#!/usr/bin/env python3
"""Assemble the verified multi-set catalog without duplicate Oracle identities."""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import sys

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))
import card_evidence
import card_set
import card_support


ROOT = SCRIPT_DIR.parent
SOURCE = ROOT / "fixtures" / "cards" / "supported-playtest.jsonl"
EVIDENCE = ROOT / "fixtures" / "cardpacks" / "supported-playtest.evidence"
ORACLE_REFRESH = ROOT / "fixtures" / "cards" / "oracle-grammar-refresh.jsonl"


def main(arguments: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--set-code", action="append")
    subparsers = parser.add_subparsers(dest="command", required=True)
    assemble = subparsers.add_parser("assemble")
    assemble.add_argument("source", type=Path)
    assemble.add_argument("evidence", type=Path)
    check = subparsers.add_parser("check")
    check.add_argument("source", nargs="?", type=Path, default=SOURCE)
    check.add_argument("evidence", nargs="?", type=Path, default=EVIDENCE)
    sources = subparsers.add_parser("sources", help="write the supported membership alone, before set evidence exists")
    sources.add_argument("source", nargs="?", type=Path, default=SOURCE)
    oracle_sources = subparsers.add_parser("oracle-sources", help="stage the verified catalog with reviewed Oracle refreshes")
    oracle_sources.add_argument("source", type=Path)
    oracle_sources.add_argument("--refresh", type=Path, default=ORACLE_REFRESH)

    printings = subparsers.add_parser("refresh-printings", help="apply reviewed Oracle text and type refreshes to generated set sources")
    printings.add_argument("sources", type=Path, nargs="+")
    seed = subparsers.add_parser("seed", help="list newly verified compiled cards in the source before the set packs are built")
    seed.add_argument("source", nargs="?", type=Path, default=SOURCE)
    parsed = parser.parse_args(arguments)
    if parsed.command == "refresh-printings":
        refresh_set_printings(parsed.sources, ORACLE_REFRESH)
        return 0
    codes = selected_set_codes(parsed.set_code)
    if parsed.command == "sources":
        write_membership(parsed.source, codes)
        return 0
    if parsed.command == "oracle-sources":
        refresh = load_candidates(parsed.refresh, "Oracle refresh")
        source = apply_oracle_refresh(assemble_sources(codes), refresh)
        parsed.source.parent.mkdir(parents=True, exist_ok=True)
        parsed.source.write_bytes(source)
        return 0
    if parsed.command == "seed":
        for code, oracle_id, name in seed_verified(codes, parsed.source):
            print(f"seeded {code} {oracle_id} {name} into the supported source")
        return 0
    source_bytes, evidence_bytes = assemble_publication(codes)
    if parsed.command == "check":
        if parsed.source.read_bytes() != source_bytes:
            raise ValueError("supported playtest source is stale")
        if parsed.evidence.read_bytes() != evidence_bytes:
            raise ValueError("supported playtest evidence is stale")
    else:
        parsed.source.parent.mkdir(parents=True, exist_ok=True)
        parsed.evidence.parent.mkdir(parents=True, exist_ok=True)
        parsed.source.write_bytes(source_bytes)
        parsed.evidence.write_bytes(evidence_bytes)
    return 0


def selected_set_codes(requested: list[str] | None, root: Path = ROOT) -> list[str]:
    if requested:
        return sorted({card_support.canonical_set_code(value) for value in requested})
    support = root / "fixtures" / "card-support"
    return sorted(
        path.name
        for path in support.iterdir()
        if path.is_dir() and (path / "collection.json").is_file()
    )


def verified_printings(set_codes: list[str], *, root: Path = ROOT):
    """Each set's verified support records and candidates, earliest release first.

    A reprinted card keeps the printing from its earliest release, so a newly
    imported set never changes the representative of an existing card.
    """
    loaded = []
    with card_set.shared_support_records():
        for code in set_codes:
            context = card_set.set_context(code, root)
            collection, records = card_set.load_support(context)
            loaded.append((collection["released_at"], code, context, records))
    for _, code, context, records in sorted(loaded, key=lambda value: value[:2]):
        candidates = load_candidates(context.candidates, code)
        yield code, context, [record for record in records if record["verification_status"] == "verified"], candidates


def encode_sources(chosen_sources: dict[str, tuple[str, dict]]) -> bytes:
    sources = [value[1] for _, value in sorted(chosen_sources.items())]
    return "".join(
        json.dumps(row, ensure_ascii=False, separators=(",", ":")) + "\n"
        for row in sources
    ).encode()


def assemble_sources(set_codes: list[str], *, root: Path = ROOT) -> bytes:
    """The supported membership alone, from the verified records, needing no set evidence.

    Each set's playtest source selects its cards by this membership, and the
    assembly below needs each selected card's set evidence. Written only
    together with the evidence, the membership lagged a batch: a newly
    verified card, and every reprint that inherits its verification, had no
    set evidence when the assembly demanded it, and the integrator restored
    the rows by hand in batches 0c3ab9e7 and a1d40b98 (2026-09-23).
    Publication now writes the membership first. A batch can verify a card
    before its set candidate has been regenerated. Its Oracle identity and
    name suffice for the temporary membership; publication's final assembly
    still requires the compiled candidate.
    """
    chosen_sources: dict[str, tuple[str, dict]] = {}
    for code, _, records, candidates in verified_printings(set_codes, root=root):
        for record in records:
            if record["import_status"] != "compiled":
                raise ValueError(f"verified card {record['name']} is not compiled")
            oracle_id = record["oracle_id"]
            row = candidates.get(oracle_id)
            if row is None:
                row = {"name": record["name"], "oracle_id": oracle_id}
            elif row.get("name") != record["name"]:
                raise ValueError(f"verified card {record['name']} has no matching candidate")
            chosen_sources.setdefault(oracle_id, (code, row))
    return encode_sources(chosen_sources)


def write_membership(path: Path, set_codes: list[str], *, root: Path = ROOT) -> bool:
    """Write the membership; unchanged bytes keep their mtime. Returns whether it changed."""
    data = assemble_sources(set_codes, root=root)
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.is_file() and path.read_bytes() == data:
        return False
    path.write_bytes(data)
    return True


def refresh_set_printings(sources: list[Path], refresh_path: Path) -> None:
    refresh = load_candidates(refresh_path, "Oracle refresh")
    for source in sources:
        source.write_bytes(apply_oracle_refresh(source.read_bytes(), refresh, set_printings=True))


def apply_oracle_refresh(source: bytes, refresh: dict[str, dict], *, set_printings: bool = False) -> bytes:
    """Apply reviewed printed facts to the same verified identities."""
    mutable = ("oracle_text", "type_line")
    printing_fields = {"set", "collector_number"} if set_printings else set()
    rows = []
    applied = set()
    for line in source.splitlines():
        row = json.loads(line)
        oracle_id = row["oracle_id"]
        if oracle_id in refresh:
            revised = refresh[oracle_id]
            stable = row.keys() | revised.keys()
            if any(row.get(field) != revised.get(field) for field in stable.difference(mutable, printing_fields)):
                raise ValueError(f"Oracle refresh changes source identity or metadata for {oracle_id}")
            for field in mutable:
                if not isinstance(revised.get(field), str) or field not in row:
                    raise ValueError(f"Oracle refresh requires printed {field} for {oracle_id}")
                row[field] = revised[field]
            applied.add(oracle_id)
        rows.append(json.dumps(row, ensure_ascii=True, separators=(",", ":")))
    missing = refresh.keys() - applied
    if missing and not set_printings:
        raise ValueError(f"Oracle refresh names unverified identities: {', '.join(sorted(missing))}")
    return "".join(line + "\n" for line in rows).encode()


def assemble_publication(
    set_codes: list[str],
    *,
    root: Path = ROOT,
) -> tuple[bytes, bytes]:
    chosen_sources: dict[str, tuple[str, dict]] = {}
    evidence_by_id: dict[str, dict[str, list[str]]] = {}
    aggregates = []
    for code, context, records, candidates in verified_printings(set_codes, root=root):
        evidence = card_evidence.parse_aggregate(context.evidence_aggregate)
        aggregates.append(evidence)
        for record in records:
            require_compiled_record(record, candidates, evidence)
            oracle_id = record["oracle_id"]
            chosen_sources.setdefault(oracle_id, (code, candidates[oracle_id]))
            evidence_by_id.setdefault(oracle_id, {})[code] = evidence[oracle_id]
    validate_duplicate_evidence(evidence_by_id)
    source_bytes = encode_sources(chosen_sources)
    selected_evidence = {
        oracle_id: evidence_by_id[oracle_id][code]
        for oracle_id, (code, _) in chosen_sources.items()
    }
    return source_bytes, card_evidence.assemble_bytes(
        card_evidence.publication_records(selected_evidence, aggregates))


def seed_verified(set_codes: list[str], source: Path = SOURCE, *, root: Path = ROOT) -> list[tuple[str, str, str]]:
    """Add every verified compiled card the source lacks, so the set packs can build its evidence.

    A set's pack holds the members of this source, and its evidence is
    generated from that pack; `assemble_publication` then refuses a verified
    card without evidence. A card a packet verified is in neither until
    something lists it, so publication of a batch failed at "verified card ...
    has no aggregate evidence" and the integrator seeded the source by hand in
    batches 0c3ab9e7, 0054367c and a1d40b98. The seeded row is the card's
    candidate; `assemble_publication` rewrites the whole source from the
    records afterwards, so which printing was seeded does not matter. A
    verified card with no matching candidate is left for `assemble_publication`
    to name.
    """
    members = {
        row["oracle_id"]: line
        for line in source.read_text(encoding="utf-8").splitlines()
        if line.strip()
        for row in [json.loads(line)]
    }
    added = []
    with card_set.shared_support_records():
        for code in set_codes:
            context = card_set.set_context(code, root)
            _, records = card_set.load_support(context)
            candidates = load_candidates(context.candidates, code)
            for record in records:
                oracle_id = record["oracle_id"]
                row = candidates.get(oracle_id)
                if (record["verification_status"] != "verified" or record["import_status"] != "compiled"
                        or oracle_id in members or row is None or row.get("name") != record["name"]):
                    continue
                members[oracle_id] = json.dumps(row, ensure_ascii=False, separators=(",", ":"))
                added.append((code, oracle_id, record["name"]))
    if added:
        source.write_text("".join(members[key] + "\n" for key in sorted(members)), encoding="utf-8")
    return added


def load_candidates(path: Path, set_code: str) -> dict[str, dict]:
    candidates = {}
    for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        if not line.strip():
            continue
        row = json.loads(line)
        oracle_id = row.get("oracle_id")
        if not isinstance(oracle_id, str) or not oracle_id:
            raise ValueError(f"{set_code} candidate line {number} has no Oracle ID")
        if oracle_id in candidates:
            raise ValueError(f"duplicate {set_code} candidate Oracle ID {oracle_id}")
        candidates[oracle_id] = row
    return candidates


def require_compiled_record(
    record: dict,
    candidates: dict[str, dict],
    evidence: dict[str, list[str]] | None,
) -> None:
    """`evidence` is None only for the membership, which is written before set evidence exists."""
    if record["import_status"] != "compiled":
        raise ValueError(f"verified card {record['name']} is not compiled")
    oracle_id = record["oracle_id"]
    row = candidates.get(oracle_id)
    if row is None or row.get("name") != record["name"]:
        raise ValueError(f"verified card {record['name']} has no matching candidate")
    if evidence is not None and oracle_id not in evidence:
        raise ValueError(f"verified card {record['name']} has no aggregate evidence")


def validate_duplicate_evidence(evidence_by_id: dict[str, dict[str, list[str]]]) -> None:
    for oracle_id, by_set in evidence_by_id.items():
        expected: tuple[str, ...] | None = None
        expected_set = ""
        for set_code, lines in sorted(by_set.items()):
            semantic = semantic_evidence(lines)
            if expected is not None and semantic != expected:
                raise ValueError(
                    f"semantic evidence for {oracle_id} differs between "
                    f"{expected_set} and {set_code}"
                )
            expected = semantic
            expected_set = set_code


def semantic_evidence(lines: list[str]) -> tuple[str, ...]:
    if lines and lines[0].lstrip().startswith("{"):
        return card_evidence.v1.semantic_evidence(lines)
    return tuple(sorted(line for line in lines if line.split("|", 4)[3] != "import"))


def cli(arguments: list[str] | None = None) -> int:
    try:
        return main(arguments)
    except (OSError, ValueError, KeyError, json.JSONDecodeError) as error:
        print(error, file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(cli())
