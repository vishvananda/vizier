#!/usr/bin/env python3
"""Plan which sets to import so the corpus holds every playable paper card.

The report counts playable Oracle cards (card_corpus owns the rule), the cards
the imported sets already hold, and the sets whose import would add the rest.
It prefers each card's original printing set, drops any planned set whose
cards all arrive through another planned or imported set, and explains every
card that no importable set can bring in.
"""

from __future__ import annotations

import argparse
from collections import Counter, defaultdict
from dataclasses import dataclass, field
import gzip
import json
from pathlib import Path
import sys

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR))
import card_corpus
import card_set
import card_support


# Core and expansion sets hold the cards in their usual frames; promotional
# and collectible products are the last resort for a card.
LAST_RESORT_SET_TYPES = frozenset({"memorabilia", "minigame", "promo", "token"})


@dataclass
class SetFacts:
    code: str
    name: str
    set_type: str
    released_at: str = ""
    error: str | None = None
    oracle_ids: set[str] = field(default_factory=set)

    @property
    def tier(self) -> int:
        if self.set_type in {"core", "expansion"}:
            return 0
        return 2 if self.set_type in LAST_RESORT_SET_TYPES else 1


@dataclass
class Snapshot:
    names: dict[str, str]
    exclusions: dict[str, str]
    sets: dict[str, SetFacts]
    originals: card_corpus.OriginalPrintings


def main(arguments: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--oracle", type=Path, default=card_set.CATALOG_CARDS)
    parser.add_argument("--default-cards", type=Path, default=card_set.DEFAULT_CARDS)
    parser.add_argument("--manifest", type=Path, default=card_set.RESEARCH_MANIFEST)
    parser.add_argument(
        "--support-root", type=Path, default=card_set.ROOT / "fixtures/card-support"
    )
    parser.add_argument(
        "--sets-registry", type=Path, default=card_set.ROOT / card_set.SETS_COVERAGE
    )
    parser.add_argument("--json", type=Path, help="also write the report as JSON")
    parser.add_argument(
        "--sets", action="store_true",
        help="print only the set codes still to import, for update-card-set.sh",
    )
    parsed = parser.parse_args(arguments)
    snapshot = read_snapshot(parsed.oracle, parsed.default_cards, parsed.manifest)
    report = coverage_report(
        snapshot,
        imported_sets(parsed.support_root),
        card_set.registered_sets(parsed.sets_registry),
    )
    if parsed.json is not None:
        parsed.json.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")
    if parsed.sets:
        print(" ".join(report["plan"]["to_import"]))
    else:
        print(render(report))
    return 0


def cli(arguments: list[str] | None = None) -> int:
    try:
        return main(arguments)
    except (OSError, ValueError, KeyError, json.JSONDecodeError) as error:
        print(error, file=sys.stderr)
        return 2


def imported_sets(support_root: Path) -> dict[str, set[str]]:
    """Oracle IDs each imported set's support records already hold."""
    result = {}
    for collection in sorted(support_root.glob("*/collection.json")):
        code = collection.parent.name
        records = card_support.load_records(root=collection.parent / "cards")
        result[code] = {record["oracle_id"] for record in records}
    return result


def read_snapshot(oracle: Path, default_cards: Path, manifest_path: Path) -> Snapshot:
    entries = json.loads(manifest_path.read_text(encoding="utf-8"))["entries"]
    card_set.verify_snapshot(oracle, entries["oracle_grammar_source"]["sha256"])
    card_set.verify_snapshot(default_cards, entries["default_cards"]["sha256"])
    released_by = card_corpus.snapshot_date(entries)
    names: dict[str, str] = {}
    exclusions: dict[str, str] = {}
    with gzip.open(oracle, "rt", encoding="utf-8") as stream:
        for _, card in card_set.snapshot_rows(stream):
            names[card["oracle_id"]] = card["name"]
            reason = card_corpus.exclusion(card)
            if reason is not None:
                exclusions[card["oracle_id"]] = reason
    set_types: dict[str, tuple[str, str]] = {}
    paper: dict[str, bool] = {}

    def observed(rows):
        for number, value in rows:
            code = value.get("set")
            if isinstance(code, str) and code not in set_types:
                set_types[code] = (value.get("set_name", ""), value.get("set_type", ""))
            identity = card_corpus.printing_identity(value)
            if (
                identity is not None
                and value.get("lang") == "en"
                and card_corpus.is_paper_printing(value)
            ):
                released = card_corpus.is_released_english_paper_printing(value, released_by)
                paper[identity[0]] = paper.get(identity[0], False) or released
            yield number, value

    with gzip.open(default_cards, "rt", encoding="utf-8") as stream:
        members, originals = card_set.select_members(
            observed(card_set.snapshot_rows(stream)), None, released_by
        )
    for oracle_id in names:
        reason = exclusions.get(oracle_id)
        if reason is not None and reason != card_corpus.NOT_LEGAL:
            continue
        if oracle_id not in paper:
            exclusions[oracle_id] = "no English paper printing"
        elif not paper[oracle_id]:
            exclusions[oracle_id] = "unreleased on the snapshot date"
        elif reason is not None:
            first_sets = originals.first_paper[oracle_id][1]
            kinds = sorted({set_types[code.lower()][1] for code in first_sets})
            exclusions[oracle_id] = f"{reason}, first printed in {'/'.join(kinds)}"
    sets = {}
    for code, rows in members.items():
        name, set_type = set_types[code.lower()]
        sets[code] = describe_set(code, name, set_type, rows, originals)
    return Snapshot(names, exclusions, sets, originals)


def describe_set(
    code: str,
    name: str,
    set_type: str,
    members: list[dict],
    originals: card_corpus.OriginalPrintings,
) -> SetFacts:
    """Apply the importer's own membership checks to one set's printings."""
    facts = SetFacts(code, name, set_type)
    facts.oracle_ids = {member["oracle_id"] for member in members}
    try:
        card_support.canonical_set_code(code)
    except ValueError:
        facts.error = "set code is not three to five characters"
        return facts
    try:
        card_set.member_original_sets(members, originals)
        for _, rows in card_set.validate_and_group_members(code, members):
            card_set.support_record(rows, {})
        facts.released_at = card_set.set_release_date(members)
    except ValueError as error:
        facts.error = str(error)
    return facts


def coverage_report(
    snapshot: Snapshot,
    imported: dict[str, set[str]],
    registered: dict[str, str | None],
) -> dict:
    """Plan imports around the sets the corpus already covers.

    Imported sets cover the cards in their support records. Any other set in
    the compliance registry, such as one registered as equivalent to another
    set's suite, covers its snapshot membership and is never planned:
    importing it again would register its code twice.
    """
    playable = set(snapshot.names) - set(snapshot.exclusions)
    equivalents = {code: target for code, target in registered.items() if target}
    fixed = {code: cards & playable for code, cards in imported.items()}
    for code in registered.keys() - fixed.keys():
        fixed[code] = snapshot.sets[code].oracle_ids & playable if code in snapshot.sets else set()
    covered_now = set().union(*fixed.values())
    candidates = {
        code: facts for code, facts in snapshot.sets.items()
        if facts.error is None and code not in fixed
    }
    containing: dict[str, list[SetFacts]] = defaultdict(list)
    for facts in candidates.values():
        for oracle_id in facts.oracle_ids & playable:
            containing[oracle_id].append(facts)
    chosen = {
        choice.code
        for oracle_id in sorted(playable - covered_now)
        if (choice := preferred_set(oracle_id, containing[oracle_id], snapshot.originals))
    }
    holds = {**fixed, **{code: candidates[code].oracle_ids & playable for code in chosen}}
    kept = prune(holds, sorted(chosen, key=lambda code: prune_order(candidates[code], holds)))
    copies = Counter(oracle_id for code in [*fixed, *kept] for oracle_id in holds[code])
    predicted = set(copies)
    planned = sorted(kept, key=lambda code: (candidates[code].released_at, code))
    return {
        "oracle_cards": len(snapshot.names),
        "excluded": dict(sorted(Counter(snapshot.exclusions.values()).items())),
        "playable": len(playable),
        "covered": {
            "imported": sorted(imported),
            "registered": sorted(registered.keys() - imported.keys()),
            "equivalent": dict(sorted(equivalents.items())),
            "cards": len(covered_now),
        },
        "plan": {
            "sets": [
                {
                    "code": code,
                    "name": candidates[code].name,
                    "set_type": candidates[code].set_type,
                    "released_at": candidates[code].released_at,
                    "playable_cards": len(holds[code]),
                    "unique_cards": sum(copies[oracle_id] == 1 for oracle_id in holds[code]),
                }
                for code in planned
            ],
            "to_import": planned,
            "covered": len(predicted),
        },
        "missing": {
            reason: sorted(snapshot.names[oracle_id] for oracle_id in ids)
            for reason, ids in group({
                oracle_id: missing_reason(oracle_id, snapshot)
                for oracle_id in playable - predicted
            }).items()
        },
        "rejected_sets": {
            code: facts.error for code, facts in sorted(snapshot.sets.items())
            if facts.error is not None and facts.oracle_ids & playable
        },
    }


def preferred_set(
    oracle_id: str,
    candidates: list[SetFacts],
    originals: card_corpus.OriginalPrintings,
) -> SetFacts | None:
    """Choose the card's original printing set, else its best reprint set."""
    original_codes = originals.codes(oracle_id) or set()
    return min(
        candidates,
        key=lambda facts: (
            facts.code not in original_codes, facts.tier, facts.released_at, facts.code
        ),
        default=None,
    )


def prune_order(facts: SetFacts, holds: dict[str, set[str]]) -> tuple:
    """Try promotional products first, then the sets with the fewest cards."""
    return (-facts.tier, len(holds[facts.code]), facts.code)


def prune(holds: dict[str, set[str]], planned: list[str]) -> list[str]:
    """Drop each planned set, in order, whose cards all arrive another way.

    Sets in `holds` but not in `planned` are already covered and stay. A card
    first printed as a promo then arrives with a later set that reprints it.
    """
    copies = Counter(oracle_id for cards in holds.values() for oracle_id in cards)
    kept = []
    for code in planned:
        if holds[code] and all(copies[oracle_id] > 1 for oracle_id in holds[code]):
            copies.subtract(holds[code])
        else:
            kept.append(code)
    return kept


def missing_reason(oracle_id: str, snapshot: Snapshot) -> str:
    blocked = sorted(
        f"{code} ({facts.error})" for code, facts in snapshot.sets.items()
        if oracle_id in facts.oracle_ids and facts.error is not None
    )
    if blocked:
        return "only in sets the importer rejects: " + ", ".join(blocked)
    return "no playable printing in any set"


def group(reasons: dict[str, str]) -> dict[str, list[str]]:
    result: dict[str, list[str]] = defaultdict(list)
    for oracle_id, reason in reasons.items():
        result[reason].append(oracle_id)
    return dict(sorted(result.items()))


def render(report: dict) -> str:
    plan = report["plan"]
    covered = report["covered"]
    total = report["playable"]
    registered = " ".join(
        f"{code} (equivalent to {covered['equivalent'][code]})"
        if code in covered["equivalent"] else code
        for code in covered["registered"]
    )
    lines = [
        f"Oracle cards in snapshot: {report['oracle_cards']}",
        f"Excluded: {report['oracle_cards'] - total}",
        *(f"  {reason}: {count}" for reason, count in report["excluded"].items()),
        f"Playable paper cards: {total}",
        f"Covered now: {covered['cards']} ({percent(covered['cards'], total)})",
        f"  imported sets: {' '.join(covered['imported'])}",
        f"  registered sets without their own import: {registered}",
        f"Sets to import: {len(plan['to_import'])}",
        *(
            f"  {row['code']:<4} {row['released_at']:<10} {row['set_type']:<16} "
            f"{row['playable_cards']:>4} cards {row['unique_cards']:>4} only here  "
            f"{row['name']}"
            for row in plan["sets"]
        ),
        f"Predicted coverage after importing them: {plan['covered']} / {total} "
        f"({percent(plan['covered'], total)})",
        f"Still missing: {total - plan['covered']}",
        *(
            f"  {reason}: {len(names)}: {', '.join(names[:8])}"
            for reason, names in report["missing"].items()
        ),
    ]
    rejected = group(report["rejected_sets"])
    if rejected:
        lines.append("Sets with playable cards that the importer rejects:")
        lines.extend(
            f"  {error}: {len(codes)}: {' '.join(codes[:12])}"
            f"{' ...' if len(codes) > 12 else ''}"
            for error, codes in rejected.items()
        )
    lines.append("Set codes to import: " + " ".join(plan["to_import"]))
    return "\n".join(lines)


def percent(part: int, whole: int) -> str:
    return f"{100 * part / whole:.2f}%" if whole else "n/a"
