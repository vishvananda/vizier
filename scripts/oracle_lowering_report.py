#!/usr/bin/env python3
"""Write searchable lowering inventories from an audited Oracle AST inventory."""

import argparse
from collections import Counter, defaultdict
import csv
import json
from pathlib import Path


DEFAULT_REVIEWS = Path(__file__).resolve().parents[1] / "design/oracle-lowering-status.json"
REVIEW_FIELDS = ("status", "scope", "lowering", "evidence")
REVIEW_STATUSES = ("verified", "partial", "potentially_incorrect", "gap")


def write_table(path, header, rows):
    with path.open("w", encoding="utf-8", newline="") as stream:
        writer = csv.writer(stream, delimiter="\t", lineterminator="\n")
        writer.writerow(header)
        writer.writerows(rows)


def example_path(example, faces):
    if example is None:
        return ("", "", "")
    face = faces[example["face"]]
    return (face["oracle_id"], face["face_index"], example["path"])


def read_reviews(path, inventory):
    reviews = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(reviews, dict) or reviews.get("schema_version") != inventory["schema_version"]:
        raise ValueError("review schema version must match the AST inventory")
    forms = reviews.get("forms")
    if not isinstance(forms, dict):
        raise ValueError("lowering reviews must be keyed by AST form")
    unknown = set(forms).difference(inventory["forms"])
    if unknown:
        raise ValueError("reviewed forms missing from the AST inventory: " + ", ".join(sorted(unknown)))
    for name, review in forms.items():
        if (not isinstance(review, dict) or review.keys() != set(REVIEW_FIELDS)
                or review["status"] not in REVIEW_STATUSES
                or not all(isinstance(value, str) and value.strip() for value in review.values())):
            raise ValueError(f"invalid lowering review for {name}")
    return forms


def admitted_assessment(form, review):
    """Triage an admitted occurrence without promoting it to reviewed support."""
    if not form["unique_card_outcomes"].get("compiled"):
        return "", ""
    status = review["status"]
    if status == "verified":
        return "complete", "scoped_review"
    if status == "potentially_incorrect":
        return status, "scoped_finding"
    if status == "partial":
        return status, "scoped_review"
    return "partial", "catalog_witness"


def form_coverage(form):
    """Group forms by the best available whole-card witness, independently of review."""
    counts = form["unique_card_outcomes"]
    paths = form.get("compiled_card_paths", {})
    named = tuple(paths.get(path, 0) for path in ("node", "matcher", "dungeon"))
    other = counts.get("compiled", 0) - sum(named)
    witnesses = (*named, other, counts.get("catalog_error", 0), counts.get("refused", 0))
    labels = ("node", "matcher", "dungeon", "other_compiled", "catalog_error", "refused")
    best = next((label for label, n in zip(labels, witnesses) if n), "no_audit")
    return best, *named, other


def write_forms(directory, inventory, audit, reviews):
    first_refused = audit["first_ability_form_counts"]
    faces = inventory["faces"]
    outcomes = ("compiled", "refused", "catalog_error", "unaudited")
    rows = []
    admitted_rows = []
    coverage = Counter()
    for name, form in sorted(inventory["forms"].items()):
        counts = form["unique_card_outcomes"]
        paths = form_coverage(form)
        coverage[paths[0]] += 1
        review = reviews.get(name, {"status": "unreviewed"})
        assessment, basis = admitted_assessment(form, review)
        example = form.get("admitted_example")
        witness = example_path(example, faces)
        witness_name = faces[example["face"]]["name"] if example is not None else ""
        assessment_fields = (assessment, basis, witness_name, *witness,
                             example["exact_verified"] if example is not None else "")
        review_fields = tuple(review.get(field, "") for field in REVIEW_FIELDS)
        rows.append((
            name, *(counts.get(status, 0) for status in outcomes),
            first_refused.get(name, 0), *example_path(form["example"], faces),
            *review_fields, *assessment_fields, *paths,
        ))
        if assessment:
            admitted_rows.append((
                name, *assessment_fields, counts["compiled"], counts.get("refused", 0),
                first_refused.get(name, 0), *review_fields,
            ))
    assessment_columns = (
        "admitted_status", "admitted_basis", "admitted_card", "admitted_oracle_id",
        "admitted_face", "admitted_path", "admitted_exact_verified",
    )
    review_columns = ("lowering_status", "lowering_scope", "lowering", "lowering_evidence")
    write_table(directory / "forms.tsv", (
        "form", "compiled_cards", "refused_cards", "catalog_error_cards", "unaudited_cards",
        "cards_with_form_in_first_refused_ability", "example_oracle_id", "face", "path",
        *review_columns, *assessment_columns, "best_card_witness", "node_cards",
        "matcher_cards", "dungeon_cards", "other_compiled_cards",
    ), rows)
    write_table(directory / "admitted-forms.tsv", (
        "form", *assessment_columns, "compiled_cards", "refused_cards",
        "cards_with_form_in_first_refused_ability", *review_columns,
    ), admitted_rows)
    return coverage


def write_amount_cohorts(directory, cohorts):
    rows = []
    for digest, members in cohorts.items():
        exact_abilities = {member[-1] for member in members}
        if len(exact_abilities) < 2:
            continue
        for shape, card, oracle_id, face, path, exact in members:
            rows.append((len(members), len(exact_abilities), digest, shape, card, oracle_id,
                         face, path, exact))
    write_table(directory / "first-ability-amount-cohorts.tsv", (
        "cards", "exact_abilities", "amount_cohort_sha256", "shape", "card", "oracle_id", "face",
        "path", "ability_sha256",
    ), sorted(rows, key=lambda row: (-row[0], -row[1], row[2], row[4], row[5])))


def write_blockers(directory, audit):
    rows = []
    counts = defaultdict(Counter)
    cohorts = defaultdict(list)
    amount_cohorts = defaultdict(list)
    for oracle_id, entry in sorted(audit["outcomes"].items()):
        if entry["status"] == "compiled":
            continue
        diagnostic = entry.get("diagnostic", {})
        node = entry.get("published_node", {})
        reason = diagnostic.get("reason", entry["status"])
        shape = node.get("shape", "")
        detail = diagnostic.get("detail", entry.get("error", ""))
        face = diagnostic.get("face")
        ability = diagnostic.get("ability")
        digest = node.get("ability_sha256", "")
        rows.append((reason, shape, entry["name"], oracle_id, face, ability, node.get("path"), detail,
                     digest))
        counts[reason][shape] += 1
        if digest:
            member = (shape, entry["name"], oracle_id, face, node["path"])
            cohorts[digest].append(member)
            if amount_cohort := node.get("amount_cohort_sha256"):
                amount_cohorts[amount_cohort].append((*member, digest))
    write_table(directory / "cards.tsv", (
        "reason", "first_ability_shape", "card", "oracle_id", "face", "ability", "path", "diagnostic",
        "ability_sha256",
    ), sorted(rows, key=lambda row: row[:4]))
    groups = [(reason, shape, count) for reason, shapes in counts.items()
              for shape, count in shapes.items()]
    write_table(directory / "first-ability-shapes.tsv", ("reason", "shape", "cards"),
                sorted(groups, key=lambda row: (-row[2], row[0], row[1])))
    exact = [(len(cards), digest, *min(cards)) for digest, cards in cohorts.items()]
    write_table(directory / "exact-first-abilities.tsv", (
        "cards", "ability_sha256", "shape", "example_card", "example_oracle_id", "face", "path",
    ), sorted(exact, key=lambda row: (-row[0], *row[2:5])))
    write_amount_cohorts(directory, amount_cohorts)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("inventory", type=Path, help="oracle_ast_inventory.py output with --compiler-audit")
    parser.add_argument("output_directory", type=Path)
    parser.add_argument("--reviews", type=Path, default=DEFAULT_REVIEWS)
    args = parser.parse_args()
    inventory = json.loads(args.inventory.read_text(encoding="utf-8"))
    audit = inventory.get("compiler_audit")
    if audit is None:
        parser.error("the inventory must include --compiler-audit results")
    try:
        reviews = read_reviews(args.reviews, inventory)
    except (ValueError, OSError) as error:
        parser.error(str(error))
    args.output_directory.mkdir(parents=True, exist_ok=True)
    coverage = write_forms(args.output_directory, inventory, audit, reviews)
    write_blockers(args.output_directory, audit)
    print("Oracle AST forms by best whole-card witness")
    for witness, count in sorted(coverage.items()):
        print(f"  {witness:<22} {count:>5}")
    counts = Counter(review["status"] for review in reviews.values())
    counts["unreviewed"] = len(inventory["forms"]) - len(reviews)
    print("Oracle AST forms by lowering status")
    for status in (*REVIEW_STATUSES, "unreviewed"):
        print(f"  {status:<10} {counts[status]:>5}")
    admitted = Counter(
        admitted_assessment(form, reviews.get(name, {"status": "unreviewed"}))
        for name, form in inventory["forms"].items()
        if form["unique_card_outcomes"].get("compiled")
    )
    print("Admitted AST forms by assessment and evidence")
    for (status, basis), count in sorted(admitted.items()):
        print(f"  {status:<22} {basis:<16} {count:>5}")
    if unexpanded := inventory.get("unexpanded_types"):
        print("AST types awaiting schema expansion")
        print("  " + ", ".join(unexpanded))


if __name__ == "__main__":
    main()
