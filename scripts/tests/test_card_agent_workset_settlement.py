"""Terminal editor uploads release shared owners, never Oracle/source budgets."""

from contextlib import closing
import copy
import json
from pathlib import Path
import sqlite3
import subprocess
import sys
import unittest
from unittest import mock

from test_card_agent_store import coordinator
import test_card_agent_foundation_admission as fixtures
import card_agent_foundation_intake as fresh
import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_workset_batch as batch
import card_agent_workset_claim as claims
import card_agent_workset_refill as refill
import card_agent_workset_settlement as settlement


class WorksetSettlementTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.FoundationAdmissionTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        for key in ("db", "repo", "root", "base", "owner", "source", "second"):
            setattr(self, key, getattr(self.fixture, key))
        self.foundation = self.fixture.fixture
        self.scope = dict(owner=self.owner, base=self.base, lane_id="a", generation=1)
        # This fixture starts with a candidate; model a never-candidate source
        # before any source review/admission is created. No retained receipt is edited.
        with closing(store.connect(self.db)) as db, db:
            for table in ("candidate_dependencies", "candidate_sources", "candidate_paths", "candidate_lifecycle", "validations"):
                db.execute(f"DELETE FROM {table} WHERE candidate_id IN (SELECT id FROM candidates WHERE job_id=?)", (self.source["job_id"],))
            db.execute("DELETE FROM candidates WHERE job_id=?", (self.source["job_id"],))
            db.execute("UPDATE jobs SET candidate_json=NULL,verification_json=NULL WHERE id=?", (self.source["job_id"],))
        self.plan, self.receipt_path = self.fixture.planned()
        self.job_id = self.fixture.admit(self.plan)["job_id"]
        self.foundation.open_dispatch()
        self.job = coordinator.claim_job(self.db, "editor", None, 300, authority=self.owner,
            execution_profile="astra-implement", job_ids=[self.job_id], base_commit=self.base,
            lane_id="a", generation=1)
        self.assertIsNotNone(self.job)
        store.start_attempt(self.db, self.job_id, "editor", "terminal-attempt", kind=self.job["job_kind"], base_commit=self.base)
        result = {"contract": "card-edit-result-v1", "schema_version": 1, "job_id": self.job_id,
            "decision": "needs_review", "summary": "No patch created; invocation owner is outside the exact grant.",
            "reason": "The missing owner must be reviewed, not edited outside the grant.", "commit_message": "",
            "case_ids": [], "test_filters": [], "changed_semantics": [], "changed_serialization": [],
            "remaining_clauses": ["The assigned card remains unimplemented."]}
        result_path = self.root / "terminal-result.json"
        result_path.write_text(json.dumps(result))
        coordinator.finish_job(self.db, self.job_id, "editor", result_path, attempt_id="terminal-attempt",
            attempt_state={"schema_version": 1, "stage": "needs_review", "result": result, "worktree_retained": False})
        refill.park(self.db, self.source["job_id"], "Informed recovery finished without a candidate", **self.scope)

    def prepare(self, **scope):
        return settlement.prepare(self.db, self.source["job_id"], **(scope or self.scope))

    def history(self):
        with closing(store.connect(self.db)) as db:
            return {table: [tuple(row) for row in db.execute(f"SELECT * FROM {table} ORDER BY rowid")] for table in
                ("jobs", "attempts", "candidates", "validations", "card_worksets", "job_supersessions", "lane_jobs",
                 "canary_runs", "pipeline_lanes", "job_cards", "job_planning", "capability_revisions")}

    def test_maintenance_settlement_preserves_history_pauses_and_peer_attempt(self):
        peer_id = self.second["job_id"]
        with closing(store.connect(self.db)) as db, db:
            lanes.bind_jobs(db, "b", 1, [peer_id], self.owner, role="source")
            db.execute("UPDATE jobs SET status='leased',worker='peer',lease_expires_at=? WHERE id=?", ("2099-01-01", peer_id))
            stamp = store.now()
            db.execute("INSERT INTO attempts VALUES('peer-attempt',?,1,'parsed-consumer','editing','peer',?,'{}',?,?,NULL)",
                       (peer_id, self.base, stamp, stamp))
            lanes.pause_lane(db, "a", 1, "hold while B publishes", self.owner)
        store.set_leasing_paused(self.db, True, "controlled workflow upgrade")
        before, receipt = self.history(), self.receipt_path.read_bytes()
        with closing(store.connect(self.db)) as db:
            reserved = batch.lane_cohort(db, "a", 1)["reserved_cards"]
        value = self.prepare()
        self.assertGreater(settlement.apply(self.db, value)["released_claims"], 0)
        self.assertEqual(settlement.apply(self.db, value)["status"], "already-settled")
        self.assertEqual(self.prepare(), value)
        self.assertEqual(self.history(), before)
        self.assertEqual(self.receipt_path.read_bytes(), receipt)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(batch.lane_cohort(db, "a", 1)["reserved_cards"], reserved)
            self.assertEqual({row[0] for row in db.execute("SELECT claim_kind FROM claims WHERE job_id=?", (self.job_id,))}, {"oracle"})
            self.assertFalse(claims.ready(db, db.execute("SELECT * FROM jobs WHERE id=?", (self.job_id,)).fetchone(), self.owner))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type=?", (settlement.EVENT,)).fetchone()[0], 1)

    def test_refill_settles_old_park_then_reviews_only_a_distinct_source(self):
        other = self.foundation.foundation(self.second)
        with self.assertRaisesRegex(ValueError, "terminal park"):
            self.foundation.enqueue(other)
        before = self.receipt_path.read_bytes()
        outcome = self.fixture.cycle()
        self.assertEqual(outcome["status"], "admitting")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(len(fresh.records(db)), 2)
            self.assertEqual(batch.lane_cohort(db, "a", 1)["reserved_cards"], 2)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE job_id=?", (self.job_id,)).fetchone()[0], 1)
            row = db.execute("SELECT job_json,result_json FROM jobs WHERE id=?", (self.plan["job_id"],)).fetchone()
            self.assertEqual(json.loads(row[1])["result"]["decision"], "planned")
        self.assertEqual(self.receipt_path.read_bytes(), before)
        with self.assertRaises(ValueError):
            self.foundation.enqueue()  # Settled source keeps its one decision and Oracle charge.
        alias = copy.deepcopy(self.source)
        alias["job_id"] = "same-oracle-new-source"
        with self.assertRaises(sqlite3.IntegrityError), closing(store.connect(self.db)) as db, db:
            coordinator.insert_job(db, "fem-wave", alias)
        self.assertEqual(coordinator.claim_job(self.db, "another-editor", None, 300, authority=self.owner,
            job_ids=[self.job_id], execution_profile="astra-implement",
            lane_id="a", generation=1), None)

    def test_candidate_history_live_ownership_and_missing_upload_cannot_settle(self):
        statements = [
            ("UPDATE attempts SET stage='editing',finished_at=NULL WHERE id='terminal-attempt'", ()),
            ("UPDATE jobs SET worker='still-owned' WHERE id=?", (self.job_id,)),
            ("UPDATE jobs SET status='failed',failure_reason='operational:storage' WHERE id=?", (self.job_id,)),
            ("INSERT INTO dependencies VALUES(?,?)", (self.second["job_id"], self.job_id)),
            ("INSERT INTO owner_reservations(claim_key,owner,reason,created_at,updated_at) VALUES('path:retained',?,'live owner',?,?)",
             (self.job_id, store.now(), store.now())),
            ("UPDATE events SET payload_json='{}' WHERE entity_id=? AND event_type='job-finished'", (self.job_id,)),
            ("UPDATE candidates SET job_id=? WHERE job_id=?", (self.job_id, self.second["job_id"])),
        ]
        for sql, args in statements:
            with self.subTest(sql=sql), closing(store.connect(self.db)) as db:
                db.execute("BEGIN")
                db.execute(sql, args)
                with self.assertRaises(ValueError):
                    settlement.boundary(db, self.source["job_id"], **self.scope)
                db.rollback()
        with closing(store.connect(self.db)) as db:
            self.assertFalse(db.execute("SELECT 1 FROM events WHERE event_type=?", (settlement.EVENT,)).fetchone())

    def test_claim_boundary_race_and_injected_audit_failure_roll_back_every_release(self):
        value = self.prepare()
        original = settlement.prepare
        def race(*args, **kwargs):
            checked = original(*args, **kwargs)
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE jobs SET failure_reason='late retained state' WHERE id=?", (self.job_id,))
            return checked
        with mock.patch.object(settlement, "prepare", side_effect=race), self.assertRaisesRegex(ValueError, "during preparation"):
            settlement.apply(self.db, value)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET failure_reason=NULL WHERE id=?", (self.job_id,))
            before = list(db.execute("SELECT * FROM claims ORDER BY claim_key"))
        with mock.patch.object(store, "record_event", side_effect=RuntimeError("audit unavailable")), self.assertRaises(RuntimeError):
            settlement.apply(self.db, value)
        with closing(store.connect(self.db)) as db:
            self.assertEqual([tuple(row) for row in db.execute("SELECT * FROM claims ORDER BY claim_key")], [tuple(row) for row in before])
        self.assertEqual(settlement.apply(self.db, value)["status"], "settled")

    def test_scope_admission_and_tombstone_changes_fail_closed(self):
        for change in ({"lane_id": "b"}, {"generation": 2}, {"owner": "other"}, {"base": "0" * 40}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                self.prepare(**{**self.scope, **change})
        value = self.prepare()
        settlement.apply(self.db, value)
        with closing(store.connect(self.db)) as db, db:
            db.execute("DELETE FROM claims WHERE job_id=?", (self.job_id,))
        with self.assertRaisesRegex(ValueError, "tombstones"):
            self.prepare()
        with self.assertRaises(ValueError):
            self.foundation.enqueue(self.foundation.foundation(self.second))

    def test_parent_card_budget_stays_spent_under_pause(self):
        self.fixture.limit(1)
        with closing(store.connect(self.db)) as db, db:
            lanes.pause_lane(db, "a", 1, "maintenance", self.owner)
        store.set_leasing_paused(self.db, True, "maintenance")
        manifest = self.prepare()
        self.assertEqual(settlement.apply(self.db, manifest)["status"], "settled")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(batch.lane_cohort(db, "a", 1)["reserved_cards"], 1)
            self.assertEqual(batch.card_capacity(db, lane_id="a", generation=1), 0)
            self.assertTrue(store.leasing_paused(db))
            self.assertEqual(lanes.lane(db, "a")["pause_reason"], "maintenance")


if __name__ == "__main__":
    unittest.main()
