#!/usr/bin/env python3
"""Load and validate independently owned card-support shards."""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import tomllib
from typing import Callable, Iterable
import unicodedata
from repository_paths import ROOT


DEFAULT_SET_CODE = "2ED"
SET_CODE = re.compile(r"^[A-Z0-9]{3,5}$")
SUPPORT_ROOT = ROOT / "fixtures" / "card-support" / DEFAULT_SET_CODE
COLLECTION = SUPPORT_ROOT / "collection.json"
CARDS = SUPPORT_ROOT / "cards"
DERIVED_COVERAGE = ROOT / "compliance" / "coverage" / "sets" / f"{DEFAULT_SET_CODE}.conf"

COLLECTION_FIELDS = (
    "coverage_version",
    "set_code",
    "set_name",
    "released_at",
    "rules_release",
    "oracle_release",
    "oracle_sha256",
    "source",
    "source_retrieved_on",
    "set_api_uri",
    "membership_uri",
    "baseline_audited_on",
)
RECORD_FIELDS = {
    "schema",
    "name",
    "oracle_id",
    "collector_numbers",
    "import_status",
    "verification_status",
    "foundation_cases",
    "set_cases",
}
# `attraction_light_sets`: for an Attraction, each set of lit numbers that one
# of its printings shows. Absent for every other card.
# A card's compliance template instances (design/compliance-templates.md): the cases the runner expands from a
# foundation template with the card in its subject's place. Absent when the card has none.
OPTIONAL_RECORD_FIELDS = {"attraction_light_sets", "instances"}
INSTANCE_FIELDS = {"case_id", "template", "bindings"}
IMPORT_STATUSES = {"compiled", "unsupported", "pending"}
VERIFICATION_STATUSES = {"verified", "partial", "pending"}
SCHEMA_TWO_COLLECTION_FIELDS = {
    "membership_source_sha256": str,
    "printing_count": int,
    "oracle_card_count": int,
}


def canonical_set_code(value: str) -> str:
    code = value.upper()
    if SET_CODE.fullmatch(code) is None:
        raise ValueError(f"invalid set code {value!r}")
    return code


def support_root(set_code: str) -> Path:
    return ROOT / "fixtures" / "card-support" / canonical_set_code(set_code)


def collection_path(set_code: str) -> Path:
    return support_root(set_code) / "collection.json"


def cards_root(set_code: str) -> Path:
    return support_root(set_code) / "cards"


def coverage_path(set_code: str) -> Path:
    return ROOT / "compliance" / "coverage" / "sets" / f"{canonical_set_code(set_code)}.conf"


def shard_path(oracle_id: str, root: Path = CARDS) -> Path:
    return root / oracle_id[:2] / f"{oracle_id}.json"


def load_collection(path: Path = COLLECTION, expected_set_code: str | None = None) -> dict:
    value = json.loads(path.read_text(encoding="utf-8"))
    if value.get("schema") not in (1, 2):
        raise ValueError("card-support collection needs schema 1 or 2")
    missing = [field for field in COLLECTION_FIELDS if field not in value]
    if missing:
        raise ValueError(f"card-support collection is missing {', '.join(missing)}")
    for field in COLLECTION_FIELDS:
        expected = int if field == "coverage_version" else str
        if not isinstance(value[field], expected):
            raise ValueError(f"card-support collection has invalid {field}")
    if value["schema"] == 2:
        for field, expected in SCHEMA_TWO_COLLECTION_FIELDS.items():
            if not isinstance(value.get(field), expected):
                raise ValueError(f"card-support collection has invalid {field}")
    if expected_set_code is not None:
        expected = canonical_set_code(expected_set_code)
        if value["set_code"] != expected:
            raise ValueError(
                f"card-support collection has set {value['set_code']!r}, expected {expected!r}"
            )
    return value


def support_paths(root: Path = CARDS) -> list[Path]:
    return sorted(root.glob("[0-9a-f][0-9a-f]/*.json"))


def load_records(
    paths: Iterable[Path] | None = None,
    root: Path = CARDS,
    read: Callable[[Path], str] | None = None,
) -> list[dict]:
    """Load and validate records; `read` may supply text a caller already read."""
    records = []
    seen_ids: set[str] = set()
    collectors: dict[str, str] = {}
    for path in support_paths(root) if paths is None else paths:
        text = path.read_text(encoding="utf-8") if read is None else read(path)
        record = json.loads(text)
        validate_record(record, path, root)
        oracle_id = record["oracle_id"]
        if oracle_id in seen_ids:
            raise ValueError(f"duplicate card-support Oracle ID {oracle_id}")
        seen_ids.add(oracle_id)
        for collector in record["collector_numbers"]:
            canonical = collector_text(collector)
            prior = collectors.get(canonical)
            if prior is not None:
                raise ValueError(
                    f"collector number {canonical} is shared by {prior} and {oracle_id}"
                )
            collectors[canonical] = oracle_id
        records.append(record)
    return sorted(
        records,
        key=lambda value: (
            min(collector_sort_key(item) for item in value["collector_numbers"]),
            value["oracle_id"],
        ),
    )


def validate_record(record: dict, path: Path, root: Path = CARDS) -> None:
    if not RECORD_FIELDS <= set(record) <= RECORD_FIELDS | OPTIONAL_RECORD_FIELDS:
        missing = sorted(RECORD_FIELDS - set(record))
        extra = sorted(set(record) - RECORD_FIELDS - OPTIONAL_RECORD_FIELDS)
        details = []
        if missing:
            details.append(f"missing {', '.join(missing)}")
        if extra:
            details.append(f"unexpected {', '.join(extra)}")
        raise ValueError(f"invalid card-support record {path}: {'; '.join(details)}")
    oracle_id = record["oracle_id"]
    if not isinstance(oracle_id, str) or len(oracle_id) != 36:
        raise ValueError(f"invalid card-support Oracle ID in {path}")
    if path != shard_path(oracle_id, root):
        raise ValueError(f"card-support record is in the wrong shard: {path}")
    schema = record["schema"]
    if schema not in (1, 2):
        raise ValueError(f"card-support record {oracle_id} needs schema 1 or 2")
    if not isinstance(record["name"], str) or not record["name"]:
        raise ValueError(f"card-support record {oracle_id} has no name")
    collectors = record["collector_numbers"]
    if (
        not isinstance(collectors, list)
        or not collectors
        or any(not valid_collector_number(schema, value) for value in collectors)
        or collectors != sorted(set(collectors), key=collector_sort_key)
    ):
        raise ValueError(f"card-support record {oracle_id} has invalid collector numbers")
    if record["import_status"] not in IMPORT_STATUSES:
        raise ValueError(f"card-support record {oracle_id} has invalid import status")
    if record["verification_status"] not in VERIFICATION_STATUSES:
        raise ValueError(f"card-support record {oracle_id} has invalid verification status")
    for field in ("foundation_cases", "set_cases"):
        values = record[field]
        if (
            not isinstance(values, list)
            or any(not isinstance(value, str) or not value for value in values)
            or len(values) != len(set(values))
        ):
            raise ValueError(f"card-support record {oracle_id} has invalid {field}")
    if "attraction_light_sets" in record:
        validate_light_sets(record["attraction_light_sets"], oracle_id)
    if "instances" in record:
        validate_instances(record["instances"], oracle_id)


def validate_light_sets(sets: object, oracle_id: str) -> None:
    """Distinct sorted sets of the numbers 1 to 6, in order."""
    if (
        not isinstance(sets, list)
        or not sets
        or any(
            not isinstance(lit, list)
            or not lit
            or any(type(number) is not int or not 1 <= number <= 6 for number in lit)
            or lit != sorted(set(lit))
            for lit in sets
        )
        or sets != sorted(sets)
        or len({tuple(lit) for lit in sets}) != len(sets)
    ):
        raise ValueError(f"card-support record {oracle_id} has invalid attraction light sets")


def validate_instances(instances: object, oracle_id: str) -> None:
    """A nonempty list of {case_id, template, bindings}, in case order.

    A binding is an integer or the spelling of a typed value (`"white"`, `'["Legendary"]'`, `"{ red: 1 }"`,
    `"none"`; compliance/spec/templates.md); which parameters a template declares, and their types, is the
    template's to check when the runner expands it. Class generation lists an instance before promotion cites it in `set_cases`,
    as it writes a case file before promotion; the corpus check refuses a set case no record cites unless
    it is declared pending, for instances as for files.
    """
    if (
        not isinstance(instances, list)
        or not instances
        or any(not isinstance(value, dict) or set(value) != INSTANCE_FIELDS for value in instances)
    ):
        raise ValueError(f"card-support record {oracle_id} has invalid instances")
    case_ids = [value["case_id"] for value in instances]
    for value in instances:
        bindings = value["bindings"]
        if (
            not isinstance(value["case_id"], str)
            or not value["case_id"].startswith("set.")
            or not isinstance(value["template"], str)
            or not value["template"].startswith("foundation.")
            or not isinstance(bindings, dict)
            or any(not isinstance(name, str) or not re.fullmatch(r"[a-z_][a-z0-9_]*", name)
                   or not (type(value) is int or (isinstance(value, str) and value))
                   for name, value in bindings.items())
            or list(bindings) != sorted(bindings)
        ):
            raise ValueError(f"card-support record {oracle_id} has an invalid instance {value!r}")
    if case_ids != sorted(set(case_ids)):
        raise ValueError(f"card-support record {oracle_id} needs distinct instances in case order")


def valid_collector_number(schema: int, value: object) -> bool:
    """Accept the upstream printing identifier exactly as Scryfall prints it.

    Besides plain and suffixed numbers, real printings carry letter prefixes
    (Eighth Edition starter-deck `S7`, The List `XLN-217`) and a few Secret
    Lair identifiers have no digits (`VS`). Padding, separators used by the
    membership hash, and control characters remain invalid.
    """
    if schema == 1:
        return type(value) is int and value > 0
    return (
        isinstance(value, str)
        and bool(value)
        and value == value.strip()
        and "|" not in value
        and not any(unicodedata.category(character).startswith("C") for character in value)
    )


def collector_text(value: int | str) -> str:
    return str(value)


def collector_sort_key(value: int | str) -> tuple:
    """Order printings naturally: plain numbers first, then prefixed ones.

    Identifiers that start with a digit keep their established order. A
    prefixed identifier sorts by its prefix, then its first number. The raw
    text breaks remaining ties so the order never depends on input order.
    """
    text = collector_text(value)
    match = re.fullmatch(r"([^0-9]*)([0-9]*)(.*)", text, re.DOTALL)
    if match is None or not text:
        raise ValueError(f"invalid collector number {text!r}")
    prefix, digits, suffix = match.groups()
    return (
        prefix.casefold(), prefix, int(digits) if digits else -1,
        bool(suffix), suffix.casefold(), suffix, text,
    )


def membership_hash(records: list[dict]) -> str:
    rows = [
        (collector, record["name"], record["oracle_id"])
        for record in records
        for collector in record["collector_numbers"]
    ]
    ordered = sorted(
        rows,
        key=lambda row: (collector_sort_key(row[0]), row[1], row[2]),
    )
    lines = [f"{collector}|{name}|{oracle_id}" for collector, name, oracle_id in ordered]
    return hashlib.sha256(("\n".join(lines) + "\n").encode()).hexdigest()


def source_inventory_bytes(collection: dict, records: list[dict]) -> bytes:
    return source_inventory_with_provenance_bytes(collection, records, None)


def source_inventory_with_provenance_bytes(
    collection: dict,
    records: list[dict],
    original_set_codes: dict[str, list[str]] | None,
) -> bytes:
    expected_schema = collection["schema"]
    mismatched = [record["oracle_id"] for record in records if record["schema"] != expected_schema]
    if mismatched:
        raise ValueError(
            f"card-support record schema does not match collection: {mismatched[0]}"
        )
    printing_count = sum(len(record["collector_numbers"]) for record in records)
    if expected_schema == 2 and (
        collection["printing_count"] != printing_count
        or collection["oracle_card_count"] != len(records)
    ):
        raise ValueError("card-support collection counts do not match records")
    if original_set_codes is not None and set(original_set_codes) != {
        record["oracle_id"] for record in records
    }:
        raise ValueError("original-set provenance does not match support membership")
    inventory = {
        "schema_version": 3 if original_set_codes is not None else expected_schema,
        "set_code": collection["set_code"],
        "oracle_release": collection["oracle_release"],
        "oracle_sha256": collection["oracle_sha256"],
        "membership_sha256": membership_hash(records),
        "printing_count": printing_count,
        "oracle_card_count": len(records),
        "cards": [
            dict(
                {
                    "name": record["name"],
                    "oracle_id": record["oracle_id"],
                    "collector_numbers": record["collector_numbers"],
                },
                **(
                    {"original_set_codes": original_set_codes[record["oracle_id"]]}
                    if original_set_codes is not None
                    else {}
                ),
                **(
                    {"attraction_light_sets": record["attraction_light_sets"]}
                    if "attraction_light_sets" in record
                    else {}
                ),
            )
            for record in records
        ],
    }
    return (json.dumps(inventory, ensure_ascii=False, indent=2) + "\n").encode()


def import_derived_coverage(
    path: Path = DERIVED_COVERAGE,
    *,
    collection_output: Path = COLLECTION,
    cards_output: Path = CARDS,
) -> None:
    values = tomllib.loads(path.read_text(encoding="utf-8"))
    cards = values["cards"]
    schema = 2 if any(
        isinstance(collector, str)
        for card in cards
        for collector in card["collector_numbers"]
    ) else 1
    collection = {"schema": schema}
    collection.update({field: values[field] for field in COLLECTION_FIELDS})
    collection_output.parent.mkdir(parents=True, exist_ok=True)
    collection_output.write_text(
        json.dumps(collection, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    expected = set()
    for card in cards:
        record = {
            "schema": schema,
            "name": card["name"],
            "oracle_id": card["oracle_id"],
            "collector_numbers": card["collector_numbers"],
            "import_status": card["import_status"],
            "verification_status": card["verification_status"],
            "foundation_cases": card.get("foundation_cases", []),
            "set_cases": card.get("set_cases", []),
        }
        output = shard_path(record["oracle_id"], cards_output)
        output.parent.mkdir(parents=True, exist_ok=True)
        output.write_text(
            json.dumps(record, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
        )
        expected.add(output)
    extras = set(support_paths(cards_output)) - expected
    if extras:
        raise ValueError(f"card-support import left unexpected shard {sorted(extras)[0]}")
    load_records(root=cards_output)


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--set-code", default=DEFAULT_SET_CODE)
    subparsers = parser.add_subparsers(dest="command", required=True)
    import_parser = subparsers.add_parser("import-derived-coverage")
    import_parser.add_argument("source", nargs="?", type=Path, default=DERIVED_COVERAGE)
    subparsers.add_parser("check")
    arguments = parser.parse_args()
    set_code = canonical_set_code(arguments.set_code)
    collection = collection_path(set_code)
    cards = cards_root(set_code)
    coverage = coverage_path(set_code)
    if arguments.command == "import-derived-coverage":
        source = arguments.source if arguments.source != DERIVED_COVERAGE else coverage
        import_derived_coverage(
            source,
            collection_output=collection,
            cards_output=cards,
        )
    else:
        values = load_collection(collection, set_code)
        records = load_records(root=cards)
        source_inventory_bytes(values, records)
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, json.JSONDecodeError, tomllib.TOMLDecodeError) as error:
        print(error)
        raise SystemExit(2) from error
