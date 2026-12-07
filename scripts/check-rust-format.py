#!/usr/bin/env python3
"""Check the complete local Cargo formatting inventory with bounded processes."""

from __future__ import annotations

import argparse
from concurrent.futures import ThreadPoolExecutor
import json
from pathlib import Path
import subprocess
from card_agent_paths import ROOT


def targets(metadata: dict) -> list[tuple[str, str]]:
    # Like cargo fmt --all, include local path dependencies outside the
    # workspace too. Cargo reports bins, examples, tests and build scripts.
    selected: dict[str, str] = {}
    for package in metadata["packages"]:
        if package["source"] is not None:
            continue
        for target in package["targets"]:
            path, edition = target["src_path"], target["edition"]
            if path in selected and selected[path] != edition:
                raise ValueError(f"conflicting editions for formatting target {path}")
            selected[path] = edition
    if not selected:
        raise ValueError("Cargo reported no local formatting targets")
    return sorted(selected.items())


def batches(selected: list[tuple[str, str]], jobs: int) -> list[list[tuple[str, str]]]:
    editions: dict[str, list[tuple[str, str]]] = {}
    weights: dict[Path, int] = {}
    for path, edition in selected:
        parent = Path(path).parent
        if parent not in weights:
            weights[parent] = sum(child.stat().st_size for child in parent.rglob("*.rs"))
        editions.setdefault(edition, []).append((path, edition))
    groups = []
    for items in editions.values():
        bins: list[list[tuple[str, str]]] = [[] for _ in range(min(jobs, len(items)))]
        sizes = [0] * len(bins)
        for item in sorted(items, key=lambda item: (-weights[Path(item[0]).parent], item)):
            index = min(range(len(bins)), key=lambda index: (sizes[index], index))
            bins[index].append(item)
            sizes[index] += weights[Path(item[0]).parent]
        groups.extend(sorted(group) for group in bins)
    return groups


def check(selected: list[tuple[str, str]], *, root: Path = ROOT) -> subprocess.CompletedProcess:
    editions = {edition for _, edition in selected}
    if len(editions) != 1:
        raise ValueError("a formatting process needs one edition")
    edition = next(iter(editions))
    # rustfmt retains module recursion and discovers the target's config.
    return subprocess.run(
        ("rustfmt", "--edition", edition, "--check", *(path for path, _ in selected)), cwd=root,
        stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, timeout=60,
    )


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jobs", type=int, default=4)
    parser.add_argument("--list", action="store_true")
    args = parser.parse_args()
    if args.jobs < 1:
        parser.error("--jobs must be positive")
    metadata = subprocess.run(
        ("cargo", "metadata", "--locked", "--format-version", "1"),
        cwd=ROOT, check=True, stdout=subprocess.PIPE, text=True,
    )
    selected = targets(json.loads(metadata.stdout))
    if args.list:
        print(json.dumps(selected))
        return 0
    with ThreadPoolExecutor(max_workers=args.jobs) as executor:
        results = list(executor.map(check, batches(selected, args.jobs)))
    for result in results:
        if result.stdout:
            print(result.stdout, end="")
    print(f"Checked {len(selected)} Rust formatting roots; jobs={args.jobs}")
    return int(any(result.returncode != 0 for result in results))


if __name__ == "__main__":
    raise SystemExit(main())
