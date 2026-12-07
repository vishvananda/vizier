"""Offline contract tests for the research-only comparison tool."""

import gzip
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import mtgjson_probe as probe
import mtgjson_tokens as tokens


class ComparisonTests(unittest.TestCase):
    def test_join_uses_identity_not_name(self):
        rows = [{"name": "Same Name", "layout": "normal",
                 "identifiers": {"scryfallOracleId": "unknown"}}]
        report = probe.compare(rows, {"known": {"name": "Same Name"}})
        self.assertEqual(report["counts"]["oracle_id_not_in_pinned_scryfall"], 1)
        self.assertNotIn("joined_rows", report["counts"])

    def test_absent_identity_does_not_join(self):
        report = probe.compare([{"name": "Card", "layout": "normal"}], {})
        self.assertEqual(report["counts"]["missing_oracle_id"], 1)

    def test_multiface_rows_share_printing_but_compare_separate_faces(self):
        rows = [{"name": "Front // Back", "faceName": name, "text": name,
                 "layout": "transform", "identifiers": {
                     "scryfallOracleId": "oid", "scryfallId": "pid"}}
                for name in ("Front", "Back")]
        oracle = {"oid": {"card_faces": [
            {"name": name, "oracle_text": name} for name in ("Front", "Back")]}}
        report = probe.compare(rows, oracle)
        self.assertEqual(report["counts"]["field_identical_rows"], 2)
        self.assertEqual(report["unique_oracle_ids"], 1)
        self.assertEqual(report["repeated_scryfall_printing_ids"], 1)
        rows[1]["faceName"] = "Wrong"
        self.assertEqual(probe.compare(rows, oracle)["counts"]["unmatched_face"], 1)

    def test_missing_cost_is_not_zero_and_color_order_is_irrelevant(self):
        rows = [{"name": "Card", "layout": "normal", "colors": ["U", "W"],
                 "identifiers": {"scryfallOracleId": "oid"}}]
        oracle = {"oid": {"mana_cost": "{0}", "colors": ["W", "U"]}}
        report = probe.compare(rows, oracle)
        self.assertEqual(report["different_fields"], {"manaCost": 1})


class PinTests(unittest.TestCase):
    def test_capture_checks_compressed_bytes_and_replays_without_network(self):
        document = {"meta": {"date": "2026-09-22", "version": "5"}, "data": {}}
        raw = gzip.compress(json.dumps(document).encode())
        with tempfile.TemporaryDirectory() as temp, patch.object(probe, "ROOT", Path(temp)):
            with patch.object(probe, "fetch", side_effect=[probe.digest(raw).encode(), raw]):
                pin = probe.capture("Fixture", Path(temp))
            with patch.object(probe, "fetch", side_effect=AssertionError("offline")):
                self.assertEqual(probe.load_pin(pin), {})
            pin["sha256"] = "0" * 64
            with self.assertRaisesRegex(ValueError, "snapshot mismatch"):
                probe.load_pin(pin)

    def test_bad_upstream_digest_never_writes_a_snapshot(self):
        with tempfile.TemporaryDirectory() as temp, patch.object(probe, "ROOT", Path(temp)):
            with patch.object(probe, "fetch", side_effect=[b"0" * 64, b"bad"]):
                with self.assertRaisesRegex(ValueError, "upstream checksum"):
                    probe.capture("Fixture", Path(temp))
            self.assertFalse((Path(temp) / "Fixture.json.gz").exists())

    def test_capture_refuses_to_replace_a_different_pin(self):
        document = {"meta": {}, "data": {}}
        raw = gzip.compress(json.dumps(document).encode())
        with tempfile.TemporaryDirectory() as temp, patch.object(probe, "ROOT", Path(temp)):
            destination = Path(temp) / "Fixture.json.gz"
            destination.write_bytes(b"previous pin")
            with patch.object(probe, "fetch", side_effect=[probe.digest(raw).encode(), raw]):
                with self.assertRaisesRegex(ValueError, "refusing to overwrite"):
                    probe.capture("Fixture", Path(temp))
            self.assertEqual(destination.read_bytes(), b"previous pin")


class TokenLinkTests(unittest.TestCase):
    def fixture(self):
        token_uuid = "00000000-0000-4000-8000-000000000001"
        card = {"name": "Maker", "identifiers": {"scryfallId": "maker"},
                "relatedCards": {"tokens": [token_uuid]}}
        token = {"name": "Soldier", "identifiers": {"scryfallId": "token"},
                 "layout": "token"}
        printings = {"maker": {"all_parts": [{"id": "token", "component": "token"}]},
                     "token": {"layout": "token"}}
        return {"cards": [card]}, {token_uuid: token}, printings

    def test_resolves_uuid_to_exact_printing_and_existing_link(self):
        data, index, printings = self.fixture()
        report = tokens.audit_set(data, index, printings)
        self.assertEqual(report["counts"]["uuid_shaped_links"], 1)
        self.assertEqual(report["counts"]["token_printing_joined"], 1)
        self.assertEqual(report["counts"]["same_printing_in_scryfall_all_parts"], 1)

    def test_cross_set_missing_link_is_not_a_name_fallback(self):
        data, _, printings = self.fixture()
        report = tokens.audit_set(data, {}, printings)
        self.assertEqual(report["counts"]["outside_captured_token_index"], 1)
        self.assertNotIn("resolved_links", report["counts"])

    def test_non_uuid_link_and_non_token_part_are_not_silently_accepted(self):
        data, index, printings = self.fixture()
        data["cards"][0]["relatedCards"]["tokens"].append("Soldier")
        printings["maker"]["all_parts"][0]["component"] = "combo_piece"
        report = tokens.audit_set(data, index, printings)
        self.assertEqual(report["counts"]["non_uuid_links"], 1)
        self.assertEqual(report["counts"]["not_in_scryfall_all_parts"], 1)


if __name__ == "__main__":
    unittest.main()
