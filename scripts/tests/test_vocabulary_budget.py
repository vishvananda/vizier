"""The vocabulary budget refuses unrecorded growth and never lets a deleted vocabulary grow."""

import importlib.util
import json
from pathlib import Path
import shutil
import tempfile
import unittest

import vocabulary_budget as budget

ROOT = Path(__file__).resolve().parents[2]
SPEC = importlib.util.spec_from_file_location(
    "vizier_card_scale_architecture_budget", ROOT / "scripts/check-card-scale-architecture.py")
ARCHITECTURE = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(ARCHITECTURE)


class VocabularyBudgetTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        (self.root / "policy").mkdir()
        shutil.copy(ROOT / budget.BUDGET_PATH, self.root / budget.BUDGET_PATH)
        self.current = budget.counts(ROOT, ARCHITECTURE.enum_variants)

    def write(self, **changes):
        value = json.loads((self.root / budget.BUDGET_PATH).read_text())
        value.update(changes)
        (self.root / budget.BUDGET_PATH).write_text(json.dumps(value))

    def test_the_checked_in_tree_is_within_its_budget(self):
        self.assertEqual(budget.failures(ROOT, self.current), [])
        self.assertEqual(set(self.current), set(budget.VOCABULARIES))

    def test_unrecorded_growth_is_refused_and_a_record_admits_one_variant(self):
        grown = {**self.current, "ActionKind": self.current["ActionKind"] + 1}
        [failure] = budget.failures(self.root, grown)
        self.assertIn("ActionKind grew", failure)
        self.write(growth=[*budget.budget(self.root)["growth"],
                           {"vocabulary": "ActionKind", "variant": "Probe", "operation": "rule 701.x",
                            "consumers": ["Operation::Probe"]}])
        self.assertEqual(budget.failures(self.root, grown), [])
        self.assertEqual(len(budget.failures(self.root, {**grown, "ActionKind": grown["ActionKind"] + 1})), 1)

    def test_a_deleted_vocabulary_never_grows(self):
        for vocabulary in budget.FIXED:
            [failure] = budget.failures(self.root, {**self.current, vocabulary: self.current[vocabulary] + 1})
            self.assertIn("never grows", failure)
        self.write(growth=[{"vocabulary": "EffectSpec", "variant": "Probe", "operation": "x", "consumers": ["y"]}])
        with self.assertRaisesRegex(ValueError, "growth record 0"):
            budget.failures(self.root, self.current)

    def test_a_record_needs_its_operation_and_consumers(self):
        self.write(growth=[{"vocabulary": "QueryKind", "variant": "Probe", "operation": "x", "consumers": []}])
        with self.assertRaisesRegex(ValueError, "growth record 0"):
            budget.failures(self.root, self.current)

    def test_lowering_follows_a_removal_and_never_raises_a_count(self):
        shrunk = {**self.current, "SelectorKind": self.current["SelectorKind"] - 2,
                  "QueryKind": self.current["QueryKind"] + 3}
        records = sum(record["vocabulary"] == "SelectorKind" for record in budget.budget(self.root)["growth"])
        lowered = budget.lower(self.root, shrunk)
        self.assertEqual(lowered["SelectorKind"], self.current["SelectorKind"] - 2 - records)
        self.assertEqual(lowered["QueryKind"], json.loads((ROOT / budget.BUDGET_PATH).read_text())["counts"]["QueryKind"])
        self.assertIn("SelectorKind grew", budget.failures(self.root, self.current)[0])


if __name__ == "__main__":
    unittest.main()
