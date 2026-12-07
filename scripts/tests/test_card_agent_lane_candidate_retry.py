"""Real retained repair receipts route validation failures without replanning."""

from contextlib import closing
import json
import unittest
from unittest import mock

import test_card_agent_lane_repair as fixtures
from test_card_agent_store import coordinator
from test_card_agent_epoch_build import output, run
import card_agent_draft as draft
import card_agent_draft_queue as drafts
import card_agent_lane_candidate_retry as retry
import card_agent_lane_epoch as progression
import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_workset_retry as eligible


class LaneCandidateRetryTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.LaneRepairTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo, self.root = self.fixture.db, self.fixture.repo, self.fixture.root
        self.base, self.owner, self.epoch = self.fixture.base, self.fixture.owner, self.fixture.b
        self.scope = self.fixture.scope("b")
        self.fixture.apply_b()
        with closing(store.connect(self.db)) as db, db:
            pending = retry.repair.pending(db, self.epoch)
            manifest = retry.repair.read_manifest(retry.artifact(db, json.loads(pending["payload_json"])["manifest_digest"]))
            self.job = manifest["replacements"][0]["job"]
            self.job_id = self.job["job_id"]
            db.execute("UPDATE canary_runs SET config_json=? WHERE id=?",
                       (store.canonical_json({"workflow_commit": self.base}), self.owner))
            lanes.set_phase(db, "b", 1, "repairing", self.owner)
            db.execute("UPDATE jobs SET automatic_validation_retries=2 WHERE id=?", (self.job_id,))
        patcher = mock.patch("card_agent_provenance.validate")
        patcher.start()
        self.addCleanup(patcher.stop)
        self.complete_candidate("original")
        self.controller = progression.LaneEpoch(self.db, "b", 1, self.owner, self.repo,
            self.root / "controller", {"prompt": "test"}, 4)

    def complete_candidate(self, attempt):
        claimed = coordinator.claim_job(self.db, "editor", None, 300, job_ids=[self.job_id],
                                       base_commit=self.base, execution_profile="astra-implement", **self.scope)
        self.assertEqual(claimed, self.job)
        store.start_attempt(self.db, self.job_id, "editor", attempt, kind=self.job["job_kind"], base_commit=self.base)
        run(("git", "checkout", "--quiet", "--detach", self.base), self.repo)
        relative = self.job["path_grant"]["exact"][0]
        path = self.repo / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(f"retained implementation {attempt}\n")
        run(("git", "add", relative), self.repo)
        run(("git", "commit", "--quiet", "-m", "Retain repair candidate"), self.repo)
        bundle = self.root / (attempt + ".bundle")
        run(("git", "bundle", "create", str(bundle), "HEAD", "^" + self.base), self.repo)
        candidate = {"contract": "card-edit-candidate-v1", "schema_version": 1, "job_id": self.job_id,
            "base_commit": self.base, "commit": output(("git", "rev-parse", "HEAD"), self.repo),
            "tree": output(("git", "rev-parse", "HEAD^{tree}"), self.repo), "bundle": str(bundle),
            "bundle_sha256": store.sha256(bundle), "changed_paths": [relative],
            "executor_provenance": {"workflow_commit": self.base}}
        result = {"contract": "card-edit-result-v1", "schema_version": 1, "job_id": self.job_id,
            "decision": "completed", "summary": "Retained repair", "reason": "",
            "case_ids": self.job["evidence"]["set_cases"] + self.job["evidence"]["foundation_cases"],
            "test_filters": sum((self.job["evidence"][key] for key in ("compiler_tests", "roundtrip_tests", "runtime_tests")), []),
            "changed_semantics": self.job["claims"]["semantic"],
            "changed_serialization": self.job["claims"]["serialized_boundaries"], "remaining_clauses": [],
            "commit_message": "Retain repair candidate"}
        result_path, candidate_path = self.root / (attempt + "-result.json"), self.root / (attempt + "-candidate.json")
        result_path.write_text(json.dumps(result))
        candidate_path.write_text(json.dumps(candidate))
        coordinator.finish_job(self.db, self.job_id, "editor", result_path, candidate_path, attempt,
                               attempt_state={"stage": "candidate"})
        run(("git", "checkout", "--quiet", "--detach", self.base), self.repo)
        validation = coordinator.claim_validation(self.db, "validator", 300, **self.scope)
        self.assertEqual(validation["job"]["job_id"], self.job_id)
        log = self.root / "verification.log"
        log.write_text("Clippy needless_pass_by_value at runtime test line 126; missing semicolon at 221\n")
        coordinator.fail_validation(self.db, self.job_id, "validator", "Clippy failed", logs=[log],
                                    validation_id=validation["validation_id"])
        self.validation_id = validation["validation_id"]

    def history(self):
        with closing(store.connect(self.db)) as db:
            return {table: [dict(row) for row in db.execute("SELECT * FROM " + table + " ORDER BY rowid")]
                    for table in ("attempts", "candidates", "candidate_lifecycle", "validations", "claims", "epoch_candidates")}

    def retry(self, **scope):
        return retry.retry_failed(self.db, self.epoch, self.job_id, self.repo, self.root / "retries",
                                 **(scope or self.scope))

    def test_failed_validation_retries_once_and_restores_exact_draft_with_diagnostics(self):
        before = self.history()
        with mock.patch.object(progression.replan, "enqueue", side_effect=AssertionError("not candidate-free")):
            result = self.controller.tick()
            self.assertEqual(result["repair"]["status"], "retried", result)
            for _ in range(3):
                self.assertEqual(self.controller.tick()["repair"]["status"], "waiting")
                self.assertEqual(self.retry()["status"], "waiting")
        self.assertEqual(self.history(), before)
        with closing(store.connect(self.db)) as db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (self.job_id,)).fetchone()
            self.assertEqual((row["status"], row["automatic_edit_retries"], row["automatic_validation_retries"]), ("queued", 1, 2))
            self.assertEqual(json.loads(row["job_json"]), self.job)
            self.assertTrue(eligible.retry_ready(db, self.job_id))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='candidate-retry-authorized'").fetchone()[0], 1)
        claimed = coordinator.claim_job(self.db, "retry-editor", None, 300, job_ids=[self.job_id],
                                       base_commit=self.base, execution_profile="astra-implement", **self.scope)
        self.assertEqual(claimed, self.job)
        store.start_attempt(self.db, self.job_id, "retry-editor", "retry", kind=self.job["job_kind"], base_commit=self.base)
        envelope = drafts.retained_draft_continuation(self.db, self.job_id, "retry-editor", "retry", repo=self.repo)
        authorization, checkpoint = draft.validate_continuation(envelope, self.job, "retry")
        self.assertEqual(authorization["parent_attempt_id"], "original")
        self.assertIn("needless_pass_by_value", checkpoint["notes"]["log"]["text"])
        self.assertEqual(checkpoint["verification"], "unverified")
        self.assertEqual(envelope, drafts.retained_draft_continuation(self.db, self.job_id, "retry-editor", "retry", repo=self.repo))
        restored = self.root / "restored"
        run(("git", "worktree", "add", "--quiet", "--detach", str(restored), self.base), self.repo)
        draft.restore({"worktree": restored, "continuation": self.root / "continuation.json",
                       "continuation_notes": self.root / "notes.json"},
                      {**self.job, "base_commit": self.base, "attempt_id": "retry"}, envelope)
        self.assertEqual((restored / self.job["path_grant"]["exact"][0]).read_text(), "retained implementation original\n")
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET automatic_edit_retries=0 WHERE id=?", (self.job_id,))
        with self.assertRaisesRegex(ValueError, "counters"):
            drafts.retained_draft_continuation(self.db, self.job_id, "retry-editor", "retry", repo=self.repo)

    def test_second_failed_candidate_exhausts_budget_without_replan_or_history_reset(self):
        self.retry()
        self.complete_candidate("second")
        before = self.history()
        with mock.patch.object(progression.replan, "enqueue", side_effect=AssertionError("not candidate-free")):
            result = self.controller.tick()
        self.assertEqual(result["status"], "paused")
        self.assertIn("budget exhausted", result["reason"])
        self.assertEqual(self.history(), before)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='candidate-retry-authorized'").fetchone()[0], 1)
            self.assertEqual(lanes.lane(db, "a")["pause_reason"], "")

    def test_peer_live_attempt_and_pause_are_unchanged(self):
        peer = self.fixture.peer_lease(self.fixture.first.old_job)
        with closing(store.connect(self.db)) as db, db:
            lanes.pause_lane(db, "a", 1, "retained foundation pause", self.owner)
            saved = lanes.lane(db, "a")
        self.assertEqual(self.retry()["status"], "retried")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(dict(db.execute("SELECT * FROM jobs WHERE id=?", (peer["id"],)).fetchone()), peer)
            self.assertEqual(lanes.lane(db, "a"), saved)
            self.assertEqual(db.execute("SELECT leasing_paused FROM queue_control").fetchone()[0], 0)

    def test_wrong_lane_generation_authority_and_pauses_cannot_authorize(self):
        for scope in ({**self.scope, "lane_id": "a"}, {**self.scope, "generation": 2}, {**self.scope, "authority": "other"}):
            with self.subTest(scope=scope), self.assertRaises(ValueError):
                self.retry(**scope)
        for statement in ("UPDATE queue_control SET leasing_paused=1", "UPDATE pipeline_lanes SET pause_reason='stop' WHERE id='b'"):
            with closing(store.connect(self.db)) as db, db:
                db.execute(statement)
            with self.assertRaises(ValueError):
                self.retry()
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE queue_control SET leasing_paused=0")
                db.execute("UPDATE pipeline_lanes SET pause_reason='' WHERE id='b'")

    def test_claim_or_validation_change_during_preparation_rolls_back_retry(self):
        original = drafts.prepare_candidate_retry
        for statement in ("UPDATE claims SET job_id='" + self.fixture.first.old_job + "' WHERE job_id=?",
                          "UPDATE validations SET failure_reason='changed' WHERE candidate_id IN (SELECT id FROM candidates WHERE job_id=?)"):
            with self.subTest(statement=statement):
                before = self.history()
                def race(*args, **kwargs):
                    prepared = original(*args, **kwargs)
                    with closing(store.connect(self.db)) as db, db:
                        db.execute(statement, (self.job_id,))
                    return prepared
                with mock.patch.object(drafts, "prepare_candidate_retry", side_effect=race), self.assertRaises(ValueError):
                    self.retry()
                with closing(store.connect(self.db)) as db, db:
                    self.assertEqual(db.execute("SELECT status,automatic_edit_retries FROM jobs WHERE id=?", (self.job_id,)).fetchone()[:], ("verification-failed", 0))
                    self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='candidate-retry-authorized'").fetchone()[0], 0)
                    for table in ("claims", "validations"):
                        for row in before[table]:
                            keys = list(row)
                            db.execute("INSERT OR REPLACE INTO " + table + "(" + ",".join(keys) + ") VALUES(" + ",".join("?" for _ in keys) + ")", tuple(row.values()))

    def test_admission_change_after_prepare_is_fenced(self):
        original = drafts.prepare_candidate_retry
        def race(*args, **kwargs):
            prepared = original(*args, **kwargs)
            with closing(store.connect(self.db)) as db, db:
                store.record_event(db, "epoch", self.epoch, "epoch-repair-applied", {"changed": True})
            return prepared
        with mock.patch.object(drafts, "prepare_candidate_retry", side_effect=race), self.assertRaisesRegex(ValueError, "pending frozen"):
            self.retry()
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='candidate-retry-authorized'").fetchone()[0], 0)

    def test_live_or_retained_lease_cannot_be_cleared_by_retry(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET worker='still-owned',lease_expires_at='2099-01-01T00:00:00+00:00' WHERE id=?", (self.job_id,))
        with self.assertRaisesRegex(ValueError, "released job leases"):
            self.retry()
        with closing(store.connect(self.db)) as db, db:
            self.assertEqual(db.execute("SELECT worker FROM jobs WHERE id=?", (self.job_id,)).fetchone()[0], "still-owned")
            db.execute("UPDATE jobs SET worker=NULL,lease_expires_at=NULL WHERE id=?", (self.job_id,))
            db.execute("UPDATE attempts SET stage='editing',finished_at=NULL WHERE id='original'")
        with self.assertRaisesRegex(ValueError, "quiescent"):
            self.retry()

    def assert_pause_resume_preserves_retry(self):
        history = self.history()
        with closing(store.connect(self.db)) as db, db:
            receipt = dict(db.execute("SELECT * FROM events WHERE entity_id=? AND event_type='candidate-retry-authorized'",
                                      (self.job_id,)).fetchone())
            approval = json.loads(receipt["payload_json"])
            self.assertTrue(eligible.retry_ready(db, self.job_id))
            lanes.pause_lane(db, "b", 1, "temporarily drain lane", self.owner)
            self.assertFalse(eligible.retry_ready(db, self.job_id))
            with self.assertRaisesRegex(ValueError, "paused"):
                retry.require_continuation_authority(db, self.job_id, approval)
            lanes.resume_lane(db, "b", 1, self.owner)
            self.assertTrue(eligible.retry_ready(db, self.job_id))
            db.execute("UPDATE queue_control SET leasing_paused=1")
            self.assertFalse(eligible.retry_ready(db, self.job_id))
            db.execute("UPDATE queue_control SET leasing_paused=0")
            retry.require_continuation_authority(db, self.job_id, approval)
            self.assertTrue(eligible.retry_ready(db, self.job_id))
            self.assertEqual(dict(db.execute("SELECT * FROM events WHERE id=?", (receipt["id"],)).fetchone()), receipt)
            self.assertEqual(db.execute("SELECT automatic_edit_retries,automatic_validation_retries FROM jobs WHERE id=?",
                                       (self.job_id,)).fetchone()[:], (1, 2))
            for field, changed in (("base_commit", "f" * 40), ("generation", 2), ("active_epoch_id", self.fixture.a),
                                   ("phase", "editing"), ("source_digests_json", store.canonical_json({"FEM": "b" * 64}))):
                with self.subTest(field=field):
                    db.execute("SAVEPOINT changed_boundary")
                    db.execute("UPDATE pipeline_lanes SET " + field + "=? WHERE id='b'", (changed,))
                    self.assertFalse(eligible.retry_ready(db, self.job_id))
                    with self.assertRaises(ValueError):
                        retry.require_continuation_authority(db, self.job_id, approval)
                    db.execute("ROLLBACK TO changed_boundary")
                    db.execute("RELEASE changed_boundary")
        self.assertEqual(self.history(), history)

    def test_unused_retry_survives_pause_resume_but_not_changed_boundary(self):
        self.retry()
        self.assert_pause_resume_preserves_retry()
        with closing(store.connect(self.db)) as db:
            approval = json.loads(db.execute("SELECT payload_json FROM events WHERE entity_id=? "
                "AND event_type='candidate-retry-authorized'", (self.job_id,)).fetchone()[0])
        self.assertEqual(set(approval["automatic_retry"]["lane"]), set(retry.LANE_BOUNDARY_FIELDS))

    def test_original_full_lane_receipt_survives_pause_without_rewriting_history(self):
        original = retry.boundary
        def full_lane_receipt(db, job_id, scope):
            return {**original(db, job_id, scope), "lane": lanes.lane(db, scope["lane_id"])}
        with mock.patch.object(retry, "boundary", side_effect=full_lane_receipt):
            self.retry()
        self.assert_pause_resume_preserves_retry()


if __name__ == "__main__":
    unittest.main()
