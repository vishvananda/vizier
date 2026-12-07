"""Initial intake is finite without closing dispatch or losing retained reviews."""

from contextlib import closing
import json
import unittest
from unittest import mock

import test_card_agent_lane_intake as fixtures
import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_workset_batch as batch
import card_agent_workset_dispatch as dispatch
import card_agent_workset_refill as refill
from card_agent_lane_epoch import LaneEpoch


class LaneCohortTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.LaneIntakeTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo, self.root = self.fixture.db, self.fixture.repo, self.fixture.root
        self.base, self.owner = self.fixture.base, self.fixture.owner
        self.scope = self.fixture.scope("a")

    def limit(self, value):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET config_json=? WHERE id=?", (json.dumps({"max_cards": value}), self.owner))

    def cycle(self):
        return refill.cycle(self.db, self.base, self.repo, self.root / "cohort-receipts", **self.scope)

    def attach(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO epochs(id,epoch_number,status,base_commit,source_digests_json,workflow_versions_json,"
                "created_at,updated_at) VALUES('cohort',1,'frozen',?,?,'{}',?,?)",
                (self.base, json.dumps({"FEM": "a" * 64}), store.now(), store.now()))
            lanes.attach_epoch(db, "a", 1, "cohort", self.owner)

    def test_lane_cap_reserves_failed_reviews_without_consuming_peer_budget(self):
        self.limit(1)
        with self.assertRaisesRegex(ValueError, "horizon"):
            batch.enqueue(self.db, [self.fixture.first["job_id"], self.fixture.second["job_id"]],
                          self.base, self.repo, **self.scope)
        plan = self.fixture.plan(self.fixture.first, "a")
        self.fixture.finish(plan, self.fixture.fixture.result(plan, "park"))
        self.assertEqual(self.cycle()["status"], "admission-closed")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(batch.card_capacity(db, lane_id="a", generation=1), 0)
            self.assertEqual(batch.card_capacity(db, lane_id="b", generation=1), 1)
        with self.assertRaisesRegex(ValueError, "lane admission closed"):
            self.fixture.plan(self.fixture.second, "a")
        self.fixture.plan(self.fixture.second, "b")

    def test_reserved_review_admits_after_budget_closes_and_keeps_queue_claims_open(self):
        self.limit(1)
        plan = self.fixture.plan(self.fixture.first, "a")
        with mock.patch.object(dispatch.Dispatcher, "run"):
            pump = dispatch.Dispatcher(self.db, None, self.base, self.root / "state", 6,
                self.owner, self.repo, lambda command: None, lane_id="a", generation=1,
                launch_workers=False, resume=True)
        self.addCleanup(pump.close_claims)
        self.fixture.finish(plan)
        pump.intake_state = self.cycle()
        self.assertEqual(pump.tick()["status"], "admission-closed")
        self.assertFalse(pump.closed)
        with closing(store.connect(self.db)) as db:
            from card_agent_workset_claim import scope
            self.assertIsNotNone(scope(db, self.owner, lane_id="a", generation=1))
            workset = db.execute("SELECT * FROM card_worksets WHERE source_id=?", (self.fixture.first["job_id"],)).fetchone()
            self.assertEqual(workset["status"], "admitted")
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (workset["implementation_job_id"],)).fetchone()[0], "queued")

    def test_attached_epoch_rejects_new_sources_but_collects_retained_review(self):
        plan = self.fixture.plan(self.fixture.first, "a")
        self.attach()
        with self.assertRaisesRegex(ValueError, "frozen epoch"):
            self.fixture.plan(self.fixture.second, "a")
        with self.assertRaisesRegex(ValueError, "frozen epoch"):
            batch.enqueue(self.db, [self.fixture.second["job_id"]], self.base, self.repo, **self.scope)
        self.fixture.finish(plan)
        result = self.cycle()
        self.assertEqual((result["status"], result["reason"]), ("admission-closed", "frozen epoch"))
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM card_worksets WHERE source_id=?", (self.fixture.first["job_id"],)).fetchone()[0], "admitted")
            self.assertIsNone(lanes.job_membership(db, self.fixture.second["job_id"]))

    def test_freeze_between_scan_and_enqueue_cannot_admit_a_new_source(self):
        original = batch.enqueue
        def attach_before_enqueue(*args, **kwargs):
            self.attach()
            return original(*args, **kwargs)
        with mock.patch.object(batch, "enqueue", side_effect=attach_before_enqueue):
            result = self.cycle()
        self.assertIn("frozen epoch", result["reason"])
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM card_worksets").fetchone()[0], 0)
        self.assertEqual(self.cycle()["status"], "admission-closed")

    def test_empty_exhausted_cohort_is_retained_once_and_does_not_mint_intake(self):
        with closing(store.connect(self.db)) as db, db:
            lanes.bind_jobs(db, "b", 1, [self.fixture.first["job_id"], self.fixture.second["job_id"]], self.owner, role="source")
        self.assertEqual(self.cycle()["status"], "cohort-exhausted")
        later = self.fixture.fixture.seed("later", "00000000-0000-4000-8000-000000000003")
        self.assertEqual(self.cycle()["status"], "cohort-exhausted")
        with self.assertRaisesRegex(ValueError, "admission closed"):
            self.fixture.plan(later, "a")
        controller = LaneEpoch(self.db, "a", 1, self.owner, self.repo, self.root / "epoch", {"prompt": "test"}, 4)
        self.assertEqual(controller.tick()["status"], "cohort-exhausted")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='lane-admission-closed'").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM card_worksets").fetchone()[0], 0)

    def test_global_capacity_wait_is_not_permanent_source_exhaustion(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE planner_policy SET epoch_candidate_limit=1,horizon_epochs=1")
        self.fixture.plan(self.fixture.second, "b")
        self.assertEqual(self.cycle()["status"], "waiting-intake-capacity")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='lane-admission-closed'").fetchone()[0], 0)

    def test_failed_cohort_implementation_cannot_become_an_unbounded_new_source(self):
        plan = self.fixture.plan(self.fixture.first, "a")
        self.fixture.finish(plan)
        job_id = self.fixture.admit(self.fixture.first, "a")["job_id"]
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='failed',failure_reason='spent editor' WHERE id=?", (job_id,))
            lanes.bind_jobs(db, "b", 1, [self.fixture.second["job_id"]], self.owner, role="source")
        self.assertEqual(self.cycle()["status"], "cohort-exhausted")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM card_worksets").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE kind='supervisor'").fetchone()[0], 1)
        with self.assertRaises(ValueError):
            fixtures.intake.enqueue(self.db, job_id, self.base, repo=self.repo, **self.scope)

    def test_peer_heartbeat_and_progress_do_not_prevent_empty_cohort_closure(self):
        with closing(store.connect(self.db)) as db, db:
            lanes.bind_jobs(db, "b", 1, [self.fixture.first["job_id"], self.fixture.second["job_id"]], self.owner, role="source")
        original = fixtures.intake.scan
        def peer_progress(*args, **kwargs):
            found = original(*args, **kwargs)
            with closing(store.connect(self.db)) as db, db:
                store.record_event(db, "lane", "b", "test-peer-progress", {})
                db.execute("UPDATE jobs SET updated_at='2099-01-01' WHERE id=?", (self.fixture.second["job_id"],))
                db.execute("UPDATE canary_runs SET completed_epochs=1,updated_at='2099-01-01'")
            return found
        with mock.patch.object(fixtures.intake, "scan", side_effect=peer_progress):
            self.assertEqual(self.cycle()["status"], "cohort-exhausted")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='lane-admission-closed'").fetchone()[0], 1)
        self.assertEqual(self.cycle()["status"], "cohort-exhausted")

    def race_empty_scan(self, change):
        original = fixtures.intake.scan
        def change_after_scan(*args, **kwargs):
            found = original(*args, **kwargs)
            change()
            return found
        with mock.patch.object(fixtures.intake, "scan", side_effect=change_after_scan):
            result = self.cycle()
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='lane-admission-closed'").fetchone()[0], 0)
        return result

    def hide_sources(self):
        with closing(store.connect(self.db)) as db, db:
            lanes.bind_jobs(db, "b", 1, [self.fixture.first["job_id"], self.fixture.second["job_id"]], self.owner, role="source")

    def test_new_eligible_source_during_scan_prevents_closure(self):
        with closing(store.connect(self.db)) as db, db:
            lanes.bind_jobs(db, "b", 1, [self.fixture.second["job_id"]], self.owner, role="source")
            db.execute("UPDATE jobs SET status='queued' WHERE id=?", (self.fixture.first["job_id"],))
        def source_finished():
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE jobs SET status='needs_review' WHERE id=?", (self.fixture.first["job_id"],))
        self.assertEqual(self.race_empty_scan(source_finished)["status"], "waiting-intake-capacity")
        self.assertIn("review_job_id", self.cycle())

    def test_ownership_release_during_scan_prevents_closure(self):
        first, second = self.fixture.first["job_id"], self.fixture.second["job_id"]
        oracle = "oracle:" + self.fixture.first["cards"][0]["oracle_id"]
        with closing(store.connect(self.db)) as db, db:
            lanes.bind_jobs(db, "b", 1, [second], self.owner, role="source")
            db.execute("UPDATE claims SET job_id=? WHERE claim_key=?", (second, oracle))
        def release_foreign_owner():
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE claims SET job_id=? WHERE claim_key=?", (first, oracle))
        self.assertEqual(self.race_empty_scan(release_foreign_owner)["status"], "waiting-intake-capacity")
        self.assertIn("review_job_id", self.cycle())

    def test_source_dependency_change_during_scan_prevents_closure(self):
        first, second = self.fixture.first["job_id"], self.fixture.second["job_id"]
        job = {**self.fixture.first, "dependencies": [second]}
        with closing(store.connect(self.db)) as db, db:
            lanes.bind_jobs(db, "b", 1, [second], self.owner, role="source")
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(job), first))
            db.execute("INSERT INTO dependencies VALUES(?,?)", (first, second))
            db.execute("UPDATE waves SET green_base=0 WHERE id=(SELECT wave_id FROM jobs WHERE id=?)", (first,))
        def investigation_completed():
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE jobs SET kind='investigation',status='investigated' WHERE id=?", (second,))
        self.assertEqual(self.race_empty_scan(investigation_completed)["status"], "waiting-intake-capacity")
        # The source remains ineligible until its exact source wave is green.
        self.assertEqual(self.cycle()["status"], "cohort-exhausted")

    def test_source_wave_becomes_eligible_during_scan_without_holding_writer(self):
        first, second = self.fixture.first["job_id"], self.fixture.second["job_id"]
        with closing(store.connect(self.db)) as db, db:
            lanes.bind_jobs(db, "b", 1, [second], self.owner, role="source")
            db.execute("UPDATE waves SET green_base=0 WHERE id=(SELECT wave_id FROM jobs WHERE id=?)", (first,))
        def green_source_wave():
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE waves SET green_base=1 WHERE id=(SELECT wave_id FROM jobs WHERE id=?)", (first,))
        self.assertEqual(self.race_empty_scan(green_source_wave)["status"], "waiting-intake-capacity")
        self.assertIn("review_job_id", self.cycle())

    def test_same_lane_review_admission_during_scan_prevents_closure(self):
        # This source retains an older tooling decision, so the existing
        # checked reopening API permits its one policy-bound reassessment.
        import card_agent_workset_evidence as evidence
        with mock.patch.object(evidence, "VERSION", "old-test-tooling"):
            plan = self.fixture.plan(self.fixture.first, "a")
        self.fixture.finish(plan, self.fixture.fixture.result(plan, "park"))
        fixtures.intake.collect(self.db, self.fixture.first["job_id"], self.repo, **self.scope)
        with closing(store.connect(self.db)) as db, db:
            lanes.bind_jobs(db, "b", 1, [self.fixture.second["job_id"]], self.owner, role="source")
        def reviewed_reopen():
            fixtures.intake.enqueue(self.db, self.fixture.first["job_id"], self.base, repo=self.repo,
                                   reopen_reason="One retained reassessment before closure", **self.scope)
        self.assertEqual(self.race_empty_scan(reviewed_reopen)["status"], "waiting-intake-capacity")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(batch.pending(db, lane_id="a", generation=1), 1)
        self.assertEqual(self.cycle()["status"], "waiting-intake-review")

    def test_budget_and_freeze_changes_during_scan_prevent_closure(self):
        self.hide_sources()
        self.assertEqual(self.race_empty_scan(lambda: self.limit(2))["status"], "waiting-intake-capacity")
        self.assertEqual(self.race_empty_scan(self.attach)["status"], "waiting-intake-capacity")
        self.assertEqual(self.cycle()["reason"], "frozen epoch")

    def test_authority_pause_during_scan_prevents_closure(self):
        self.hide_sources()
        def pause():
            store.set_leasing_paused(self.db, True, "operator emergency pause")
        with self.assertRaisesRegex(ValueError, "pause"):
            self.race_empty_scan(pause)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='lane-admission-closed'").fetchone()[0], 0)

    def test_oversized_blocked_source_does_not_keep_an_underfull_cohort_open(self):
        self.limit(1)
        # Source discovery can return a retained status without its cards.
        # Resolve the immutable card membership instead of treating it as fit.
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO job_cards(job_id,oracle_id,set_code) SELECT ?,oracle_id,set_code FROM job_cards WHERE job_id=?",
                       (self.fixture.second["job_id"], self.fixture.first["job_id"]))
        found = [{"source_id": self.fixture.second["job_id"], "status": "owner-conflict"}]
        with mock.patch.object(fixtures.intake, "scan", return_value=found):
            self.assertEqual(self.cycle()["status"], "cohort-exhausted")


if __name__ == "__main__":
    unittest.main()
