"""Real queue transitions keep retained edits separate from validation credit."""

from contextlib import closing
import base64
import hashlib
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

from test_card_agent_store import coordinator, parsed_job, store
from test_card_agent_workflow import investigation_job, investigation_result
import card_agent_draft as draft
import card_agent_draft_queue as queue


class DraftQueueTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.repo = self.root / "repo"
        self.repo.mkdir()
        self.job = parsed_job()
        self.relative = self.job["path_grant"]["exact"][0]
        self.fixture = self.repo / self.relative
        self.fixture.parent.mkdir(parents=True)
        self.fixture.write_text("original case\n")
        self.git("init", "-q")
        self.git("config", "user.name", "Draft Queue Test")
        self.git("config", "user.email", "draft-queue@example.invalid")
        self.git("add", ".")
        self.git("commit", "-qm", "Fixture base")
        self.job["base_ref"] = self.git("rev-parse", "HEAD").strip()
        self.database = self.root / "queue.sqlite"
        with closing(store.connect(self.database)) as db, db:
            store.create_schema(db)
            db.execute("INSERT INTO waves(id,set_code,base_commit,green_base,created_at) VALUES('wave','DRK',?,1,?)",
                       (self.job["base_ref"], store.now()))
            coordinator.insert_job(db, "wave", self.job)
        self.lease("worker-parent", "attempt-parent")
        self.fixture.write_text("retained incomplete case\n")
        snapshot = draft.snapshot(self.repo, self.job)
        self.checkpoint = {"contract": draft.CONTRACT, "schema_version": 1, "verification": "unverified",
                           **snapshot, "attempt_id": "attempt-parent", "parent": None,
                           "executor_provenance": {"workflow_commit": self.job["base_ref"]},
                           "notes": {key: None for key in ("result", "state", "tool_state", "log")}}
        self.checkpoint_path = self.root / "draft-checkpoint.json"
        self.checkpoint_digest = draft.write_json(self.checkpoint_path, self.checkpoint)
        self.metadata = {"path": str(self.checkpoint_path), "sha256": self.checkpoint_digest}
        self.result = {"contract": "card-edit-result-v1", "schema_version": 1, "job_id": self.job["job_id"],
                       "decision": "needs_review", "summary": "Retain the incomplete case", "reason": "Fixture still fails",
                       "case_ids": [], "test_filters": [], "changed_semantics": [], "changed_serialization": [],
                       "remaining_clauses": [], "commit_message": ""}

    def git(self, *args):
        return subprocess.check_output(("git", *args), cwd=self.repo, text=True)

    def lease(self, worker, attempt):
        job = coordinator.claim_job(self.database, worker, None, 300)
        self.assertIsNotNone(job)
        store.start_attempt(self.database, self.job["job_id"], worker, attempt,
                            kind=job["job_kind"], base_commit=job["base_ref"])

    def finish(self, *, retain=True, worker="worker-parent", attempt="attempt-parent", result=None):
        result = result or self.result
        path = self.root / f"{attempt}-result.json"
        path.write_text(json.dumps(result))
        state = {"stage": result["decision"], "schema_version": 1}
        if retain:
            state["draft_checkpoint"] = self.metadata
        coordinator.finish_job(self.database, self.job["job_id"], worker, path,
                               attempt_id=attempt, attempt_state=state)

    def authorize_and_lease(self):
        store.set_leasing_paused(self.database, True, "authorize one exact retry")
        coordinator.retry_terminal(self.database, self.job["job_id"], "Continue the retained fixture")
        store.set_leasing_paused(self.database, False, "run the authorized retry")
        self.lease("worker-retry", "attempt-retry")

    def continuation(self, worker="worker-retry", attempt="attempt-retry"):
        return coordinator.retained_draft_continuation(self.database, self.job["job_id"], worker, attempt)

    def events(self, kind):
        with closing(store.connect(self.database)) as db:
            return [json.loads(row[0]) for row in db.execute(
                "SELECT payload_json FROM events WHERE event_type=? ORDER BY id", (kind,))]

    def test_terminal_finish_retry_and_restore_preserve_history_without_validation_credit(self):
        self.finish()
        with closing(store.connect(self.database)) as db:
            before = dict(db.execute("SELECT * FROM attempts WHERE id='attempt-parent'").fetchone())
            self.assertEqual(db.execute("SELECT status FROM jobs").fetchone()[0], "needs_review")
            self.assertEqual(db.execute("SELECT media_type FROM artifacts WHERE digest=?",
                                        (self.checkpoint_digest,)).fetchone()[0], draft.MEDIA_TYPE)
        self.authorize_and_lease()
        envelope = self.continuation()
        authorization, checkpoint = draft.validate_continuation(envelope, self.job, "attempt-retry")
        self.assertEqual(checkpoint, self.checkpoint)
        self.assertEqual(authorization["parent_attempt_id"], "attempt-parent")
        retry_root = self.root / "retry"
        self.git("worktree", "add", "--quiet", "--detach", str(retry_root), self.job["base_ref"])
        paths = {"worktree": retry_root, "continuation": self.root / "continuation.json",
                 "continuation_notes": self.root / "notes.json"}
        draft.restore(paths, {**self.job, "base_commit": self.job["base_ref"], "attempt_id": "attempt-retry"}, envelope)
        self.assertEqual((retry_root / self.relative).read_text(), "retained incomplete case\n")
        self.assertFalse((self.root / "candidate.json").exists())
        with closing(store.connect(self.database)) as db:
            self.assertEqual(dict(db.execute("SELECT * FROM attempts WHERE id='attempt-parent'").fetchone()), before)
            self.assertEqual(db.execute("SELECT status FROM jobs").fetchone()[0], "leased")
            self.assertEqual(db.execute("SELECT COUNT(*) FROM candidates").fetchone()[0], 0)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM validations").fetchone()[0], 0)
            self.assertEqual(db.execute("SELECT automatic_edit_retries FROM jobs").fetchone()[0], 0)
        approval = self.events("terminal-retry-authorized")[0]
        self.assertEqual(json.loads(approval["prior_job"]["result_json"]), self.result)
        completed = {**self.result, "decision": "completed", "reason": "", "summary": "Ready for validation",
                     "case_ids": self.job["evidence"]["set_cases"], "commit_message": "Complete the retained fixture"}
        path = self.root / "completed.json"
        path.write_text(json.dumps(completed))
        with self.assertRaisesRegex(ValueError, "immutable candidate"):
            coordinator.finish_job(self.database, self.job["job_id"], "worker-retry", path,
                                   attempt_id="attempt-retry", attempt_state={"stage": "candidate"})

    def test_registration_and_same_attempt_issuance_are_idempotent(self):
        request = {"worker": "worker-parent", "attempt_id": "attempt-parent", "draft_checkpoint": self.metadata}
        with closing(store.connect(self.database)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            first = queue.register_terminal_draft(db, request, self.job, self.result)
            self.assertEqual(queue.register_terminal_draft(db, request, self.job, self.result), first)
        self.finish()
        self.assertEqual(len(self.events("draft-retained")), 1)
        self.authorize_and_lease()
        self.assertEqual(self.continuation(), self.continuation())
        self.assertEqual(len(self.events("draft-continuation-issued")), 1)

    def test_one_attempt_cannot_replace_its_registered_draft(self):
        coordinator.retain_failed_draft(self.database, self.job["job_id"], "worker-parent",
                                        "attempt-parent", self.checkpoint_path)
        log = self.root / "later.log"
        log.write_text("different checkpoint diagnostics\n")
        self.checkpoint["notes"]["log"] = draft.note(log)
        draft.write_json(self.checkpoint_path, self.checkpoint)
        with self.assertRaisesRegex(ValueError, "different draft"):
            coordinator.retain_failed_draft(self.database, self.job["job_id"], "worker-parent",
                                            "attempt-parent", self.checkpoint_path)
        self.assertEqual(len(self.events("draft-retained")), 1)

    def test_bridge_transport_rewrites_only_the_checkpoint_location(self):
        from test_card_agent_astra import bridge
        lease = {"job_id": self.job["job_id"], "worker": "worker-parent", "attempt_id": "attempt-parent"}
        artifacts = self.root / "received"
        state = {"stage": "needs_review", "draft_checkpoint": {**self.metadata, "path": "/mac-only/draft-checkpoint.json"}}
        for name, value in (("draft-checkpoint.json", self.checkpoint), ("result.json", self.result), ("state.json", state)):
            data = draft.encode(value)
            bridge.dispatch(self.database, artifacts, {"operation": "put", **lease, "name": name,
                                                       "data": base64.b64encode(data).decode(),
                                                       "sha256": hashlib.sha256(data).hexdigest()})
        bridge.dispatch(self.database, artifacts, {"operation": "finish", **lease})
        self.authorize_and_lease()
        self.assertEqual(draft.validate_continuation(self.continuation(), self.job, "attempt-retry")[1], self.checkpoint)
        with closing(store.connect(self.database)) as db:
            uri = db.execute("SELECT uri FROM artifacts WHERE digest=?", (self.checkpoint_digest,)).fetchone()[0]
            self.assertEqual(Path(uri), (artifacts / "attempt-parent/draft-checkpoint.json").resolve())

    def test_no_authorization_or_no_retained_artifact_returns_no_continuation(self):
        self.assertIsNone(self.continuation("worker-parent", "attempt-parent"))
        self.finish(retain=False)
        self.authorize_and_lease()
        self.assertIsNone(self.continuation())
        self.assertEqual(self.events("draft-continuation-issued"), [])

    def test_authorized_investigation_retry_remains_a_no_draft_handoff(self):
        self.database = self.root / "investigation.sqlite"
        self.job = {**investigation_job(), "base_ref": self.job["base_ref"]}
        self.result = {**investigation_result(), "decision": "needs_review", "proposed_changed_paths": []}
        with closing(store.connect(self.database)) as db, db:
            store.create_schema(db)
            db.execute("INSERT INTO waves(id,set_code,base_commit,green_base,created_at) VALUES('wave','DRK',?,1,?)",
                       (self.job["base_ref"], store.now()))
            coordinator.insert_job(db, "wave", self.job)
        self.lease("worker-parent", "attempt-parent")
        self.finish(retain=False)
        self.authorize_and_lease()
        self.assertIsNone(self.continuation())
        self.assertEqual(self.events("draft-continuation-issued"), [])

    def test_changed_artifact_is_rejected_before_issuance(self):
        self.finish()
        self.authorize_and_lease()
        self.checkpoint_path.write_bytes(self.checkpoint_path.read_bytes() + b" ")
        with self.assertRaisesRegex(ValueError, "corrupt"):
            self.continuation()
        self.assertEqual(self.events("draft-continuation-issued"), [])

    def test_changed_base_job_or_exact_grant_is_rejected(self):
        self.finish()
        self.authorize_and_lease()
        variants = [{**self.job, "base_ref": "b" * 40},
                    {**self.job, "contract_spec": "Changed semantic assignment"},
                    {**self.job, "path_grant": {**self.job["path_grant"],
                                              "exact": [*self.job["path_grant"]["exact"], "compliance/cases/sets/DRK/extra.mtg"]}}]
        for changed in variants:
            with self.subTest(changed=changed):
                with closing(store.connect(self.database)) as db, db:
                    db.execute("UPDATE jobs SET job_json=? WHERE id=?", (json.dumps(changed), self.job["job_id"]))
                with self.assertRaisesRegex(ValueError, "authorized assignment"):
                    self.continuation()
        self.assertEqual(self.events("draft-continuation-issued"), [])

    def test_wrong_worker_attempt_and_expired_lease_cannot_receive_or_attach_drafts(self):
        self.finish()
        self.authorize_and_lease()
        for worker, attempt in (("other-worker", "attempt-retry"), ("worker-retry", "attempt-parent")):
            with self.subTest(worker=worker, attempt=attempt), self.assertRaisesRegex(ValueError, "own"):
                self.continuation(worker, attempt)
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET lease_expires_at='2000-01-01T00:00:00+00:00'")
        with self.assertRaisesRegex(ValueError, "expired"):
            self.continuation()
        with self.assertRaisesRegex(ValueError, "expired"):
            coordinator.retain_failed_draft(self.database, self.job["job_id"], "worker-retry",
                                            "attempt-retry", self.checkpoint_path)
        self.assertEqual(len(self.events("draft-retained")), 1)

    def test_changed_digest_or_parent_rejects_finish_atomically(self):
        self.metadata["sha256"] = "b" * 64
        with self.assertRaisesRegex(ValueError, "digest changed"):
            self.finish()
        changed = {**self.checkpoint, "attempt_id": "other-parent"}
        self.metadata["sha256"] = draft.write_json(self.checkpoint_path, changed)
        with self.assertRaisesRegex(ValueError, "parent or contract"):
            self.finish()
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT status FROM jobs").fetchone()[0], "leased")
            self.assertEqual(db.execute("SELECT stage FROM attempts").fetchone()[0], "leased")
        self.assertEqual(self.events("draft-retained"), [])

    def test_one_authorized_retry_does_not_issue_to_a_replacement_attempt(self):
        self.finish()
        self.authorize_and_lease()
        self.assertIsNotNone(self.continuation())
        coordinator.release_lease(self.database, self.job["job_id"], "worker-retry", validation=False)
        self.lease("worker-replacement", "attempt-replacement")
        self.assertIsNone(self.continuation("worker-replacement", "attempt-replacement"))
        self.assertEqual(len(self.events("draft-continuation-issued")), 1)

    def test_retry_budget_remains_consumed_after_resuming(self):
        self.finish()
        self.authorize_and_lease()
        self.continuation()
        self.finish(retain=False, worker="worker-retry", attempt="attempt-retry")
        store.set_leasing_paused(self.database, True, "check retry budget")
        with self.assertRaisesRegex(ValueError, "budget exhausted"):
            coordinator.retry_terminal(self.database, self.job["job_id"], "Do not silently repeat a retry")
        self.assertEqual(len(self.events("terminal-retry-authorized")), 1)

    def test_executor_failure_retains_an_unverified_artifact_without_automatic_restore(self):
        metadata = coordinator.retain_failed_draft(self.database, self.job["job_id"], "worker-parent",
                                                   "attempt-parent", self.checkpoint_path)
        self.assertEqual(metadata["verification"], "unverified")
        coordinator.fail_job(self.database, self.job["job_id"], "worker-parent", "fixture executor failed", "attempt-parent")
        coordinator.retry_job(self.database, self.job["job_id"], automatic_limit=1)
        self.lease("worker-retry", "attempt-retry")
        self.assertIsNone(self.continuation())
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT automatic_edit_retries FROM jobs").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM candidates").fetchone()[0], 0)

    def assert_explicit_failure_retry(self, stage):
        store.update_attempt(self.database, "attempt-parent", stage, {"stage": stage, "exit_code": 2})
        coordinator.retain_failed_draft(self.database, self.job["job_id"], "worker-parent",
                                        "attempt-parent", self.checkpoint_path)
        coordinator.fail_job(self.database, self.job["job_id"], "worker-parent", "fixture executor failed", "attempt-parent")
        with closing(store.connect(self.database)) as db:
            prior = dict(db.execute("SELECT * FROM attempts WHERE id='attempt-parent'").fetchone())
        self.authorize_and_lease()
        envelope = self.continuation()
        authorization, checkpoint = draft.validate_continuation(envelope, self.job, "attempt-retry")
        self.assertEqual(checkpoint, self.checkpoint)
        self.assertEqual(authorization["authorization"]["event_type"], "terminal-retry-authorized")
        target = self.root / "failure-retry"
        self.git("worktree", "add", "--quiet", "--detach", str(target), self.job["base_ref"])
        draft.restore({"worktree": target, "continuation": self.root / "failure-authorization.json",
                       "continuation_notes": self.root / "failure-notes.json"},
                      {**self.job, "base_commit": self.job["base_ref"], "attempt_id": "attempt-retry"}, envelope)
        self.assertEqual((target / self.relative).read_text(), "retained incomplete case\n")
        with closing(store.connect(self.database)) as db:
            self.assertEqual(dict(db.execute("SELECT * FROM attempts WHERE id='attempt-parent'").fetchone()), prior)
            self.assertEqual(db.execute("SELECT automatic_edit_retries FROM jobs").fetchone()[0], 0)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM candidates").fetchone()[0], 0)

    def test_explicit_executor_failure_retry_restores_its_draft(self):
        self.assert_explicit_failure_retry("editing")

    def test_explicit_agent_failure_retry_restores_its_draft(self):
        self.assert_explicit_failure_retry("agent-failed")

    def test_explicit_agent_timeout_retry_restores_its_draft(self):
        self.assert_explicit_failure_retry("agent-timeout")


class DraftBridgePreparationTests(unittest.TestCase):
    def setUp(self):
        from test_card_agent_astra import bridge
        self.bridge = bridge
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.database = self.root / "queue.sqlite"
        with closing(store.connect(self.database)) as db, db:
            store.create_schema(db)
            db.execute("INSERT INTO waves(id,set_code,base_commit,green_base,created_at) VALUES('wave','DRK',?,1,?)",
                       ("a" * 40, store.now()))

    def seed(self, kind="semantic-review", name="review-bridge-owner"):
        from test_card_agent_astra import review_job
        import card_agent_supervisor_contract as supervisor
        job = {**review_job(), "job_id": name}
        if kind == "supervisor":
            job.update(contract=supervisor.CONTRACT, job_kind=kind, execution_profile="astra-supervise")
            supervisor.parse_job(job)
        with closing(store.connect(self.database)) as db, db:
            db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                       "VALUES(?,'wave',?,'D',5,'queued',?,?,?)",
                       (name, kind, json.dumps(job), store.now(), store.now()))
        return job

    def claim(self, worker):
        return self.bridge.dispatch(self.database, self.root / "artifacts", {"operation": "claim", "worker": worker})

    def check_readonly_retry(self, kind):
        job = self.seed(kind)
        first = self.claim("first-worker")
        store.update_attempt(self.database, first["attempt_id"], "editing", {
            "stage": "editing", "usage": {"requests": 18, "input_tokens": 1000}})
        coordinator.fail_job(self.database, job["job_id"], "first-worker", "Retained invalid terminal JSON", first["attempt_id"])
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET automatic_edit_retries=2,automatic_validation_retries=1")
            previous = dict(db.execute("SELECT * FROM attempts WHERE id=?", (first["attempt_id"],)).fetchone())
        store.set_leasing_paused(self.database, True, "explicit same-job retry")
        coordinator.retry_terminal(self.database, job["job_id"], "Retry the unchanged read-only task after the workflow fix")
        store.set_leasing_paused(self.database, False, "run the authorized retry")
        # The implementation binder must never inspect either read-only kind,
        # even though terminal retry authorization is present.
        with mock.patch.object(draft, "job_binding", side_effect=AssertionError("not an implementation job")):
            second = self.claim("retry-worker")
        self.assertEqual(second["job"], job)
        self.assertNotIn("draft_continuation", second)
        self.assertNotEqual(first["attempt_id"], second["attempt_id"])
        with closing(store.connect(self.database)) as db:
            self.assertEqual(dict(db.execute("SELECT * FROM attempts WHERE id=?", (first["attempt_id"],)).fetchone()), previous)
            self.assertEqual(tuple(db.execute("SELECT status,automatic_edit_retries,automatic_validation_retries FROM jobs").fetchone()),
                             ("leased", 2, 1))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts").fetchone()[0], 2)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='draft-continuation-issued'").fetchone()[0], 0)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='terminal-retry-authorized'").fetchone()[0], 1)

    def test_terminal_retried_supervisor_claim_skips_draft_binding(self):
        self.check_readonly_retry("supervisor")

    def test_terminal_retried_semantic_review_claim_skips_draft_binding(self):
        self.check_readonly_retry("semantic-review")

    def assert_preparation_failed(self, job_id, expected, attempts=1):
        with closing(store.connect(self.database)) as db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
            self.assertEqual(row["status"], "failed")
            self.assertIsNone(row["worker"])
            self.assertIsNone(row["lease_expires_at"])
            self.assertIn(expected, row["failure_reason"])
            self.assertEqual((row["automatic_edit_retries"], row["automatic_validation_retries"]), (0, 0))
            rows = db.execute("SELECT * FROM attempts WHERE job_id=?", (job_id,)).fetchall()
            self.assertEqual(len(rows), attempts)
            for attempt in rows:
                self.assertEqual(attempt["stage"], "executor-failed")
                self.assertIsNotNone(attempt["finished_at"])
                self.assertIn(expected, json.loads(attempt["state_json"])["reason"])
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type IN "
                                        "('job-retried','terminal-retry-authorized')").fetchone()[0], 0)

    def test_envelope_failure_finishes_exact_attempt_and_preserves_other_lease(self):
        self.seed(name="review-a-control")
        control = self.claim("control-worker")
        job = self.seed(name="review-b-failing")
        with mock.patch.object(self.bridge.coordinator, "retained_draft_continuation",
                               side_effect=ValueError("injected draft envelope failure")):
            with self.assertRaisesRegex(ValueError, "injected draft envelope failure"):
                self.claim("failed-worker")
        self.assert_preparation_failed(job["job_id"], "operational:claim-prepare: ValueError: injected draft envelope failure")
        with closing(store.connect(self.database)) as db:
            self.assertEqual(tuple(db.execute("SELECT status,worker FROM jobs WHERE id=?", (control["job"]["job_id"],)).fetchone()),
                             ("leased", "control-worker"))
            self.assertEqual(db.execute("SELECT stage FROM attempts WHERE id=?", (control["attempt_id"],)).fetchone()[0], "leased")

    def test_unserializable_envelope_cannot_strand_its_lease(self):
        job = self.seed()
        with mock.patch.object(self.bridge.coordinator, "retained_draft_continuation", return_value=object()):
            with self.assertRaises(TypeError):
                self.claim("failed-worker")
        self.assert_preparation_failed(job["job_id"], "operational:claim-prepare: TypeError")

    def test_attempt_start_failure_clears_only_its_unstarted_lease(self):
        job = self.seed()
        with mock.patch.object(store, "start_attempt", side_effect=ValueError("attempt insertion failed")):
            with self.assertRaisesRegex(ValueError, "attempt insertion failed"):
                self.claim("failed-worker")
        self.assert_preparation_failed(job["job_id"], "operational:attempt-start: ValueError", attempts=0)

    def test_preparation_interruption_finishes_its_recorded_attempt(self):
        job = self.seed()
        with mock.patch.object(self.bridge.coordinator, "retained_draft_continuation", side_effect=SystemExit(2)):
            with self.assertRaises(SystemExit):
                self.claim("failed-worker")
        self.assert_preparation_failed(job["job_id"], "operational:claim-prepare: SystemExit")

    def test_interruption_after_attempt_commit_does_not_leave_a_live_attempt(self):
        job = self.seed()
        start = store.start_attempt
        def interrupted(*args, **kwargs):
            start(*args, **kwargs)
            raise SystemExit("interrupted after commit")
        with mock.patch.object(store, "start_attempt", side_effect=interrupted):
            with self.assertRaises(SystemExit):
                self.claim("failed-worker")
        self.assert_preparation_failed(job["job_id"], "operational:attempt-start: SystemExit")
