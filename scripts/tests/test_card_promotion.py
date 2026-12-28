from __future__ import annotations

import json
from pathlib import Path
import tempfile
import unittest
from unittest import mock

from scripts import card_promotion, card_support


ORACLE_A = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"


class CardPromotionTests(unittest.TestCase):
    def test_report_uses_case_comparison_including_expected_command_rejection(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            report = Path(directory) / "report.json"
            rows = [
                {"id": "set.ARN.alpha", "passed": True, "failures": [], "result_code": 0},
                {"id": "foundation.rejected", "passed": True, "failures": [], "result_code": 1},
            ]
            report.write_text(json.dumps({"cases": rows}))
            self.assertEqual(
                card_promotion.passed_report_cases(report),
                {"set.ARN.alpha", "foundation.rejected"},
            )
            for cases in [
                [], rows + rows, [None], [{"id": "missing_result"}],
                [{**rows[0], "passed": False}],
                [{**rows[0], "failures": ["wrong life total"]}],
            ]:
                with self.subTest(cases=cases):
                    report.write_text(json.dumps({"cases": cases}))
                    with self.assertRaises(ValueError):
                        card_promotion.passed_report_cases(report)

    def test_paired_reports_require_distinct_matching_passing_cases(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            native = Path(directory) / "native.json"
            view = Path(directory) / "player-view.json"
            rows = [
                {"id": "set.ARN.alpha", "passed": True, "failures": [], "result_code": 0},
                {"id": "foundation.rejected", "passed": True, "failures": [], "result_code": 1},
            ]
            native.write_text(json.dumps({"cases": rows}))
            view.write_text(json.dumps({"cases": list(reversed(rows))}))
            self.assertEqual(card_promotion.paired_report_cases(native, view),
                             {"set.ARN.alpha", "foundation.rejected"})
            with self.assertRaisesRegex(ValueError, "different files"):
                card_promotion.paired_report_cases(native, native)
            for bad in [rows[:1], rows + rows, [{**rows[0], "passed": False}],
                        [rows[0], {**rows[1], "result_code": 0}],
                        [rows[0], {**rows[1], "result_code": True}],
                        [rows[0], {**rows[1], "result_code": 2}],
                        [{**rows[0], "failures": ["wrong outcome"]}]]:
                with self.subTest(bad=bad):
                    view.write_text(json.dumps({"cases": bad}))
                    with self.assertRaises(ValueError):
                        card_promotion.paired_report_cases(native, view)

    def test_cli_requires_both_reports_before_promotion(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            native = Path(directory) / "native.json"
            view = Path(directory) / "player-view.json"
            rows = [{"id": "set.ARN.alpha", "passed": True, "failures": [],
                     "result_code": 1}]
            native.write_text(json.dumps({"cases": rows}))
            view.write_text(json.dumps({"cases": rows}))
            args = ["--set-code", "ARN", "--native-report", str(native),
                    "--player-view-report", str(view), "--promote", f"{ORACLE_A}=set.ARN.alpha"]
            with mock.patch.object(card_promotion, "promote", return_value=[]) as promote:
                self.assertEqual(card_promotion.main(args), 0)
                self.assertEqual(promote.call_args.args[2], {"set.ARN.alpha"})
                view.write_text(json.dumps({"cases": [{**rows[0], "passed": False}]}))
                with self.assertRaises(ValueError):
                    card_promotion.main(args)
                self.assertEqual(promote.call_count, 1)
            with self.assertRaises(SystemExit):
                card_promotion.main(args + ["--passed-case", "set.ARN.alpha"])
            with self.assertRaises(SystemExit):
                card_promotion.main(args + ["--passed-report", str(native)])
            with self.assertRaises(SystemExit):
                card_promotion.main(["--set-code", "ARN", "--native-report", str(native)])

    def test_promotes_only_exact_cases_that_the_gate_passed(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = self.write_pending(root)
            promotion = card_promotion.parse_promotion(
                f"{ORACLE_A}=foundation.mana.shared,set.ARN.alpha"
            )

            changed = card_promotion.promote(
                "ARN",
                [promotion],
                {"foundation.mana.shared", "set.ARN.alpha", "set.ARN.unrelated"},
                root=root,
            )

            self.assertEqual(changed, [path])
            record = json.loads(path.read_text(encoding="utf-8"))
            self.assertEqual(record["import_status"], "compiled")
            self.assertEqual(record["verification_status"], "verified")
            self.assertEqual(record["foundation_cases"], ["foundation.mana.shared"])
            self.assertEqual(record["set_cases"], ["set.ARN.alpha"])

    def test_rejects_unproved_or_cross_set_evidence_without_writing(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = self.write_pending(root)
            original = path.read_bytes()
            unproved = card_promotion.parse_promotion(f"{ORACLE_A}=set.ARN.alpha")
            with self.assertRaisesRegex(ValueError, "unproved case"):
                card_promotion.promote("ARN", [unproved], set(), root=root)
            cross_set = card_promotion.parse_promotion(f"{ORACLE_A}=set.ATQ.alpha")
            with self.assertRaisesRegex(ValueError, "out-of-scope"):
                card_promotion.promote(
                    "ARN", [cross_set], {"set.ATQ.alpha"}, root=root
                )
            self.assertEqual(path.read_bytes(), original)

    def test_repromotion_keeps_inherited_printing_cases_and_replaces_own_cases(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = self.write_pending(root)
            record = json.loads(path.read_text())
            record.update(import_status="compiled", verification_status="verified",
                          set_cases=["set.ARN.obsolete", "set.ATQ.alpha"])
            path.write_text(json.dumps(record))
            promotion = card_promotion.parse_promotion(f"{ORACLE_A}=set.ARN.alpha")
            card_promotion.promote("ARN", [promotion], {"set.ARN.alpha"}, root=root)
            promoted = json.loads(path.read_text())
            self.assertEqual(promoted["set_cases"], ["set.ARN.alpha", "set.ATQ.alpha"])
            before = path.read_bytes()
            cross_set = card_promotion.parse_promotion(f"{ORACLE_A}=set.ATQ.unproved")
            with self.assertRaisesRegex(ValueError, "out-of-scope"):
                card_promotion.promote("ARN", [cross_set], {"set.ATQ.unproved"}, root=root)
            self.assertEqual(path.read_bytes(), before)

    @staticmethod
    def write_pending(root: Path) -> Path:
        cards = root / "fixtures/card-support/ARN/cards"
        path = card_support.shard_path(ORACLE_A, cards)
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(
            json.dumps(
                {
                    "schema": 2,
                    "name": "Alpha",
                    "oracle_id": ORACLE_A,
                    "collector_numbers": ["1"],
                    "import_status": "unsupported",
                    "verification_status": "pending",
                    "foundation_cases": [],
                    "set_cases": [],
                }
            )
            + "\n",
            encoding="utf-8",
        )
        return path


if __name__ == "__main__":
    unittest.main()
