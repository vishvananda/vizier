"""Unissued blocked intake cannot deadlock a closed, proved cohort."""

from contextlib import closing
import json
import unittest

from card_agent_fixtures import LANE_PUBLICATION as fixtures
import card_agent_lane_deferral as deferral
from card_agent_lane_epoch import LaneEpoch
import card_agent_lanes as lanes
import card_agent_store as store
from card_agent_workset_batch import lane_cohort, cohort_pending


class LaneDeferralTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.LaneFreezeTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        f = self.fixture.fixture
        self.db, self.repo, self.base, self.owner = f.db, f.repo, f.base, f.owner
        self.source = f.second["job_id"]
        self.plan = f.plan(f.second, "a")
        f.finish(self.plan)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE card_worksets SET status='owner-conflict',reason='owner held by ready candidate' "
                       "WHERE source_id=?", (self.source,))
            store.record_event(db, "lane", "a", "lane-admission-closed",
                               {"generation": 1, "reason": "initial admission budget exhausted"})

    def defer(self, lane="a", generation=1):
        return deferral.defer_blocked(self.db, lane, generation, self.owner)

    def preserved(self):
        with closing(store.connect(self.db)) as db:
            return {table: [tuple(row) for row in db.execute("SELECT * FROM " + table)] for table in (
                "jobs", "claims", "owner_reservations", "attempts", "candidates", "validations",
                "lane_jobs", "lane_epochs", "pipeline_lanes")}

    def test_deferral_preserves_receipts_ownership_budget_and_unblocks_freeze(self):
        before = self.preserved()
        with closing(store.connect(self.db)) as db:
            count = lane_cohort(db, "a", 1)["reserved_cards"]
            self.assertIsNotNone(cohort_pending(db, "a", 1))
        self.assertEqual(self.defer(), [self.source])
        self.assertEqual(self.preserved(), before)
        self.assertEqual(self.defer(), [])
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(cohort_pending(db, "a", 1))
            self.assertEqual(lane_cohort(db, "a", 1)["reserved_cards"], count)
            event = json.loads(db.execute("SELECT payload_json FROM events WHERE event_type='lane-intake-deferred'").fetchone()[0])
            self.assertEqual(event["previous_workset"]["status"], "owner-conflict")
            self.assertFalse(event["retry_granted"])
            self.assertFalse(event["ownership_released"])
        self.assertEqual(self.fixture.freeze()["status"], "frozen")

    def test_normal_epoch_tick_defers_and_freezes_while_peer_stays_paused(self):
        with closing(store.connect(self.db)) as db, db:
            lanes.pause_lane(db, "b", 1, "foundation owner", self.owner)
            peer = lanes.lane(db, "b")
        controller = LaneEpoch(self.db, "a", 1, self.owner, self.repo,
            self.fixture.root / "progress", {"workflow": "test"}, 4)
        self.assertEqual(controller.tick()["status"], "build")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, "b"), peer)

    def test_open_admission_keeps_blocked_source_pending(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE events SET event_type='fixture-unrelated' WHERE event_type='lane-admission-closed'")
        self.assertEqual(self.defer(), [])

    def test_live_or_unverified_work_and_review_are_never_deferred(self):
        for job, statuses in ((self.fixture.job_id, ("queued", "blocked-base", "leased", "candidate-unverified", "validating")),
                              (self.plan["job_id"], ("queued", "leased"))):
            for status in statuses:
                with closing(store.connect(self.db)) as db, db:
                    old = db.execute("SELECT status FROM jobs WHERE id=?", (job,)).fetchone()[0]
                    db.execute("UPDATE jobs SET status=? WHERE id=?", (status, job))
                with self.subTest(job=job, status=status):
                    self.assertEqual(self.defer(), [])
                with closing(store.connect(self.db)) as db, db:
                    db.execute("UPDATE jobs SET status=? WHERE id=?", (old, job))

    def test_no_verified_candidate_cannot_close_pending_intake(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE candidates SET status='unverified'")
        self.assertEqual(self.defer(), [])

    def test_ready_intake_and_issued_assignments_are_not_parked(self):
        for status in ("reviewing", "ready", "admitted"):
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE card_worksets SET status=? WHERE source_id=?", (status, self.source))
            self.assertEqual(self.defer(), [])
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE card_worksets SET status='capacity',implementation_job_id=? WHERE source_id=?",
                       (self.fixture.job_id, self.source))
        self.assertEqual(self.defer(), [])

    def test_paused_foreign_and_stale_lanes_cannot_change_members(self):
        before = self.preserved()
        self.assertEqual(self.defer("b"), [])
        with self.assertRaises(ValueError):
            self.defer(generation=2)
        self.assertEqual(before, self.preserved())
        store.set_leasing_paused(self.db, True, "operator")
        with self.assertRaises(ValueError):
            self.defer()

    def test_capacity_deferral_requires_completed_review_receipt(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE card_worksets SET status='capacity' WHERE source_id=?", (self.source,))
            db.execute("UPDATE events SET event_type='fixture-unrelated' WHERE event_type='supervisor-finished'")
        self.assertEqual(self.defer(), [])


if __name__ == "__main__":
    unittest.main()
