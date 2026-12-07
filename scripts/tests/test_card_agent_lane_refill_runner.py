"""The parent owns non-model refill children without blocking peer work."""

from contextlib import closing
import json
import subprocess
import unittest
from unittest import mock

import test_card_agent_lane_packet_policy as fixtures
import card_agent_lanes as lanes
import card_agent_store as store
from card_agent_lane_runner import Parent


class LaneRefillRunnerTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.PacketPolicyTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.root, self.owner = self.fixture.db, self.fixture.root, self.fixture.owner
        self.children = []
        self.addCleanup(self.cleanup)
        self.parent = Parent(self.db, self.owner, self.fixture.repo, self.root / "parent",
            self.root / "slots", self.root / "ledger", self.start, publish=True)
        with closing(store.connect(self.db)) as db:
            self.saved = lanes.lane(db, "a")
            self.peer = lanes.lane(db, "b")
            self.attempt_count = db.execute("SELECT COUNT(*) FROM attempts").fetchone()[0]

    def start(self, command):
        child = subprocess.Popen(command, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True)
        self.children.append(child)
        return child

    def cleanup(self):
        for child in self.children:
            if child.poll() is None:
                child.terminate()
            child.communicate(timeout=10)

    def test_real_refill_child_admits_while_peer_child_remains_alive(self):
        self.fixture.activate()
        peer = self.start(("sleep", "20"))
        self.parent.tasks["peer"] = {"kind": "build", "lane": self.peer,
            "report": self.root / "unused-peer.json", "child": peer}
        self.assertEqual(self.parent.next_cohort(self.saved)["status"], "preparing-next-cohort")
        tasks = [task for task in self.parent.tasks.values() if task["kind"] == "packet-refill"]
        self.assertEqual(len(tasks), 1)
        self.parent.next_cohort(self.saved)
        self.assertEqual(len(self.children), 2)  # The same lane cannot spawn another preparation.
        child = tasks[0]["child"]
        output, _ = child.communicate(timeout=20)
        self.assertEqual(child.returncode, 0, output)
        self.parent.poll_children()
        self.assertEqual(self.parent.results["a"]["status"], "admitted")
        self.assertIsNone(peer.poll())
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "b"), self.peer)
            self.assertEqual(lanes.lane(db, "a")["generation"], self.saved["generation"] + 1)
            self.assertFalse(store.leasing_paused(db))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts").fetchone()[0], self.attempt_count)

    def report_task(self, report):
        path = self.root / "reported.json"
        path.write_text(json.dumps(report))
        return {"kind": "packet-refill", "lane": self.saved, "report": path, "child": mock.Mock()}

    def test_held_refill_has_a_nonblocking_cooldown(self):
        self.fixture.activate()
        report = {"status": "held", "reason": "claims", "lane_id": "a", "generation": self.saved["generation"]}
        with mock.patch("card_agent_lane_runner.time.monotonic", return_value=10):
            self.parent.finish_refill(self.report_task(report), 0)
            self.assertEqual(self.parent.next_cohort(self.saved), report)
        self.assertEqual(self.children, [])
        with mock.patch("card_agent_lane_runner.time.monotonic", return_value=41):
            self.assertEqual(self.parent.next_cohort(self.saved)["status"], "preparing-next-cohort")

    def test_bad_report_pauses_only_its_lane(self):
        for report, code in (({"status": "failed", "error": "bad source proof"}, 1),
                             ({"status": "admitted", "lane_id": "b", "generation": 3}, 0)):
            with self.subTest(report=report):
                self.parent.finish_refill(self.report_task(report), code)
                with closing(store.connect(self.db)) as db:
                    self.assertTrue(lanes.lane(db, "a")["pause_reason"])
                    self.assertEqual(lanes.lane(db, "b"), self.peer)
                    self.assertFalse(store.leasing_paused(db))
                    lanes.resume_lane(db, "a", self.saved["generation"], self.owner)
        missing = self.report_task({})
        missing["report"].unlink()
        self.parent.finish_refill(missing, 1)
        self.assertEqual(self.parent.results["a"]["status"], "paused")

    def test_unconfigured_lane_preserves_legacy_continuation(self):
        with mock.patch("card_agent_lane_continuation.advance", return_value={"status": "legacy"}) as advance:
            self.assertEqual(self.parent.next_cohort(self.saved), {"status": "legacy"})
        advance.assert_called_once_with(self.db, "a", self.saved["generation"], self.owner, self.fixture.repo)
        self.assertEqual(self.children, [])


if __name__ == "__main__":
    unittest.main()
