#!/usr/bin/env python3
"""Materialize pinned card snapshots inside isolated worktrees."""

from __future__ import annotations

from pathlib import Path
import shutil
import subprocess
import sys


SNAPSHOTS = (
    "default-cards.jsonl.gz",
    "oracle-cards.jsonl.gz",
    "oracle-faces.jsonl.gz",
    "oracle-grammar-source.jsonl.gz",
    "rulings.jsonl.gz",
    "magic-comprehensive-rules-2026-08-07.txt",
    "magic-tournament-rules-2026-02-27.pdf",
)


def materialize(root: Path, worktree: Path, purpose: str) -> None:
    destination = worktree / "research" / "snapshots"
    destination.mkdir(parents=True, exist_ok=True)
    for name in SNAPSHOTS:
        source = root / "research" / "snapshots" / name
        if not source.is_file():
            raise ValueError(f"{purpose} requires pinned snapshot {name}")
        target = destination / name
        if target.exists() or target.is_symlink():
            validate_existing(source, target, purpose)
            continue
        clone_or_copy(source, target)
        target.chmod(0o444)


def validate_existing(source: Path, target: Path, purpose: str) -> None:
    if target.is_symlink() or not target.is_file():
        raise ValueError(f"{purpose} snapshot is not an internal regular file: {target}")
    if target.stat().st_size != source.stat().st_size or target.stat().st_mode & 0o222:
        raise ValueError(f"{purpose} snapshot does not match the pinned source: {target}")


def clone_or_copy(source: Path, target: Path) -> None:
    command = (
        ("cp", "-c", str(source), str(target))
        if sys.platform == "darwin"
        else ("cp", "--reflink=auto", "--", str(source), str(target))
    )
    result = subprocess.run(command, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if result.returncode != 0:
        shutil.copyfile(source, target)
        shutil.copymode(source, target)
