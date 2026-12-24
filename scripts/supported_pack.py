#!/usr/bin/env python3
"""Where a checkout keeps its supported playtest pack, and which cards it holds.

The pack is a release directory with its ID ledger and its card evidence. A
checkout from before the switch has one artifact and one evidence file instead,
so each script takes the paths from here and names neither form.

`python3 scripts/supported_pack.py pack` prints the pack's path, `evidence` the
card evidence's and `cards` the Oracle ID of every card.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import shutil
import subprocess

ROOT = Path(__file__).resolve().parents[1]
DIRECTORY = "fixtures/cardpacks/supported-playtest"
ARTIFACT = DIRECTORY + ".vzc"
ARTIFACT_EVIDENCE = DIRECTORY + ".evidence"
RELEASE_EVIDENCE = DIRECTORY + "/cards.evidence"
SOURCE = "fixtures/cards/supported-playtest.jsonl"
# The one file of a release that commits to every row of it.
DESCRIPTOR = "release.bin"


def is_release(root: Path = ROOT) -> bool:
    return (Path(root) / DIRECTORY).is_dir()


def pack_path(root: Path = ROOT) -> str:
    """The pack relative to `root`: the release directory, or the artifact."""
    return DIRECTORY if is_release(root) else ARTIFACT


def evidence_path(root: Path = ROOT) -> str:
    """The card evidence relative to `root`, the input of the pack's build."""
    return RELEASE_EVIDENCE if is_release(root) else ARTIFACT_EVIDENCE


def card_ids(root: Path = ROOT) -> list[str]:
    """The Oracle ID of each card that the pack holds, in source order."""
    lines = (Path(root) / SOURCE).read_text(encoding="utf-8").splitlines()
    return [json.loads(line)["oracle_id"] for line in lines if line.strip()]


def digest(pack: Path) -> str:
    """SHA-256 of the artifact, or of the descriptor of a release directory."""
    pack = Path(pack)
    return hashlib.sha256((pack / DESCRIPTOR if pack.is_dir() else pack).read_bytes()).hexdigest()


def copy(pack: Path, destination: Path) -> None:
    """A private copy of a pack of either form."""
    if Path(pack).is_dir():
        shutil.copytree(pack, destination)
    else:
        shutil.copyfile(pack, destination)


def extract(root: Path, commit: str, destination: Path) -> Path | None:
    """Write the pack of `commit` below the directory `destination`.

    Returns the path written, or None when that commit has no pack.
    """
    for relative in (DIRECTORY, ARTIFACT):
        listed = subprocess.run(("git", "ls-tree", "-r", "-z", "--name-only", commit, "--", relative),
                                cwd=root, capture_output=True)
        names = [name.decode() for name in listed.stdout.split(b"\0") if name]
        if listed.returncode or not names:
            continue
        for name in names:
            shown = subprocess.run(("git", "show", f"{commit}:{name}"), cwd=root, capture_output=True, check=True)
            path = Path(destination) / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(shown.stdout)
        return Path(destination) / relative
    return None


def main(arguments: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("value", choices=("pack", "evidence", "cards"))
    parser.add_argument("--root", type=Path, default=ROOT)
    parsed = parser.parse_args(arguments)
    if parsed.value == "cards":
        print("\n".join(card_ids(parsed.root)))
    else:
        relative = pack_path(parsed.root) if parsed.value == "pack" else evidence_path(parsed.root)
        print(parsed.root / relative)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
