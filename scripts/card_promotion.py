#!/usr/bin/env python3
"""Promote card-support shards from explicitly supplied passing case evidence."""

from __future__ import annotations

import argparse
from dataclasses import dataclass
import json
from pathlib import Path
import re
import sys

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))
import card_set
import card_support


ROOT = SCRIPT_DIR.parent
ORACLE_ID = re.compile(r"^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$")


@dataclass(frozen=True)
class Promotion:
    oracle_id: str
    cases: tuple[str, ...]


def parse_promotion(value: str) -> Promotion:
    oracle_id, separator, encoded_cases = value.partition("=")
    cases = tuple(item for item in encoded_cases.split(",") if item)
    if separator != "=" or ORACLE_ID.fullmatch(oracle_id) is None or not cases:
        raise ValueError("promotion must use ORACLE_ID=CASE_ID[,CASE_ID...]")
    if len(cases) != len(set(cases)):
        raise ValueError(f"promotion for {oracle_id} repeats a case")
    return Promotion(oracle_id, cases)


def promoted_records(
    set_code: str,
    promotions: list[Promotion],
    passed_cases: set[str],
    *,
    root: Path = ROOT,
) -> list[tuple[Path, dict]]:
    code = card_support.canonical_set_code(set_code)
    context = card_set.set_context(code, root)
    if not promotions:
        raise ValueError("at least one promotion is required")
    oracle_ids = [promotion.oracle_id for promotion in promotions]
    if len(oracle_ids) != len(set(oracle_ids)):
        raise ValueError("an Oracle ID may be promoted only once per gate")

    results = []
    for promotion in promotions:
        missing = sorted(set(promotion.cases) - passed_cases)
        if missing:
            raise ValueError(
                f"promotion for {promotion.oracle_id} names unproved case {missing[0]}"
            )
        foundation, set_cases = promotion_cases(code, promotion)

        path = card_support.shard_path(promotion.oracle_id, context.cards)
        record = json.loads(path.read_text(encoding="utf-8"))
        card_support.validate_record(record, path, context.cards)
        results.append((path, promoted_record(record, foundation, set_cases)))
    return results


def promotion_cases(code: str, promotion: Promotion) -> tuple[list[str], list[str]]:
    """The foundation and set cases one promotion records, each sorted."""
    foundation = sorted(case for case in promotion.cases if case.startswith("foundation."))
    set_cases = sorted(case for case in promotion.cases if case.startswith(f"set.{code}."))
    invalid = sorted(set(promotion.cases) - set(foundation) - set(set_cases))
    if invalid:
        raise ValueError(
            f"promotion for {promotion.oracle_id} names out-of-scope case {invalid[0]}"
        )
    if not set_cases:
        raise ValueError(f"promotion for {promotion.oracle_id} requires a set.{code} case")
    return foundation, set_cases


def with_instances(record: dict, values: dict[str, dict]) -> dict:
    """The record listing `values` ({case id: {template, bindings}}) among its template instances, in case order.

    Class generation lists a card's instances (design/compliance-templates.md) before promotion cites them, and
    the native template review derives the record it expects through this and `promoted_record`.
    """
    merged = {value["case_id"]: value for value in record.get("instances", [])}
    merged.update({case_id: {"case_id": case_id, "template": value["template"],
                             "bindings": dict(sorted(value["bindings"].items()))}
                   for case_id, value in values.items()})
    result = {key: value for key, value in record.items() if key != "instances"}
    if merged:
        result["instances"] = [merged[case_id] for case_id in sorted(merged)]
    return result


def promoted_record(record: dict, foundation: list[str], set_cases: list[str]) -> dict:
    """The support record those cases earn, from the card's current record.

    The native template review derives the record a candidate must carry from
    the base's record through this, so it cannot drift from what promotion writes.
    Other printings' established cases are inherited Oracle evidence, as in
    card_set.verification_facts; replacing this printing's cases retains them.
    """
    promoted_sets = {case.split(".", 2)[1] for case in set_cases}
    inherited_cases = {
        case for case in record.get("set_cases", [])
        if case.split(".", 2)[1] not in promoted_sets
    }
    return {**record, "import_status": "compiled", "verification_status": "verified",
            "foundation_cases": foundation, "set_cases": sorted(inherited_cases | set(set_cases))}


def promote(
    set_code: str,
    promotions: list[Promotion],
    passed_cases: set[str],
    *,
    root: Path = ROOT,
    dry_run: bool = False,
) -> list[Path]:
    records = promoted_records(set_code, promotions, passed_cases, root=root)
    if dry_run:
        return [path for path, _ in records]
    for path, record in records:
        temporary = path.with_suffix(".json.tmp")
        temporary.write_text(
            json.dumps(record, ensure_ascii=False, indent=2) + "\n",
            encoding="utf-8",
        )
        temporary.replace(path)
    return [path for path, _ in records]


def report_outcomes(path: Path) -> dict[str, int]:
    report = json.loads(path.read_text(encoding="utf-8"))
    cases = report.get("cases") if isinstance(report, dict) else None
    if not isinstance(cases, list) or not cases:
        raise ValueError("compliance report must contain a nonempty case list")
    passed: dict[str, int] = {}
    for case in cases:
        case_id = case.get("id") if isinstance(case, dict) else None
        if not isinstance(case_id, str) or not case_id or case_id in passed:
            raise ValueError("compliance report contains an invalid or duplicate case ID")
        # A case can expect a rejected command. The runner's comparison decides
        # success; an adapter result code is not the test's pass/fail result.
        if case.get("passed") is not True or case.get("failures") != []:
            raise ValueError(f"compliance report contains failed case {case_id}")
        code = case.get("result_code")
        if type(code) is not int or code not in (0, 1):
            raise ValueError(f"invalid command outcome for {case_id}")
        passed[case_id] = code
    return passed


def passed_report_cases(path: Path) -> set[str]:
    return set(report_outcomes(path))


def paired_report_cases(native: Path, player_view: Path) -> set[str]:
    """Require distinct reports with exactly the same passing case IDs."""
    if native.resolve() == player_view.resolve() or native.samefile(player_view):
        raise ValueError("native and PlayerView reports must be different files")
    native_cases = report_outcomes(native)
    view_cases = report_outcomes(player_view)
    if native_cases.keys() != view_cases.keys():
        raise ValueError("native and PlayerView reports cover different case IDs")
    if native_cases != view_cases:
        raise ValueError("native and PlayerView reports disagree on command outcomes")
    return set(native_cases)


def main(arguments: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--set-code", required=True)
    parser.add_argument("--native-report", type=Path, required=True)
    parser.add_argument("--player-view-report", type=Path, required=True)
    parser.add_argument("--promote", action="append", type=parse_promotion, default=[])
    parser.add_argument("--dry-run", action="store_true")
    parsed = parser.parse_args(arguments)
    paths = promote(
        parsed.set_code,
        parsed.promote,
        paired_report_cases(parsed.native_report, parsed.player_view_report),
        dry_run=parsed.dry_run,
    )
    action = "would promote" if parsed.dry_run else "promoted"
    for path in paths:
        print(f"{action} {path.relative_to(ROOT)}")
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, KeyError, json.JSONDecodeError) as error:
        print(error, file=sys.stderr)
        raise SystemExit(2) from error
