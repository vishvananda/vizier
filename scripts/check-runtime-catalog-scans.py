#!/usr/bin/env python3
"""Reject full immutable-catalog traversals from match-runtime code."""

from __future__ import annotations

import argparse
from pathlib import Path
import re
from card_agent_paths import ROOT


RUNTIME = ROOT / "crates" / "vizier-magic" / "src"
COLLECTIONS = (
    "cards",
    "faces",
    "abilities",
    "tokens",
    "costs",
    "programs",
    "components",
    "printings",
)
COLLECTION = "|".join(COLLECTIONS)
DIRECT_ITERATION = re.compile(
    rf"\bcatalog(?:\(\))?\.({COLLECTION})\.(?:iter|into_iter)\("
)
BORROWED_ITERATION = re.compile(
    rf"\bfor\b.{{0,160}}\bin\s*&(?:\w+\.)?catalog(?:\(\))?\.({COLLECTION})\b"
)


def normalized(source: str) -> str:
    source = re.sub(r"/\*.*?\*/", "", source, flags=re.DOTALL)
    source = re.sub(r"//[^\n]*", "", source)
    return re.sub(r"\s+", "", source)


def violations(root: Path) -> list[str]:
    failures = []
    for path in sorted(root.rglob("*.rs")):
        relative = path.relative_to(root)
        if "tests" in relative.parts or "test" in path.stem:
            continue
        source = normalized(path.read_text(encoding="utf-8"))
        for pattern in (DIRECT_ITERATION, BORROWED_ITERATION):
            for match in pattern.finditer(source):
                failures.append(
                    f"{path.relative_to(root)}: runtime full-catalog scan of {match.group(1)}"
                )
    return failures


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--root", type=Path, default=RUNTIME)
    arguments = parser.parse_args()
    failures = violations(arguments.root)
    if failures:
        print("\n".join(failures))
        return 1
    print("runtime card-catalog scan check passed")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
