"""Prepare derived artifacts for a foundation gate without changing its candidate."""

from __future__ import annotations

from contextlib import contextmanager
import json
from pathlib import Path
import re
import resource
import subprocess
import time

import card_agent_characterization_dispatch as characterization
import card_agent_reports as reports
import card_agent_test_inventory as test_inventory
import card_agent_test_budget as test_budget
from card_agent_process import bounded_run
from card_agent_process import git


GENERATED_PATHS = (
    r"compliance/suites/sets/(?:index|[A-Z0-9]{3})\.conf",
    r"design/unlimited/tracker\.md",
    r"fixtures/cards/(?:vertical-slice|unlimited-(?:audit|candidates|playtest)|supported-playtest)\.(?:jsonl|json)",
    r"fixtures/cards/sets/[A-Z0-9]{3}/(?:audit\.json|candidates\.jsonl)",
    r"fixtures/bench/board-keys\.txt",
    r"fixtures/cardpacks/(?:sets/[A-Z0-9]{3}-playtest|vertical-slice|unlimited-playtest|supported-playtest)\.(?:vzc|evidence|manifest\.json)",
    r"fixtures/cardpacks/supported-playtest/"
    r"(?:(?:release|core|evidence)\.bin|shards/[0-9a-f]{2}\.bin|ledger\.txt|cards\.evidence)",
    r"fixtures/client-kernel/transcript-v1\.json",
    r"fixtures/protocol/mtg_reconnect\.textproto",
    r"policy/card-scale-middle-tier-census\.json",
    r"policy/required-tests\.json",
)
# What a packet that only adds cases changes: a case pair per card, the card's support shard and the set's
# playtest evidence, which is one of the generated paths above and which publication regenerates. A batch whose
# every candidate stays inside this allowance merges mechanically and the coordinator integrates it without a
# model turn (card_agent_integrator_cases_only). Anything else, including a 2ED packet's
# fixtures/cardpacks/unlimited-playtest.evidence, goes to the model as before.
CASES_ONLY_PATHS = (
    r"compliance/cases/sets/.+",
    r"fixtures/card-support/.+",
    r"fixtures/cardpacks/sets/[^/]+-playtest\.evidence",
)


def cases_only_violations(paths) -> list[str]:
    """The paths a cases-only packet may not change, in order."""
    return [path for path in paths if not any(re.fullmatch(pattern, path) for pattern in CASES_ONLY_PATHS)]


def cases_only(paths) -> bool:
    """Whether a change stays inside the cases-only allowance; a change of nothing is not cases-only."""
    paths = list(paths)
    return bool(paths) and not cases_only_violations(paths)


def changed_paths(root: Path, *, characterization_record: dict | None = None,
                  characterization_authority=None) -> list[str]:
    paths = set(git(root, "diff", "HEAD", "--name-only", "-z").split("\0"))
    paths.update(git(root, "diff", "--cached", "HEAD", "--name-only", "-z").split("\0"))
    paths.update(git(root, "ls-files", "--others", "--exclude-standard", "-z").split("\0"))
    paths.discard("")
    for name in sorted(paths):
        path = root / name
        if (path.is_symlink() or not path.is_file()
                or path.resolve() != root.resolve() / name):
            raise ValueError(f"publication changed a non-generated path; validator slot retained: {name}")
        if name == characterization.BASELINE:
            characterization.require_refresh(root, characterization_record,
                **({"authority": characterization_authority} if characterization_authority is not None else {}))
        elif not any(re.fullmatch(pattern, name) for pattern in GENERATED_PATHS):
            raise ValueError(f"publication changed a non-generated path; validator slot retained: {name}")
    return sorted(paths)


def retain_generated_changes(root: Path, paths: list[str], patch_path: Path, message: str,
                             *, base: str = "HEAD") -> dict:
    git(root, "add", "--", *paths)
    if not patch_path.exists():
        with patch_path.open("xb") as patch:
            bounded_run(("git", "diff", "--cached", "--binary", base),
                        cwd=root, check=True, stdout=patch)
    git(root, "-c", "user.name=Vizier Card Validator", "-c",
        "user.email=card-agent@vizier.invalid", "commit", "-m", message)
    return {"paths": paths, "patch": reports.describe(patch_path),
            "partial_commit": git(root, "rev-parse", "HEAD"),
            "partial_tree": git(root, "rev-parse", "HEAD^{tree}")}


def recover(root: Path, failed_record_path: Path, candidate: dict, *, characterization_authority=None) -> dict:
    """Recover an inactive, locked slot; the host must fence its queue lease first."""
    if (git(root, "rev-parse", "--abbrev-ref", "HEAD") != "HEAD"
            or git(root, "rev-parse", "HEAD") != candidate["commit"]
            or git(root, "rev-parse", "HEAD^{tree}") != candidate["tree"]):
        raise ValueError("publication recovery requires the exact detached candidate")
    if failed_record_path.is_symlink() or not failed_record_path.is_file():
        raise ValueError("publication recovery requires the retained failed record")
    failed = json.loads(failed_record_path.read_text())
    if (failed.get("contract") != "card-validation-publication-v1" or failed.get("status") != "failed"
            or failed.get("candidate_commit") != candidate["commit"] or failed.get("candidate_tree") != candidate["tree"]):
        raise ValueError("publication recovery record does not match the failed candidate")
    paths = changed_paths(root, characterization_record=failed.get("characterization"),
                          characterization_authority=characterization_authority)
    output = failed_record_path.parent
    record_path = output / "validation-publication-recovery.json"
    patch_path = output / "validation-publication-recovery.patch"
    if record_path.exists() or record_path.is_symlink() or patch_path.exists() or patch_path.is_symlink():
        raise ValueError("publication recovery evidence paths must be new")
    if not paths:
        raise ValueError("publication recovery requires retained generated changes")
    record = {"contract": "card-validation-publication-recovery-v1", "status": "retained",
              "candidate_commit": candidate["commit"], "candidate_tree": candidate["tree"],
              "failed_record": reports.describe(failed_record_path),
              **retain_generated_changes(root, paths, patch_path, "Retain quarantined validator artifact generation")}
    record_path.write_text(json.dumps(record, indent=2, sort_keys=True) + "\n")
    git(root, "switch", "--detach", candidate["commit"])
    if git(root, "status", "--porcelain") or git(root, "rev-parse", "HEAD^{tree}") != candidate["tree"]:
        raise ValueError("publication recovery did not restore the immutable candidate")
    record["status"] = "restored"
    record_path.write_text(json.dumps(record, indent=2, sort_keys=True) + "\n")
    return record


@contextmanager
def prepared(root: Path, output: Path, candidate: dict, publish, *, jobs: list[dict] | None = None,
             resolve_characterization_authority=None):
    """Only the trusted publisher writes here; the model's grant does not expand."""
    original = git(root, "rev-parse", "HEAD")
    if git(root, "rev-parse", "--abbrev-ref", "HEAD") != "HEAD":
        raise ValueError("foundation publication requires a detached validator")
    if original != candidate["commit"] or git(root, "status", "--porcelain"):
        raise ValueError("foundation publication requires the clean original candidate")
    if git(root, "rev-parse", "HEAD^{tree}") != candidate["tree"]:
        raise ValueError("foundation publication candidate tree mismatch")
    record_path = output / "validation-publication.json"
    patch_path = output / "validation-publication.patch"
    if record_path.exists() or patch_path.exists():
        raise ValueError("validation publication evidence paths must be new")
    record = {
        "contract": "card-validation-publication-v1",
        "candidate_commit": original, "candidate_tree": candidate["tree"],
        "command": ["scripts/update-publication-artifacts.sh"],
        "status": "preparing",
    }
    started = time.monotonic()
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    authority = None
    try:
        record["test_budget_policy"] = test_budget.apply(root)
        publication_base = git(root, "rev-parse", "HEAD")
        publish(tuple(record["command"]))
        if git(root, "diff", "HEAD", "--", test_inventory.POLICY):
            raise ValueError("publisher changed the accepted test inventory")
        record["test_inventory"] = test_inventory.extend(root, jobs or [])
        paths = changed_paths(root)
        if git(root, "rev-parse", "HEAD") != publication_base:
            raise ValueError("publisher changed candidate history")
        if paths:
            git(root, "add", "--", *paths)
            git(root, "-c", "user.name=Vizier Card Validator", "-c",
                "user.email=card-agent@vizier.invalid", "commit", "-m",
                "Prepare disposable foundation publication source")
        record["publication_source_commit"] = git(root, "rev-parse", "HEAD")
        record["publication_source_tree"] = git(root, "rev-parse", "HEAD^{tree}")
        base = candidate.get("base_commit")
        if base is None:
            bases = {job["base_commit"] for job in jobs or [] if job.get("base_commit")}
            if len(bases) == 1:
                base = bases.pop()
        if (root / characterization.BASELINE).exists() and base is None:
            raise ValueError("characterization publication requires the assigned accepted base")
        if base is not None:
            authority = (resolve_characterization_authority(base, record["publication_source_commit"])
                         if resolve_characterization_authority is not None else None)
            record["characterization"] = characterization.refresh(
                root, output / "characterization", base_commit=base,
                **({"authority": authority} if authority is not None else {}))
        refreshed_paths = changed_paths(root, characterization_record=record.get("characterization"),
                                        characterization_authority=authority)
        if refreshed_paths:
            git(root, "add", "--", *refreshed_paths)
        paths = sorted(set(paths) | set(refreshed_paths))
        after = resource.getrusage(resource.RUSAGE_CHILDREN)
        record.update(
            elapsed_seconds=round(time.monotonic() - started, 3),
            child_user_seconds=round(after.ru_utime - before.ru_utime, 3),
            child_system_seconds=round(after.ru_stime - before.ru_stime, 3),
        )
        with patch_path.open("xb") as patch:
            bounded_run(("git", "diff", "--cached", "--binary", original),
                        cwd=root, check=True, stdout=patch)
        record.update(status="prepared", paths=paths,
                      validation_tree=git(root, "write-tree"),
                      patch=reports.describe(patch_path))
        # No candidate/branch/bundle is replaced. A temporary local commit lets
        # normal git switch restore the validator after success or gate failure.
        if refreshed_paths:
            git(root, "-c", "user.name=Vizier Card Validator", "-c",
                "user.email=card-agent@vizier.invalid", "commit", "-m",
                "Prepare disposable foundation validation artifacts")
        record["validation_commit"] = git(root, "rev-parse", "HEAD")
        record_path.write_text(json.dumps(record, indent=2, sort_keys=True) + "\n")
        yield [reports.describe(record_path), reports.describe(patch_path),
               *characterization.retained_artifacts(output / "characterization")]
    except BaseException as error:
        if not record_path.exists():
            record.update(status="failed", error=str(error),
                          elapsed_seconds=round(time.monotonic() - started, 3))
            record_path.write_text(json.dumps(record, indent=2, sort_keys=True) + "\n")
        raise
    finally:
        # Unexpected writes are quarantined instead of being swept away.
        paths = changed_paths(root, characterization_record=record.get("characterization"),
                              characterization_authority=authority)
        if paths:
            retained = retain_generated_changes(root, paths, patch_path, "Retain incomplete validator artifact generation",
                                                base=original)
            if record["status"] == "failed":
                record.update(retained)
                record_path.write_text(json.dumps(record, indent=2, sort_keys=True) + "\n")
        if not patch_path.exists() and record.get("publication_source_commit") != original and record.get("publication_source_commit"):
            with patch_path.open("xb") as patch:
                bounded_run(("git", "diff", "--binary", original), cwd=root, check=True, stdout=patch)
            record["patch"] = reports.describe(patch_path)
            record_path.write_text(json.dumps(record, indent=2, sort_keys=True) + "\n")
        git(root, "switch", "--detach", original)
        if git(root, "status", "--porcelain") or git(root, "rev-parse", "HEAD^{tree}") != candidate["tree"]:
            raise ValueError("validator did not restore the immutable candidate")
