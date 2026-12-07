from __future__ import annotations

import copy
import json
from pathlib import Path
import tempfile
import unittest
from unittest import mock

from scripts import card_set
from scripts.tests import test_card_set as fixtures


cache = card_set.membership_cache
ORACLE_A = fixtures.ORACLE_A
ORACLE_B = fixtures.ORACLE_B


class MembershipCacheTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.root = Path(self.temporary.name)
        self.path = self.root / "cache" / "membership.json"
        self.payload = {"ARN": ([{"oracle_id": ORACLE_A}], {ORACLE_A: ["LEA"]})}
        self.scan = mock.Mock(side_effect=lambda: copy.deepcopy(self.payload))

    def select(self, **kwargs) -> dict:
        return cache.select(self.path, "pinned", ["ARN"], self.scan, **kwargs)

    def test_hit_retains_complete_values_without_rescanning_or_aliasing(self) -> None:
        self.assertEqual(self.select(), self.payload)
        result = self.select()
        self.assertEqual(result, self.payload)
        result["ARN"][0][0]["oracle_id"] = "changed"
        self.assertEqual(self.select(), self.payload)
        self.scan.assert_called_once()
        self.assertEqual([item.name for item in self.path.parent.iterdir()], [self.path.name])

    def test_checked_hits_rescan_and_fail_on_typed_disagreement(self) -> None:
        self.select()
        self.assertEqual(self.select(checked=True), self.payload)
        before = self.path.read_bytes()
        self.payload["ARN"][0][0]["oracle_id"] = "changed"
        with self.assertRaisesRegex(ValueError, "complete snapshot scan"):
            self.select(checked=True)
        self.assertEqual(self.path.read_bytes(), before)
        self.assertEqual(self.scan.call_count, 3)

    def test_keys_cover_snapshot_reader_and_selection(self) -> None:
        self.select()
        for field, changed in [
            ("snapshot_sha256", "other"), ("reader_sha256", "other"), ("sets", ["ATQ"]),
        ]:
            record = json.loads(self.path.read_bytes())
            record["key"][field] = changed
            self.path.write_bytes(cache.encoded(record))
            self.assertEqual(self.select(), self.payload)
        self.assertEqual(self.scan.call_count, 4)

    def test_reader_fingerprint_includes_all_implementation_files(self) -> None:
        before = cache.reader_hash()
        original = Path.read_bytes
        for changed in cache.READER_FILES:
            def read(path):
                return original(path) + (b"changed" if path.name == changed else b"")
            with self.subTest(file=changed), mock.patch.object(Path, "read_bytes", read):
                self.assertNotEqual(cache.reader_hash(), before)

    def test_corruption_and_malformed_payloads_rebuild(self) -> None:
        for damaged in [b"{broken", b"null", b"[]", b"{}"]:
            self.select()
            self.path.write_bytes(damaged)
            self.assertEqual(self.select(), self.payload)
        self.select()
        record = json.loads(self.path.read_bytes())
        record["payload"]["ARN"][0][0]["oracle_id"] = "corrupt"
        self.path.write_bytes(cache.encoded(record))
        self.assertEqual(self.select(), self.payload)
        key = json.loads(self.path.read_bytes())["key"]
        for malformed in [{}, {"ARN": None}, {"ARN": [[], []]}, {"ARN": [[42], {}]}]:
            cache.write(self.path, key, malformed)
            self.assertEqual(self.select(), self.payload)

    def test_bounded_entries_and_unwritable_storage_keep_fresh_path(self) -> None:
        self.select()
        with mock.patch.object(cache, "MAX_BYTES", 8):
            self.assertEqual(self.select(), self.payload)
        self.path.unlink()
        with mock.patch.object(cache.os, "replace", side_effect=PermissionError):
            self.assertEqual(self.select(), self.payload)
        self.assertFalse(self.path.exists())
        self.assertEqual(list(self.path.parent.iterdir()), [])

    def test_pin_and_support_checks_still_run_on_hits(self) -> None:
        snapshot, manifest = fixtures.CardSetTests.write_snapshot(self.root / "data", [
            fixtures.CardSetTests.member(ORACLE_A, "First", "1"),
            fixtures.CardSetTests.member(ORACLE_B, "Second", "80b", set_code="atq"),
        ])
        contexts = [card_set.set_context(code, self.root) for code in ["ARN", "ATQ"]]
        card_set.import_memberships(contexts, snapshot, manifest, cache_path=self.path)
        with mock.patch.object(card_set, "memberships_from_snapshot") as scan:
            card_set.import_memberships(list(reversed(contexts)), snapshot, manifest,
                                        check=True, cache_path=self.path)
            for context in contexts:
                path = next(context.cards.rglob("*.json"))
                before = path.read_bytes()
                record = json.loads(before)
                record["collector_numbers"] = ["wrong"]
                path.write_text(json.dumps(record))
                with self.assertRaises(ValueError):
                    card_set.import_memberships(contexts, snapshot, manifest,
                                                check=True, cache_path=self.path)
                path.write_bytes(before)
            snapshot.write_bytes(b"not the pinned snapshot")
            with self.assertRaisesRegex(ValueError, "pinned SHA-256"):
                card_set.import_memberships(contexts, snapshot, manifest,
                                            check=True, cache_path=self.path)
        scan.assert_not_called()

    def test_cli_exposes_fresh_and_checked_paths(self) -> None:
        for mode in ["use", "fresh", "checked"]:
            with mock.patch.object(card_set, "import_memberships") as imported:
                card_set.main(["--set-code", "ARN", "import-membership", "--snapshot-cache", mode])
            self.assertEqual(imported.call_args.kwargs["cache_path"] is None, mode == "fresh")
            self.assertEqual(imported.call_args.kwargs["check_cache"], mode == "checked")


if __name__ == "__main__":
    unittest.main()
