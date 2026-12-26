from __future__ import annotations

import json
from pathlib import Path
import tempfile
import unittest

from scripts import card_support


def record(oracle_id: str, collector: int | str, schema: int = 1) -> dict:
    return {
        "schema": schema,
        "name": f"Card {collector}",
        "oracle_id": oracle_id,
        "collector_numbers": [collector],
        "import_status": "compiled",
        "verification_status": "verified",
        "foundation_cases": [],
        "set_cases": [],
    }


class CardSupportTests(unittest.TestCase):
    def test_traversal_order_does_not_change_record_order(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            paths = []
            for value in (
                record("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb", 2),
                record("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa", 1),
            ):
                path = card_support.shard_path(value["oracle_id"], root)
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(json.dumps(value), encoding="utf-8")
                paths.append(path)
            forward = card_support.load_records(paths, root)
            backward = card_support.load_records(reversed(paths), root)
            self.assertEqual(forward, backward)
            self.assertEqual([value["collector_numbers"][0] for value in forward], [1, 2])

    def test_canonical_collectors_use_natural_order(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            paths = []
            for oracle_id, collector in (
                ("dddddddd-dddd-dddd-dddd-dddddddddddd", "80d"),
                ("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa", "2†"),
                ("cccccccc-cccc-cccc-cccc-cccccccccccc", "80a"),
                ("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb", "11"),
            ):
                value = record(oracle_id, collector, 2)
                path = card_support.shard_path(oracle_id, root)
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(json.dumps(value), encoding="utf-8")
                paths.append(path)

            loaded = card_support.load_records(reversed(paths), root)

            self.assertEqual(
                [value["collector_numbers"][0] for value in loaded],
                ["2†", "11", "80a", "80d"],
            )

    def test_prefixed_collectors_sort_after_plain_numbers(self) -> None:
        values = ["S7", "VS", "80a", "S10", "2", "S5a", "XLN-217", "S5"]
        ordered = sorted(values, key=card_support.collector_sort_key)
        self.assertEqual(
            ordered, ["2", "80a", "S5", "S5a", "S7", "S10", "VS", "XLN-217"]
        )
        self.assertEqual(
            sorted(["05", "5"], key=card_support.collector_sort_key),
            sorted(["5", "05"], key=card_support.collector_sort_key),
        )

    def test_collector_identifiers_keep_upstream_text_but_reject_malformed(self) -> None:
        for value in ["S7", "XLN-217", "VS", "2026-12", "1F\u2605"]:
            with self.subTest(value=value):
                self.assertTrue(card_support.valid_collector_number(2, value))
        for value in ["", " S7", "S7 ", "S7|1", "S\u00077", 7, None]:
            with self.subTest(value=value):
                self.assertFalse(card_support.valid_collector_number(2, value))

    def test_legacy_and_canonical_duplicate_collectors_are_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            paths = []
            for value in (
                record("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa", 1),
                record("bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb", "1", 2),
            ):
                path = card_support.shard_path(value["oracle_id"], root)
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(json.dumps(value), encoding="utf-8")
                paths.append(path)

            with self.assertRaisesRegex(ValueError, "collector number 1 is shared"):
                card_support.load_records(paths, root)

    def test_set_paths_are_parameterized_and_validated(self) -> None:
        self.assertEqual(
            card_support.cards_root("arn"),
            card_support.ROOT / "fixtures" / "card-support" / "ARN" / "cards",
        )
        self.assertEqual(
            card_support.coverage_path("atq"),
            card_support.ROOT / "compliance" / "coverage" / "sets" / "ATQ.conf",
        )
        with self.assertRaisesRegex(ValueError, "invalid set code"):
            card_support.support_root("arabian-nights")

    def test_source_inventory_keeps_legacy_schema_bytes(self) -> None:
        collection = {"schema": 1, "set_code": "2ED", "oracle_release": "test", "oracle_sha256": "0" * 64}
        records = [record("aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa", 1)]

        inventory = json.loads(card_support.source_inventory_bytes(collection, records))

        self.assertEqual(inventory["schema_version"], 1)
        self.assertEqual(inventory["cards"][0]["collector_numbers"], [1])

    def test_source_inventory_adds_original_set_provenance(self) -> None:
        oracle_id = "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa"
        collection = {
            "schema": 1,
            "set_code": "2ED",
            "oracle_release": "test",
            "oracle_sha256": "0" * 64,
        }
        records = [record(oracle_id, 1)]

        inventory = json.loads(
            card_support.source_inventory_with_provenance_bytes(
                collection, records, {oracle_id: ["LEA"]}
            )
        )

        self.assertEqual(inventory["schema_version"], 3)
        self.assertEqual(inventory["cards"][0]["collector_numbers"], [1])
        self.assertEqual(inventory["cards"][0]["original_set_codes"], ["LEA"])

    def test_attraction_light_sets_are_checked_and_reach_the_inventory(self) -> None:
        card_support.validate_light_sets([[2, 6], [3, 6]], "ride")
        for invalid in ([], [[]], [[6, 2]], [[2, 7]], [[3, 6], [2, 6]], [[2, 6], [2, 6]], [2]):
            with self.assertRaisesRegex(ValueError, "light sets"):
                card_support.validate_light_sets(invalid, "ride")
        lit = record("11111111-1111-4111-8111-111111111111", 1)
        lit["attraction_light_sets"] = [[2, 6]]
        plain = record("22222222-2222-4222-8222-222222222222", 2)
        collection = {
            "schema": 1, "set_code": "UNF", "oracle_release": "test", "oracle_sha256": "0" * 64,
        }
        cards = json.loads(card_support.source_inventory_bytes(collection, [lit, plain]))["cards"]
        self.assertEqual(cards[0]["attraction_light_sets"], [[2, 6]])
        self.assertNotIn("attraction_light_sets", cards[1])

    def test_duplicate_collector_number_is_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            paths = []
            for oracle_id in (
                "aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa",
                "bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb",
            ):
                value = record(oracle_id, 1)
                path = card_support.shard_path(oracle_id, root)
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(json.dumps(value), encoding="utf-8")
                paths.append(path)
            with self.assertRaisesRegex(ValueError, "collector number 1 is shared"):
                card_support.load_records(paths, root)


if __name__ == "__main__":
    unittest.main()
