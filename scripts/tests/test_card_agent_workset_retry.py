"""An admitted workset consumes only its already-authorized candidate retry."""

from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import json
import subprocess
import unittest
from unittest import mock

import test_card_agent_workset_dispatch as fixtures
from test_card_agent_staging import coordinator
import card_agent_draft as draft
import card_agent_draft_queue as drafts
import card_agent_store as store
import card_agent_workset_claim as claims
import card_agent_workset_dispatch as dispatch
import card_agent_workset_refill as refill
import card_agent_workset_retry as retry

REASON = "Fix only Clippy needless_raw_string_hashes; retain the candidate and full verification requirements."


class WorksetCandidateRetryTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.DispatchTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.database, self.root, self.repo = self.fixture.db, self.fixture.root, self.fixture.repo
        self.job_id = self.fixture.admitted()
        self.fixture.activate()
        self.phase = self.fixture.phase()
        self.job = self.fixture.claim("original-editor")
        store.start_attempt(self.database, self.job_id, "original-editor", "original-attempt",
                            kind=self.job["job_kind"], base_commit=self.job["base_ref"])
        self.git("checkout", "--quiet", "--detach", self.job["base_ref"])
        changed = self.repo / self.job["path_grant"]["exact"][0]
        changed.parent.mkdir(parents=True, exist_ok=True)
        changed.write_text('Retained candidate with r#"unnecessary raw string hashes"#.\n')
        self.git("add", str(changed.relative_to(self.repo)))
        self.git("commit", "--quiet", "-m", "Retain candidate for Clippy correction")
        bundle = self.root / "retry-candidate.bundle"
        self.git("bundle", "create", str(bundle), "HEAD", "^" + self.job["base_ref"])
        candidate = {"contract": "card-edit-candidate-v1", "schema_version": 1, "job_id": self.job_id,
                     "base_commit": self.job["base_ref"], "commit": self.git("rev-parse", "HEAD"),
                     "tree": self.git("rev-parse", "HEAD^{tree}"), "bundle": str(bundle),
                     "bundle_sha256": store.sha256(bundle), "changed_paths": [str(changed.relative_to(self.repo))],
                     "executor_provenance": {"workflow_commit": self.job["base_ref"]}}
        candidate_path = self.root / "retry-candidate.json"
        candidate_path.write_text(json.dumps(candidate))
        result = {"contract": "card-edit-result-v1", "schema_version": 1, "job_id": self.job_id,
                  "decision": "completed", "summary": "Retain implementation awaiting independent validation", "reason": "",
                  "case_ids": self.job["evidence"]["set_cases"], "test_filters": [], "changed_semantics": [],
                  "changed_serialization": [], "remaining_clauses": [], "commit_message": "Retain implementation"}
        result_path = self.root / "retry-result.json"
        result_path.write_text(json.dumps(result))
        coordinator.finish_job(self.database, self.job_id, "original-editor", result_path, candidate_path,
                               "original-attempt", attempt_state={"stage": "candidate"})
        self.validation = coordinator.claim_validation(self.database, "validator", 300, authority=self.fixture.owner)
        log = self.root / "verification.log"
        log.write_text("compiler/tests/vizier_content_compiler_hymn_to_tourach_tests.rs: Clippy needless_raw_string_hashes\n")
        coordinator.fail_validation(self.database, self.job_id, "validator", "Clippy needless_raw_string_hashes", logs=[log])
        store.set_leasing_paused(self.database, True, "authorize retained candidate")
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE canary_runs SET status='failed',finished_at=? WHERE id=?", (store.now(), self.fixture.owner))
            store.release_lease_authority(db, self.fixture.owner)
        patcher = mock.patch("card_agent_provenance.validate")
        patcher.start()
        self.addCleanup(patcher.stop)

    def git(self, *arguments):
        return subprocess.check_output(("git", *arguments), cwd=self.repo, text=True).strip()

    def authorize(self):
        coordinator.retry_job(self.database, self.job_id, resume_candidate=self.job_id + ":g1",
                              validation_id=self.validation["validation_id"], reason=REASON, repo=self.repo)

    def restart(self):
        with closing(store.connect(self.database)) as db, db:
            store.acquire_lease_authority(db, self.fixture.owner)
            db.execute("UPDATE canary_runs SET status='running',finished_at=NULL WHERE id=?", (self.fixture.owner,))
        store.set_leasing_paused(self.database, False, "run retained authorization")

    def history(self):
        with closing(store.connect(self.database)) as db:
            return {table: [dict(row) for row in db.execute("SELECT * FROM " + table)]
                    for table in ("attempts", "candidates", "candidate_lifecycle", "validations", "claims")}

    def cycle(self):
        refill.cycle(self.database, self.fixture.base, self.repo, self.root / "receipts", owner=self.fixture.owner)

    def test_unused_retry_survives_polling_and_issues_original_candidate_once(self):
        before = self.history()
        self.authorize()
        self.assertEqual(before, self.history())
        self.restart()
        with closing(store.connect(self.database)) as db:
            count = db.execute("SELECT COUNT(*) FROM events").fetchone()[0]
            for _ in range(4):
                self.assertTrue(retry.retry_ready(db, self.job_id))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events").fetchone()[0], count)
        for _ in range(2):
            self.cycle()
        with closing(store.connect(self.database)) as db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (self.job_id,)).fetchone()
            self.assertTrue(claims.ready(db, row, self.fixture.owner))
            self.assertEqual(row["automatic_edit_retries"], 1)
            self.assertEqual(db.execute("SELECT status FROM card_worksets").fetchone()[0], "admitted")
        self.assertEqual(self.fixture.claim("retry-editor")["job_id"], self.job_id)
        store.start_attempt(self.database, self.job_id, "retry-editor", "retry-attempt",
                            kind=self.job["job_kind"], base_commit=self.job["base_ref"])
        envelope = drafts.retained_draft_continuation(self.database, self.job_id, "retry-editor", "retry-attempt", repo=self.repo)
        authorization, checkpoint = draft.validate_continuation(envelope, self.job, "retry-attempt")
        self.assertEqual(authorization["authorization"]["reason"], REASON)
        self.assertIn("needless_raw_string_hashes", checkpoint["notes"]["log"]["text"])
        self.assertEqual(checkpoint["verification"], "unverified")
        self.assertEqual(checkpoint["attempt_id"], "original-attempt")
        with closing(store.connect(self.database)) as db:
            self.assertFalse(retry.retry_authorized(db, self.job_id))
        after = self.history()
        self.assertEqual(after["attempts"][:-1], before["attempts"])
        self.assertEqual({k: v for k, v in after.items() if k != "attempts"}, {k: v for k, v in before.items() if k != "attempts"})

    def test_competing_claims_consume_one_lease_without_minting_authorization(self):
        self.authorize()
        self.restart()
        with ThreadPoolExecutor(max_workers=3) as pool:
            results = list(pool.map(self.fixture.claim, ("first", "second", "third")))
        self.assertEqual(sum(value is not None for value in results), 1)
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='candidate-retry-authorized'").fetchone()[0], 1)

    def test_dispatch_handoff_revives_only_unused_exact_deferral(self):
        self.authorize()
        self.restart()
        with closing(store.connect(self.database)) as db, db:
            store.record_event(db, "canary", self.fixture.owner, "workset-dispatch-closed", {"started_event": self.phase})
        with mock.patch.object(dispatch.Dispatcher, "run"):
            with self.fixture.context():
                pass
            self.cycle()
            with closing(store.connect(self.database)) as db:
                self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.job_id,)).fetchone()[0], "blocked-base")
                self.assertTrue(retry.retry_authorized(db, self.job_id))
            with self.fixture.context():
                self.assertEqual(self.fixture.claim("retry-editor")["job_id"], self.job_id)
                store.start_attempt(self.database, self.job_id, "retry-editor", "retry-attempt",
                                    kind=self.job["job_kind"], base_commit=self.job["base_ref"])
                coordinator.release_lease(self.database, self.job_id, "retry-editor")
            with self.fixture.context():
                self.assertIsNone(self.fixture.claim("not-another-attempt"))
                with closing(store.connect(self.database)) as db:
                    self.assertFalse(retry.retry_authorized(db, self.job_id))
                    self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.job_id,)).fetchone()[0], "blocked-base")

    def test_missing_receipt_or_changed_history_does_not_authorize_dispatch(self):
        self.authorize()
        self.restart()
        with closing(store.connect(self.database)) as db:
            original = db.execute("SELECT job_json FROM jobs WHERE id=?", (self.job_id,)).fetchone()[0]
            event = db.execute("SELECT * FROM events WHERE event_type='candidate-retry-authorized'").fetchone()
            mutations = (
                ("UPDATE jobs SET job_json=? WHERE id=?", (original.replace("contract_spec", "different_contract_spec"), self.job_id)),
                ("UPDATE jobs SET automatic_edit_retries=automatic_edit_retries+1 WHERE id=?", (self.job_id,)),
                ("UPDATE candidates SET status='verified' WHERE job_id=?", (self.job_id,)),
                ("UPDATE validations SET failure_reason='different result' WHERE id=?", (self.validation["validation_id"],)),
                ("DELETE FROM claims WHERE job_id=?", (self.job_id,)),
                ("UPDATE events SET event_type='unrelated-event' WHERE id=?", (event["id"],)),
            )
            for statement, args in mutations:
                with self.subTest(statement=statement):
                    db.execute("BEGIN IMMEDIATE")
                    db.execute(statement, args)
                    self.assertFalse(retry.retry_authorized(db, self.job_id))
                    self.assertFalse(claims.ready(db, db.execute("SELECT * FROM jobs WHERE id=?", (self.job_id,)).fetchone(), self.fixture.owner))
                    db.rollback()
            checkpoint = drafts.artifact(db, json.loads(event["payload_json"])["checkpoint_digest"])
        checkpoint.write_text("{}")
        with closing(store.connect(self.database)) as db:
            self.assertFalse(retry.retry_authorized(db, self.job_id))


if __name__ == "__main__":
    unittest.main()
