"""Bind native catalog identity evidence to one baseline-only final commit.

The native producer owns execution and complete artifact verification. This
adapter adds no normalization and grants no production-gate or card credit.
"""

import copy
import importlib
import json
from pathlib import Path

import card_agent_characterization as legacy
import card_agent_publish as publisher
import card_agent_reports as reports
import card_agent_review as review
import card_agent_review_evidence as evidence
from card_agent_epoch_checkpoint import artifact

CONTRACT = "card-catalog-characterization-binding-v1"
NATIVE = "card-catalog-identity-proof-v1"
FRAGMENT = "card-catalog-characterization-review-fragment-v1"
ROLES = {"base_probe", "source_probe", "common_input", "common_result", "base_log", "source_log", "common_log"}
MAX_ARTIFACT_BYTES = 64 * 1024 * 1024
SCOPE_LIMIT = ("The trusted executor verifies the complete registered raw exports and native replay artifacts. "
    "The model receives per-domain coverage/digests, the complete printing changes and hash ledgers, and committed tooling. "
    "Full ID/reference vectors and raw state/event exports remain in the registered artifacts, not model attachments. "
    "This proof covers the retained 24 characterization cases; it does not accept cards or replace exact-tree review and the full gate.")


def _native():
    try:
        return importlib.import_module("card_agent_catalog_identity")
    except ImportError as error:
        raise ValueError("the production catalog identity verifier is unavailable") from error


def _artifacts(record):
    if not isinstance(record.get("artifacts"), dict) or set(record["artifacts"]) != ROLES:
        raise ValueError("catalog characterization needs its complete native artifact group")
    normalized, local = {}, []
    for role, saved in sorted(record["artifacts"].items()):
        if not isinstance(saved, dict) or set(saved) != {"path", "sha256", "media_type"}:
            raise ValueError("catalog characterization has a noncanonical artifact descriptor")
        path = Path(saved["path"])
        if reports.describe(path) != saved or not 0 < path.stat().st_size <= MAX_ARTIFACT_BYTES:
            raise ValueError("catalog characterization artifact changed or exceeds its bound")
        normalized[role] = {"sha256": saved["sha256"], "media_type": saved["media_type"], "size_bytes": path.stat().st_size}
        local.append(saved)
    return normalized, local


def _tooling(native, key):
    """Expose the committed producer, not a same-named engine-target helper."""
    root = Path(native.__file__).resolve().parents[1]
    commit = key["workflow_commit"]
    tree = publisher.exact_commit(root, commit)
    files = []
    for path, checksum in sorted(key["tools"].items()):
        location = Path(path)
        if (location.is_absolute() or ".." in location.parts or location.as_posix() != path
                or not path.startswith("scripts/") or location.suffix not in {".py", ".rs"}):
            raise ValueError("catalog identity tooling requires exact repository script paths")
        entry = publisher.git(root, "ls-tree", commit, "--", path)
        data = legacy.blob(root, commit, path)
        if not entry.startswith("100644 blob ") or legacy.digest(data) != checksum:
            raise ValueError("catalog identity producer differs from its committed tooling")
        files.append({"path": path, "sha256": checksum, "source_utf8": data.decode("utf-8")})
    if not files:
        raise ValueError("catalog identity proof omitted its trusted producer and verifier")
    return {"workflow_commit": commit, "workflow_tree": tree, "files": files}


def check(repo, base, target, record):
    """Recompute proof from full retained artifacts; never run a native workload."""
    if (not isinstance(record, dict) or record.get("contract") != NATIVE
            or set(record) != {"contract", "base_commit", "source_commit", "key", "artifacts", "invocations"}):
        raise ValueError("catalog characterization requires the production native proof contract")
    repo = Path(repo)
    base_tree, target_tree = publisher.exact_commit(repo, base), publisher.exact_commit(repo, target)
    source = record.get("source_commit")
    source_tree = publisher.exact_commit(repo, source)
    if (record.get("base_commit") != base or source == target or base == source
            or publisher.git(repo, "merge-base", base, source) != base
            or publisher.git(repo, "merge-base", source, target) != source
            or record["key"].get("base_tree") != base_tree or record["key"].get("source_tree") != source_tree):
        raise ValueError("catalog characterization changed its accepted base, source or target")
    changed = publisher.git(repo, "diff", "--name-only", source, target, "--").splitlines()
    if changed != [legacy.BASELINE]:
        raise ValueError("catalog proof permits only the exact baseline change after its source")
    for commit in (base, source, target):
        if not publisher.git(repo, "ls-tree", commit, "--", legacy.BASELINE).startswith("100644 blob "):
            raise ValueError("catalog baseline must remain an existing non-executable regular file")
    original = legacy.blob(repo, base, legacy.BASELINE)
    if (legacy.blob(repo, source, legacy.BASELINE) != original
            or record["key"].get("baseline_sha256") != legacy.digest(original)):
        raise ValueError("catalog source must retain the unchanged accepted baseline")
    baseline = legacy.baseline_value(original)
    fixtures = [name for case in baseline["cases"] for name in
                (case["case"], str(Path(case["case"]).with_suffix(".check")))]
    legacy.require_proof_sources(repo, base, source, fixtures)
    if publisher.git(repo, "diff", "--name-only", base, source, "--", legacy.CHARACTERIZATION, *fixtures):
        raise ValueError("catalog characterization changed the existing fixture or diagnostic owner")
    saved_artifacts, local = _artifacts(record)
    native = _native()
    proven = native.verify(repo, record)
    expected = legacy.baseline_value(review.canonical_bytes(proven["expected_baseline"]))
    # Dense catalog IDs may change native event/state hashes; command traces,
    # case identities, domains, order and schema are still exact obligations.
    def unchanged(value):
        return {**value, "cases": [{k: v for k, v in case.items() if k != "event_chain_hash"}
                                    for case in value["cases"]]}
    # Match the existing generator's formatting and retained key order. The
    # verifier proves values, not a license to rewrite the baseline's layout.
    refreshed = copy.deepcopy(baseline)
    for saved, proven_case in zip(refreshed["cases"], expected["cases"], strict=True):
        saved["event_chain_hash"] = proven_case["event_chain_hash"]
    actual = legacy.blob(repo, target, legacy.BASELINE)
    if (unchanged(expected) != unchanged(baseline)
            or actual != (json.dumps(refreshed, indent=2) + "\n").encode()):
        raise ValueError("catalog target differs from the exact native-proven baseline bytes")
    tooling = _tooling(native, record["key"])
    if _artifacts(record)[0] != saved_artifacts:
        raise ValueError("catalog proof artifacts changed during verification")
    stable_record = {**copy.deepcopy(record), "artifacts": saved_artifacts}
    bound = {"contract": CONTRACT, "key": {"native_contract": NATIVE, "native_key": copy.deepcopy(record["key"]),
        "base_commit": base, "base_tree": base_tree, "source_commit": source, "source_tree": source_tree,
        "target_commit": target, "target_tree": target_tree},
        "baseline": {"path": legacy.BASELINE, "before_sha256": legacy.digest(original), "after_sha256": legacy.digest(actual),
            "before_blob": publisher.git(repo, "rev-parse", f"{base}:{legacy.BASELINE}"),
            "after_blob": publisher.git(repo, "rev-parse", f"{target}:{legacy.BASELINE}")},
        "proof": stable_record, "summary": proven["summary"], "correspondence": proven["correspondence"], "tooling": tooling}
    return {"binding": bound, "artifacts": local, "review_items": review_items(bound)}


def identity(stable):
    """Output paths, execution logs or timings cannot buy another model review."""
    if stable.get("contract") != CONTRACT:
        raise ValueError("unknown catalog characterization binding")
    return review.digest(stable["key"])


def restore(db, stable):
    """Recover original proof inputs by registered digest, not old local paths."""
    identity(stable)
    record = copy.deepcopy(stable["proof"])
    if record.get("contract") != NATIVE or set(record.get("artifacts", {})) != ROLES:
        raise ValueError("retained catalog proof changed its artifact group")
    for role, saved in record["artifacts"].items():
        if set(saved) != {"sha256", "media_type", "size_bytes"}:
            raise ValueError("retained catalog artifact manifest is noncanonical")
        path = artifact(db, saved["sha256"])
        if not 0 < path.stat().st_size == saved["size_bytes"] <= MAX_ARTIFACT_BYTES:
            raise ValueError("retained catalog proof artifact size changed")
        current = reports.describe(path)
        if current["media_type"] != saved["media_type"]:
            raise ValueError("retained catalog proof artifact type changed")
        record["artifacts"][role] = current
    return record


def _fragments(label, value, scope):
    """Transport one complete JSON document through existing bounded attachments."""
    data = review.canonical_bytes(value).decode()
    checksum, size = evidence.sha256(data.encode()), len(data.encode())
    def item(fragment, index, count):
        value = {"contract": FRAGMENT, "document": label, "index": index, "count": count,
                 "document_sha256": checksum, "document_size_bytes": size, "json_fragment": fragment}
        return evidence.attachment(f"catalog-characterization-{label}-{index:02d}", f"catalog-{label}-{index:02d}.json",
                                   review.canonical_bytes(value), scope)
    chunks = [data]
    index = 0
    while index < len(chunks):
        try:
            item(chunks[index], 15, 16)
        except ValueError:
            fragment = chunks[index]
            if len(chunks) >= 16 or len(fragment) < 2:
                raise ValueError("complete catalog characterization evidence exceeds review attachment bounds") from None
            half = len(fragment) // 2
            chunks[index:index + 1] = [fragment[:half], fragment[half:]]
            continue
        index += 1
    return [item(chunk, index, len(chunks)) for index, chunk in enumerate(chunks)]


def review_items(stable):
    identity(stable)
    scope = {key: stable["key"][key] for key in ("base_commit", "base_tree", "source_commit", "source_tree",
                                                "target_commit", "target_tree")}
    documents = {"proof": {"contract": CONTRACT, "binding": scope, "key": stable["key"], "baseline": stable["baseline"],
        "artifacts": stable["proof"]["artifacts"], "invocations": stable["proof"]["invocations"],
        "summary": stable["summary"], "scope_limit": SCOPE_LIMIT},
        "correspondence": stable["correspondence"], "tooling": stable["tooling"]}
    items = [item for label, value in documents.items() for item in _fragments(label, value, scope)]
    if len(items) > 16:
        raise ValueError("complete catalog characterization evidence exceeds the shared 16-item limit")
    return items
