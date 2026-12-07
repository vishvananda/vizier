#!/usr/bin/env python3
"""Validate and update canonical aggregate cardpack evidence."""

from __future__ import annotations

import argparse
import json
from collections import defaultdict
import os
from pathlib import Path
import re
import sys
from typing import Iterable

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))
import card_set
import card_evidence_v1 as v1
from card_agent_paths import ROOT


AGGREGATE = ROOT / "fixtures" / "cardpacks" / "unlimited-playtest.evidence"
HEADER = "vizier-evidence-v0"
ORACLE_ID = re.compile(r"^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$")
HASH = re.compile(r"^[0-9a-f]{64}$")


def parse_lines(lines: Iterable[str], source: str) -> dict[str, list[str]]:
    lines = list(lines)
    if lines and lines[0].lstrip().startswith("{"):
        return v1.parse_rows(lines)
    by_id: dict[str, list[str]] = defaultdict(list)
    seen: set[str] = set()
    for number, line in enumerate(lines, 1):
        if not line:
            raise ValueError(f"blank evidence line at {source}:{number}")
        fields = line.split("|")
        if len(fields) != 5:
            raise ValueError(f"invalid evidence line at {source}:{number}")
        oracle_id, face, ability, scope, digest = fields
        if ORACLE_ID.fullmatch(oracle_id) is None:
            raise ValueError(f"invalid evidence Oracle ID at {source}:{number}")
        if face != "-" and not face.isdigit():
            raise ValueError(f"invalid evidence face at {source}:{number}")
        if ability != "-" and not ability.isdigit():
            raise ValueError(f"invalid evidence ability at {source}:{number}")
        if not scope or HASH.fullmatch(digest) is None:
            raise ValueError(f"invalid evidence payload at {source}:{number}")
        if line in seen:
            raise ValueError(f"duplicate evidence line at {source}:{number}")
        seen.add(line)
        by_id[oracle_id].append(line)
    return dict(by_id)


def parse_aggregate(path: Path = AGGREGATE) -> dict[str, list[str]]:
    return parse_text(path.read_text(encoding="utf-8"), str(path))


def assemble_bytes(records: dict[str, list[str]]) -> bytes:
    if is_current(records):
        return v1.assemble_bytes(records)
    lines = [HEADER]
    for oracle_id in sorted(records):
        lines.extend(records[oracle_id])
    return ("\n".join(lines) + "\n").encode()


def evidence_keys(lines: Iterable[str], source: str, oracle_id: str) -> list[tuple[str, ...]]:
    """Validate and return the semantic keys for one Oracle identity's rows."""
    rows = list(lines)
    parsed = parse_lines(rows, source)
    if set(parsed) != {oracle_id}:
        raise ValueError(f"evidence Oracle identity differs: {source}")
    if isinstance(parsed, v1.Records):
        return [(oracle_id, row) for row in parsed[oracle_id]]
    keys = []
    seen = set()
    for line in rows:
        key = tuple(line.split("|")[:4])
        if (key[3] not in {"import", "resolve"} or any(
            value != "-" and (
                re.fullmatch(r"0|[1-9][0-9]{0,9}", value) is None
                or int(value) > 0xffffffff
            )
            for value in key[1:3]
        ) or key in seen):
            raise ValueError(f"noncanonical or duplicate evidence row: {source}")
        keys.append(key)
        seen.add(key)
    return keys


def check(generated: Path, aggregate: Path = AGGREGATE) -> None:
    generated_records = parse_aggregate(generated)
    if assemble_bytes(generated_records) != aggregate.read_bytes():
        raise ValueError("generated evidence does not reproduce aggregate evidence")


def merge_selected(
    current: dict[str, list[str]],
    parent: dict[str, list[str]],
    incoming: dict[str, list[str]],
    selected: Iterable[str],
) -> dict[str, list[str]]:
    """Merge one worker's assigned records into a possibly advanced aggregate."""
    if any(is_current(side) for side in (current, parent, incoming)):
        current, parent, incoming = current_sides(current, parent, incoming)
        parent, incoming = rebase_profile(current, parent, incoming)
        return v1.merge_selected(current, parent, incoming, selected)
    selected_ids = list(selected)
    if not selected_ids or len(selected_ids) != len(set(selected_ids)):
        raise ValueError("selected evidence update requires unique Oracle IDs")
    assigned = set(selected_ids)
    if ({key: value for key, value in incoming.items() if key not in assigned}
            != {key: value for key, value in parent.items() if key not in assigned}):
        raise ValueError("candidate aggregate evidence changed an unassigned Oracle identity")
    combined = dict(current)
    for oracle_id in selected_ids:
        if oracle_id not in incoming:
            raise ValueError(f"candidate aggregate evidence omits assigned Oracle identity {oracle_id}")
        combined[oracle_id] = incoming[oracle_id]
    return combined


def parse_text(text: str, source: str) -> dict[str, list[str]]:
    """Parse aggregate evidence held as text, header included."""
    if text.lstrip().startswith("{"):
        return v1.parse_text(text)
    lines = text.splitlines()
    if not lines or lines[0] != HEADER:
        raise ValueError(f"{source} has the wrong evidence header")
    return parse_lines(lines[1:], source)


def is_current(records):
    return isinstance(records, v1.Records) or any(
        rows and rows[0].lstrip().startswith("{") for rows in records.values())


def current_sides(*sides):
    parsed = [v1.parse_rows(line for rows in side.values() for line in rows)
              if is_current(side) and not isinstance(side, v1.Records) else side
              for side in sides]
    profile = next(side.profile for side in parsed if isinstance(side, v1.Records))
    result = []
    for side in parsed:
        if isinstance(side, v1.Records):
            result.append(side)
        elif not side:
            result.append(v1.Records(profile=profile))
        else:
            raise ValueError("mixed evidence versions require a shared baseline migration")
    return result


def empty_like(text: str) -> bytes:
    records = parse_text(text, "empty evidence profile")
    if isinstance(records, v1.Records):
        return assemble_bytes(v1.Records(profile=records.profile))
    return assemble_bytes({})


def publication_records(records, aggregates):
    """Preserve the current profile even for an empty publication."""
    if any(is_current(side) for side in aggregates):
        sides = current_sides(*aggregates)
        v1.require_same_profile(*sides)
        return v1.Records(records, profile=sides[0].profile)
    return records


def row_key(line: str) -> tuple[str, str, str, str]:
    """What identifies a row: its Oracle identity, face, ability and kind. The hash is its value."""
    oracle_id, face, ability, scope, _ = line.split("|")
    return (oracle_id, face, ability, scope)


def row_order(line: str) -> tuple:
    """The generator's order: by Oracle identity, then face and ability with `-` first, imports before resolutions."""
    oracle_id, face, ability, scope = row_key(line)
    ordinal = lambda value: (0, 0) if value == "-" else (1, int(value))
    return (oracle_id, ordinal(face), ordinal(ability), scope != "import")


def merge_rows(ours: str, base: str, theirs: str, source: str) -> tuple[dict[str, list[str]], int]:
    """Three-way merge of aggregate evidence by row key; returns the records and how many rows came from `theirs` alone.

    A generated file used to keep the merged side's copy on a conflict, for
    publication to regenerate; but a set's evidence for a card is written when
    that card is verified, and publication regenerates only what the supported
    catalog already holds, so a batch whose packets each added rows lost the
    other packets' rows (batches 0c3ab9e7, 0054367c and a1d40b98 restored them
    by hand). Rows are merged by key instead: a row one side added or changed is
    taken, a row one side removed is dropped, and the same key changed to two
    different hashes is a real disagreement and raises.
    """
    parsed = [parse_text(text, source) for text in (ours, base, theirs)]
    if any(is_current(side) for side in parsed):
        return v1.merge_rows(*current_sides(*parsed), source)
    sides = [
        {row_key(line): line for lines in parse_text(text, source).values() for line in lines}
        for text in (ours, base, theirs)
    ]
    mine, old, yours = sides
    merged: dict[tuple[str, str, str, str], str] = {}
    from_theirs = 0
    for key in set(mine) | set(old) | set(yours):
        ours_value, base_value, theirs_value = mine.get(key), old.get(key), yours.get(key)
        if ours_value == theirs_value:
            value = ours_value
        elif theirs_value == base_value:
            value = ours_value
        elif ours_value == base_value:
            value = theirs_value
            from_theirs += value is not None
        else:
            raise ValueError(f"evidence row {'|'.join(key)} differs between the merged side and the packet: {source}")
        if value is not None:
            merged[key] = value
    records: dict[str, list[str]] = defaultdict(list)
    for line in sorted(merged.values(), key=row_order):
        records[line.split("|", 1)[0]].append(line)
    return dict(records), from_theirs


def profile_body(rows):
    """A card's cached evidence rows without the set-wide profile row each one carries."""
    return [row for row in rows if v1.loads(row).get("kind") != "profile"]


def under_profile(records, profile):
    """The same cards' evidence, each card carrying `profile` as its profile row."""
    marker = v1.compact({"kind": "profile", **profile})
    return v1.Records({oracle: [marker] + profile_body(rows) for oracle, rows in records.items()}, profile=profile)


def rebase_profile(current, parent, incoming):
    """A packet's parent and incoming evidence under the profile main has moved to since the packet's base.

    The set-wide profile carries the syntax registrations and the base ruleset hash, so a publication that
    registers syntax moves it on main for every set, and a reviewed packet based on the older main carries the
    older profile. From 2026-10-22 every cases-only batch fell back to the model at its merge with "evidence
    profile changed": batch f83cccd7 (2026-10-23) carried corpus-ev-e0934125, based on 3c0d84d920, whose five
    sets' evidence lacked the five registrations (prowl among them) main 2aa23c5222 had gained. The packet's
    parent and incoming profiles agreed and it changed only its own cards' rows.

    Only a packet that left the profile alone is rebased, and only onto a main that kept the base ruleset hash
    and every registration the packet had, adding others: the selected merge still proves the packet changed no
    unassigned card, now by the rows without the profile row, and keeps main's rows for every other card.
    Assembling the merged aggregate checks the carried rows against main's registrations, and the gate's
    check-card-sets regenerates each set's evidence on the merged tree, so rows the new profile would derive
    differently are refused there. A packet that moved the profile itself, or one whose base main has since
    moved some other way, is still refused.
    """
    if parent.profile != incoming.profile or current.profile in (None, parent.profile) or parent.profile is None:
        return parent, incoming
    if current.profile["base_ruleset_hash"] != parent.profile["base_ruleset_hash"]:
        return parent, incoming
    if any(form not in current.profile["registrations"] for form in parent.profile["registrations"]):
        return parent, incoming
    return under_profile(parent, current.profile), under_profile(incoming, current.profile)


def adopt_profile(current, fresh, selected: Iterable[str]):
    """The aggregate under the fresh profile, when only the assigned cards' evidence differs.

    The set-wide profile carries the syntax registrations, so a foundation that registers new syntax changes it
    for every card. corpus-fnd-889e9f0d (2026-10-12) registered mtg.frame.deck-permission.commander and every
    selected-card update refused "evidence profile changed", with no refresh a packet could run. The profile moves
    only if every unassigned card's rows, apart from the profile row itself, are unchanged.
    """
    if not (isinstance(current, v1.Records) and isinstance(fresh, v1.Records)) or current.profile == fresh.profile:
        return current
    assigned = set(selected)
    for oracle in sorted(set(current) | set(fresh)):
        if oracle not in assigned and profile_body(current.get(oracle, [])) != profile_body(fresh.get(oracle, [])):
            raise ValueError("evidence profile changed and so did an unassigned Oracle identity's evidence; "
                             "refresh the shared baseline before selected-card merges")
    return under_profile(current, fresh.profile)


def meld_closure(set_code: str, selected: Iterable[str], root: Path = ROOT) -> list[str]:
    """The selected identities and every meld partner of a selected meld card, in the set's own catalog.

    A meld card's evidence carries its pair's shared meld result, so promoting one half rewrites the receipts of
    the other, already verified, half: Midnight Scavengers moved Graf Rats' rows (corpus-ev-17f9a497,
    2026-10-17) and publication refused the unassigned change. Only a selected card's own `meld_part` partners
    join it, named by the catalog the set compiles from; every other unassigned identity stays unchanged.
    A partner joins only when it is verified, since only verified cards have evidence: Brisela's pending
    Bruna has no rows to rewrite, and requiring them stopped corpus-ev-3b2c714a (2026-10-17).
    """
    selected = list(selected)
    try:
        context = card_set.set_context(set_code, root)
        text = context.candidates.read_text(encoding="utf-8")
    except (OSError, ValueError):
        return selected
    rows = [json.loads(line) for line in text.splitlines() if line.strip()]
    by_name = {}
    for row in rows:
        by_name.setdefault(row.get("name"), set()).add(row.get("oracle_id"))
    chosen = set(selected)
    partners = set()
    for row in rows:
        if row.get("oracle_id") not in chosen or row.get("layout") != "meld":
            continue
        for part in row.get("all_parts") or []:
            if part.get("component") == "meld_part" and part.get("name") != row.get("name"):
                found = by_name.get(part.get("name"), set())
                if len(found) == 1:
                    partners.update(found)
    return selected + sorted(oracle for oracle in partners - chosen if verified(context.cards, oracle))


def verified(cards: Path, oracle_id: str) -> bool:
    """Whether the set's support shard verifies this identity, the cards the cardpack emits evidence for."""
    try:
        row = json.loads((cards / oracle_id[:2] / f"{oracle_id}.json").read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return False
    return row.get("verification_status") == "verified"


def update_selected(generated: Path, selected: Iterable[str], aggregate: Path) -> None:
    """Publish assigned identities while proving all unassigned evidence is unchanged."""
    fresh = parse_aggregate(generated)
    selected = list(selected)
    current = adopt_profile(parse_aggregate(aggregate), fresh, selected)
    data = assemble_bytes(merge_selected(current, current, fresh, selected))
    # A packet union replays promotions on a tree whose aggregate already holds
    # these rows while other sets' checks read the worktree, so an unchanged
    # aggregate is left alone and a changed one is replaced in one rename.
    if aggregate.read_bytes() != data:
        temporary = aggregate.with_name(f".{aggregate.name}.{os.getpid()}.tmp")
        temporary.write_bytes(data)
        temporary.replace(aggregate)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--set-code", default="2ED")
    subparsers = parser.add_subparsers(dest="command", required=True)
    check_parser = subparsers.add_parser("check")
    check_parser.add_argument("generated", type=Path)
    update_parser = subparsers.add_parser("update-selected")
    update_parser.add_argument("generated", type=Path)
    update_parser.add_argument("oracle_ids", nargs="+")
    arguments = parser.parse_args()
    aggregate = card_set.set_context(arguments.set_code).evidence_aggregate
    if arguments.command == "update-selected":
        update_selected(arguments.generated, meld_closure(arguments.set_code, arguments.oracle_ids), aggregate)
    else:
        check(arguments.generated, aggregate)
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError) as error:
        print(error, file=sys.stderr)
        raise SystemExit(2) from error
