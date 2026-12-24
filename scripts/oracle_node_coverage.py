#!/usr/bin/env python3
"""Track every schema variant against node checks, independent of matcher support."""

import argparse
from collections import Counter, defaultdict
from pathlib import Path

from oracle_ast_inventory import json_lines, load_schema
from oracle_matcher_queue import ContractQueue
from oracle_reset_report import audit_rows, exclusion, index_rows, node_units, write_table


STATES = ("refused", "mixed", "blocked", "no_ability_check", "unobserved", "witness")


class Coverage:
    """A passing ability is evidence for its forms, never proof of every operand or slot."""

    def __init__(self, visitor, rows):
        self.visitor = visitor
        self.rows = rows
        self.matchers = ContractQueue({
            oid: row for oid, row in rows.items()
            if "catalog_hash" in row and row["lowering"]["path"] == "matcher"
        })
        self.pending = ContractQueue({
            oid: row for oid, row in rows.items()
            if "unsupported" in row and node_units(row["node"])
        })
        self.checks = {}
        self.node_cards = defaultdict(set)
        self.seen = set()
        self.clear = Counter()
        self.blocked = Counter()
        self.refused = defaultdict(Counter)
        self.example = {}
        self.faces = set()
        for oid, row in rows.items():
            nodes = row["node"]
            if not isinstance(nodes, list):
                continue
            for node in nodes:
                key = (oid, node["face"], node["ordinal"])
                if key in self.checks:
                    raise ValueError(f"duplicate node check for {key}")
                self.checks[key] = node["refusals"]
                for refusal in node["refusals"]:
                    form = refusal["form"]
                    self.refused[form][refusal["capability"]] += 1
                    self.example.setdefault(form, (*key, refusal["path"]))

    def record(self, row):
        oid = row["identity"]["provider_id"]
        face = row["identity"]["face_index"]
        if oid not in self.rows or row["status"] != "unique" or row["semantic_readings"] != 1:
            return
        if (oid, face) in self.faces:
            raise ValueError(f"duplicate published face for {oid}/{face}")
        self.faces.add((oid, face))
        # The compiler takes the first presentation of a unique semantic reading.
        card = row["readings"][0]["card"]
        root = "UnifiedCard" if row.get("record_kind") == "sticker_sheet" else "Card"
        present = {}
        self.visitor.walk_named(root, card, "", present)
        self.seen.update(present)
        queue = self.matchers if oid in self.matchers.cards else self.pending
        if oid in queue.cards:
            queue.present[oid].update(present)
        result = self.rows[oid]
        if "catalog_hash" in result and result["lowering"]["path"] == "node":
            for form in present:
                self.node_cards[form].add(oid)
        for ordinal, ability in enumerate(card.get("abilities", [])):
            refusals = self.checks.pop((oid, face, ordinal), None)
            if refusals is None:
                continue
            occurrences = self.visitor.occurrences("Ability", ability, f"abilities[{ordinal}]")
            if refusals and oid in queue.cards:
                occurrences = list(occurrences)
                queue.record_ability(oid, face, ordinal, refusals, occurrences)
            counts = self.blocked if refusals else self.clear
            counts.update({form for form, _, _ in occurrences})

    def state(self, form):
        witness = self.clear[form] or self.node_cards.get(form)
        if form in self.refused:
            return "mixed" if witness else "refused"
        if witness:
            return "witness"
        if self.blocked[form]:
            return "blocked"
        return "no_ability_check" if form in self.seen else "unobserved"

    def write(self, output):
        if self.checks:
            raise ValueError(f"unmatched node checks: {len(self.checks)}, first {next(iter(self.checks))}")
        if self.visitor.unexpanded_types:
            raise ValueError(f"unexpanded schema types: {sorted(self.visitor.unexpanded_types)}")
        totals = Counter()
        owners = defaultdict(Counter)
        variants = []
        forms = self.visitor.forms.keys() | self.seen
        for form in sorted(forms):
            owner = form.partition("::")[0]
            state = self.state(form)
            totals[state] += 1
            owners[owner][state] += 1
            reasons = self.refused.get(form, {})
            variants.append((form, state, len(self.node_cards.get(form, ())), self.clear[form],
                             self.blocked[form], sum(reasons.values()), " | ".join(sorted(reasons)),
                             *self.example.get(form, ("", "", "", ""))))
        output.mkdir(parents=True, exist_ok=True)
        write_table(output / "node-forms.tsv", (
            "form", "state", "node_cards", "clear_abilities", "blocked_abilities",
            "direct_refusals", "capabilities", "refused_oracle_id", "face", "ordinal", "path",
        ), variants)
        write_table(output / "node-owners.tsv", ("type", "forms", *STATES), (
            (name, sum(counts.values()), *(counts[state] for state in STATES))
            for name, counts in sorted(owners.items())
        ))
        # Some diagnostics name structs or binding slots, outside the schema enums.
        write_table(output / "other-node-refusals.tsv", (
            "unit", "capability", "refusals",
        ), ((unit, reason, count) for unit in sorted(self.refused.keys() - forms)
            for reason, count in sorted(self.refused[unit].items())))
        witnessed = self.clear.keys() | self.node_cards.keys()
        self.node_counts = self.pending.write(
            output / "node-queue.tsv", output / "node-inputs.tsv", witnessed)
        self.matcher_counts = self.matchers.write(
            output / "matcher-queue.tsv", output / "matcher-forms.tsv", witnessed)
        return totals


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("export", type=Path, help="published face JSONL, optionally gzipped")
    parser.add_argument("schema", type=Path, help="expanded frozen schema")
    parser.add_argument("audit", type=Path, help="normal compiler audit with node checks")
    parser.add_argument("sources", type=Path, help="ordinary sources from the same audit")
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    version, visitor, _ = load_schema(args.schema)
    sources = index_rows(args.sources, lambda source: source["oracle_id"])
    rows = audit_rows(args.audit, sources)
    coverage = Coverage(visitor, {
        oid: row for oid, row in rows.items()
        if not exclusion(row, sources[oid]["layout"])
    })
    for row in json_lines(args.export):
        if row["schema_version"] != version:
            raise ValueError(f"wrong schema version for {row['identity']}")
        coverage.record(row)
    totals = coverage.write(args.output)
    print(f"{sum(totals.values())} schema forms across {len(coverage.rows)} in-scope cards")
    for state in STATES:
        print(f"  {state:<21} {totals[state]:>5}")
    tasks, missing = coverage.node_counts
    print(f"{len(coverage.pending.cards)} refused cards with printed blockers, "
          f"{tasks} contracts, {missing} unwitnessed forms")
    tasks, missing = coverage.matcher_counts
    print(f"{len(coverage.matchers.cards)} matcher cards, {tasks} contracts, {missing} unwitnessed forms")


if __name__ == "__main__":
    main()
