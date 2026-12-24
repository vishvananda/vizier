#!/usr/bin/env python3
"""Rank node lowering blockers from an Oracle Grammar audit.

The audit gives each card's compiler path, node refusals and programs
emitted by the fallback. This report writes the tables that set the order
of work in design/oracle-lowering-reset.md:

- cards.tsv: every card, its actual compiler path, admission and printed blockers;
- blockers.tsv: each refused form with the cards it blocks, the cards it
  alone blocks, and its place in a greedy cover;
- work-groups.tsv: disjoint groups of cards reporting one blocker signature,
  with separate refused and fallback counts and the complete witness IDs;
- beneath.tsv: the variants inside refused nodes, by the cards they occur
  on, which shows what an owner meets once its parent lowers;
- legacy-hits.tsv: the abilities each matcher family still admits;
- refusal-sets.tsv: exact combinations of form and capability on fallback cards;
- catalog-errors.tsv: failed catalog constructions, separate from refusals;
- runtime-errors.tsv: successful catalogs rejected by the engine;
- changes.tsv: gains, losses, hash changes and route changes against each supplied audit;
- card-review.tsv and verified-rechecks.tsv with --verified-sources: whole-card
  packets for second-pass review and regressions for already verified cards;
- summary.txt: the totals.

Identities that are not cards, and cards with no published printing, are
outside the gap.
"""

import argparse
from collections import Counter, defaultdict
import csv
import json
from pathlib import Path

# Layouts of identities that are not cards, and layouts out of scope.
EXCLUDED_LAYOUTS = frozenset({
    "art_series", "token", "double_faced_token", "emblem", "front_card",
    "planar", "scheme", "vanguard",
})
NO_PRINTING = "published AST has no printing for this Oracle ID"


def write_table(path, header, rows):
    with path.open("w", encoding="utf-8", newline="") as stream:
        writer = csv.writer(stream, delimiter="\t", lineterminator="\n")
        writer.writerow(header)
        writer.writerows(rows)


def read_jsonl(path):
    with path.open(encoding="utf-8") as stream:
        for line in stream:
            if line.strip():
                yield json.loads(line)


def catalog_status(row):
    if "catalog_hash" in row:
        return "admitted"
    if "catalog_error" in row:
        return "catalog_error"
    return "refused"


def no_printing(row):
    """Either reading reports that the published AST lacks this Oracle ID. The matcher pipeline can refuse a
    layout before it reads a face, so its diagnostics alone miss some."""
    node = row.get("node")
    return (isinstance(node, dict) and NO_PRINTING in (node.get("error") or "")
            or any(NO_PRINTING in (item.get("detail") or "") for item in row.get("unsupported", [])))


def exclusion(row, layout):
    if layout in EXCLUDED_LAYOUTS:
        return layout
    return "no_printing" if no_printing(row) else None


def node_units(node):
    """The refused forms of one card, or None when its faces cannot be read."""
    if not isinstance(node, list):
        return None
    return {refusal["form"] for ability in node for refusal in ability["refusals"]}


def node_beneath(node):
    """The variant names inside the refused nodes of one card."""
    return {name for ability in node for refusal in ability["refusals"] for name in refusal["beneath"]}


def work_groups(rows):
    """Group by the only reported form, capability and set of nested variants.

    A matching signature suggests a shared fix. The audit omits operand values
    and some parent nodes hide additional blockers until they lower.
    """
    groups = defaultdict(lambda: defaultdict(list))
    for row in rows:
        path = row["lowering"]["path"]
        status = catalog_status(row)
        # Selecting the node compiler can still end in a typed refusal.
        if status == "catalog_error" or (status == "admitted" and path == "node"):
            continue
        signatures = {(r["form"], r["capability"], tuple(sorted(set(r["beneath"]))))
                      for ability in row["node"] for r in ability["refusals"]}
        if len(signatures) == 1:
            (signature,) = signatures
            bucket = path if status == "admitted" else "refused"
            groups[signature][bucket].append(row["card"]["oracle_id"])
    for (form, capability, variants), buckets in groups.items():
        ids = [sorted(buckets[key]) for key in ("refused", "matcher", "dungeon")]
        yield (sum(map(len, ids)), *map(len, ids), form, capability, " ".join(variants),
               *(" ".join(group) for group in ids))


def greedy_cover(requirements):
    """Repeatedly take the unit that most often is a card's last open unit,
    then the unit that occurs on most open cards. Return (unit, closed)."""
    open_cards = {card: set(units) for card, units in requirements.items() if units}
    by_unit = defaultdict(set)
    for card, units in open_cards.items():
        for unit in units:
            by_unit[unit].add(card)
    order = []
    closed = 0
    while by_unit:
        def score(unit):
            cards = by_unit[unit]
            last = sum(1 for card in cards if len(open_cards[card]) == 1)
            return (last, len(cards), unit)
        unit = max(by_unit, key=score)
        for card in by_unit.pop(unit):
            remaining = open_cards[card]
            remaining.discard(unit)
            if not remaining:
                closed += 1
        order.append((unit, closed))
    return order


def index_rows(path, identity):
    result = {}
    for row in read_jsonl(path):
        key = identity(row)
        if key in result:
            raise ValueError(f"{path}: duplicate Oracle ID {key}")
        result[key] = row
    if not result:
        raise ValueError(f"{path}: empty input")
    return result


def audit_rows(path, layouts, *, matchers_only=False):
    rows = index_rows(path, lambda row: row["card"]["oracle_id"])
    if rows.keys() != layouts.keys():
        raise ValueError(f"{path}: audit and source IDs differ by {len(rows.keys() ^ layouts.keys())}")
    for key, row in rows.items():
        route = row["lowering"]
        if route["path"] not in {"unselected", "node", "matcher", "dungeon"}:
            raise ValueError(f"{path}: unknown compiler path for {key}")
        if sum(field in row for field in ("catalog_hash", "catalog_error", "unsupported")) != 1:
            raise ValueError(f"{path}: invalid catalog result for {key}")
        if "catalog_hash" in row and (not row["catalog_hash"] or route["path"] == "unselected"):
            raise ValueError(f"{path}: missing admission evidence for {key}")
        if "runtime_error" in row:
            error = row["runtime_error"]
            if "catalog_hash" not in row or error is not None and (not isinstance(error, str) or not error):
                raise ValueError(f"{path}: invalid runtime result for {key}")
        if route["path"] == "matcher" and not route.get("reason"):
            raise ValueError(f"{path}: missing fallback reason for {key}")
        if matchers_only and (route["path"] == "node" or
                              route["path"] == "matcher" and route["reason"] not in {
                                  "matchers_only", "multiple_faces"}):
            raise ValueError(f"{path}: normal result in matcher baseline for {key}")
        if not matchers_only and route.get("reason") == "matchers_only":
            raise ValueError(f"{path}: forced matcher result in normal audit for {key}")
    return rows


def compare(rows, baseline, label, changes):
    counts = Counter()
    for key, row in rows.items():
        old = baseline[key]
        before = old.get("catalog_hash")
        after = row.get("catalog_hash")
        source = old["lowering"]["path"]
        destination = row["lowering"]["path"]
        if before and not after:
            change = "lost"
        elif after and not before:
            change = "new"
        elif before and after:
            if source != destination:
                counts[f"{source}_to_{destination}"] += 1
            if before != after:
                counts["changed_hash"] += 1
            if source == destination and before == after:
                continue
            change = "retained"
        else:
            continue
        if change != "retained":
            counts[change] += 1
        changes.append((label, key, row["card"]["name"], change, source, destination,
                        before or "", after or ""))
    return [f"{label}.{name}\t{counts[name]}" for name in
            ("new", "lost", "changed_hash", "matcher_to_node", "node_to_matcher",
             "dungeon_to_node", "node_to_dungeon")]


def write_card_packets(output, rows, sources, verified, previous):
    """Keep every face of a runtime-loaded node card in one review packet."""
    review, rechecks = [], []
    for oid, row in rows.items():
        source = sources[oid]
        if (exclusion(row, source["layout"])
                or row["lowering"]["path"] != "node" or not row.get("catalog_hash")
                or "runtime_error" not in row or row["runtime_error"] is not None):
            continue
        old = previous.get(oid)
        change, blockers = "backlog", ""
        if old is not None:
            if not old.get("catalog_hash"):
                change = "new"
            elif old["lowering"]["path"] != "node":
                change = old["lowering"]["path"] + "_to_node"
            elif old["catalog_hash"] != row["catalog_hash"]:
                change = "changed"
            blockers = " ".join(sorted(node_units(old.get("node")) or ()))
        faces = source.get("card_faces") or [row["card"]]
        names = [face["name"] for face in faces]
        packet = (change, (source.get("set") or "").upper(), oid, row["card"]["name"],
                  source["layout"], len(names), " // ".join(names), blockers, row["catalog_hash"])
        if oid not in verified:
            review.append(packet)
        elif change != "backlog" or old is None:
            rechecks.append(packet)
    fields = ("change", "printing_set", "oracle_id", "name", "layout", "faces", "face_names",
              "previous_refusals", "catalog_hash")
    # A version bump can change every catalog hash. Keep newly admitted
    # faces and migrations together ahead of those rechecks, across sets.
    priority = {"new": 0, "matcher_to_node": 1, "dungeon_to_node": 1, "changed": 2, "backlog": 3}
    for filename, packets in (("card-review.tsv", review), ("verified-rechecks.tsv", rechecks)):
        write_table(output / filename, fields, sorted(
            packets, key=lambda row: (priority[row[0]], row[1], row[0], row[2])))
    return [f"card_review.{key}\t{value}" for key, value in (
        ("unverified", len(review)), ("unverified_faces", sum(row[5] for row in review)),
        ("new", sum(row[0] == "new" for row in review)),
        ("new_faces", sum(row[5] for row in review if row[0] == "new")),
        ("migrated", sum(row[0].endswith("_to_node") for row in review)),
        ("changed", sum(row[0] == "changed" for row in review)),
        ("verified_rechecks", len(rechecks)),
    )]


def report(audit_path, sources_path, output, *, previous=None, matchers=None, verified_sources=None):
    sources = index_rows(sources_path, lambda source: source["oracle_id"])
    layouts = {key: source["layout"] for key, source in sources.items()}
    rows = audit_rows(audit_path, layouts)
    fallback_sets = defaultdict(list)
    routes = Counter()
    errors = []
    runtime_errors = []
    checked = unchecked = 0
    ability_counts = Counter()
    cards = []
    excluded = Counter()
    requirements = {}
    sole = Counter()
    occurrences = Counter()
    beneath = Counter()
    capabilities = defaultdict(Counter)
    legacy_hits = Counter()
    for row in rows.values():
        identity = row["card"]
        oracle_id = identity["oracle_id"]
        layout = layouts[oracle_id]
        status = catalog_status(row)
        path = row["lowering"]["path"]
        reason = row["lowering"].get("reason", "")
        if status == "catalog_error":
            errors.append((oracle_id, identity["name"], path, row["catalog_error"]))
        if status == "admitted":
            if "runtime_error" not in row:
                unchecked += 1
            elif row["runtime_error"] is not None:
                runtime_errors.append((oracle_id, identity["name"], path, row["runtime_error"]))
            else:
                checked += 1
        node = row.get("node")
        units = node_units(node)
        if reason_excluded := exclusion(row, layout):
            excluded[reason_excluded] += 1
            scope = "excluded"
        else:
            scope = "gap"
        node_status = "error" if units is None else "clear" if not units else "refused"
        if scope == "gap":
            if status == "admitted":
                routes[path] += 1
                if isinstance(node, list):
                    ability_counts["total"] += len(node)
                    ability_counts["clear"] += sum(not a["refusals"] for a in node)
                if path in {"matcher", "dungeon"}:
                    # The whole card fell back. A printed line can emit zero,
                    # one or several programs and does not index the AST.
                    for item in row["legacy"]:
                        legacy_hits[(item["syntax"], item["mechanic"])] += 1
                    refusals = {f'{r["form"]} [{r["capability"]}]'
                                for ability in node for r in ability["refusals"]} if units else set()
                    signature = tuple(sorted(refusals)) or (f"card [{reason or path}]",)
                    fallback_sets[signature].append((oracle_id, identity["name"]))
            if units:
                requirements[oracle_id] = units
                for unit in units:
                    occurrences[unit] += 1
                beneath.update(node_beneath(node))
                if len(units) == 1:
                    sole[next(iter(units))] += 1
                for ability in node:
                    for refusal in ability["refusals"]:
                        capabilities[refusal["form"]][refusal["capability"]] += 1
        cards.append((oracle_id, identity["name"], layout, scope, status, node_status,
                      len(units or ()), " ".join(sorted(units or ())), path, reason))

    output.mkdir(parents=True, exist_ok=True)
    write_table(output / "cards.tsv",
                ("oracle_id", "name", "layout", "scope", "catalog", "printed_nodes", "units",
                 "refused_forms", "path", "reason"),
                sorted(cards))
    rank = {unit: (index + 1, closed) for index, (unit, closed) in enumerate(greedy_cover(requirements))}
    write_table(output / "blockers.tsv",
                ("unit", "capabilities", "cards", "sole_blocker_cards", "greedy_rank", "closed_after"),
                sorted(((unit, " ".join(f"{name}:{count}" for name, count
                                        in sorted(capabilities[unit].items())),
                         occurrences[unit], sole[unit], *rank.get(unit, ("", "")))
                        for unit in occurrences),
                       key=lambda row: (row[4] if row[4] != "" else 10**9, row[0])))
    write_table(output / "work-groups.tsv",
                ("cards", "refused", "matcher", "dungeon", "unit", "capability", "beneath",
                 "refused_ids", "matcher_ids", "dungeon_ids"),
                sorted(work_groups(rows[key] for key in requirements),
                       key=lambda row: (-row[0], -row[1], row[4:])))
    write_table(output / "beneath.tsv", ("variant", "cards"),
                sorted(beneath.items(), key=lambda row: (-row[1], row[0])))
    write_table(output / "legacy-hits.tsv", ("syntax", "mechanic", "abilities"),
                sorted(((syntax, mechanic, count) for (syntax, mechanic), count in legacy_hits.items()),
                       key=lambda row: (-row[2], row[0], row[1])))
    write_table(output / "catalog-errors.tsv", ("oracle_id", "name", "path", "error"), sorted(errors))
    write_table(output / "runtime-errors.tsv", ("oracle_id", "name", "path", "error"),
                sorted(runtime_errors))
    write_table(output / "refusal-sets.tsv", ("cards", "refusals", "oracle_id", "example"),
                [(len(matches), " | ".join(signature), *min(matches)) for signature, matches in
                 sorted(fallback_sets.items(), key=lambda item: (-len(item[1]), item[0]))])
    gap = [card for card in cards if card[3] == "gap"]
    summary = [
        f"cards\t{len(cards)}",
        f"excluded\t{len(cards) - len(gap)}",
        *(f"excluded.{name}\t{count}" for name, count in sorted(excluded.items())),
        f"gap\t{len(gap)}",
        f"catalog_errors\t{len(errors)}",
        f"runtime_loaded\t{checked}",
        f"runtime_errors\t{len(runtime_errors)}",
        f"runtime_unchecked\t{unchecked}",
        f"gap.catalog_admitted\t{sum(routes.values())}",
        f"gap.node_admitted\t{routes['node']}",
        f"gap.matcher_admitted\t{routes['matcher']}",
        f"gap.dungeon_admitted\t{routes['dungeon']}",
        f"gap.printed_abilities\t{ability_counts['total']}",
        f"gap.printed_abilities_clear\t{ability_counts['clear']}",
        f"gap.node_error\t{sum(card[5] == 'error' for card in gap)}",
        f"refused_forms\t{len(occurrences)}",
        f"legacy_families\t{len({syntax for syntax, _ in legacy_hits})}",
        f"legacy_abilities\t{sum(legacy_hits.values())}",
    ]
    changes = []
    prior = {}
    for label, path in (("previous", previous), ("matchers", matchers)):
        if path:
            baseline = audit_rows(path, layouts, matchers_only=label == "matchers")
            summary.extend(compare(rows, baseline, label, changes))
            if label == "previous":
                prior = baseline
    if verified_sources is not None:
        verified = index_rows(verified_sources, lambda source: source["oracle_id"])
        summary.extend(write_card_packets(output, rows, sources, verified, prior))
    write_table(output / "changes.tsv", ("baseline", "oracle_id", "name", "change", "from_path",
                                         "to_path", "before_hash", "after_hash"), sorted(changes))
    (output / "summary.txt").write_text("\n".join(summary) + "\n", encoding="utf-8")
    return summary


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("audit", type=Path, help="oracle-grammar-audit JSONL output")
    parser.add_argument("sources", type=Path, help="the audit's source JSONL input")
    parser.add_argument("output", type=Path, help="directory for the report tables")
    parser.add_argument("--previous", type=Path, help="previous accepted normal audit")
    parser.add_argument("--matchers", type=Path, help="frozen --matchers-only audit")
    parser.add_argument("--verified-sources", type=Path,
                        help="verified pack source JSONL for the second-pass card queues")
    parser.add_argument("--require-runtime", action="store_true",
                        help="require an engine check for every successful catalog (oracle_runtime_audit)")
    arguments = parser.parse_args()
    summary = report(arguments.audit, arguments.sources, arguments.output,
                     previous=arguments.previous, matchers=arguments.matchers,
                     verified_sources=arguments.verified_sources)
    print("\n".join(summary))
    counts = dict(line.split("\t") for line in summary)
    if int(counts["runtime_errors"]):
        raise SystemExit("engine refused catalogs, see runtime-errors.tsv")
    if arguments.require_runtime and int(counts["runtime_unchecked"]):
        raise SystemExit("missing engine checks, use the oracle_runtime_audit example")
    if any(int(counts.get(key, 0)) for key in ("catalog_errors", "previous.lost", "matchers.lost")):
        raise SystemExit("catalog errors or lost admissions, see catalog-errors.tsv and changes.tsv")


if __name__ == "__main__":
    main()
