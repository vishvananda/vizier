"""The shared child slot cannot starve the lane with the publication turn."""

from contextlib import closing
from types import SimpleNamespace
import unittest

import test_card_agent_lane_publication_turn as fixtures
import card_agent_lane_publication as publication
import card_agent_lane_publication_turn as turn
import card_agent_lanes as lanes
import card_agent_store as store
from card_agent_lane_runner import Parent


class RunnerTurnTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.PublicationTurnTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.fixture.peer_ready()
        self.commands = []
        def start(command):
            self.commands.append(command)
            return SimpleNamespace(poll=lambda: None)
        f = self.fixture
        self.parent = Parent(f.database, f.authority, f.repo, f.root / "runner-state",
                             f.root / "slots", f.ledger, start, publish=True)

    def offer(self, lane_id):
        with closing(store.connect(self.fixture.database)) as db:
            self.parent.publish(lanes.lane(db, lane_id))

    def assert_owner_launches(self):
        # Model an adverse rotation: the waiting peer gets first access on
        # each free-slot tick. The owner's child remains live for two polls.
        for _ in range(3):
            self.parent.tasks.clear()
            before = len(self.commands)
            self.offer("b")
            self.assertEqual(len(self.commands), before)
            self.offer("a")
            self.assertEqual(len(self.commands), before + 1)
            self.offer("b")
            self.offer("a")
            self.assertEqual(len(self.commands), before + 1)
            command = self.commands[-1]
            self.assertEqual(command[command.index("--lane-id") + 1], "a")

    def test_oldest_ready_receipt_wins_even_when_peer_is_polled_first(self):
        self.assert_owner_launches()

    def test_ready_and_publishing_turn_owner_keep_the_shared_slot(self):
        f = self.fixture
        lease = f.prepare("a")["lease"]
        self.assert_owner_launches()
        with closing(store.connect(f.database)) as db:
            publication.release_publisher(db, lease["token"], lease["owner"], lease["expected_main"], "Retry exact publication")
        self.assert_owner_launches()

    def test_retained_pre_turn_publisher_keeps_recovery_priority(self):
        f = self.fixture
        with closing(store.connect(f.database)) as db:
            publication.acquire_publisher(db, "a", 1, f.authority, "retained-publisher", f.base)
            self.assertIsNone(turn.active(db))
        self.assert_owner_launches()

    def test_failed_or_paused_owner_allows_peer_failure_settlement(self):
        f = self.fixture
        f.external = f.fixture.advance()
        f.prepare("a")
        f.failed_build()
        with closing(store.connect(f.database)) as db:
            self.assertEqual(turn.active(db)["scope"]["lane_id"], "a")
            lanes.pause_lane(db, "a", 1, "Retain failed build for repair", f.authority)
        self.offer("b")
        self.assertEqual(len(self.commands), 1)
        # Parent scheduling only creates the opportunity. The authoritative
        # subprocess, not this advisory check, owns failure settlement.
        with closing(store.connect(f.database)) as db:
            self.assertIsNotNone(turn.active(db))
        self.assertEqual(f.prepare("b")["status"], "reconciling")


if __name__ == "__main__":
    unittest.main()
