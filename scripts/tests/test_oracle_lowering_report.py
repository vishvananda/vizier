"""Card admission does not determine a form's lowering status."""

import csv
import json
from pathlib import Path
import tempfile
import unittest

from oracle_ast_inventory import SchemaInventory
import oracle_lowering_report as report


class LoweringReviewTests(unittest.TestCase):
    def test_inventory_prefers_an_exact_verified_admitted_occurrence(self):
        visitor = SchemaInventory({
            "Card": {"Enum": {"adjacent": True, "variants": [("Probe", "Unit")]}},
        })
        row = {"readings": [{"card": {"kind": "Probe"}}]}
        visitor.record(0, row)
        visitor.record(1, row, admitted=True)
        visitor.record(2, row, admitted=True, exact_verified=True)
        visitor.record(3, row, admitted=True)
        self.assertEqual(visitor.examples["Card::Probe"]["face"], 0)
        self.assertEqual(visitor.admitted_examples["Card::Probe"]["face"], 2)

    def test_review_status_is_independent_of_card_outcomes(self):
        inventory = {
            "schema_version": 239,
            "faces": [],
            "forms": {
                "Operation::Move": {"unique_card_outcomes": {"compiled": 4}, "example": None},
                "Operation::Search": {"unique_card_outcomes": {"refused": 3}, "example": None},
            },
        }
        entry = {"status": "partial", "scope": "Basic land", "lowering": "Choice",
                 "evidence": "foundation.library_movement.evolving_wilds"}
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            review = root / "reviews.json"
            review.write_text(json.dumps({"schema_version": 239,
                                          "forms": {"Operation::Search": entry}}), encoding="utf-8")
            reviews = report.read_reviews(review, inventory)
            report.write_forms(root, inventory, {"first_ability_form_counts": {}}, reviews)
            with (root / "forms.tsv").open(encoding="utf-8") as stream:
                rows = {row["form"]: row for row in csv.DictReader(stream, delimiter="\t")}
            with (root / "admitted-forms.tsv").open(encoding="utf-8") as stream:
                admitted = list(csv.DictReader(stream, delimiter="\t"))
        self.assertEqual(rows["Operation::Move"]["lowering_status"], "unreviewed")
        self.assertEqual(rows["Operation::Move"]["admitted_status"], "partial")
        self.assertEqual(rows["Operation::Move"]["admitted_basis"], "catalog_witness")
        self.assertEqual(rows["Operation::Search"]["lowering_status"], "partial")
        self.assertEqual(rows["Operation::Search"]["lowering_evidence"], entry["evidence"])
        self.assertEqual(rows["Operation::Search"]["admitted_status"], "")
        self.assertEqual([row["form"] for row in admitted], ["Operation::Move"])

    def test_admitted_review_keeps_scoped_findings_and_a_distinct_witness(self):
        witness = {"face": 1, "path": "readings[0].card.abilities[0]", "exact_verified": True}
        form = {
            "unique_card_outcomes": {"compiled": 1, "refused": 1},
            "example": {"face": 0, "path": "readings[0].card"},
            "admitted_example": witness,
        }
        inventory = {
            "faces": [
                {"oracle_id": "refused", "face_index": 0},
                {"oracle_id": "admitted", "face_index": 1, "name": "Printed witness"},
            ],
            "forms": {"ManaColor::White": form, "Operation::ModifyEvent": form},
        }
        reviews = {
            "ManaColor::White": {"status": "verified", "scope": "Literal color"},
            "Operation::ModifyEvent": {"status": "potentially_incorrect", "scope": "History window"},
        }
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            report.write_forms(root, inventory, {"first_ability_form_counts": {}}, reviews)
            with (root / "admitted-forms.tsv").open(encoding="utf-8") as stream:
                rows = {row["form"]: row for row in csv.DictReader(stream, delimiter="\t")}
        self.assertEqual(rows["ManaColor::White"]["admitted_status"], "complete")
        finding = rows["Operation::ModifyEvent"]
        self.assertEqual(finding["admitted_status"], "potentially_incorrect")
        self.assertEqual(finding["admitted_oracle_id"], "admitted")
        self.assertEqual(finding["admitted_path"], witness["path"])

    def test_review_rejects_a_form_missing_from_the_inventory(self):
        with tempfile.TemporaryDirectory() as directory:
            review = Path(directory) / "reviews.json"
            review.write_text('{"schema_version":239,"forms":{"Operation::Missing":{}}}',
                              encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "Operation::Missing"):
                report.read_reviews(review, {"schema_version": 239, "forms": {}})
