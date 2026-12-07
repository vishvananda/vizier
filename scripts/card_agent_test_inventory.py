"""Record expected Rust inventory additions from trusted jobs or exact tests."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path
import sys

from card_agent_rust_test import parse


POLICY = "policy/required-tests.json"
# The jobs of one frozen integration batch (card_agent_optimistic.MAX_BATCH_PACKETS): the normalization passes
# every packet of the batch. It was 32 while a batch held at most sixteen.
MAX_TRUSTED_JOBS = 128


def declared_tests(jobs: list[dict]) -> list[str]:
    if not isinstance(jobs, list) or len(jobs) > MAX_TRUSTED_JOBS:
        raise ValueError(f"test inventory requires at most {MAX_TRUSTED_JOBS} trusted jobs")
    names = set()
    for job in jobs:
        evidence = job.get("evidence", {})
        for kind in ("compiler_tests", "roundtrip_tests", "runtime_tests"):
            tests = evidence.get(kind, [])
            if not isinstance(tests, list) or len(tests) > 24:
                raise ValueError("invalid declared test inventory")
            for test in tests:
                names.add(parse(test).selection_name)
    return sorted(names)


def digest(names: list[str]) -> str:
    return hashlib.sha256(("\n".join(names) + "\n").encode()).hexdigest()


def extend(root: Path, jobs: list[dict]) -> dict:
    return _extend(root, declared_tests(jobs))


def extend_tests(root: Path, specifications: list[str]) -> dict:
    """Record 1–8 expected additions, never observed test success."""
    if not isinstance(specifications, list) or not 1 <= len(specifications) <= 8:
        raise ValueError("test inventory requires one to eight exact Rust tests")
    return _extend(root, sorted({parse(value).selection_name for value in specifications}))


def _extend(root: Path, declared: list[str]) -> dict:
    if not declared:
        return {"added": []}
    path = root / POLICY
    if path.is_symlink() or path.resolve() != root.resolve() / POLICY:
        raise ValueError("accepted test inventory must be a regular repository file")
    original = json.loads(path.read_text())
    previous = original.get("selected_tests")
    if (original.get("schema_version") != 1 or original.get("canonical_stage") != "workspace-tests"
            or not isinstance(previous, list) or any(not isinstance(name, str) for name in previous)
            or previous != sorted(set(previous)) or original.get("selected_test_count") != len(previous)
            or original.get("selected_tests_sha256") != digest(previous)
            or not isinstance(original.get("required"), list)
            or not set(original["required"]).issubset(previous)):
        raise ValueError("accepted test inventory is inconsistent")
    added = sorted(set(declared) - set(previous))
    selected = sorted(set(previous) | set(declared))
    if added:
        updated = {**original, "selected_tests": selected,
                   "selected_test_count": len(selected), "selected_tests_sha256": digest(selected)}
        path.write_text(json.dumps(updated, indent=2, sort_keys=True) + "\n")
    # The unchanged full gate still rejects removed, skipped, missing or
    # undeclared tests. This records expected additions, not observed success.
    return {"added": added, "previous_sha256": original["selected_tests_sha256"],
            "expected_sha256": digest(selected)}


if __name__ == "__main__":
    if sys.argv[1:2] == ["--tests"]:
        print(json.dumps(extend_tests(Path.cwd(), sys.argv[2:]), sort_keys=True))
    elif len(sys.argv) != 2:
        raise SystemExit("usage: card_agent_test_inventory.py TRUSTED_JOBS_JSON")
    else:
        print(json.dumps(extend(Path.cwd(), json.loads(Path(sys.argv[1]).read_text())), sort_keys=True))
