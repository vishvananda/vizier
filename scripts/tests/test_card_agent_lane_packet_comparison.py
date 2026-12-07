"""Unselected peer diagnostics cannot invalidate exact fresh packet authority."""

from contextlib import closing
import copy
import gzip
import hashlib
import json
import unittest
from unittest import mock

import test_card_agent_lane_packet_admission as fixtures
from card_agent_lane_packet_admission import sources, store, lanes
import card_agent_lane_packet_admission as packets


def larger_catalog(original):
    """Expand the existing actual-publication fixture to two unused packets."""
    packed, files = original()
    cards = [json.loads(line) for line in gzip.decompress(packed).splitlines()]
    cards.extend({**cards[0], "oracle_id": f"30000000-0000-4000-8000-{index:012d}",
                  "id": f"printing-{index}", "name": f"Card {index}", "collector_number": str(index)}
                 for index in range(9, 13))
    text = "".join(json.dumps(card) + "\n" for card in cards)
    packed = gzip.compress(text.encode(), mtime=0)
    checksum = hashlib.sha256(packed).hexdigest()
    manifest = json.loads(files["research/snapshot-manifest.json"])
    manifest["entries"]["default_cards"]["sha256"] = checksum
    files["research/snapshot-manifest.json"] = json.dumps(manifest)
    collection = json.loads(files["fixtures/card-support/TST/collection.json"])
    collection.update(oracle_card_count=12, membership_source_sha256=checksum)
    files["fixtures/card-support/TST/collection.json"] = json.dumps(collection)
    files["fixtures/cards/sets/TST/audit.json"] = json.dumps({"schema_version": 3, "cards": [
        {"oracle_id": card["oracle_id"], "name": card["name"], "status": "parsed", "blockers": []} for card in cards]})
    files["fixtures/cards/sets/TST/candidates.jsonl"] = text
    return packed, files


class PacketComparisonTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.FreshPacketTests()
        original = fixtures.fixtures.source_files
        with mock.patch.object(fixtures.fixtures, "source_files", side_effect=lambda: larger_catalog(original)):
            self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.owner = self.fixture.db, self.fixture.owner
        self.fixture.approval["max_cards"] = 8
        jobs = self.fixture.plan()["inputs"]["jobs"]
        self.assertEqual(len(jobs), 2)
        self.unselected = jobs[0]
        self.old_key = "path:" + self.unselected["path_grant"]["exact"][0]
        self.reserve(self.old_key)
        self.manifest = self.fixture.plan()
        self.assertEqual(len(self.manifest["inputs"]["jobs"]), 1)
        self.assertEqual(len(self.manifest["blocked_packets"]), 1)

    def reserve(self, key):
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO owner_reservations(claim_key,owner,reason,created_at,updated_at) "
                       "VALUES(?,'peer','Retained independent owner','now','now')", (key,))

    def state(self):
        return self.fixture.fixture.state()

    def test_peer_only_diagnostic_change_preserves_exact_selection_and_receipt(self):
        self.fixture.fixture.peer()
        new_key = "path:" + self.unselected["path_grant"]["exact"][1]
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE owner_reservations SET claim_key=? WHERE claim_key=?", (new_key, self.old_key))
        current = self.fixture.plan()
        self.assertNotEqual(current["blocked_packets"], self.manifest["blocked_packets"])
        self.assertEqual({key: value for key, value in current.items() if key != "blocked_packets"},
                         {key: value for key, value in self.manifest.items() if key != "blocked_packets"})
        with closing(store.connect(self.db)) as db:
            peer = lanes.lane(db, "b")
        result = packets.apply(self.db, self.manifest)
        self.assertEqual(result["status"], "admitted")
        self.assertEqual(result["manifest"], self.manifest)
        self.assertEqual(result["manifest_sha256"], sources.digest(self.manifest))
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "b"), peer)
            self.assertTrue(db.execute("SELECT 1 FROM owner_reservations WHERE claim_key=?", (new_key,)).fetchone())

    def test_changed_selected_work_or_authority_still_rejects(self):
        for kind in ("selected-job", "authority", "source-history"):
            changed = copy.deepcopy(self.manifest)
            if kind == "selected-job":
                changed["inputs"]["jobs"][0]["contract_spec"] += " Forged additional obligation."
            elif kind == "authority":
                changed["boundary"]["lane"]["authority"] = "another-parent"
            else:
                changed["excluded_oracles"] = []
            before = self.state()
            with self.subTest(kind=kind), self.assertRaises(ValueError):
                packets.apply(self.db, changed)
            self.assertEqual(self.state(), before)

    def test_selected_claim_change_is_not_an_ignored_diagnostic(self):
        selected = self.manifest["inputs"]["jobs"][0]
        self.reserve("path:" + selected["path_grant"]["exact"][0])
        before = self.state()
        with self.assertRaises(packets.Held) as held:
            packets.apply(self.db, self.manifest)
        self.assertEqual(held.exception.report["reason"], "claims")
        self.assertEqual(self.state(), before)


if __name__ == "__main__":
    unittest.main()
