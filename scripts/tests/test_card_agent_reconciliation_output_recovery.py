"""Retained read-only approval recovery does not manufacture another execution."""

from contextlib import closing
import copy
import hashlib
import json
from pathlib import Path
import unittest
from unittest import mock

import card_agent_reconciliation_output_recovery as recovery
import card_agent_reconciliation_patch as patch
import card_agent_review as review
import card_agent_review_evidence as evidence
import card_agent_store as store
from card_agent_fixtures import RECONCILIATION_PATCH as fixtures


class ReconciliationOutputRecoveryTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.ReconciliationPatchTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        for name in ("db", "repo", "root", "scope", "epoch_id"):
            setattr(self, name, getattr(self.fixture, name))
        self.job = patch.enqueue(self.db, self.fixture.plan(), self.repo, self.root / "enqueued", self.scope)
        self.header, _ = patch.context(self.job)
        self.attempt = self.job["job_id"] + "-original-attempt"
        self.state = {"schema_version": 1, "stage": "executor-failed", "reason": recovery.FAILURE,
            "model": "gpt-6-astra", "reasoning_effort": "xhigh", "profile": "astra-supervise",
            "placement": "local", "timeout_seconds": 900,
            "usage": {"thread_id": "01234567-1234-1234-1234-123456789abc"}}
        with closing(store.connect(self.db)) as db, db:
            stamp = store.now()
            db.execute("INSERT INTO attempts(id,job_id,attempt_number,kind,stage,worker,base_commit,state_json,started_at,updated_at,finished_at) "
                "VALUES(?,?,1,'supervisor','executor-failed','original-astra',?,?,?,?,?)",
                (self.attempt, self.job["job_id"], self.job["base_ref"], store.canonical_json(self.state), stamp, stamp, stamp))
            db.execute("UPDATE jobs SET status='failed',failure_reason=? WHERE id=?", (recovery.FAILURE, self.job["job_id"]))
            store.record_event(db, "job", self.job["job_id"], "job-failed", {
                "worker": "original-astra", "attempt_id": self.attempt, "reason": recovery.FAILURE})
        self.original = {"decision": "approve", "summary": "Exact test-only patch approved; full gate still required.",
            "subject_digest": self.header["subject_digest"], "patch_commit": self.job["base_ref"],
            "paths": self.header["patch"]["files"], "tests": self.header["patch"]["tests"],
            "compatibility": "unchanged", "evidence": [item["label"] for item in self.job["evidence"]]}
        raw = json.dumps(self.original).encode()
        self.data = {"result.json": raw, "result-invalid.json": raw,
            "result-corrected.json": json.dumps({**self.original, "paths": self.job["scope"]}).encode(),
            "executor.log": self.transcript().encode(),
            "failure.json": json.dumps({"contract": "card-review-failure-v1", "kind": "invalid-result",
                "job_digest": review.digest(self.job), "reason": recovery.FAILURE.removeprefix("review output rejected: ")}).encode(),
            "result-correction.json": json.dumps({"contract": "card-supervisor-format-correction-v1",
                "error": recovery.FORMAT_ERROR, "thread_id": self.state["usage"]["thread_id"],
                "usage_before": self.state["usage"], "original_timeout_seconds": 900,
                "remaining_seconds": 638.16, "correction_timeout_seconds": 180}).encode()}
        self.artifacts, self.output = self.root / "uploads", self.root / "recovery"
        (self.artifacts / self.attempt).mkdir(parents=True)
        self.hashes = {}
        for name, data in self.data.items():
            self.write(name, data)

    def write(self, name, data):
        (self.artifacts / self.attempt / name).write_bytes(data)
        self.hashes[name] = hashlib.sha256(data).hexdigest()

    def transcript(self):
        source = Path("/fixture/attempts") / self.attempt / "review/source"
        directory = self.root / "transcript-evidence"
        attachments = evidence.materialize(self.job["evidence"], directory)
        attachments = json.loads(json.dumps(attachments).replace(str(directory), str(source.parent / "evidence")))
        task = {**self.job, "evidence": attachments}
        header = (f"OpenAI Codex vtest\n--------\nworkdir: {source}\nmodel: gpt-6-astra\nprovider: openai\n"
            f"approval: never\nsandbox: read-only\nreasoning effort: xhigh\nsession id: {self.state['usage']['thread_id']}\n--------\n")
        raw = json.dumps(self.original)
        return header + "user\nRead-only task\nTASK\n" + json.dumps(task) + "\ncodex\n" + raw + "\ntokens used\n123\n" + raw + "\n"

    def recover(self, **kwargs):
        return recovery.recover(self.db, self.job["job_id"], self.attempt, self.artifacts, self.output,
                                self.repo, hashes=self.hashes, **kwargs)

    def snapshot(self):
        with closing(store.connect(self.db)) as db:
            return {table: [tuple(row) for row in db.execute("SELECT * FROM " + table + " ORDER BY 1")]
                    for table in ("jobs", "attempts", "events", "claims", "candidates", "epoch_builds", "pipeline_lanes")}

    def test_recovery_enters_ordinary_admission_without_successful_attempt_or_new_budget(self):
        before = self.snapshot()
        self.assertEqual(self.recover(check_only=True)["status"], "checked")
        self.assertEqual(self.snapshot(), before)
        self.assertFalse(self.output.exists())
        self.assertEqual(self.recover()["status"], "recovered")
        after = self.snapshot()
        for table in ("attempts", "claims", "candidates", "epoch_builds", "pipeline_lanes"):
            self.assertEqual(after[table], before[table], table)
        with closing(store.connect(self.db)) as db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (self.job["job_id"],)).fetchone()
            receipt = json.loads(row["result_json"])
            self.assertEqual(receipt["result"], self.original)
            self.assertEqual(row["failure_reason"], recovery.FAILURE)
            self.assertEqual((row["automatic_edit_retries"], row["automatic_validation_retries"]), (0, 0))
            self.assertIsNone(db.execute("SELECT 1 FROM events WHERE entity_id=? AND event_type='supervisor-finished'",
                                        (self.job["job_id"],)).fetchone())
            proof = patch._approved(db, self.job, row)
            self.assertEqual(proof["attempt"]["stage"], "executor-failed")
            self.assertEqual(proof["result"], {**self.original, "paths": self.job["scope"]})
        ticket = patch.admit(self.db, self.job["job_id"], self.repo, self.root / "admitted", self.scope)
        with closing(store.connect(self.db)) as db:
            patch.checked(db, ticket)
        for name, data in self.data.items():
            self.assertEqual((self.artifacts / self.attempt / name).read_bytes(), data)
        with self.assertRaisesRegex(ValueError, "original terminal failed"):
            self.recover()

    def test_all_six_hashes_and_equivalent_correction_are_mandatory(self):
        before = self.snapshot()
        for name, data in self.data.items():
            (self.artifacts / self.attempt / name).write_bytes(data + b" ")
            with self.subTest(name=name), self.assertRaisesRegex(ValueError, "independently checked"):
                self.recover(check_only=True)
            (self.artifacts / self.attempt / name).write_bytes(data)
        changed = json.loads(self.data["result-corrected.json"])
        changed["summary"] = "A different disposition, not byte-equivalent normalization."
        self.write("result-corrected.json", json.dumps(changed).encode())
        with self.assertRaisesRegex(ValueError, "corrected disposition"):
            self.recover(check_only=True)
        self.assertEqual(before, self.snapshot())

    def test_forged_original_blob_proof_or_transcript_never_recovers(self):
        changed = copy.deepcopy(self.original)
        changed["paths"][next(iter(changed["paths"]))]["after"] = "0" * 40
        raw = json.dumps(changed).encode()
        self.write("result.json", raw)
        self.write("result-invalid.json", raw)
        with self.assertRaisesRegex(ValueError, "exact paths proof"):
            self.recover(check_only=True)
        for name in ("result.json", "result-invalid.json"):
            self.write(name, self.data[name])
        self.write("executor.log", self.data["executor.log"].replace(b"sandbox: read-only", b"sandbox: danger-full-access"))
        with self.assertRaisesRegex(ValueError, "transcript differs"):
            self.recover(check_only=True)

    def test_wrong_model_attempt_and_stale_lane_subject_are_rejected(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE attempts SET state_json=? WHERE id=?",
                       (json.dumps({**self.state, "reasoning_effort": "high"}), self.attempt))
        with self.assertRaisesRegex(ValueError, "provenance"):
            self.recover(check_only=True)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE attempts SET state_json=? WHERE id=?", (store.canonical_json(self.state), self.attempt))
            db.execute("UPDATE pipeline_lanes SET generation=2 WHERE id='a'")
        with self.assertRaisesRegex(ValueError, "generation"):
            self.recover(check_only=True)

    def test_peer_progress_does_not_invalidate_scoped_cas(self):
        boundary = recovery._boundary
        calls = []
        def peer(*args):
            value = boundary(*args)
            if not calls:
                with closing(store.connect(self.db)) as db, db:
                    store.record_event(db, "lane", "b", "peer-heartbeat", {})
                    db.execute("UPDATE canary_runs SET completed_epochs=completed_epochs+1")
            calls.append(True)
            return value
        with mock.patch.object(recovery, "_boundary", side_effect=peer):
            self.assertEqual(self.recover()["status"], "recovered")

    def test_same_subject_cas_change_and_event_failure_leave_attempt_spent(self):
        boundary = recovery._boundary
        calls = []
        def changed(*args):
            value = boundary(*args)
            if not calls:
                with closing(store.connect(self.db)) as db, db:
                    db.execute("UPDATE jobs SET automatic_edit_retries=1 WHERE id=?", (self.job["job_id"],))
            calls.append(True)
            return value
        with mock.patch.object(recovery, "_boundary", side_effect=changed), self.assertRaisesRegex(ValueError, "changed during"):
            self.recover()
        before = self.snapshot()
        with mock.patch.object(store, "record_event", side_effect=ValueError("injected failure")), \
                self.assertRaisesRegex(ValueError, "injected failure"):
            self.recover()
        self.assertEqual(before, self.snapshot())

    def test_retained_event_receipt_and_failed_attempt_tampering_fail_closed(self):
        self.recover()
        with closing(store.connect(self.db)) as db:
            for query, arguments in (
                ("UPDATE events SET payload_json='{}' WHERE event_type=?", (recovery.EVENT,)),
                ("UPDATE attempts SET stage='investigated' WHERE id=?", (self.attempt,)),
                ("UPDATE jobs SET automatic_edit_retries=1 WHERE id=?", (self.job["job_id"],)),
                ("UPDATE jobs SET result_json='{}' WHERE id=?", (self.job["job_id"],)),
            ):
                db.execute("BEGIN")
                db.execute(query, arguments)
                row = db.execute("SELECT * FROM jobs WHERE id=?", (self.job["job_id"],)).fetchone()
                with self.subTest(query=query), self.assertRaises(ValueError):
                    recovery.require_retained(db, self.job, row)
                db.rollback()


if __name__ == "__main__":
    unittest.main()
