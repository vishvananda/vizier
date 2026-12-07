#!/usr/bin/env python3
"""Reject unbounded disposable Cargo caches before they exhaust local disk."""

from __future__ import annotations

import argparse
import shutil
from pathlib import Path
import subprocess
import sys
from card_agent_paths import ROOT


GIB = 1024**3
MANAGED_CACHE_LIMIT_BYTES = 20 * GIB
MINIMUM_FREE_BYTES = 16 * GIB
MINIMUM_FREE_FRACTION = 0.05
MANAGED_CACHE_PATHS = (
    Path("target/debug"),
    Path("target/verify-checks"),
    Path("target/verify-minimal"),
)


def allocated_size_bytes(path: Path) -> int:
    if not path.exists():
        return 0
    completed = subprocess.run(
        ("du", "-sk", str(path)),
        check=True,
        capture_output=True,
        text=True,
        timeout=30,
    )
    return int(completed.stdout.split()[0]) * 1024


def health_failures(managed_bytes: int, free_bytes: int, total_bytes: int) -> list[str]:
    failures = []
    if managed_bytes > MANAGED_CACHE_LIMIT_BYTES:
        failures.append(
            f"managed Cargo caches use {managed_bytes / GIB:.1f} GiB; "
            f"limit is {MANAGED_CACHE_LIMIT_BYTES / GIB:.0f} GiB"
        )
    free_fraction = free_bytes / total_bytes if total_bytes else 0.0
    if free_bytes < MINIMUM_FREE_BYTES and free_fraction < MINIMUM_FREE_FRACTION:
        failures.append(
            f"filesystem has {free_bytes / GIB:.1f} GiB free "
            f"({free_fraction:.1%}); require at least {MINIMUM_FREE_BYTES / GIB:.0f} "
            f"GiB or {MINIMUM_FREE_FRACTION:.0%}"
        )
    return failures


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--root', type=Path, default=ROOT,
                        help='inspect the candidate filesystem and caches before preparation')
    root = parser.parse_args().root.resolve(strict=True)
    sizes = [(path, allocated_size_bytes(root / path)) for path in MANAGED_CACHE_PATHS]
    managed_bytes = sum(size for _, size in sizes)
    disk = shutil.disk_usage(root)
    failures = health_failures(managed_bytes, disk.free, disk.total)
    details = ", ".join(f"{path}={size / GIB:.1f} GiB" for path, size in sizes)
    print(
        f"Build cache: {managed_bytes / GIB:.1f} GiB managed "
        f"({details}); {disk.free / GIB:.1f} GiB filesystem free"
    )
    if not failures:
        return 0
    for failure in failures:
        print(f"error: {failure}", file=sys.stderr)
    print(
        "Inspect scripts/prune-build-cache.sh --dry-run --json, then rerun without "
        "--dry-run when the reported caches are idle. It retains lock files, release "
        "artifacts and verification evidence; recheck actual free space afterward.",
        file=sys.stderr,
    )
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
