"""Select workflow tests and bind their receipt to the tested tooling inputs.

Engine batches consume an existing workflow receipt. Changing an engine source,
card fixture or generated baseline does not require retesting the controller.
"""

from __future__ import annotations

import argparse
import fnmatch
import hashlib
import json
import os
from pathlib import Path
import subprocess
from card_agent_process import git
from card_agent_paths import ROOT


POLICY = "policy/python-test-lanes.json"
CONTRACT = "workflow-test-receipt-v1"
# `engine` runs in verify (the card gate) and `workflow` in the workflow receipt. A test belongs to exactly one.
# Trees before the hosted service left (2026-12-04) also name `meta`, its art, product and hosting tooling, which
# the card gate never ran; their policies stay readable.
LANES = ("engine", "workflow", "meta")


def policy(root=ROOT):
    value = json.loads((root / POLICY).read_text())
    required = {"schema", "engine", "workflow", "workflow_inputs"}
    if (value.get("schema") != 1 or not required <= set(value) <= required | {"meta"}
            or any(not isinstance(value[key], list) or not value[key]
                   or any(not isinstance(p, str) or not p for p in value[key])
                   for key in set(value) - {"schema"})):
        raise ValueError("invalid Python test lane policy")
    return value


def matches(path, patterns):
    return any(fnmatch.fnmatchcase(path, pattern) for pattern in patterns)


def select(paths, lane, configuration):
    selected = []
    for path in paths:
        owners = [name for name in LANES if matches(path.name, configuration.get(name, []))]
        if len(owners) != 1:
            raise ValueError(f"test needs exactly one lane: {path.name} ({owners})")
        if lane == "all" or lane == owners[0]:
            selected.append(path)
    return selected


def workflow_changes(paths, configuration):
    return sorted(path for path in paths if matches(path, configuration["workflow_inputs"]))


def changed_paths(root, base):
    # Disabling rename detection preserves both sides of a move across the boundary.
    commit = git(root, "rev-parse", "--verify", f"{base}^{{commit}}")
    return git(root, "diff", "--name-only", "--no-renames", commit, "HEAD", "--").splitlines()


def binding(root=ROOT):
    configuration = policy(root)
    paths = subprocess.check_output(
        ("git", "ls-files", "-z", "--cached", "--others", "--exclude-standard"), cwd=root,
    ).decode().split("\0")
    records = []
    for name in workflow_changes(set(paths) - {""}, configuration):
        path = root / name
        if not path.exists() and not path.is_symlink():
            continue
        data = os.readlink(path).encode() if path.is_symlink() else path.read_bytes()
        mode = "symlink" if path.is_symlink() else "executable" if path.stat().st_mode & 0o111 else "file"
        records.append([name, mode, hashlib.sha256(data).hexdigest()])
    dirty = git(root, "diff", "--name-only", "HEAD", "--").splitlines()
    dirty += git(root, "ls-files", "--others", "--exclude-standard").splitlines()
    return {
        "commit": git(root, "rev-parse", "HEAD"),
        "input_digest": hashlib.sha256(json.dumps(records, separators=(",", ":")).encode()).hexdigest(),
        "clean_inputs": not workflow_changes(dirty, configuration),
        "input_count": len(records),
    }


def require_receipt(path, root=ROOT):
    value = json.loads(Path(path).read_text())
    current = binding(root)
    if (value.get("contract") != CONTRACT or value.get("lane") != "workflow"
            or value.get("passed") is not True or value.get("complete") is not True
            or value.get("source", {}).get("clean_inputs") is not True
            or not current["clean_inputs"]
            or value.get("source", {}).get("input_digest") != current["input_digest"]):
        raise ValueError("a passing complete workflow receipt for these clean tooling inputs is required")
    expected = select(sorted((root / "scripts/tests").glob("test_*.*")), "workflow", policy(root))
    rows = value.get("modules", [])
    if (len(rows) != len(expected) or {r.get("path") for r in rows} !=
            {str(p.relative_to(root)) for p in expected}
            or any(r.get("returncode") != 0 for r in rows)):
        raise ValueError("workflow receipt must cover every selected module exactly once")
    return value


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    selection = sub.add_parser("changed")
    selection.add_argument("--base", required=True)
    sub.add_parser("require").add_argument("receipt", type=Path)
    args = parser.parse_args()
    if args.command == "changed":
        paths = workflow_changes(changed_paths(ROOT, args.base), policy())
        print(json.dumps({"required": bool(paths), "paths": paths}))
    else:
        value = require_receipt(args.receipt)
        print(json.dumps({"status": "passed", "source": value["source"]}))


if __name__ == "__main__":
    main()
