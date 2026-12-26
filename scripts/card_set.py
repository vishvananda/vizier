#!/usr/bin/env python3
"""Set-neutral card support, tracker, and playtest source operations."""

from __future__ import annotations

import argparse
import contextlib
from collections import Counter, defaultdict
from dataclasses import dataclass
import gzip
import hashlib
import json
from pathlib import Path
import re
import sys
import tomllib
from typing import Iterable

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))
import card_corpus
import card_derived
import card_support
import membership_cache


ROOT = SCRIPT_DIR.parent
RESEARCH_MANIFEST = ROOT / "research" / "snapshot-manifest.json"
DEFAULT_CARDS = ROOT / "research" / "snapshots" / "default-cards.jsonl.gz"
# The release that compliance cases and set records name.
ORACLE_CARDS = ROOT / "research" / "snapshots" / "oracle-cards.jsonl.gz"
# The cards that the compiler reads.
CATALOG_CARDS = ROOT / "research" / "snapshots" / "oracle-grammar-source.jsonl.gz"
ORIGINAL_SET_CODE = re.compile(r"^[A-Z0-9]{3,8}$")
SETS_COVERAGE = Path("compliance/coverage/sets.conf")


@dataclass(frozen=True)
class SetContext:
    set_code: str
    collection: Path
    cards: Path
    original_set_provenance: Path
    coverage: Path
    tracker: Path
    candidates: Path
    audit: Path
    evidence_aggregate: Path
    cardpack: Path
    manifest: Path


def set_context(set_code: str, root: Path = ROOT) -> SetContext:
    code = card_support.canonical_set_code(set_code)
    if code == "2ED":
        return SetContext(
            set_code=code,
            collection=root / "fixtures/card-support/2ED/collection.json",
            cards=root / "fixtures/card-support/2ED/cards",
            original_set_provenance=root
            / "fixtures/card-support/2ED/original-set-provenance.json",
            coverage=root / "compliance/coverage/sets/2ED.conf",
            tracker=root / "design/unlimited/tracker.md",
            candidates=root / "fixtures/cards/unlimited-candidates.jsonl",
            audit=root / "fixtures/cards/unlimited-audit.json",
            evidence_aggregate=root / "fixtures/cardpacks/unlimited-playtest.evidence",
            cardpack=root / "fixtures/cardpacks/unlimited-playtest.vzc",
            manifest=root / "fixtures/cardpacks/unlimited-playtest.manifest.json",
        )
    fixture_root = root / "fixtures/cards/sets" / code
    return SetContext(
        set_code=code,
        collection=root / f"fixtures/card-support/{code}/collection.json",
        cards=root / f"fixtures/card-support/{code}/cards",
        original_set_provenance=root
        / f"fixtures/card-support/{code}/original-set-provenance.json",
        coverage=root / f"compliance/coverage/sets/{code}.conf",
        tracker=root / f"design/early-expansions/{code}-tracker.md",
        candidates=fixture_root / "candidates.jsonl",
        audit=fixture_root / "audit.json",
        evidence_aggregate=root / f"fixtures/cardpacks/sets/{code}-playtest.evidence",
        cardpack=root / f"fixtures/cardpacks/sets/{code}-playtest.vzc",
        manifest=root / f"fixtures/cardpacks/sets/{code}-playtest.manifest.json",
    )


# Commands that take many sets at once. They read every set's support records
# once, where one process per set would re-read them all for each set.
MULTI_SET_COMMANDS = frozenset({
    "import-membership", "verify-oracle", "source-inventory", "sync-audit", "playtest",
})


def main(arguments: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--set-code", required=True, action="append")
    subparsers = parser.add_subparsers(dest="command", required=True)
    import_parser = subparsers.add_parser("import-membership")
    import_parser.add_argument("snapshot", nargs="?", type=Path, default=DEFAULT_CARDS)
    import_parser.add_argument("--manifest", type=Path, default=RESEARCH_MANIFEST)
    import_parser.add_argument("--check", action="store_true")
    import_parser.add_argument(
        "--snapshot-cache", choices=("use", "fresh", "checked"), default="use",
        help="reuse decoded membership, bypass it, or compare hits with a full scan",
    )
    provenance_parser = subparsers.add_parser("refresh-original-set-provenance")
    provenance_parser.add_argument("snapshot", nargs="?", type=Path, default=DEFAULT_CARDS)
    provenance_parser.add_argument("--manifest", type=Path, default=RESEARCH_MANIFEST)
    provenance_parser.add_argument("--check", action="store_true")
    source_parser = subparsers.add_parser("source-inventory")
    source_parser.add_argument("output", type=Path, nargs="+", help="one per --set-code, in order")
    verify_parser = subparsers.add_parser("verify-oracle")
    verify_parser.add_argument("snapshot", nargs="?", type=Path, default=ORACLE_CARDS)
    sync_parser = subparsers.add_parser("sync-audit")
    sync_parser.add_argument(
        "audit", nargs="*", type=Path, help="one per --set-code, in order; default each set's audit"
    )
    sync_parser.add_argument("--check", action="store_true")
    playtest_parser = subparsers.add_parser("playtest")
    playtest_parser.add_argument("source", type=Path, nargs="+", help="one per --set-code, in order")
    subparsers.add_parser("render")
    subparsers.add_parser("check")
    parsed = parser.parse_args(arguments)
    contexts = [set_context(code) for code in parsed.set_code]
    if len({context.set_code for context in contexts}) != len(contexts):
        parser.error("duplicate set code")
    if len(contexts) != 1 and parsed.command not in MULTI_SET_COMMANDS:
        parser.error("multiple sets require " + ", ".join(sorted(MULTI_SET_COMMANDS)))
    paths = next(
        (value for name in ("output", "audit", "source") if (value := getattr(parsed, name, None))),
        None,
    )
    if paths and len(paths) != len(contexts):
        parser.error(f"{parsed.command} needs one path per --set-code")
    context = contexts[0]
    if parsed.command == "import-membership":
        import_memberships(
            contexts, parsed.snapshot, parsed.manifest, check=parsed.check,
            cache_path=(ROOT / "target/card-sets/membership-cache.json")
            if parsed.snapshot_cache != "fresh" else None,
            check_cache=parsed.snapshot_cache == "checked",
        )
    elif parsed.command == "refresh-original-set-provenance":
        refresh_original_set_provenance(
            context, parsed.snapshot, parsed.manifest, check=parsed.check
        )
    elif parsed.command == "source-inventory":
        with shared_support_records():
            for each, output in zip(contexts, parsed.output):
                write_source_inventory(each, output)
    elif parsed.command == "verify-oracle":
        verify_oracle_snapshots(contexts, parsed.snapshot)
    elif parsed.command == "sync-audit":
        audits = parsed.audit or [each.audit for each in contexts]
        with shared_support_records():
            for each, audit in zip(contexts, audits):
                sync_audit(each, audit, check=parsed.check)
    elif parsed.command == "playtest":
        write_playtest_sources(contexts, parsed.source)
    elif parsed.command == "render":
        write_tracker(context)
    else:
        return check_tracker(context)
    return 0


def cli(arguments: list[str] | None = None) -> int:
    try:
        return main(arguments)
    except (OSError, ValueError, KeyError, json.JSONDecodeError) as error:
        print(error, file=sys.stderr)
        return 2


def import_membership(
    context: SetContext,
    snapshot: Path,
    manifest_path: Path,
    *,
    check: bool = False,
) -> None:
    import_memberships([context], snapshot, manifest_path, check=check)


def import_memberships(
    contexts: list[SetContext],
    snapshot: Path,
    manifest_path: Path,
    *,
    check: bool = False,
    cache_path: Path | None = None,
    check_cache: bool = False,
) -> None:
    codes = [context.set_code for context in contexts]
    if not codes or len(set(codes)) != len(codes):
        raise ValueError("membership import needs distinct, nonempty sets")
    for context in contexts:
        registered = registered_sets(context.collection.parents[3] / SETS_COVERAGE)
        if registered.get(context.set_code) is not None:
            raise ValueError(
                f"{context.set_code} is registered as equivalent to "
                f"{registered[context.set_code]}; importing it would register it twice"
            )
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    entries = manifest["entries"]
    verify_snapshot(snapshot, entries["default_cards"]["sha256"])
    released_by = card_corpus.snapshot_date(entries)
    if cache_path is None:
        selected = memberships_from_snapshot(snapshot, codes, released_by)
    else:
        selected = membership_cache.select(
            cache_path, entries["default_cards"]["sha256"], codes,
            lambda: memberships_from_snapshot(snapshot, codes, released_by),
            checked=check_cache,
        )
    with shared_support_records():
        for context in contexts:
            members, original_set_codes = selected[context.set_code]
            collection, records = membership_records(context, members, entries)
            if check:
                check_membership(context, collection, records, original_set_codes)
            else:
                write_membership(context, collection, records, original_set_codes)


def registered_sets(path: Path) -> dict[str, str | None]:
    """Map each set in the compliance set registry to the set that covers it.

    A set with its own suite maps to None. A set registered as equivalent to
    another set's suite maps to that set: it has no support records of its own,
    and importing it as an ordinary set would register its code twice.
    """
    if not path.is_file():
        return {}
    registry = tomllib.loads(path.read_text(encoding="utf-8"))
    return {
        entry["code"]: (
            None if entry["disposition"] == "suite" else entry["equivalent_to"]
        )
        for entry in registry.get("sets", [])
    }


def selected_members_and_original_sets(
    snapshot: Path, set_code: str, released_by: str
) -> tuple[list[dict], dict[str, list[str]]]:
    code = card_support.canonical_set_code(set_code)
    return memberships_from_snapshot(snapshot, [code], released_by)[code]


def memberships_from_snapshot(
    snapshot: Path, set_codes: Iterable[str], released_by: str
) -> dict[str, tuple[list[dict], dict[str, list[str]]]]:
    with gzip.open(snapshot, "rt", encoding="utf-8") as stream:
        members, originals = select_members(snapshot_rows(stream), set_codes, released_by)
    return {
        code: (rows, member_original_sets(rows, originals))
        for code, rows in members.items()
    }


def snapshot_rows(lines: Iterable[str]) -> Iterable[tuple[int, dict]]:
    for number, line in enumerate(lines, 1):
        if line.strip():
            yield number, json.loads(line)


def select_members(
    rows: Iterable[tuple[int, dict]],
    set_codes: Iterable[str] | None,
    released_by: str,
) -> tuple[dict[str, list[dict]], card_corpus.OriginalPrintings]:
    """Select each set's playable printings and observe every original printing.

    A set's membership is its released English paper printings of playable
    cards (see card_corpus). Digital-only rebalanced printings, previews and
    non-card rows such as tokens stay out; they are not paper cards.
    `set_codes=None` selects every set, for the corpus coverage report.
    """
    selected: dict[str, list[dict]] = (
        defaultdict(list) if set_codes is None
        else {code.lower(): [] for code in set_codes}
    )
    originals = card_corpus.OriginalPrintings()
    # Printings of one Attraction light different numbers (rule 717.1), so
    # every printing counts, in the selected sets or not.
    lights: dict[str, set[tuple]] = defaultdict(set)
    for number, value in rows:
        identity = card_corpus.printing_identity(value)
        originals.observe(value, identity[0] if identity else None)
        if identity and value.get("attraction_lights"):
            lights[identity[0]].add(tuple(sorted(set(value["attraction_lights"]))))
        code = value.get("set")
        if (
            not isinstance(code, str)
            or (set_codes is not None and code not in selected)
            or value.get("lang") != "en"
        ):
            continue
        if identity is None:
            raise ValueError(f"membership row {number} has no Oracle ID")
        if card_corpus.playable_printing(value, released_by):
            selected[code].append(member_facts(value, *identity))
    for members in selected.values():
        for member in members:
            found = lights.get(member["oracle_id"])
            if found:
                member["attraction_light_sets"] = sorted(map(list, found))
    return {code.upper(): members for code, members in selected.items()}, originals


MEMBER_FIELDS = (
    "set", "lang", "set_name", "released_at", "set_uri", "set_search_uri",
    "collector_number",
)


def member_facts(value: dict, oracle_id: str, name: str) -> dict:
    """Keep only the printing facts that membership records are built from."""
    return {
        "oracle_id": oracle_id,
        "name": name,
        **{field: value.get(field) for field in MEMBER_FIELDS},
    }


def member_original_sets(
    members: list[dict], originals: card_corpus.OriginalPrintings
) -> dict[str, list[str]]:
    member_ids = {member["oracle_id"] for member in members}
    original_sets = {oracle_id: originals.codes(oracle_id) for oracle_id in member_ids}
    missing = sorted(oracle_id for oracle_id, codes in original_sets.items() if not codes)
    if missing:
        raise ValueError(f"membership identity has no original printing: {missing[0]}")
    invalid = sorted(
        (oracle_id, code)
        for oracle_id, codes in original_sets.items()
        for code in codes
        if ORIGINAL_SET_CODE.fullmatch(code) is None
    )
    if invalid:
        oracle_id, code = invalid[0]
        raise ValueError(f"membership identity {oracle_id} has invalid original set {code!r}")
    return {
        oracle_id: sorted(original_sets[oracle_id]) for oracle_id in sorted(member_ids)
    }


def refresh_original_set_provenance(
    context: SetContext,
    snapshot: Path,
    manifest_path: Path,
    *,
    check: bool = False,
) -> None:
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    entries = manifest["entries"]
    verify_snapshot(snapshot, entries["default_cards"]["sha256"])
    members, original_set_codes = selected_members_and_original_sets(
        snapshot, context.set_code, card_corpus.snapshot_date(entries)
    )
    snapshot_ids = {member["oracle_id"] for member in members}
    collection, records = load_support(context)
    if snapshot_ids != {record["oracle_id"] for record in records}:
        raise ValueError(f"{context.set_code} snapshot and support membership differ")
    expected = original_set_provenance_bytes(
        collection, records, original_set_codes
    )
    if check:
        if context.original_set_provenance.read_bytes() != expected:
            raise ValueError(f"{context.set_code} original-set provenance is stale")
    else:
        context.original_set_provenance.write_bytes(expected)


def membership_records(
    context: SetContext,
    members: list[dict],
    manifest_entries: dict,
) -> tuple[dict, list[dict]]:
    if not members:
        raise ValueError(
            f"default-card snapshot has no English {context.set_code} printings of "
            "released, playable paper cards; foreign-only and digital-only sets "
            "have nothing to import"
        )
    previous = previous_records(context)
    inherited = verification_records(context)
    groups = validate_and_group_members(context.set_code, members)
    first = members[0]
    oracle_entry = manifest_entries["oracle_cards"]
    default_entry = manifest_entries["default_cards"]
    rules_entry = manifest_entries["comprehensive_rules"]
    source_date = default_entry["updated_at"].split("T", 1)[0]
    oracle_date = oracle_entry["updated_at"].split("T", 1)[0]
    collection = {
        "schema": 2,
        "coverage_version": 1,
        "set_code": context.set_code,
        "set_name": first["set_name"],
        "released_at": set_release_date(members),
        "rules_release": f"mcr-{rules_entry['effective_date']}",
        "oracle_release": f"oracle-{oracle_date}",
        "oracle_sha256": oracle_entry["sha256"],
        "source": "Scryfall",
        "source_retrieved_on": source_date,
        "set_api_uri": first["set_uri"],
        "membership_uri": first["set_search_uri"],
        "baseline_audited_on": source_date,
        "membership_source_sha256": default_entry["sha256"],
        "printing_count": len(members),
        "oracle_card_count": len(groups),
    }
    records = [
        support_record(
            rows,
            previous.get(oracle_id, {}),
            inherited.get(oracle_id, []),
        )
        for oracle_id, rows in groups
    ]
    return collection, records


def set_release_date(members: list[dict]) -> str:
    """Date most of the set's printings released, the earliest on a tie.

    Scryfall's set objects are not in the pinned snapshot. The date shared by
    most printings is the set's own release date; a handful of earlier concept
    promos or later set extensions do not move it.
    """
    dates = Counter(member["released_at"] for member in members)
    return min(dates, key=lambda date: (-dates[date], date))


def validate_and_group_members(
    set_code: str, members: list[dict]
) -> list[tuple[str, list[dict]]]:
    collectors: set[str] = set()
    by_oracle: dict[str, list[dict]] = defaultdict(list)
    expected_set = set_code.lower()
    expected_metadata: tuple[str, str, str] | None = None
    for member in members:
        if member.get("set") != expected_set or member.get("lang") != "en":
            raise ValueError(f"membership contains a non-English or non-{set_code} printing")
        # A printing's release date is its own: set extensions, early concept
        # promos and later additions share the set yet release on other days.
        metadata = tuple(
            member.get(field, "") for field in ("set_name", "set_uri", "set_search_uri")
        )
        if (
            not all(metadata)
            or not member.get("released_at")
            or (expected_metadata is not None and metadata != expected_metadata)
        ):
            raise ValueError("membership has missing or inconsistent set metadata")
        expected_metadata = metadata
        collector = member.get("collector_number")
        if not card_support.valid_collector_number(2, collector):
            raise ValueError(f"invalid collector number {collector!r}")
        if collector in collectors:
            raise ValueError(f"duplicate collector number {collector}")
        collectors.add(collector)
        by_oracle[member["oracle_id"]].append(member)
    return sorted(
        by_oracle.items(),
        key=lambda item: min(
            card_support.collector_sort_key(row["collector_number"])
            for row in item[1]
        ),
    )


def support_record(rows: list[dict], old: dict, inherited: list[dict] | None = None) -> dict:
    names = {row["name"] for row in rows}
    if len(names) != 1:
        raise ValueError(f"one Oracle identity has several names: {sorted(names)}")
    collectors = sorted(
        {row["collector_number"] for row in rows},
        key=card_support.collector_sort_key,
    )
    verification = verification_facts([old, *(inherited or [])])
    lights = rows[0].get("attraction_light_sets")
    return {
        "schema": 2,
        "name": rows[0]["name"],
        "oracle_id": rows[0]["oracle_id"],
        "collector_numbers": collectors,
        "import_status": old.get("import_status", "pending"),
        **verification,
        **({"attraction_light_sets": lights} if lights else {}),
    }


def verification_facts(records: Iterable[dict]) -> dict:
    records = list(records)
    rank = {"pending": 0, "partial": 1, "verified": 2}
    status = max(
        (record.get("verification_status", "pending") for record in records),
        key=lambda value: rank.get(value, -1),
    )
    foundation_cases = sorted({
        case for record in records for case in record.get("foundation_cases", [])
    })
    set_cases = sorted({
        case for record in records for case in record.get("set_cases", [])
    })
    # A record's template instances (design/compliance-templates.md) are cases of its own set: the first
    # record is the card's own, and other printings' instances stay with their sets.
    instances = records[0].get("instances") if records else None
    return {
        "verification_status": status,
        "foundation_cases": foundation_cases,
        "set_cases": set_cases,
        **({"instances": instances} if instances else {}),
    }


def previous_records(context: SetContext) -> dict[str, dict]:
    if not context.collection.is_file():
        return {}
    card_support.load_collection(context.collection, context.set_code)
    return {card["oracle_id"]: card for card in set_records(context)}


# Support records by support root, then by set, while a bulk operation holds
# them (see shared_support_records). None when no operation does.
_SHARED_SUPPORT: dict[Path, dict[str, list[dict]]] | None = None
# The Oracle-identity index over those records, by support root, built once
# and dropped whenever a set's shared records are refreshed.
_SHARED_INDEX: dict[Path, dict[str, list[dict]]] = {}
# The text of each set's shards as read for those records, by set directory,
# so loading one set's validated records does not read its files again.
_SHARED_TEXT: dict[Path, dict[Path, str]] = {}
SHARD_DIRECTORY = re.compile(r"[0-9a-f]{2}")


@contextlib.contextmanager
def shared_support_records():
    """Read every set's support records once for a bulk operation.

    Verification is inherited across sets, so each set's import or audit
    reads every other set's records. Across many sets that re-reads the whole
    corpus once per set. Inside this block the records are read once per
    support root, and a set's entry is refreshed when this module rewrites
    that set's records. Outside it every read scans the files afresh.
    """
    global _SHARED_SUPPORT
    if _SHARED_SUPPORT is not None:
        yield
        return
    _SHARED_SUPPORT = {}
    try:
        yield
    finally:
        _SHARED_SUPPORT = None
        _SHARED_INDEX.clear()
        _SHARED_TEXT.clear()


def _set_support_records(set_root: Path) -> list[dict]:
    texts = {
        path: path.read_text(encoding="utf-8")
        for path in sorted(set_root.glob("cards/*/*.json"))
    }
    if _SHARED_SUPPORT is not None:
        _SHARED_TEXT[set_root] = texts
    return [json.loads(text) for text in texts.values()]


def _support_by_set(support_root: Path) -> dict[str, list[dict]]:
    if _SHARED_SUPPORT is not None and support_root in _SHARED_SUPPORT:
        return _SHARED_SUPPORT[support_root]
    by_set: dict[str, list[dict]] = defaultdict(list)
    texts: dict[Path, dict[Path, str]] = defaultdict(dict)
    for path in sorted(support_root.glob("*/cards/*/*.json")):
        text = path.read_text(encoding="utf-8")
        texts[path.parents[2]][path] = text
        by_set[path.parts[-4]].append(json.loads(text))
    if _SHARED_SUPPORT is not None:
        _SHARED_SUPPORT[support_root] = by_set
        _SHARED_TEXT.update(texts)
    return by_set


def set_records(context: SetContext) -> list[dict]:
    """Validated records of one set, from the shared text when a bulk read has it."""
    texts = _SHARED_TEXT.get(context.cards.parent) if _SHARED_SUPPORT is not None else None
    if texts is None:
        return card_support.load_records(root=context.cards)
    paths = sorted(
        path for path in texts
        if path.parent.parent == context.cards and SHARD_DIRECTORY.fullmatch(path.parent.name)
    )
    return card_support.load_records(paths, root=context.cards, read=texts.__getitem__)


def _support_written(context: SetContext) -> None:
    """Refresh the shared records of a set this module just rewrote.

    The Oracle index spans every set, so rebuilding it costs a pass over the
    whole corpus. A rewrite that left the set's records equal keeps it: a
    bulk update of 210 sets otherwise rebuilt it once per set.
    """
    support_root = context.collection.parents[1]
    if _SHARED_SUPPORT is not None and support_root in _SHARED_SUPPORT:
        by_set = _SHARED_SUPPORT[support_root]
        code = context.collection.parent.name
        records = _set_support_records(context.collection.parent)
        if by_set.get(code) != records:
            by_set[code] = records
            _SHARED_INDEX.pop(support_root, None)


def verification_records(context: SetContext) -> dict[str, list[dict]]:
    """Index verification facts by Oracle identity across every supported set.

    Inside shared_support_records the index is built once, not once per set.
    Callers must not modify it.
    """
    support_root = context.collection.parents[1]
    if _SHARED_SUPPORT is not None and support_root in _SHARED_INDEX:
        return _SHARED_INDEX[support_root]
    by_set = _support_by_set(support_root)
    result: dict[str, list[dict]] = defaultdict(list)
    for code in sorted(by_set):
        for record in by_set[code]:
            oracle_id = record.get("oracle_id")
            if isinstance(oracle_id, str):
                result[oracle_id].append(record)
    index = dict(result)
    if _SHARED_SUPPORT is not None:
        _SHARED_INDEX[support_root] = index
    return index


def inherit_verification(context: SetContext, records: list[dict]) -> list[dict]:
    inherited = verification_records(context)
    result = []
    for record in records:
        facts = verification_facts([record, *inherited.get(record["oracle_id"], [])])
        # Oracle evidence can be shared across printings, but a set whose
        # compiler audit is not parsed cannot claim partial or verified import.
        # Keep the cited cases in the derived view and the source shards intact.
        if record["import_status"] != "compiled":
            facts["verification_status"] = "pending"
        result.append({**record, **facts})
    return result


def write_membership(
    context: SetContext,
    collection: dict,
    records: list[dict],
    original_set_codes: dict[str, list[str]],
) -> None:
    previous = previous_records(context)
    expected_ids = {record["oracle_id"] for record in records}
    extras = set(previous) - expected_ids
    if extras:
        raise ValueError(f"membership import would leave stale support record {sorted(extras)[0]}")
    context.collection.parent.mkdir(parents=True, exist_ok=True)
    write_changed(context.collection, json_bytes(collection))
    for record in records:
        output = card_support.shard_path(record["oracle_id"], context.cards)
        output.parent.mkdir(parents=True, exist_ok=True)
        write_changed(output, json_bytes(record))
    write_changed(
        context.original_set_provenance,
        original_set_provenance_bytes(collection, records, original_set_codes),
    )
    _support_written(context)
    loaded_collection, loaded_records = load_support(context)
    loaded_provenance = load_original_set_provenance(context, loaded_records)
    card_support.source_inventory_with_provenance_bytes(
        loaded_collection, loaded_records, loaded_provenance
    )


def check_membership(
    context: SetContext,
    collection: dict,
    records: list[dict],
    original_set_codes: dict[str, list[str]],
) -> None:
    if context.collection.read_bytes() != json_bytes(collection):
        raise ValueError(f"{context.set_code} collection is stale")
    expected = set()
    for record in records:
        path = card_support.shard_path(record["oracle_id"], context.cards)
        expected.add(path)
        if path.read_bytes() != json_bytes(record):
            raise ValueError(f"{context.set_code} support record is stale: {record['name']}")
    extras = set(card_support.support_paths(context.cards)) - expected
    if extras:
        raise ValueError(f"{context.set_code} has an unexpected support record: {sorted(extras)[0]}")
    expected_provenance = original_set_provenance_bytes(
        collection, records, original_set_codes
    )
    if context.original_set_provenance.read_bytes() != expected_provenance:
        raise ValueError(f"{context.set_code} original-set provenance is stale")


def original_set_provenance_bytes(
    collection: dict,
    records: list[dict],
    original_set_codes: dict[str, list[str]],
) -> bytes:
    if set(original_set_codes) != {record["oracle_id"] for record in records}:
        raise ValueError("original-set provenance does not match support membership")
    for oracle_id, codes in original_set_codes.items():
        if not valid_original_set_codes(codes):
            raise ValueError(f"invalid original-set provenance for {oracle_id}")
    value = {
        "schema_version": 1,
        "oracle_release": collection["oracle_release"],
        "membership_source_sha256": collection.get("membership_source_sha256", ""),
        "cards": [
            {
                "oracle_id": record["oracle_id"],
                "original_set_codes": original_set_codes[record["oracle_id"]],
            }
            for record in records
        ],
    }
    return json_bytes(value)


def load_original_set_provenance(
    context: SetContext, records: list[dict]
) -> dict[str, list[str]]:
    value = json.loads(context.original_set_provenance.read_text(encoding="utf-8"))
    if value.get("schema_version") != 1:
        raise ValueError(f"{context.set_code} original-set provenance needs schema 1")
    cards = value.get("cards")
    if not isinstance(cards, list):
        raise ValueError(f"{context.set_code} original-set provenance has no cards")
    result: dict[str, list[str]] = {}
    for card in cards:
        if not isinstance(card, dict) or set(card) != {"oracle_id", "original_set_codes"}:
            raise ValueError(f"{context.set_code} original-set provenance has invalid card")
        oracle_id = card["oracle_id"]
        codes = card["original_set_codes"]
        if (
            not isinstance(oracle_id, str)
            or not valid_original_set_codes(codes)
            or oracle_id in result
        ):
            raise ValueError(f"{context.set_code} original-set provenance has invalid values")
        result[oracle_id] = codes
    if set(result) != {record["oracle_id"] for record in records}:
        raise ValueError(f"{context.set_code} original-set provenance membership differs")
    return result


def valid_original_set_codes(value: object) -> bool:
    return (
        isinstance(value, list)
        and bool(value)
        and value == sorted(set(value))
        and all(
            isinstance(code, str) and ORIGINAL_SET_CODE.fullmatch(code) is not None
            for code in value
        )
    )


def json_bytes(value: dict) -> bytes:
    return (json.dumps(value, ensure_ascii=False, indent=2) + "\n").encode()


def write_changed(path: Path, data: bytes) -> None:
    """Write only new bytes, so an unchanged refresh keeps every file's mtime."""
    try:
        if path.read_bytes() == data:
            return
    except FileNotFoundError:
        pass
    path.write_bytes(data)


def load_support(context: SetContext) -> tuple[dict, list[dict]]:
    collection = card_support.load_collection(context.collection, context.set_code)
    records = set_records(context)
    return collection, inherit_verification(context, records)


def write_source_inventory(context: SetContext, path: Path) -> None:
    collection, records = load_support(context)
    original_set_codes = load_original_set_provenance(context, records)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(
        card_support.source_inventory_with_provenance_bytes(
            collection, records, original_set_codes
        )
    )


def verify_snapshot(path: Path, expected: str) -> None:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        while chunk := stream.read(1024 * 1024):
            digest.update(chunk)
    if digest.hexdigest() != expected:
        raise ValueError(f"{path} does not match its pinned SHA-256")


def verify_oracle_snapshot(context: SetContext, path: Path) -> None:
    verify_oracle_snapshots([context], path)


def verify_oracle_snapshots(contexts: list[SetContext], path: Path) -> None:
    if not contexts or len({context.set_code for context in contexts}) != len(contexts):
        raise ValueError("Oracle verification needs distinct, nonempty sets")
    # Only each collection's pin is needed; loading every support record with
    # inherited verification took 8 s across the imported corpus.
    pins = {
        context.set_code: card_support.load_collection(
            context.collection, context.set_code
        )["oracle_sha256"]
        for context in contexts
    }
    if len(set(pins.values())) != 1:
        raise ValueError(f"sets do not share one pinned Oracle snapshot: {pins}")
    verify_snapshot(path, next(iter(pins.values())))


def sync_audit(context: SetContext, audit_path: Path, *, check: bool = False) -> None:
    report = json.loads(audit_path.read_text(encoding="utf-8"))
    statuses = {card["oracle_id"]: import_status(card["status"]) for card in report["cards"]}
    _, records = load_support(context)
    if set(statuses) != {record["oracle_id"] for record in records}:
        raise ValueError("audit identities do not match card-support membership")
    for record in records:
        expected = statuses[record["oracle_id"]]
        if check:
            if record["import_status"] != expected:
                raise ValueError(f"{context.set_code} import status is stale: {record['name']}")
            continue
        record["import_status"] = expected
        output = card_support.shard_path(record["oracle_id"], context.cards)
        write_changed(output, json_bytes(record))
    if not check:
        _support_written(context)


def import_status(audit_status: str) -> str:
    if audit_status == "parsed":
        return "compiled"
    if audit_status == "unsupported":
        return "unsupported"
    raise ValueError(f"unsupported compiler audit status {audit_status!r}")


def supported_source_path(context: SetContext) -> Path:
    return context.collection.parents[3] / "fixtures/cards/supported-playtest.jsonl"


def supported_rows(path: Path) -> dict[str, dict]:
    return {
        row["oracle_id"]: row
        for line in path.read_text(encoding="utf-8").splitlines()
        if line.strip()
        for row in [json.loads(line)]
    }


def playtest_source(
    context: SetContext,
    records: list[dict],
    supported_source: Path | None = None,
    *,
    supported: dict[str, dict] | None = None,
) -> bytes:
    if supported is None:
        supported = supported_rows(supported_source or supported_source_path(context))
    candidates: dict[str, dict] = {}
    for number, line in enumerate(context.candidates.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip():
            continue
        row = json.loads(line)
        oracle_id = row.get("oracle_id")
        if not isinstance(oracle_id, str) or not oracle_id:
            raise ValueError(f"{context.set_code} candidate line {number} has no Oracle ID")
        if oracle_id in candidates:
            raise ValueError(f"duplicate {context.set_code} candidate Oracle ID {oracle_id}")
        candidates[oracle_id] = row
    selected = []
    for card in records:
        if card["oracle_id"] not in supported:
            continue
        if card["import_status"] != "compiled":
            raise ValueError(f"verified card {card['name']} is not compiled")
        row = candidates.get(card["oracle_id"])
        if row is None or row.get("name") != card["name"]:
            raise ValueError(f"verified card {card['name']} has no matching candidate")
        selected.append(row)
    selected += named_rows(context, {row["oracle_id"] for row in selected}, supported)
    selected.sort(key=lambda row: row["oracle_id"])
    return "".join(
        json.dumps(row, ensure_ascii=False, separators=(",", ":")) + "\n"
        for row in selected
    ).encode()


def named_rows(context: SetContext, selected: set[str], supported: dict[str, dict]) -> list[dict]:
    """The cards of other sets that the selected cards name (rule 111.11)."""
    report = json.loads(context.audit.read_text(encoding="utf-8"))
    rows = {}
    for card in report["cards"]:
        if card["oracle_id"] not in selected:
            continue
        for named in card.get("named_cards", []):
            row = supported.get(named["oracle_id"])
            if row is None:
                raise ValueError(f"{card['name']} names {named['name']}, which is not supported")
            if row["oracle_id"] not in selected:
                rows[row["oracle_id"]] = row
    return list(rows.values())


def write_playtest_sources(contexts: list[SetContext], sources: list[Path]) -> None:
    if len(contexts) != len(sources):
        raise ValueError("playtest needs one source path per set")
    supported: dict[Path, dict[str, dict]] = {}
    with shared_support_records():
        for context, source in zip(contexts, sources):
            _, records = load_support(context)
            path = supported_source_path(context)
            if path not in supported:
                supported[path] = supported_rows(path)
            source.parent.mkdir(parents=True, exist_ok=True)
            source.write_bytes(playtest_source(context, records, supported=supported[path]))


def load_coverage(context: SetContext) -> dict:
    path = context.coverage
    if not path.is_file():
        repository = context.collection.parents[3]
        path = card_derived.output_root(repository) / context.coverage.relative_to(repository)
    try:
        return tomllib.loads(path.read_text(encoding="utf-8"))
    except (OSError, tomllib.TOMLDecodeError) as error:
        raise ValueError(f"cannot load {path}: {error}") from error


def render_tracker(values: dict) -> str:
    cards = values["cards"]
    set_code = values["set_code"]
    import_counts = count(cards, "import_status")
    verification_counts = count(cards, "verification_status")
    if set_code == "2ED":
        title = "Unlimited Card Tracker"
        intro = [
            "This generated view covers 302 collector-number entries and 292 Oracle",
            "identities. The five basic lands each have three art variants. Edit the",
            "matching `fixtures/card-support/2ED/cards/<prefix>/<oracle-id>.json` shard,",
            "then run the publication command.",
        ]
    else:
        title = f"{values['set_name']} Card Tracker"
        intro = [
            f"This generated view covers {values['printing_count']} printings and",
            f"{values['oracle_card_count']} Oracle identities. Edit the matching",
            f"`fixtures/card-support/{set_code}/cards/<prefix>/<oracle-id>.json` shard,",
            "then run the set publication command.",
        ]
    lines = [f"# {title}", "", "Status: active", "", *intro, "", "## Summary", ""]
    lines.extend(
        [
            f"- Import: {format_counts(import_counts)}.",
            f"- Verification: {format_counts(verification_counts)}.",
            f"- Membership SHA-256: `{values['membership_sha256']}`.",
            "",
            "A card reaches `verified` after its importer path succeeds and its",
            "foundation, numbered-rule, and set cases pass through the production",
            "engine, with complete canonical and effective rules-text rendering.",
            "`partial` records useful evidence that does not meet that gate.",
            "",
            "## Cards",
            "",
            "| No. | Card | Import | Verification | Foundation | Rules | Set |",
            "|---:|---|---|---|---|---|---|",
        ]
    )
    for card in cards:
        collectors = ", ".join(str(value) for value in card["collector_numbers"])
        lines.append(
            "| "
            + " | ".join(
                [
                    collectors,
                    escape_table(card["name"]),
                    card["import_status"],
                    card["verification_status"],
                    format_refs(card.get("foundation_cases", [])),
                    format_refs(card.get("rules", [])),
                    format_refs(card.get("set_cases", [])),
                ]
            )
            + " |"
        )
    return "\n".join(lines) + "\n"


def count(cards: list[dict], field: str) -> dict[str, int]:
    result: dict[str, int] = defaultdict(int)
    for card in cards:
        result[card[field]] += 1
    return dict(sorted(result.items()))


def format_counts(values: dict[str, int]) -> str:
    return ", ".join(f"{name} {value}" for name, value in values.items())


def format_refs(values: list[str]) -> str:
    return ", ".join(f"`{escape_table(value)}`" for value in values) or "-"


def escape_table(value: str) -> str:
    return value.replace("|", "\\|")


def write_tracker(context: SetContext) -> None:
    context.tracker.parent.mkdir(parents=True, exist_ok=True)
    context.tracker.write_text(render_tracker(load_coverage(context)), encoding="utf-8")


def check_tracker(context: SetContext) -> int:
    values = load_coverage(context)
    expected_tracker = render_tracker(values)
    collection, records = load_support(context)
    original_set_codes = load_original_set_provenance(context, records)
    inventory = card_support.source_inventory_with_provenance_bytes(
        collection, records, original_set_codes
    )
    if hashlib.sha256(inventory).hexdigest() != values.get("source_inventory_sha256"):
        print(f"{context.set_code} source inventory hash is stale", file=sys.stderr)
        return 1
    if hashlib.sha256(context.candidates.read_bytes()).hexdigest() != values.get(
        "candidate_source_sha256"
    ):
        print(f"{context.set_code} candidate source hash is stale", file=sys.stderr)
        return 1
    if context.tracker.read_text(encoding="utf-8") != expected_tracker:
        print(f"{context.set_code} tracker is stale; run the render command", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(cli())
