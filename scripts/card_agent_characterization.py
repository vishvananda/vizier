#!/usr/bin/env python3
"""Refresh catalog-bound snapshots only after paired, full-state equivalence proof.

The caller owns its fixed validator/build slot for the whole operation. Probes
run sequentially against immutable trees in disposable diagnostic worktrees;
the trusted Rust template never becomes part of either source tree.
"""

from __future__ import annotations

import argparse
from contextlib import contextmanager
import hashlib
import json
from pathlib import Path
import re
import subprocess
import tempfile

import card_agent_reports as reports
from card_agent_process import bounded_run
from card_agent_resources import exclusive_check_lock, verification_environment
from card_agent_process import git
import card_agent_store as store
from card_agent_store import sha256_bytes as digest


BASELINE = "policy/card-scale-behavior.json"
CHARACTERIZATION = "crates/vizier-compliance/src/characterization_tests.rs"
TEMPLATE = Path(__file__).with_name("card-agent-characterization-probe.rs")
PROOF_SOURCES = (
    CHARACTERIZATION, "Cargo.lock", "Cargo.toml", ":(glob)**/Cargo.toml",
    "crates/vizier-core/src", "crates/vizier-magic-state/src/state",
    "crates/vizier-magic-wire", "crates/vizier-protocol",
)
# This reviewed leaf is excluded only through the verified, unchanged module
# chain below. The probe tests vizier-compliance --lib; its wire dependency is
# compiled without cfg(test), including when --all-features is selected.
# Do not infer runtime exclusion from a *_tests.rs filename.
TEST_ONLY_PROOF_SOURCES = {
    "crates/vizier-magic-wire/src/wire/checkpoint_evaluation_draw_chain_tests.rs": (
        ("crates/vizier-magic-wire/src/wire/checkpoint.rs",
         b'#[cfg(test)]\n#[path = "checkpoint_tests.rs"]\nmod tests;'),
        ("crates/vizier-magic-wire/src/wire/checkpoint_tests.rs",
         b'#[path = "checkpoint_evaluation_tests.rs"]\nmod evaluation_tests;'),
        ("crates/vizier-magic-wire/src/wire/checkpoint_evaluation_tests.rs",
         b'#[path = "checkpoint_evaluation_draw_chain_tests.rs"]\nmod draw_chains;'),
    ),
}
# Rules queries can share a file with protected state declarations. Permit only
# the reviewed function body, never its signature, imports, types or siblings.
# This does not waive the paired full-state proof or independent rule review.
RULE_QUERY_PROOF_SOURCES = {
    "crates/vizier-magic-state/src/state/characteristics.rs":
        b"pub fn duration_active(state: &MagicState, duration: &Duration) -> bool {\n",
}
IDENTITY = ("cluster", "card", "case")
HASHES = ("command_trace_hash", "event_chain_hash")
CASE_KEYS = (*IDENTITY, *HASHES)
LEGACY_CASE_KEYS = (*CASE_KEYS, "state_hash")
SEMANTIC = (*IDENTITY, "command_trace_hash", "event_chain_hash", "normalized_state_hash",
            "normalized_wire_state_hex", "ruleset_hash", "engine_build", "format_hash")
REFRESH_CONTRACT = "card-characterization-refresh-v1"
REBASELINE_CONTRACT = "card-characterization-rebaseline-v1"
# Owner decision, 2026-09-11: existing saves, replays and recorded behavior
# hashes need not stay byte-compatible when cards are added. When the strict
# paired proof finds a semantic difference, the baseline is re-recorded from
# the candidate's own probe. Every case must still exist with the same
# identity, the accepted base must still reproduce the retained baseline, the
# cases' .check assertions and the full suite still gate the candidate, and
# independent review sees each re-recorded case. Set True to restore the
# strict proof as the only accepted refresh.
COMPATIBILITY_REQUIRED = False


class SemanticDifference(ValueError):
    """The candidate's probe differs from the accepted base beyond the catalog header."""


def blob(root: Path, commit: str, name: str) -> bytes:
    return bounded_run(("git", "show", f"{commit}:{name}"), cwd=root,
                       check=True, stdout=subprocess.PIPE).stdout


def encoded(value: object) -> bytes:
    return (json.dumps(value, indent=2, sort_keys=True) + "\n").encode()


class _Commit:
    """One side of a proof-source comparison: an exact commit."""

    def __init__(self, root: Path, commit: str):
        self.root, self.commit = root, commit

    def regular(self, name: str) -> bool:
        entry = git(self.root, "ls-tree", self.commit, "--", name)
        return re.fullmatch(r"100644 blob [0-9a-f]{40}\t" + re.escape(name), entry) is not None

    def read(self, name: str) -> bytes:
        return blob(self.root, self.commit, name)


class _Worktree:
    """The other side for an editor's uncommitted worktree, as it would commit."""

    def __init__(self, root: Path):
        self.root = root

    def regular(self, name: str) -> bool:
        path = self.root / name
        return path.is_file() and not path.is_symlink() and not path.stat().st_mode & 0o111

    def read(self, name: str) -> bytes:
        return (self.root / name).read_bytes()


def require_proof_sources(root: Path, base: str, source: str, case_paths: list[str]) -> None:
    changed = set(git(root, "diff", "--name-only", base, source, "--", *PROOF_SOURCES, *case_paths).splitlines())
    check_proof_changes(changed, _Commit(root, base), _Commit(root, source))


def baseline_case_paths(baseline: dict) -> list[str]:
    return [name for case in baseline["cases"]
            for name in (case["case"], str(Path(case["case"]).with_suffix(".check")))]


def require_worktree_proof_sources(root: Path, base: str) -> bool:
    """The same proof-source fence for an uncommitted editor worktree.

    Publication runs require_proof_sources on the committed candidate; an
    editor audit runs this form so the fence is an exit criterion. Untracked
    files count because the candidate commit will add them. Returns whether
    a characterization baseline applies at this base.
    """
    if not git(root, "ls-tree", base, "--", BASELINE):
        return False
    case_paths = baseline_case_paths(baseline_value(blob(root, base, BASELINE)))
    pathspecs = (*PROOF_SOURCES, *case_paths)
    changed = set(git(root, "diff", "--name-only", base, "--", *pathspecs).splitlines())
    changed |= set(git(root, "ls-files", "--others", "--exclude-standard", "--", *pathspecs).splitlines())
    check_proof_changes(set(filter(None, changed)), _Commit(root, base), _Worktree(root))
    return True


def check_proof_changes(changed: set[str], before, after) -> None:
    forbidden = changed - TEST_ONLY_PROOF_SOURCES.keys() - RULE_QUERY_PROOF_SOURCES.keys()
    if forbidden:
        raise ValueError("characterization proof source, serialization, or existing case changed: "
                         + ", ".join(sorted(forbidden)))
    for name in changed & RULE_QUERY_PROOF_SOURCES.keys():
        signature = RULE_QUERY_PROOF_SOURCES[name]
        regions = []
        for side in (before, after):
            if not side.regular(name):
                raise ValueError("characterization rule query requires existing regular files")
            data = side.read(name)
            matches = list(re.finditer(rb"(?m)^" + re.escape(signature) + rb".*?^}\n", data, re.DOTALL))
            if len(matches) != 1:
                raise ValueError("characterization rule query signature or boundary changed: " + name)
            match = matches[0]
            regions.append((data[:match.start()], data[match.end():]))
        if regions[0] != regions[1]:
            raise ValueError("characterization proof source outside reviewed rule query changed: " + name)
    for leaf in changed & TEST_ONLY_PROOF_SOURCES.keys():
        chain = TEST_ONLY_PROOF_SOURCES[leaf]
        for name in (leaf, *(name for name, _ in chain)):
            if not all(side.regular(name) for side in (before, after)):
                raise ValueError("characterization test-only source requires existing regular files")
        for name, declaration in chain:
            old, new = before.read(name), after.read(name)
            pattern = rb"(?m)^" + re.escape(declaration) + rb"$"
            if old != new or any(len(re.findall(pattern, data)) != 1 for data in (old, new)):
                raise ValueError("characterization test-only source lost its unchanged cfg(test) module chain")


def baseline_value(data: bytes) -> dict:
    value = json.loads(data)
    if (not isinstance(value, dict) or set(value) != {"schema", "hash_domains", "cases"}
            or value["schema"] != 1 or not isinstance(value["hash_domains"], dict)
            or not isinstance(value["cases"], list) or len(value["cases"]) != 24):
        raise ValueError("characterization refresh requires the existing schema-1, 24-case baseline")
    case_keys = set(value["cases"][0])
    if case_keys not in (set(CASE_KEYS), set(LEGACY_CASE_KEYS)):
        raise ValueError("noncanonical characterization baseline case")
    hash_keys = HASHES + (("state_hash",) if "state_hash" in case_keys else ())
    seen = set()
    for case in value["cases"]:
        if (not isinstance(case, dict) or set(case) != case_keys
                or any(not isinstance(case[key], str) or not case[key] for key in IDENTITY)
                or any(not isinstance(case[key], str) or not re.fullmatch(r"[0-9a-f]{64}", case[key]) for key in hash_keys)):
            raise ValueError("noncanonical characterization baseline case")
        path = Path(case["case"])
        if (path.is_absolute() or ".." in path.parts or path.as_posix() != case["case"]
                or not case["case"].startswith("compliance/cases/") or path.suffix != ".mtg"
                or case["case"] in seen):
            raise ValueError("noncanonical or duplicate characterization case identity")
        seen.add(case["case"])
    return value


def prove(baseline: dict, base: dict, source: dict, *, rebaseline: bool = False) -> dict:
    """Anchor production hashes, then compare complete normalized state bytes.

    A rebaseline keeps every structural and base-reproduction check but takes
    both recorded hashes from the candidate instead of requiring them to
    match the base."""
    for probe in (base, source):
        if (probe.get("schema") != baseline["schema"]
                or probe.get("normalization") != "match_header.cardpack_hash=zero256"
                or probe.get("hash_domains") != baseline["hash_domains"]
                or not isinstance(probe.get("cases"), list)
                or len(probe["cases"]) != len(baseline["cases"])):
            raise ValueError("characterization probe changed schema, domains, or case count")
    refreshed = json.loads(json.dumps(baseline))
    for expected, old, new, result in zip(baseline["cases"], base["cases"], source["cases"], refreshed["cases"], strict=True):
        if {key: old.get(key) for key in CASE_KEYS} != expected:
            raise ValueError(f"accepted base does not reproduce retained baseline: {expected['case']}")
        for key in SEMANTIC:
            if not isinstance(old.get(key), str) or not old[key] or not isinstance(new.get(key), str) or not new[key]:
                raise ValueError(f"characterization probe lacks {key}: {expected['case']}")
            if old[key] != new[key] and (key in IDENTITY or not rebaseline):
                raise SemanticDifference(f"characterization semantic proof differs in {key}: {expected['case']}")
        for probe in (old, new):
            for key in (*HASHES, "normalized_state_hash", "normalized_wire_state_sha256", "cardpack_hash"):
                if not isinstance(probe.get(key), str) or not re.fullmatch(r"[0-9a-f]{64}", probe[key]):
                    raise ValueError(f"noncanonical characterization probe hash: {key}")
            wire = probe["normalized_wire_state_hex"]
            if (not re.fullmatch(r"(?:[0-9a-f]{2})+", wire)
                    or store.sha256_bytes(bytes.fromhex(wire)) != probe["normalized_wire_state_sha256"]):
                raise ValueError("normalized state bytes do not match their digest")
        if rebaseline:
            result.update({key: new[key] for key in HASHES})
            continue
    return refreshed


@contextmanager
def diagnostic_tree(root: Path, commit: str, output: Path):
    parent = Path(tempfile.mkdtemp(prefix="diagnostic-", dir=output))
    tree = parent / "worktree"
    git(root, "worktree", "add", "--detach", str(tree), commit)
    path = tree / CHARACTERIZATION
    original = path.read_bytes()
    instrumented = original + b"\n" + TEMPLATE.read_bytes()
    try:
        path.write_bytes(instrumented)
        yield tree
    finally:
        # Never hide a diagnostic that wrote outside the exact trusted hook.
        if path.is_symlink() or path.read_bytes() != instrumented:
            raise ValueError(f"diagnostic source changed unexpectedly; retained: {tree}")
        path.write_bytes(original)
        if git(tree, "status", "--porcelain"):
            raise ValueError(f"diagnostic wrote unexpected paths; retained: {tree}")
        git(root, "worktree", "remove", str(tree))
        parent.rmdir()


def probe(root: Path, commit: str, output: Path, label: str) -> dict:
    destination = output / f"{label}-probe.json"
    environment = verification_environment()
    environment.pop("VIZIER_UPDATE_CARD_SCALE_BEHAVIOR", None)
    target = Path(environment.get("CARGO_TARGET_DIR", root / "target"))
    if not target.is_absolute():
        target = root / target
    environment["CARGO_TARGET_DIR"] = str(target.resolve())
    environment["VIZIER_CARD_CHARACTERIZATION_PROBE_OUTPUT"] = str(destination.resolve())
    with diagnostic_tree(root, commit, output) as tree:
        with (output / f"{label}-probe.log").open("xb") as log:
            bounded_run(("cargo", "test", "--locked", "-p", "vizier-compliance", "--all-features",
                         "--lib", "characterization_tests::card_agent_publication_probe", "--", "--exact"),
                        cwd=tree, env=environment, check=True, stdout=log, stderr=subprocess.STDOUT)
    if destination.is_symlink():
        raise ValueError("diagnostic output is not a regular file")
    return json.loads(destination.read_bytes())


def refresh(root: Path, output: Path, *, base_commit: str, source_commit: str | None = None,
            cache_root: Path | None = None) -> dict:
    root, output = root.resolve(), output.resolve()
    source_commit = git(root, "rev-parse", f"{source_commit or 'HEAD'}^{{commit}}")
    base_commit = git(root, "rev-parse", f"{base_commit}^{{commit}}")
    if git(root, "rev-parse", "HEAD") != source_commit or git(root, "status", "--porcelain"):
        raise ValueError("characterization proof requires a clean exact source commit")
    path = root / BASELINE
    if not path.exists() and not git(root, "ls-tree", base_commit, "--", BASELINE):
        return {"status": "absent", "reason": "source and base have no characterization baseline"}
    if path.is_symlink() or not path.is_file():
        raise ValueError("characterization baseline must be an existing regular file")
    original = blob(root, base_commit, BASELINE)
    baseline = baseline_value(original)
    source_bytes = path.read_bytes()
    source_baseline = baseline_value(source_bytes)
    identities = lambda value, keys: {**value, "cases": [{key: item[key] for key in keys} for item in value["cases"]]}
    strict = identities(source_baseline, CASE_KEYS) == identities(baseline, CASE_KEYS)
    if not strict and (COMPATIBILITY_REQUIRED or identities(source_baseline, IDENTITY) != identities(baseline, IDENTITY)):
        raise ValueError("source changed accepted characterization identities, commands, or events")
    entries = [git(root, "ls-tree", commit, "--", BASELINE).partition("\t")[0].split()
               for commit in (base_commit, source_commit)]
    if any(len(entry) != 3 or entry[:2] != ["100644", "blob"] for entry in entries) or path.stat().st_mode & 0o111:
        raise ValueError("characterization refresh requires the existing non-executable baseline")
    require_proof_sources(root, base_commit, source_commit, baseline_case_paths(baseline))
    key = {"contract": "card-characterization-proof-v1", "base_tree": git(root, "rev-parse", f"{base_commit}^{{tree}}"),
           "source_tree": git(root, "rev-parse", f"{source_commit}^{{tree}}"),
           "baseline_sha256": store.sha256_bytes(original), "template_sha256": store.sha256_bytes(TEMPLATE.read_bytes()),
           "helper_sha256": store.sha256_bytes(Path(__file__).read_bytes())}
    cache_key = store.sha256_bytes(encoded(key))
    if cache_root is None:
        cache_root = Path(git(root, "rev-parse", "--path-format=absolute", "--git-common-dir")) / "card-characterization-proof-cache"
    cache_root.mkdir(parents=True, exist_ok=True)
    output.mkdir(parents=True, exist_ok=False)
    cache = cache_root / f"{cache_key}.json"
    with exclusive_check_lock(cache_root / f"{cache_key}.lock"):
        cached = cache.exists()
        if cached:
            if cache.is_symlink() or not cache.is_file():
                raise ValueError("characterization cache is not a regular file")
            proof = json.loads(cache.read_bytes())
            if proof.get("key") != key:
                raise ValueError("characterization cache identity differs")
        else:
            proof = {"key": key, "base": probe(root, base_commit, output, "base"),
                     "source": probe(root, source_commit, output, "source")}
        rebaseline = not strict
        try:
            refreshed = prove(baseline, proof["base"], proof["source"], rebaseline=rebaseline)
        except SemanticDifference:
            if COMPATIBILITY_REQUIRED or rebaseline:
                raise
            rebaseline = True
            refreshed = prove(baseline, proof["base"], proof["source"], rebaseline=True)
        checked = HASHES if rebaseline else ()
        for accepted, current, proven in zip(baseline["cases"], source_baseline["cases"], refreshed["cases"], strict=True):
            if any(current[key] not in {accepted[key], proven[key]} for key in checked):
                raise ValueError("source contains an unproven characterization behavior hash")
        if not cached:
            with cache.open("xb") as destination:
                destination.write(encoded(proof))
    proof_path = output / "paired-proof.json"
    proof_path.write_bytes(encoded(proof))
    for label in ("base", "source"):
        destination = output / f"{label}-probe.json"
        if not destination.exists():
            destination.write_bytes(encoded(proof[label]))
    if (git(root, "rev-parse", "HEAD") != source_commit or git(root, "status", "--porcelain")
            or path.read_bytes() != source_bytes):
        raise ValueError("source changed during characterization proof")
    changed = sum(any(old[key] != new[key] for key in HASHES)
                  for old, new in zip(source_baseline["cases"], refreshed["cases"], strict=True))
    # Match the existing generator's JSON field order and formatting exactly.
    if changed:
        path.write_text(json.dumps(refreshed, indent=2) + "\n")
    record = {"contract": REBASELINE_CONTRACT if rebaseline else REFRESH_CONTRACT, "status": "proven",
              "base_commit": base_commit, "source_commit": source_commit, "cache_key": cache_key,
              "cache_hit": cached, "changed_state_hashes": changed, "proof": reports.describe(proof_path),
              "base_probe": reports.describe(output / "base-probe.json"),
              "source_probe": reports.describe(output / "source-probe.json"),
              "baseline_sha256": store.sha256_bytes(path.read_bytes())}
    if rebaseline:
        # Review sees exactly which accepted behavior hashes moved.
        record["rebaselined_cases"] = [new["case"] for old, new in zip(baseline["cases"], refreshed["cases"], strict=True)
                                       if any(old[key] != new[key] for key in ("command_trace_hash", "event_chain_hash"))]
    record_path = output / "characterization-refresh.json"
    record_path.write_bytes(encoded(record))
    return {**record, "record": reports.describe(record_path)}


def retained_artifacts(output: Path) -> list[dict]:
    record_path = output / "characterization-refresh.json"
    if not record_path.exists():
        return []
    record = json.loads(record_path.read_bytes())
    artifacts = [reports.describe(record_path)]
    for key in ("proof", "base_probe", "source_probe"):
        artifact = record[key]
        if reports.describe(Path(artifact["path"])) != artifact:
            raise ValueError("retained characterization evidence changed")
        artifacts.append(artifact)
    for label in ("base", "source"):
        path = output / f"{label}-probe.log"
        if path.exists():
            artifacts.append(reports.describe(path))
    return artifacts


def require_refresh(root: Path, record: dict | None) -> None:
    if not record or record.get("status") != "proven":
        raise ValueError("characterization baseline refresh requires paired semantic proof")
    rebaseline = record.get("contract") == REBASELINE_CONTRACT
    if rebaseline and COMPATIBILITY_REQUIRED:
        raise ValueError("characterization rebaseline requires the strict proof while compatibility is required")
    artifact = record["proof"]
    if reports.describe(Path(artifact["path"])) != artifact:
        raise ValueError("characterization proof evidence changed")
    proof = json.loads(Path(artifact["path"]).read_bytes())
    original = blob(root, record["base_commit"], BASELINE)
    key = proof["key"]
    if (store.sha256_bytes(encoded(key)) != record["cache_key"]
            or key["baseline_sha256"] != store.sha256_bytes(original)
            or key["base_tree"] != git(root, "rev-parse", f"{record['base_commit']}^{{tree}}")
            or key["source_tree"] != git(root, "rev-parse", f"{record['source_commit']}^{{tree}}")
            or key["template_sha256"] != store.sha256_bytes(TEMPLATE.read_bytes())
            or key["helper_sha256"] != store.sha256_bytes(Path(__file__).read_bytes())):
        raise ValueError("characterization proof does not match its exact source and exporter")
    paths = set()
    for arguments in (("diff", "--name-only", record["source_commit"], "HEAD", "--"),
                      ("diff", "--name-only", record["source_commit"], "--"),
                      ("diff", "--cached", "--name-only", record["source_commit"], "--"),
                      ("ls-files", "--others", "--exclude-standard")):
        paths.update(git(root, *arguments).splitlines())
    if paths - {BASELINE}:
        raise ValueError("characterization proof is stale for the current source tree")
    baseline = baseline_value(original)
    expected = prove(baseline, proof["base"], proof["source"], rebaseline=rebaseline)
    actual = (root / BASELINE).read_bytes()
    if ((root / BASELINE).stat().st_mode & 0o111 or json.loads(actual) != expected
            or store.sha256_bytes(actual) != record["baseline_sha256"]):
        raise ValueError("publisher changed the proven characterization refresh")


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--base-commit", required=True)
    parser.add_argument("--source-commit")
    arguments = parser.parse_args()
    print(json.dumps(refresh(arguments.root, arguments.output, base_commit=arguments.base_commit,
                             source_commit=arguments.source_commit), sort_keys=True))


if __name__ == "__main__":
    main()
