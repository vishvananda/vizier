#!/usr/bin/env python3
"""Refresh set candidates and audits from the pinned Oracle Grammar export.

`cardpack refresh-sets` compiles each set's inventory against the snapshot on
its own: one set's candidates and audit depend only on that inventory, the
source and face archives, and the compiler. A set
whose inputs are unchanged since an earlier run restores that run's output
from the generation cache. The rest run through one `refresh-sets` call.
"""

from __future__ import annotations

import argparse
import json
import os
from pathlib import Path
import subprocess
import sys

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))
import card_generation_cache as generation

ROOT = SCRIPT_DIR.parent
NAMESPACE = "set-refresh"
BUILD = ("build", "--locked", "--quiet", "--message-format=json-render-diagnostics",
         "--package", "vizier-content-magic-compiler", "--features", "oracle-grammar", "--bin", "cardpack")


def build_cardpack(root: Path) -> Path:
    """Build the tool as `cargo run` would, and return its executable."""
    output = subprocess.run(
        ("cargo", BUILD[0], "--manifest-path", str(root / "Cargo.toml"), *BUILD[1:]),
        check=True, stdout=subprocess.PIPE, text=True,
    ).stdout
    for line in output.splitlines():
        message = json.loads(line)
        if (message.get("reason") == "compiler-artifact" and message.get("executable")
                and message["target"]["name"] == "cardpack"):
            return Path(message["executable"])
    raise ValueError("cargo built no cardpack executable")


def refresh(tool: Path, snapshot: Path, triples: list[tuple[Path, Path, Path]],
            faces: Path) -> None:
    arguments = [str(path) for triple in triples for path in triple]
    published = ("--oracle-grammar", "--published-faces", str(faces))
    with subprocess.Popen(("gzip", "-dc", str(snapshot)), stdout=subprocess.PIPE) as source:
        result = subprocess.run((str(tool), "refresh-sets", *published, "-", *arguments),
                                stdin=source.stdout)
        source.stdout.close()
    if result.returncode != 0:
        raise subprocess.CalledProcessError(result.returncode, (str(tool), "refresh-sets"))
    if source.returncode != 0:
        raise subprocess.CalledProcessError(source.returncode, ("gzip", "-dc", str(snapshot)))


def pinned_digest(path: Path, entry: dict, description: str) -> str:
    digest = generation.file_sha256(path)
    if digest != entry["sha256"] or path.stat().st_size != entry["bytes"]:
        raise ValueError(f"{path} does not match the {description} pinned for the Oracle Grammar release")
    return digest


def run(root: Path, snapshot: Path, triples: list[tuple[Path, Path, Path]],
        *, faces: Path) -> dict[str, int]:
    manifest = json.loads((root / "research/snapshot-manifest.json").read_text(encoding="utf-8"))
    entries = manifest["entries"]
    snapshot_sha256 = pinned_digest(snapshot, entries["oracle_grammar_source"], "raw source")
    faces_sha256 = pinned_digest(faces, entries["oracle_grammar_faces"], "face archive")
    tool = build_cardpack(root)
    selected = generation.mode()
    fingerprint = None if selected == "off" else generation.tool_fingerprint(
        root, [tool], ("cardpack", "refresh-sets"), os.environ)
    if fingerprint is None:
        refresh(tool, snapshot, triples, faces)
        return {"generated": len(triples), "restored": 0}
    cache = generation.Cache(generation.default_root(root))
    keys, cached = [], []
    for inventory, _, _ in triples:
        key = {"namespace": NAMESPACE, "tool": fingerprint, "snapshot_sha256": snapshot_sha256,
               "faces_sha256": faces_sha256, "inventory_sha256": generation.file_sha256(inventory)}
        keys.append(key)
        cached.append(cache.get(NAMESPACE, key))
    missing = [index for index, value in enumerate(cached)
               if value is None or selected == "verify"]
    if missing:
        refresh(tool, snapshot, [triples[index] for index in missing], faces)
    for index in missing:
        _, candidates, audit = triples[index]
        fresh = {"candidates": candidates.read_bytes(), "audit": audit.read_bytes()}
        generation.verified(cached[index], fresh, f"refresh of {triples[index][0]}")
        cache.put(NAMESPACE, keys[index], fresh)
    restored = 0
    for index, value in enumerate(cached):
        if index in missing:
            continue
        _, candidates, audit = triples[index]
        for path, data in ((candidates, value["candidates"]), (audit, value["audit"])):
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_bytes(data)
        restored += 1
    return {"generated": len(missing), "restored": restored}


def main(arguments: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--root", type=Path, default=ROOT)
    parser.add_argument("--published-faces", type=Path, required=True,
                        help="lower from the pinned Oracle Grammar face archive")
    parser.add_argument("snapshot", type=Path)
    parser.add_argument("paths", type=Path, nargs="+", help="INVENTORY CANDIDATES AUDIT, per set")
    parsed = parser.parse_args(arguments)
    if len(parsed.paths) % 3:
        parser.error("each set needs an inventory, a candidates path and an audit path")
    triples = [tuple(parsed.paths[index:index + 3]) for index in range(0, len(parsed.paths), 3)]
    try:
        counts = run(parsed.root.resolve(), parsed.snapshot, triples, faces=parsed.published_faces)
    except (KeyError, OSError, ValueError, subprocess.CalledProcessError) as error:
        print(error, file=sys.stderr)
        return 1
    if counts["restored"]:
        print(f"Set refresh: {counts['restored']} restored from identical inputs, "
              f"{counts['generated']} generated")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
