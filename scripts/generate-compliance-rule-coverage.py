#!/usr/bin/env python3
"""Regenerate the numbered Comprehensive Rules coverage ledger."""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import tomllib


RULE = re.compile(r"^([1-9][0-9]{2}(?:\.[0-9]+[a-z]?)*)\.?\s")


def _rules(path: Path) -> list[str]:
    numbers: list[str] = []
    seen: set[str] = set()
    for line in path.read_text(encoding="utf-8").splitlines():
        match = RULE.match(line)
        if match is None or match.group(1) in seen:
            continue
        number = match.group(1)
        numbers.append(number)
        seen.add(number)
    if not numbers:
        raise ValueError(f"{path} contains no numbered rules")
    return numbers


def _entry_lines(entry: dict) -> list[str]:
    lines = ["[[rules]]", f"number = {json.dumps(entry['number'])}"]
    lines.append(f"disposition = {json.dumps(entry.get('disposition', 'pending'))}")
    for field in ("rule", "reason"):
        if field in entry:
            lines.append(f"{field} = {json.dumps(entry[field])}")
    if entry.get("cases"):
        encoded = ", ".join(json.dumps(case_id) for case_id in entry["cases"])
        lines.append(f"cases = [{encoded}]")
    return lines


def generate(rules_path: Path, ledger_path: Path) -> tuple[int, str]:
    existing = tomllib.loads(ledger_path.read_text(encoding="utf-8"))
    overrides = {entry["number"]: entry for entry in existing.get("rules", [])}
    numbers = _rules(rules_path)
    index_hash = hashlib.sha256(("\n".join(numbers) + "\n").encode()).hexdigest()
    lines = [
        "coverage_version = 1",
        f"rules_release = {json.dumps(existing['rules_release'])}",
        f"rules_sha256 = {json.dumps(existing['rules_sha256'])}",
        f"rule_count = {len(numbers)}",
        f"rule_index_sha256 = {json.dumps(index_hash)}",
        "",
    ]
    for number in numbers:
        entry = {"number": number, **overrides.get(number, {})}
        lines.extend(_entry_lines(entry))
        lines.append("")
    ledger_path.write_text("\n".join(lines), encoding="utf-8")
    return (len(numbers), index_hash)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("rules", type=Path)
    parser.add_argument("ledger", type=Path)
    args = parser.parse_args()
    count, index_hash = generate(args.rules, args.ledger)
    print(f"generated {count} rules; index sha256 {index_hash}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
