"""Real shared-queue claims and dispatch scopes isolate lane lifetimes."""

from contextlib import closing, ExitStack
import json
import unittest
from unittest import mock

import test_card_agent_lane_intake as intake_tests
from test_card_agent_staging import coordinator
import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_workset_claim as claims
import card_agent_workset_dispatch as dispatch


class LaneDispatchTests(unittest.TestCase):
    def setUp(self):
        self.fixture = intake_tests.LaneIntakeTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.base, self.owner = self.fixture.db, self.fixture.base, self.fixture.owner
        self.jobs = {}
        for lane_id, source in (("a", self.fixture.first), ("b", self.fixture.second)):
            self.fixture.finish(self.fixture.plan(source, lane_id))
            self.jobs[lane_id] = self.fixture.admit(source, lane_id)["job_id"]
        self.contexts = ExitStack()
        self.addCleanup(self.contexts.close)
        self.contexts.enter_context(mock.patch.object(dispatch.Dispatcher, "run"))
        self.pumps = {key: self.contexts.enter_context(self.running(key)) for key in ("a", "b")}
        self.addCleanup(self.clear_fixture_leases)

    def clear_fixture_leases(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='needs_review',worker=NULL,lease_expires_at=NULL WHERE status='leased'")
            db.execute("UPDATE attempts SET stage='failed' WHERE stage IN ('claimed','running')")

    def running(self, lane_id):
        return dispatch.running(self.db, None, self.base, self.fixture.root / "state", 6,
                                authority=self.owner, repo=self.fixture.repo, lane_id=lane_id, generation=1)

    def claim(self, lane_id, *, job_id=None, worker=None):
        return coordinator.claim_job(self.db, worker or f"editor-{lane_id}", None, 3600,
            authority=self.owner, lane_id=lane_id, generation=1,
            job_ids=[job_id or self.jobs[lane_id]], base_commit=self.base)

    def started(self, lane_id):
        value = self.claim(lane_id)
        self.assertEqual(value["job_id"], self.jobs[lane_id])
        store.start_attempt(self.db, value["job_id"], f"editor-{lane_id}", f"attempt-{lane_id}",
                            kind=value["job_kind"], base_commit=self.base)
        return value

    def release_for_cleanup(self, lane_id):
        with closing(store.connect(self.db)) as db, db:
            if db.execute("SELECT 1 FROM attempts WHERE id=?", (f"attempt-{lane_id}",)).fetchone():
                store.fail_attempt_if_live(db, f"attempt-{lane_id}", "fixture complete")
            db.execute("UPDATE jobs SET status='needs_review',worker=NULL,lease_expires_at=NULL WHERE id=?",
                       (self.jobs[lane_id],))

    def candidate(self, lane_id):
        self.started(lane_id)
        bundle = self.fixture.root / f"{lane_id}.bundle"
        bundle.write_bytes(b"candidate receipt fixture")
        candidate = {"base_commit": self.base, "commit": "c" * 40, "tree": "d" * 40,
                     "bundle": str(bundle), "bundle_sha256": store.sha256(bundle)}
        with closing(store.connect(self.db)) as db, db:
            store.record_candidate(db, self.jobs[lane_id], f"attempt-{lane_id}", candidate)
            db.execute("UPDATE attempts SET stage='candidate' WHERE id=?", (f"attempt-{lane_id}",))
            db.execute("UPDATE jobs SET status='candidate-unverified',worker=NULL,lease_expires_at=NULL,"
                       "candidate_json=? WHERE id=?", (json.dumps(candidate), self.jobs[lane_id]))

    def test_paused_lane_validation_does_not_hide_peer_and_shared_limit_holds(self):
        self.candidate("a")
        self.candidate("b")
        with closing(store.connect(self.db)) as db, db:
            lanes.pause_lane(db, "a", 1, "wait for foundation owner", self.owner)
            db.execute("UPDATE canary_runs SET config_json=? WHERE id=?",
                       (json.dumps({"workers": 6, "validators": 1}), self.owner))
        picked = coordinator.claim_validation(self.db, "validator-b", 600, authority=self.owner)
        self.assertEqual(picked["job"]["job_id"], self.jobs["b"])
        with closing(store.connect(self.db)) as db, db:
            lanes.resume_lane(db, "a", 1, self.owner)
        self.assertIsNone(coordinator.claim_validation(self.db, "validator-a", 600, authority=self.owner))
        store.renew_lease(self.db, "validation", self.jobs["b"], "validator-b", 600, authority=self.owner,
                          validation_id=picked["validation_id"])

    def test_stale_validation_and_unstarted_heartbeat_are_fenced(self):
        self.candidate("a")
        self.claim("b")
        picked = coordinator.claim_validation(self.db, "validator-a", 600, authority=self.owner,
                                               lane_id="a", generation=1)
        self.assertEqual(picked["job"]["job_id"], self.jobs["a"])
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE pipeline_lanes SET generation=2 WHERE id IN('a','b')")
        with self.assertRaisesRegex(ValueError, "generation"):
            store.renew_lease(self.db, "validation", self.jobs["a"], "validator-a", 600, authority=self.owner,
                              validation_id=picked["validation_id"])
        with self.assertRaisesRegex(ValueError, "generation"):
            store.renew_lease(self.db, "job", self.jobs["b"], "editor-b", 600, authority=self.owner)
        self.release_for_cleanup("b")

    def test_explicit_wrong_lane_rejected_even_with_exact_job_id(self):
        self.assertIsNone(self.claim("a", job_id=self.jobs["b"]))
        self.started("b")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.jobs["a"],)).fetchone()[0], "queued")
            event = db.execute("SELECT payload_json FROM events WHERE entity_id='attempt-b' AND event_type='attempt-started'").fetchone()
            self.assertEqual(json.loads(event[0])["lane"]["id"], "b")
        self.release_for_cleanup("b")

    def test_paused_lane_drains_its_attempt_without_blocking_peer(self):
        self.started("a")
        with closing(store.connect(self.db)) as db, db:
            lanes.pause_lane(db, "a", 1, "retained foundation repair", self.owner)
        store.renew_lease(self.db, "job", self.jobs["a"], "editor-a", 3600,
                          authority=self.owner, attempt_id="attempt-a")
        self.started("b")
        with closing(store.connect(self.db)) as db:
            store.require_attempt_lease(db, self.jobs["a"], "editor-a", "attempt-a")
            store.require_attempt_lease(db, self.jobs["b"], "editor-b", "attempt-b")
            self.assertFalse(store.leasing_paused(db))
        self.release_for_cleanup("a")
        self.release_for_cleanup("b")

    def test_close_only_defers_its_own_unstarted_jobs(self):
        self.pumps["a"].close_claims()
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.jobs["a"],)).fetchone()[0], "blocked-base")
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.jobs["b"],)).fetchone()[0], "queued")
            self.assertIsNone(claims.scope(db, self.owner, lane_id="a", generation=1))
            self.assertIsNotNone(claims.scope(db, self.owner, lane_id="b", generation=1))
        self.started("b")
        self.release_for_cleanup("b")

    def test_pause_between_editor_launch_and_claim_is_an_empty_claim(self):
        with closing(store.connect(self.db)) as db, db:
            lanes.pause_lane(db, "a", 1, "stop new leases", self.owner)
        self.assertIsNone(self.claim("a"))
        self.started("b")
        self.release_for_cleanup("b")

    def test_old_generation_upload_is_rejected_without_affecting_peer(self):
        self.started("a")
        self.started("b")
        with closing(store.connect(self.db)) as db, db:
            # Simulate a late upload against a changed durable boundary.
            db.execute("UPDATE pipeline_lanes SET generation=2 WHERE id='a'")
            with self.assertRaisesRegex(ValueError, "generation"):
                store.require_attempt_lease(db, self.jobs["a"], "editor-a", "attempt-a")
            store.require_attempt_lease(db, self.jobs["b"], "editor-b", "attempt-b")
        self.release_for_cleanup("a")
        self.release_for_cleanup("b")

    def test_parent_main_advance_does_not_retarget_lane_claims(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET current_base=? WHERE id=?", ("f" * 40, self.owner))
        value = self.started("a")
        self.assertEqual(value["base_ref"], self.base)
        self.release_for_cleanup("a")

    def test_shared_model_budget_cannot_be_multiplied_by_lanes(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET config_json=? WHERE id=?", (json.dumps({"workers": 1}), self.owner))
        self.started("a")
        self.assertIsNone(self.claim("b"))
        self.release_for_cleanup("a")
        self.started("b")
        self.release_for_cleanup("b")


if __name__ == "__main__":
    unittest.main()
