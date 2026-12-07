#!/usr/bin/env python3
"""Prove one immutable card-wave base with the production verification gate."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import time

from card_agent_resources import maximum_resident_kib
from card_agent_snapshots import materialize as materialize_snapshots
from card_agent_process import git
import card_agent_store as store
from card_agent_paths import ROOT


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--base-ref", default="HEAD")
    parser.add_argument("--worktree", required=True, type=Path)
    parser.add_argument("--report", required=True, type=Path)
    arguments = parser.parse_args()
    report = prove_base(
        arguments.base_ref,
        arguments.worktree.resolve(),
        arguments.report.resolve(),
    )
    print(arguments.report.resolve())
    return 0 if report["status"] == "passed" else 2


def prove_base(base_ref: str, worktree: Path, report_path: Path) -> dict:
    base = git(ROOT, *("rev-parse", "--verify", f"{base_ref}^{{commit}}"))
    if worktree.exists():
        raise ValueError("base-proof worktree already exists")
    report_path.parent.mkdir(parents=True, exist_ok=True)
    worktree.parent.mkdir(parents=True, exist_ok=True)
    log_path = report_path.with_suffix(".log")
    started = time.monotonic()
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    status = "failed"
    reason = ""
    try:
        git(ROOT, *("worktree", "add", "--detach", str(worktree), base))
        link_snapshots(worktree)
        with log_path.open("w", encoding="utf-8") as log:
            run_checked(("scripts/verify.sh",), worktree, log)
            run_checked(("git", "diff", "--check", "HEAD"), worktree, log)
        if git(worktree, *("status", "--porcelain")):
            raise ValueError("production verification changed the immutable base")
        status = "passed"
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        reason = str(error)[:2000]
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    report = {
        "contract": "card-edit-green-base-report-v1",
        "schema_version": 1,
        "status": status,
        "reason": reason,
        "base_commit": base,
        "base_tree": git(ROOT, *("rev-parse", f"{base}^{{tree}}")),
        "worktree": str(worktree),
        "elapsed_seconds": round(time.monotonic() - started, 3),
        "child_user_seconds": round(after.ru_utime - before.ru_utime, 3),
        "child_system_seconds": round(after.ru_stime - before.ru_stime, 3),
        "maximum_resident_kib": maximum_resident_kib(after),
        "log_sha256": store.sha256(log_path) if log_path.is_file() else "",
        "verify_sha256": store.sha256(worktree / "scripts" / "verify.sh")
        if (worktree / "scripts" / "verify.sh").is_file()
        else "",
        "snapshot_sha256": {
            name: store.sha256(ROOT / "research" / "snapshots" / name)
            for name in (
                "default-cards.jsonl.gz", "oracle-cards.jsonl.gz",
                "oracle-faces.jsonl.gz", "oracle-grammar-source.jsonl.gz",
            )
        },
    }
    report_path.write_text(store.pretty_json_ascii(report), encoding="utf-8")
    return report


def link_snapshots(worktree: Path) -> None:
    materialize_snapshots(ROOT, worktree, "base proof")


def run_checked(command: tuple[str, ...], cwd: Path, log) -> None:
    environment = os.environ.copy()
    process = subprocess.run(
        command,
        cwd=cwd,
        env=environment,
        text=True,
        stdout=log,
        stderr=subprocess.STDOUT,
    )
    if process.returncode != 0:
        raise subprocess.CalledProcessError(process.returncode, command)


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        print(f"card-agent base proof failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
