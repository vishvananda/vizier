from contextlib import closing
import base64
import copy
import hashlib
import json
from pathlib import Path
import unittest
from unittest import mock

import test_card_agent_repair_scope_proposal as fixtures
from test_card_agent_astra import bridge
import card_agent_scope_output_recovery as recovery
import card_agent_repair_scope_proposal as scope
import card_agent_supervisor_contract as contract
import card_agent_store as store


class ScopeOutputRecoveryTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.ScopeProposalTests()
        self.addCleanup(self.fixture.doCleanups)
        self.fixture.setUp()
        self.db, self.root, self.repo = self.fixture.db, self.fixture.root, self.fixture.repo
        self.plan, self.original = self.fixture.proposal()
        del self.original["compatibility"]
        self.artifacts = self.root / "artifacts"
        envelope = bridge.dispatch(self.db, self.artifacts, {"operation": "claim", "worker": "retained-astra",
                                                          "scope_proposal": self.plan["job_id"]})
        self.attempt = envelope["attempt_id"]
        self.lease = {"job_id": self.plan["job_id"], "attempt_id": self.attempt, "worker": "retained-astra"}
        self.thread = "01234567-1234-1234-1234-123456789abc"
        state = {"stage": "editing", "model": "gpt-6-astra", "reasoning_effort": "xhigh", "placement": "local",
                 "profile": "astra-supervise", "host": "test-mac", "usage": {"thread_id": self.thread}}
        bridge.dispatch(self.db, self.artifacts, {"operation": "heartbeat", **self.lease, "state": state})
        self.raw = json.dumps(self.original).encode()
        self.log = self.transcript(self.original).encode()
        for name, data in (("result.json", self.raw), ("executor.log", self.log)):
            bridge.dispatch(self.db, self.artifacts, {"operation": "put", **self.lease, "name": name,
                "data": base64.b64encode(data).decode(), "sha256": hashlib.sha256(data).hexdigest()})
        bridge.dispatch(self.db, self.artifacts, {"operation": "fail", **self.lease, "reason": recovery.FAILURE})

    def transcript(self, result):
        source = Path("/Users/test/attempts") / self.attempt / "review/source"
        task = {**self.plan, "evidence": [{"label": e["label"], "sha256": e["sha256"],
                 "path": str(source.parent / "evidence" / f"{i}.txt")} for i, e in enumerate(self.plan["evidence"])]}
        header = (f"OpenAI Codex vtest\n--------\nworkdir: {source}\nmodel: gpt-6-astra\nprovider: openai\n"
                  f"approval: never\nsandbox: read-only\nreasoning effort: xhigh\nsession id: {self.thread}\n--------\n")
        return header + "user\nRead-only task\nTASK\n" + json.dumps(task) + "\ncodex\n" + json.dumps(result) + "\ntokens used\n123\n" + json.dumps(result) + "\n"

    def recover(self, **kwargs):
        arguments = {"result_sha256": hashlib.sha256(self.raw).hexdigest(),
                     "executor_log_sha256": hashlib.sha256(self.log).hexdigest(), **kwargs}
        with mock.patch.object(contract, "allowed_path", return_value=True):
            return recovery.recover(self.db, self.plan["job_id"], self.attempt,
                                    self.artifacts, self.root / "recovered", self.repo, **arguments)

    def test_recovers_original_only_preserving_failure_attempt_counters_and_normal_authorization(self):
        before = self.fixture.snapshot()
        self.assertEqual(self.recover(check_only=True)["status"], "checked")
        self.assertEqual(self.fixture.snapshot(), before)
        self.assertFalse((self.root / "recovered").exists())
        recovered = self.recover()
        self.assertEqual(recovered["status"], "recovered")
        after = self.fixture.snapshot()
        for table in ("attempts", "claims", "candidates", "validations"):
            self.assertEqual(before[table], after[table])
        with closing(store.connect(self.db)) as db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (self.plan["job_id"],)).fetchone()
            self.assertEqual(row["failure_reason"], recovery.FAILURE)
            receipt = json.loads(row["result_json"])
            self.assertFalse(receipt["recovery"]["new_model_execution"])
            self.assertEqual({k: v for k, v in receipt["result"].items() if k != "compatibility"}, self.original)
            self.assertTrue(db.execute("SELECT 1 FROM events WHERE event_type='job-failed' AND entity_id=?",
                                       (self.plan["job_id"],)).fetchone())
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type=?", (recovery.EVENT,)).fetchone()[0], 1)
            for data in (self.raw, self.log):
                self.assertTrue(db.execute("SELECT 1 FROM artifacts WHERE digest=?", (hashlib.sha256(data).hexdigest(),)).fetchone())
        with mock.patch.object(contract, "allowed_path", return_value=True):
            prepared = scope.prepare(self.db, self.fixture.epoch, self.plan["job_id"], self.root / "scope", self.repo)
            self.assertEqual(prepared["status"], "ready")
            self.assertEqual(scope.apply(self.db, self.fixture.epoch, self.plan["job_id"], prepared["manifest_path"],
                                        prepared["supersedes"], self.repo)["status"], "amended")
        with self.assertRaisesRegex(ValueError, "already consumed"):
            self.recover()

    def test_changed_digest_or_thread_or_failure_rolls_back(self):
        before = self.fixture.snapshot()
        with self.assertRaisesRegex(ValueError, "independently checked"):
            self.recover(result_sha256="a" * 64)
        self.assertEqual(before, self.fixture.snapshot())
        with closing(store.connect(self.db)) as db, db:
            state = json.loads(db.execute("SELECT state_json FROM attempts WHERE id=?", (self.attempt,)).fetchone()[0])
            state["usage"]["thread_id"] = "11111111-1234-1234-1234-123456789abc"
            db.execute("UPDATE attempts SET state_json=? WHERE id=?", (json.dumps(state), self.attempt))
        before = self.fixture.snapshot()
        with self.assertRaisesRegex(ValueError, "model/session"):
            self.recover()
        self.assertEqual(before, self.fixture.snapshot())
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET failure_reason='executor failed' WHERE id=?", (self.plan["job_id"],))
        before = self.fixture.snapshot()
        with self.assertRaisesRegex(ValueError, "exact original failed"):
            self.recover()
        self.assertEqual(before, self.fixture.snapshot())

    def test_transcript_cannot_supply_another_task_or_corrected_result(self):
        state = {"usage": {"thread_id": self.thread}}
        bad = copy.deepcopy(self.original)
        bad["summary"] = "Changed model decision"
        with self.assertRaisesRegex(ValueError, "original terminal"):
            recovery.transcript_proof(self.log, self.plan, self.attempt, state, bad)
        wrong = {**self.plan, "base_ref": "f" * 40}
        with self.assertRaisesRegex(ValueError, "another retained task"):
            recovery.transcript_proof(self.log, wrong, self.attempt, state, self.original)
        without_thread = {"usage": {}}
        with self.assertRaisesRegex(ValueError, "model/session"):
            recovery.transcript_proof(self.log, self.plan, self.attempt, without_thread, self.original)

    def test_unpaused_or_owned_queue_and_newer_attempt_cannot_recover(self):
        store.set_leasing_paused(self.db, False, "active")
        with self.assertRaisesRegex(ValueError, "paused, quiescent"):
            self.recover()
        store.set_leasing_paused(self.db, True, "stopped")
        with closing(store.connect(self.db)) as db, db:
            store.acquire_lease_authority(db, "new-parent")
        with self.assertRaisesRegex(ValueError, "another lease authority"):
            self.recover()
        with closing(store.connect(self.db)) as db, db:
            store.release_lease_authority(db, "new-parent")
            db.execute("UPDATE attempts SET attempt_number=2 WHERE id=?", (self.attempt,))
        before = self.fixture.snapshot()
        with self.assertRaisesRegex(ValueError, "exact original failed"):
            self.recover()
        self.assertEqual(before, self.fixture.snapshot())


if __name__ == "__main__":
    unittest.main()
