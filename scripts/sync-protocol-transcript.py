#!/usr/bin/env python3
"""Keep checked MTG transcript snapshots on the current public schema."""

from __future__ import annotations

import argparse
from pathlib import Path
import re
from card_agent_paths import ROOT


CLIENT_VERSION = ROOT / "crates/vizier-client-protocol/src/public_mtg.rs"
WIRE_VERSION = ROOT / "crates/vizier-magic-wire/src/wire/mod.rs"
TRANSCRIPT = ROOT / "fixtures/protocol/mtg_reconnect.textproto"


def rust_u32_constant(path: Path, name: str) -> int:
    source = path.read_text(encoding="utf-8")
    pattern = rf"\bpub const {re.escape(name)}: u32 = (\d+);"
    match = re.search(pattern, source)
    if match is None:
        raise ValueError(f"{path} does not define {name}")
    return int(match.group(1))


def current_schema_version(
    client_path: Path = CLIENT_VERSION,
    wire_path: Path = WIRE_VERSION,
) -> int:
    client = rust_u32_constant(client_path, "MTG_SCHEMA_VERSION")
    wire = rust_u32_constant(wire_path, "MTG_WIRE_SCHEMA_VERSION")
    if client != wire:
        raise ValueError(
            f"public MTG schema constants disagree: client={client}, wire={wire}"
        )
    return client


def render_transcript(source: str, version: int) -> tuple[str, int]:
    output: list[str] = []
    depth = 0
    snapshot_depth: int | None = None
    replacements = 0
    version_line = re.compile(r"^(\s*schema_version:\s*)\d+([ \t]*)$")

    for line in source.splitlines(keepends=True):
        body = line.rstrip("\r\n")
        ending = line[len(body) :]
        opens = body.count("{")
        closes = body.count("}")
        if re.match(r"^\s*mtg_snapshot\s*\{", body):
            if snapshot_depth is not None:
                raise ValueError("nested mtg_snapshot blocks are unsupported")
            snapshot_depth = depth + opens - closes
        if snapshot_depth is not None:
            match = version_line.match(body)
            if match is not None:
                body = f"{match.group(1)}{version}{match.group(2)}"
                replacements += 1
        output.append(body + ending)
        depth += opens - closes
        if depth < 0:
            raise ValueError("protocol transcript has unbalanced braces")
        if snapshot_depth is not None and depth < snapshot_depth:
            snapshot_depth = None

    if depth != 0:
        raise ValueError("protocol transcript has unbalanced braces")
    if replacements == 0:
        raise ValueError("protocol transcript has no MTG snapshot schema declarations")
    return "".join(output), replacements


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser()
    parser.add_argument("--check", action="store_true")
    return parser.parse_args()


def main() -> int:
    arguments = parse_args()
    version = current_schema_version()
    source = TRANSCRIPT.read_text(encoding="utf-8")
    rendered, count = render_transcript(source, version)
    if arguments.check:
        if rendered != source:
            print(
                "protocol transcript schema is stale; run "
                "scripts/update-publication-artifacts.sh"
            )
            return 1
        print(f"Protocol transcript: {count} snapshots use schema {version}")
        return 0
    if rendered != source:
        TRANSCRIPT.write_text(rendered, encoding="utf-8")
        print(f"Updated {count} protocol snapshots to schema {version}")
    else:
        print(f"Protocol transcript: {count} snapshots already use schema {version}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
