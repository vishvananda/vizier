from contextlib import closing
import json
import time
import unittest
from unittest import mock

import card_agent_store as store
import card_agent_workset_claim as claims
import card_agent_workset_interruption as recovery
import card_agent_workset_dispatch as dispatch
import test_card_agent_workset_dispatch as fixtures


class InterruptedWorksetTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.DispatchTests()
        self.addCleanup(self.fixture.doCleanups)
        self.fixture.setUp()
        self.db, self.root = self.fixture.db, self.fixture.root
        self.job_id = self.fixture.admitted()
        self.fixture.activate()
        self.phase = self.fixture.phase()
        self.job = self.fixture.claim("cancelled-editor")
        store.start_attempt(self.db, self.job_id, "cancelled-editor", "cancelled-attempt",
                            kind=self.job["job_kind"], base_commit=self.job["base_ref"])
        with closing(store.connect(self.db)) as db, db:
            store.update_attempt_in_transaction(db, "cancelled-attempt", "editing", {"stage": "editing"})
            store.fail_attempt_if_live(db, "cancelled-attempt", "job lease released by operator")
            db.execute("UPDATE jobs SET status='queued',worker=NULL,lease_expires_at=NULL WHERE id=?", (self.job_id,))
            stamp = store.now()
            reason = "epoch repair requires owner action: blocked repair"
            report = self.root / "failed-run.json"
            report.write_text(json.dumps({"canary_id": self.fixture.owner, "status": "failed",
                                          "reason": reason, "manual_interventions": 0}))
            checksum = store.register_artifact(db, report, "application/json")
            db.execute("UPDATE canary_runs SET status='failed',failure_reason=?,report_digest=?,finished_at=? WHERE id=?",
                       (reason, checksum, stamp, self.fixture.owner))
            store.release_lease_authority(db, self.fixture.owner)
        store.set_leasing_paused(self.db, True, "stopped failed run")

    def restart(self):
        with closing(store.connect(self.db)) as db, db:
            store.acquire_lease_authority(db, self.fixture.owner)
            db.execute("UPDATE canary_runs SET status='running' WHERE id=?", (self.fixture.owner,))
        store.set_leasing_paused(self.db, False, "resume test")

    def test_exact_interruption_retries_once_preserving_attempt_and_counters(self):
        with closing(store.connect(self.db)) as db:
            before = dict(db.execute("SELECT * FROM attempts WHERE id='cancelled-attempt'").fetchone())
            counter = db.execute("SELECT automatic_edit_retries FROM jobs WHERE id=?", (self.job_id,)).fetchone()[0]
        self.assertEqual(recovery.restore(self.db, self.fixture.owner), [self.job_id])
        self.assertEqual(recovery.restore(self.db, self.fixture.owner), [])
        with closing(store.connect(self.db)) as db:
            self.assertTrue(recovery.retry_ready(db, self.job_id))
            self.assertEqual(dict(db.execute("SELECT * FROM attempts WHERE id='cancelled-attempt'").fetchone()), before)
            self.assertEqual(db.execute("SELECT automatic_edit_retries FROM jobs WHERE id=?", (self.job_id,)).fetchone()[0], counter)
        self.restart()
        resumed = self.fixture.claim("resumed-editor")
        self.assertEqual(resumed["job_id"], self.job_id)
        store.start_attempt(self.db, self.job_id, "resumed-editor", "resumed-attempt",
                            kind=resumed["job_kind"], base_commit=resumed["base_ref"])
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='queued',worker=NULL WHERE id=?", (self.job_id,))
            self.assertFalse(recovery.retry_ready(db, self.job_id))
            self.assertFalse(claims.ready(db, db.execute("SELECT * FROM jobs WHERE id=?", (self.job_id,)).fetchone(), self.fixture.owner))

    def test_semantic_failure_or_unrelated_operator_stop_is_not_retryable(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE attempts SET state_json=? WHERE id='cancelled-attempt'",
                       (json.dumps({"reason": "actual editor timeout"}),))
        self.assertEqual(recovery.restore(self.db, self.fixture.owner), [])
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE attempts SET state_json=? WHERE id='cancelled-attempt'",
                       (json.dumps({"reason": "job lease released by operator"}),))
            db.execute("UPDATE canary_runs SET failure_reason='operator stopped queue' WHERE id=?", (self.fixture.owner,))
        self.assertEqual(recovery.restore(self.db, self.fixture.owner), [])

    def test_changed_assignment_cannot_reuse_interruption_authority(self):
        recovery.restore(self.db, self.fixture.owner)
        with closing(store.connect(self.db)) as db, db:
            changed = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (self.job_id,)).fetchone()[0])
            changed["contract_spec"] += " Unauthorized change."
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (json.dumps(changed), self.job_id))
            self.assertFalse(recovery.retry_ready(db, self.job_id))

    def test_refill_does_not_park_an_authorized_resume(self):
        recovery.restore(self.db, self.fixture.owner)
        self.restart()
        from card_agent_workset_refill import cycle
        cycle(self.db, self.fixture.base, self.fixture.repo, self.root / "receipts", owner=self.fixture.owner)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.job_id,)).fetchone()[0], "queued")
            self.assertTrue(recovery.retry_ready(db, self.job_id))

    def reopen_setup(self):
        recovery.restore(self.db, self.fixture.owner)
        self.restart()
        with closing(store.connect(self.db)) as db, db:
            store.record_event(db, "canary", self.fixture.owner, "workset-dispatch-closed",
                               {"started_event": self.phase})

    def test_unspent_retry_survives_dispatch_close_and_reopen(self):
        self.reopen_setup()
        with closing(store.connect(self.db)) as db:
            original = dict(db.execute("SELECT * FROM attempts WHERE id='cancelled-attempt'").fetchone())
            retries = db.execute("SELECT automatic_edit_retries FROM jobs WHERE id=?", (self.job_id,)).fetchone()[0]
        with mock.patch.object(dispatch.Dispatcher, "launch"):
            with self.fixture.context() as pump:
                pump.drain(time.monotonic() + 5)
            with closing(store.connect(self.db)) as db:
                self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.job_id,)).fetchone()[0], "blocked-base")
                self.assertFalse(recovery.retry_ready(db, self.job_id))
            with self.fixture.context():
                with closing(store.connect(self.db)) as db:
                    self.assertTrue(recovery.retry_ready(db, self.job_id))
                    self.assertEqual(db.execute("SELECT status FROM card_worksets WHERE implementation_job_id=?", (self.job_id,)).fetchone()[0], "admitted")
                claimed = self.fixture.claim("after-reopen")
                self.assertEqual(claimed["job_id"], self.job_id)
                with closing(store.connect(self.db)) as db, db:
                    db.execute("UPDATE jobs SET status='candidate-unverified',worker=NULL WHERE id=?", (self.job_id,))
        with closing(store.connect(self.db)) as db:
            self.assertEqual(dict(db.execute("SELECT * FROM attempts WHERE id='cancelled-attempt'").fetchone()), original)
            self.assertEqual(db.execute("SELECT automatic_edit_retries FROM jobs WHERE id=?", (self.job_id,)).fetchone()[0], retries)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='terminal-retry-authorized'").fetchone()[0], 1)

    def test_started_retry_is_never_revived_on_reopen(self):
        self.reopen_setup()
        with mock.patch.object(dispatch.Dispatcher, "run"):
            with self.fixture.context():
                self.fixture.claim("retry-editor")
                store.start_attempt(self.db, self.job_id, "retry-editor", "spent-retry",
                                    kind=self.job["job_kind"], base_commit=self.job["base_ref"])
                with closing(store.connect(self.db)) as db, db:
                    store.fail_attempt_if_live(db, "spent-retry", "job lease released by operator")
                    db.execute("UPDATE jobs SET status='queued',worker=NULL,lease_expires_at=NULL WHERE id=?", (self.job_id,))
            with self.fixture.context():
                self.assertIsNone(self.fixture.claim("not-another-retry"))
                with closing(store.connect(self.db)) as db:
                    self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.job_id,)).fetchone()[0], "blocked-base")
                    self.assertFalse(recovery.retry_authorized(db, self.job_id))
                    self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE job_id=?", (self.job_id,)).fetchone()[0], 2)

    def test_reopen_requires_exact_deferral_base_and_cancellation(self):
        self.reopen_setup()
        with closing(store.connect(self.db)) as db:
            original_state = db.execute("SELECT state_json FROM attempts WHERE id='cancelled-attempt'").fetchone()[0]
        mutations = (
            ("other wait reason", "UPDATE jobs SET failure_reason='Unrelated blocked state' WHERE id=?", (self.job_id,)),
            ("different base", "UPDATE card_worksets SET base_commit=? WHERE implementation_job_id=?", ("f" * 40, self.job_id)),
            ("not coordinator cancellation", "UPDATE attempts SET state_json=? WHERE id='cancelled-attempt'",
             (json.dumps({"reason": "editor failure"}),)),
        )
        with mock.patch.object(dispatch.Dispatcher, "run"):
            for label, statement, arguments in mutations:
                with self.subTest(label=label):
                    with closing(store.connect(self.db)) as db, db:
                        db.execute("UPDATE jobs SET status='blocked-base',failure_reason=? WHERE id=?", (dispatch.DEFERRED, self.job_id))
                        db.execute("UPDATE card_worksets SET base_commit=? WHERE implementation_job_id=?", (self.fixture.base, self.job_id))
                        db.execute("UPDATE attempts SET state_json=? WHERE id='cancelled-attempt'", (original_state,))
                        db.execute(statement, arguments)
                    with self.fixture.context():
                        self.assertIsNone(self.fixture.claim("invalid-reopen"))
                        with closing(store.connect(self.db)) as db:
                            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.job_id,)).fetchone()[0], "blocked-base")

    def test_retry_issues_retained_unverified_draft(self):
        import card_agent_draft as draft
        import subprocess
        from card_agent_draft_queue import retained_draft_continuation
        draft_repo = self.root / "draft-worktree"
        subprocess.run(("git", "worktree", "add", "--quiet", "--detach", str(draft_repo), self.job["base_ref"]),
                       cwd=self.fixture.repo, check=True)
        changed = draft_repo / self.job["path_grant"]["exact"][0]
        changed.parent.mkdir(parents=True, exist_ok=True)
        changed.write_text("Retained unverified fixture edit.\n")
        snapshot = draft.snapshot(draft_repo, self.job)
        checkpoint = {"contract": draft.CONTRACT, "schema_version": 1, "verification": "unverified",
                      **snapshot, "attempt_id": "cancelled-attempt", "parent": None,
                      "executor_provenance": {"workflow_commit": self.job["base_ref"]},
                      "notes": {key: None for key in ("result", "state", "tool_state", "log")}}
        path = self.root / "retained-draft.json"
        draft.write_json(path, checkpoint)
        with closing(store.connect(self.db)) as db, db:
            checksum = store.register_artifact(db, path, draft.MEDIA_TYPE)
            store.record_event(db, "attempt", "cancelled-attempt", "draft-retained", {
                "digest": checksum, "binding": draft.job_binding(self.job),
            })
        recovery.restore(self.db, self.fixture.owner)
        self.restart()
        self.fixture.claim("resumed-editor")
        store.start_attempt(self.db, self.job_id, "resumed-editor", "resumed-attempt",
                            kind=self.job["job_kind"], base_commit=self.job["base_ref"])
        envelope = retained_draft_continuation(self.db, self.job_id, "resumed-editor", "resumed-attempt")
        authorization, actual = draft.validate_continuation(envelope, self.job, "resumed-attempt")
        self.assertEqual(actual, checkpoint)
        self.assertEqual(authorization["parent_attempt_id"], "cancelled-attempt")
        self.assertEqual(authorization["authorization"]["reason"], recovery.REASON)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM candidates WHERE job_id=?", (self.job_id,)).fetchone()[0], 0)


if __name__ == "__main__":
    unittest.main()
