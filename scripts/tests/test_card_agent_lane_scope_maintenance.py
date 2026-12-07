"""The schema-19 maintenance exception must not bypass schema-20 ownership."""

from contextlib import closing
import sqlite3
import unittest

import test_card_agent_repair_scope_proposal as fixtures
from test_card_agent_astra import bridge
from test_card_agent_canary import seed_frozen_review
import card_agent_lanes as lanes
import card_agent_repair_scope_proposal as scope
import card_agent_store as store


class LaneScopeMaintenanceTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.ScopeProposalTests()
        self.addCleanup(self.fixture.doCleanups)
        self.fixture.setUp()
        self.db, self.root = self.fixture.db, self.fixture.root
        self.epoch, self.repo = self.fixture.epoch, self.fixture.repo

    def stopped_lane(self, *, jobs=None, epoch=False):
        base = self.fixture.fixture.base
        seed_frozen_review(self.db, self.root, base)
        with closing(store.connect(self.db)) as db, db:
            stamp = store.now()
            owner = "scope-lane-parent"
            store.acquire_lease_authority(db, owner)
            db.execute("INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,"
                       "config_json,started_at,updated_at) VALUES(?,'running','arn-atq-review',?,?,2,'{}',?,?)",
                       (owner, base, base, stamp, stamp))
            lanes.create_lane(db, "stopped", owner, base)
            ids = [row[0] for row in db.execute("SELECT id FROM jobs")] if jobs is None else jobs
            lanes.adopt_legacy(db, "stopped", 1, ids, [self.epoch] if epoch else [], owner)
            lanes.pause_lane(db, "stopped", 1, "fixture stop", owner)
            lanes.fence_lane(db, "stopped", 1, "fixture generation fence", owner)
            db.execute("UPDATE canary_runs SET status='stopped' WHERE id=?", (owner,))
            store.release_lease_authority(db, owner)

    def claim(self, plan):
        return bridge.dispatch(self.db, self.root / "artifacts", {
            "operation": "claim", "worker": "scope-maintenance", "scope_proposal": plan["job_id"]})

    def test_stopped_lane_epoch_cannot_enqueue_or_lease_unbound_legacy_scope(self):
        plan, _ = self.fixture.proposal()
        # Keep the proposed maintenance job unbound, as the old enqueue did.
        with closing(store.connect(self.db)) as db:
            jobs = [row[0] for row in db.execute("SELECT id FROM jobs WHERE id<>?", (plan["job_id"],))]
        self.stopped_lane(jobs=jobs, epoch=True)
        before = self.fixture.snapshot()
        with self.assertRaisesRegex(ValueError, "lane epoch"):
            scope.enqueue(self.db, self.epoch)
        with self.assertRaisesRegex(ValueError, "lane epoch"):
            self.claim(plan)
        self.assertEqual(self.fixture.snapshot(), before)

    def test_amendment_cannot_mutate_lane_replacement_even_if_epoch_is_unbound(self):
        plan, prepared = self.fixture.prepared()
        self.stopped_lane(jobs=[self.fixture.job_id])
        before = self.fixture.snapshot()
        with self.assertRaisesRegex(ValueError, "lane job"):
            scope.apply(self.db, self.epoch, plan["job_id"], prepared["manifest_path"],
                        prepared["supersedes"], self.repo)
        self.assertEqual(self.fixture.snapshot(), before)

    def test_bound_proposal_cannot_escape_its_stale_lane_generation(self):
        plan, _ = self.fixture.proposal()
        self.stopped_lane(jobs=[plan["job_id"]])
        before = self.fixture.snapshot()
        with self.assertRaisesRegex(ValueError, "lane job"):
            self.claim(plan)
        self.assertEqual(self.fixture.snapshot(), before)

    def test_unbound_legacy_scope_still_runs_beside_unrelated_stopped_lane(self):
        plan, _ = self.fixture.proposal()
        self.stopped_lane(jobs=[])
        envelope = self.claim(plan)
        self.assertEqual(envelope["job"], plan)
        with closing(store.connect(self.db)) as db:
            self.assertTrue(store.leasing_paused(db))
            self.assertIsNone(lanes.job_membership(db, plan["job_id"]))


class Schema19ScopeGuardTests(unittest.TestCase):
    def test_guard_does_not_require_or_create_lane_tables(self):
        with closing(sqlite3.connect(":memory:")) as db:
            scope.require_legacy_boundary(db, "legacy-epoch", ["legacy-job"])
            self.assertEqual(db.execute("SELECT name FROM sqlite_master").fetchall(), [])


if __name__ == "__main__":
    unittest.main()
