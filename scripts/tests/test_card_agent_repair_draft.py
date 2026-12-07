"""Actual retained editor -> Astra replan -> leased replacement draft handoff."""

import base64
from contextlib import closing
import hashlib
import json
import subprocess
import unittest
from unittest import mock

import card_agent_draft as draft
import card_agent_draft_queue as queue
import card_agent_repair_draft as handoff
import test_card_agent_repair_replan as fixtures
from test_card_agent_repair_replan import bridge, contract, replan, store


class RepairDraftTests(unittest.TestCase):
    build_once = fixtures.RepairReplanTests.build_once
    finish = fixtures.RepairReplanTests.finish
    validated_replacement = fixtures.RepairReplanTests.validated_replacement
    proposed = fixtures.RepairReplanTests.proposed

    def setUp(self):
        fixtures.RepairReplanTests.setUp(self)

    def corrected(self):
        plan, result = fixtures.RepairReplanTests.corrected(self)
        grant = result["replacements"][0]["assignment"]["path_grant"]
        grant["exact"].append("crates/vizier-magic/src/game/actions.rs")
        grant["max_changed_files"] += 1
        return plan, result

    def block_editor(self, identity):
        original = bridge.dispatch

        def dispatch(database, artifacts, request):
            if request["operation"] == "finish":
                with closing(store.connect(database)) as db:
                    job = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (identity,)).fetchone()[0])
                content = b"retained incomplete foundation\n"
                self.checkpoint = {
                    "contract": draft.CONTRACT, "schema_version": 1, "verification": "unverified",
                    "binding": draft.job_binding(job), "attempt_id": request["attempt_id"], "parent": None,
                    "files": [{"path": job["path_grant"]["exact"][0], "mode": "100644",
                               "content": base64.b64encode(content).decode(), "sha256": hashlib.sha256(content).hexdigest()}],
                    "executor_provenance": {"workflow_commit": job["base_ref"]},
                    "notes": {key: None for key in ("result", "state", "tool_state", "log")},
                }
                self.draft_path = self.root / "original-draft.json"
                self.original_digest = draft.write_json(self.draft_path, self.checkpoint)
                with closing(store.connect(database)) as db, db:
                    db.execute("BEGIN IMMEDIATE")
                    queue.register_terminal_draft(db, {**request, "draft_checkpoint": {
                        "path": str(self.draft_path), "sha256": self.original_digest}}, job, {"decision": "needs_review"})
            return original(database, artifacts, request)

        with mock.patch.object(bridge, "dispatch", side_effect=dispatch):
            fixtures.RepairReplanTests.block_editor(self, identity)

    def apply(self):
        plan, proposal = self.proposed()
        with mock.patch.object(contract, "allowed_path", return_value=True):
            admitted = replan.apply(self.db, self.epoch, plan["job_id"], proposal["manifest_path"], self.repo)
        self.new_job = admitted["jobs"][0]
        return plan

    def claim(self):
        store.set_leasing_paused(self.db, False, "execute approved replacement")
        return bridge.dispatch(self.db, self.root / "artifacts", {"operation": "claim", "worker": "local-astra"})

    def test_real_replan_claim_restores_only_binding_and_preserves_history(self):
        self.apply()
        with closing(store.connect(self.db)) as db:
            before = dict(db.execute("SELECT * FROM jobs WHERE id=?", (self.old_job,)).fetchone())
            parent = dict(db.execute("SELECT * FROM attempts WHERE job_id=?", (self.old_job,)).fetchone())
            candidates = db.execute("SELECT COUNT(*) FROM candidates").fetchone()[0]
        envelope = self.claim()
        job, attempt = envelope["job"], envelope["attempt_id"]
        authorization, checkpoint = draft.validate_continuation(envelope["draft_continuation"], job, attempt)
        self.assertEqual(checkpoint, {**self.checkpoint, "binding": draft.job_binding(job)})
        self.assertEqual(authorization["authorization"]["event_type"], handoff.EVENT)
        self.assertEqual(queue.retained_draft_continuation(self.db, self.new_job, "local-astra", attempt), envelope["draft_continuation"])
        with closing(store.connect(self.db)) as db:
            for event in ("draft-retained", "repair-replanned", "draft-continuation-issued"):
                with self.subTest(missing_issued_history=event):
                    db.execute("BEGIN IMMEDIATE")
                    db.execute("UPDATE events SET event_type='test-missing' WHERE event_type=?", (event,))
                    row = db.execute("SELECT * FROM jobs WHERE id=?", (self.new_job,)).fetchone()
                    with self.assertRaisesRegex(ValueError, "issued|envelope"):
                        handoff.continuation(db, row, attempt)
                    db.rollback()
        root = self.root / "restored"
        subprocess.run(["git", "worktree", "add", "--quiet", "--detach", str(root), job["base_ref"]], cwd=self.repo, check=True)
        report = draft.restore({"worktree": root, "continuation": self.root / "continued.json",
                                "continuation_notes": self.root / "notes.json"},
                               {**job, "base_commit": job["base_ref"], "attempt_id": attempt}, envelope["draft_continuation"])
        self.assertEqual(report["verification"], "unverified")
        self.assertEqual((root / checkpoint["files"][0]["path"]).read_bytes(), b"retained incomplete foundation\n")
        self.assertEqual(store.sha256(self.draft_path), self.original_digest)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(dict(db.execute("SELECT * FROM jobs WHERE id=?", (self.old_job,)).fetchone()), before)
            self.assertEqual(dict(db.execute("SELECT * FROM attempts WHERE id=?", (parent["id"],)).fetchone()), parent)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM candidates").fetchone()[0], candidates)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type=?", (handoff.EVENT,)).fetchone()[0], 1)
            self.assertEqual(tuple(db.execute("SELECT automatic_edit_retries,automatic_validation_retries FROM jobs WHERE id=?", (self.new_job,)).fetchone()), (0, 0))

    def test_missing_draft_starts_clean_but_unapproved_replan_never_hands_off(self):
        self.corrected()
        with closing(store.connect(self.db)) as db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (self.old_job,)).fetchone()
            self.assertIsNone(handoff.continuation(db, row, self.checkpoint["attempt_id"]))
        self.apply()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE events SET event_type='test-absent-draft' WHERE event_type='draft-retained'")
        self.assertNotIn("draft_continuation", self.claim())

    def test_tampered_history_grant_artifact_or_receipt_rejects_without_issuance(self):
        self.apply()
        # Prepare the same ordinary first replacement lease, without bridge's
        # automatic handoff, then test independent rejected snapshots.
        with mock.patch.object(queue, "retained_draft_continuation", return_value=None):
            # coordinator reexports the function, so bypass only helper dispatch.
            with mock.patch.object(handoff, "continuation", return_value=None):
                envelope = self.claim()
        with closing(store.connect(self.db)) as db:
            for sql, args in (
                ("UPDATE jobs SET result_json='{}' WHERE id=?", (self.old_job,)),
                ("UPDATE attempts SET finished_at=NULL WHERE job_id=?", (self.old_job,)),
                ("UPDATE jobs SET automatic_edit_retries=1 WHERE id=?", (self.new_job,)),
                ("UPDATE events SET payload_json='{}' WHERE event_type='epoch-repair-owner-authorized'", ()),
                ("UPDATE jobs SET job_json=json_set(job_json,'$.base_ref',?) WHERE id=?", ("a" * 40, self.new_job)),
                ("UPDATE jobs SET job_json=json_set(job_json,'$.path_grant.exact',json('[]')) WHERE id=?", (self.new_job,)),
                ("UPDATE events SET payload_json=json_set(payload_json,'$.digest',?) WHERE event_type='draft-retained'", ("b" * 64,)),
                ("UPDATE events SET event_type='test-absent-replan' WHERE event_type='epoch-repair-replan-applied'", ()),
            ):
                with self.subTest(sql=sql):
                    db.execute("BEGIN IMMEDIATE")
                    db.execute(sql, args)
                    row = db.execute("SELECT * FROM jobs WHERE id=?", (self.new_job,)).fetchone()
                    with self.assertRaises(ValueError):
                        handoff.continuation(db, row, envelope["attempt_id"])
                    db.rollback()
            self.assertFalse(db.execute("SELECT 1 FROM events WHERE event_type=?", (handoff.EVENT,)).fetchone())
        original = self.draft_path.read_bytes()
        self.draft_path.write_bytes(original + b" ")
        with self.assertRaisesRegex(ValueError, "artifact"):
            queue.retained_draft_continuation(self.db, self.new_job, "local-astra", envelope["attempt_id"])
        self.draft_path.write_bytes(original)


if __name__ == "__main__":
    unittest.main()
