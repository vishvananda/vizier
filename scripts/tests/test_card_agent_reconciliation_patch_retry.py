"""A workflow precondition continuation never renews patch/model authority."""

import copy
from contextlib import closing
import json
import unittest
from unittest import mock

from card_agent_fixtures import RECONCILIATION_PATCH as fixtures
import card_agent_reconciliation_patch as patch
import card_agent_reconciliation_patch_retry as retry
import card_agent_store as store


class ReconciliationValidationRetryTests(unittest.TestCase):
    def setUp(self):
        self.f = fixtures.ReconciliationPatchTests()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        self.value, self.build_id, worktree = self.f.reserve()
        self.applied = patch.apply_patch(self.f.db, self.f.epoch_id, self.build_id, worktree)
        names = ["reconciliation-required-tests",
            *("reconciliation-focused:" + c["candidate"]["id"] for c in self.f.contexts),
            "reconciliation-consolidation", "reconciliation-publication", "reconciliation-test-inventory",
            "reconciliation-required-test-inventory", retry.FAILED_STAGE]
        tail = [{"stage": name, "status": "passed"} for name in names]
        tail[-1]["status"] = "failed"
        self.path = self.f.root / "validation-failure.json"
        self.path.with_suffix(".log").write_text('Traceback (most recent call last):\n'
            '  File "/workflow/scripts/card_agent_test_budget.py", line 24, in apply\n' + retry.DIAGNOSTIC + '\n')
        self.report = {**copy.deepcopy(self.f.failed), "build_id": self.build_id,
            "reason": "Command '('/usr/bin/python3', '/workflow/scripts/card_agent_test_budget.py')' returned non-zero exit status 1.",
            "stages": copy.deepcopy(self.f.checkpoint["stages"]) + [self.applied] + tail,
            "semantic_reviews": copy.deepcopy(self.f.checkpoint["semantic_reviews"]),
            "log_sha256": store.sha256(self.path.with_suffix(".log")),
            "bisect": {"status": "not-needed", "gates": 0, "suspects": []}}
        self.path.write_text(json.dumps(self.report))
        fixtures.builder.finish_build(self.f.db, self.build_id, self.path, self.report)
        self.next_id = f"{self.f.epoch_id}:build-{int(self.build_id.rsplit('-', 1)[1]) + 1}"

    def prepare(self):
        return patch.prepare_build(self.f.db, self.f.epoch, self.f.contexts, self.f.repo,
                                   self.f.observed, self.f.checkpoint)

    def replace_report(self, report):
        """Create an alternative genuine failed boundary for negative fixtures."""
        path = self.f.root / ("alternative-" + str(len(list(self.f.root.glob('alternative-*')))) + ".json")
        path.write_text(json.dumps(report))
        with closing(store.connect(self.f.db)) as db, db:
            digest = store.register_artifact(db, path, "application/json")
            db.execute("UPDATE epoch_builds SET report_digest=?,failure_reason=? WHERE id=?",
                       (digest, report["reason"], self.build_id))
            db.execute("UPDATE events SET payload_json=? WHERE entity_type='epoch-build' AND entity_id=? AND event_type='epoch-build-failed'",
                       (json.dumps({"report_digest": digest, "delivery_commit": ""}), self.build_id))

    def test_restore_exact_patch_reserve_once_and_preserve_all_history(self):
        with closing(store.connect(self.f.db)) as db:
            before = {table: [tuple(row) for row in db.execute("SELECT * FROM " + table)] for table in
                      ("epoch_builds", "candidates", "attempts", "jobs", "claims", "candidate_lifecycle")}
            old_receipts = {name: patch.event(db, self.f.epoch_id, name) for name in (patch.SPENT, patch.APPLIED)}
            self.assertTrue(patch.can_resume(db, self.f.epoch_id, self.build_id))
        prepared = self.prepare()
        self.assertEqual((prepared["apply"], prepared["validate"], prepared["resume_validation"]), (False, True, True))
        self.assertEqual(prepared["checkpoint"]["target"], self.f.commit)
        self.assertEqual(prepared["checkpoint"]["tree"], self.value["patch"]["tree"])
        self.assertEqual(prepared["checkpoint"]["stages"], self.f.checkpoint["stages"] + [self.applied])
        with closing(store.connect(self.f.db)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            retry.reserve(db, self.f.epoch_id, self.next_id)
            patch.checked(db, self.value)
            with self.assertRaisesRegex(ValueError, "allowance"):
                retry.reserve(db, self.f.epoch_id, self.next_id)
            self.assertFalse(patch.can_resume(db, self.f.epoch_id, self.build_id))
            for table, expected in before.items():
                self.assertEqual([tuple(row) for row in db.execute("SELECT * FROM " + table)], expected, table)
            self.assertEqual({name: patch.event(db, self.f.epoch_id, name) for name in old_receipts}, old_receipts)
            db.execute("UPDATE epoch_builds SET failure_reason='changed' WHERE id=?", (self.build_id,))
            with self.assertRaisesRegex(ValueError, "failure changed"):
                patch.checked(db, self.value)
        with self.assertRaisesRegex(ValueError, "failure changed"):
            self.prepare()

    def test_actual_required_focused_or_later_failure_cannot_continue(self):
        offset = len(self.f.checkpoint["stages"]) + 1
        alternatives = []
        for index in (offset, offset + 1):
            other = copy.deepcopy(self.report)
            other["stages"][index]["status"] = "failed"
            alternatives.append(other)
        other = copy.deepcopy(self.report)
        other["stages"].append({"stage": "rebase-production-gate", "status": "failed"})
        alternatives.append(other)
        other = copy.deepcopy(self.report)
        other["stages"][-1]["stage"] = "reconciliation-characterization"
        alternatives.append(other)
        other = copy.deepcopy(self.report)
        other["semantic_reviews"].append({"job_id": "another-review"})
        alternatives.append(other)
        for report in alternatives:
            with self.subTest(report=report["stages"][-1]["stage"]):
                self.replace_report(report)
                with closing(store.connect(self.f.db)) as db:
                    self.assertFalse(patch.can_resume(db, self.f.epoch_id, self.build_id))
                with self.assertRaisesRegex(ValueError, "allowance is spent"):
                    self.prepare()

    def test_wrong_log_new_review_wrong_next_build_and_scope_fail_closed(self):
        original_log = self.path.with_suffix(".log").read_text()
        other = self.f.root / "wrong.log"
        other.write_text(original_log.replace(retry.DIAGNOSTIC, "ValueError: actual budget failed"))
        with closing(store.connect(self.f.db)) as db, db:
            digest = store.register_artifact(db, other, "text/plain")
        self.replace_report({**self.report, "log_sha256": digest})
        with closing(store.connect(self.f.db)) as db:
            self.assertFalse(patch.can_resume(db, self.f.epoch_id, self.build_id))
        self.replace_report(self.report)
        with closing(store.connect(self.f.db)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            with self.assertRaisesRegex(ValueError, "exact next build"):
                retry.reserve(db, self.f.epoch_id, self.next_id + "9")
            self.assertIsNone(patch.event(db, self.f.epoch_id, retry.EVENT))
            with mock.patch.object(patch, "history", return_value=self.value["subject"]["prior_review_ids"] + ["new-review"]):
                self.assertIsNone(retry.proof(db, self.value, self.build_id))
            db.execute("UPDATE pipeline_lanes SET generation=generation+1 WHERE id='a'")
            with self.assertRaisesRegex(ValueError, "generation"):
                retry.reserve(db, self.f.epoch_id, self.next_id)

    def test_retry_builder_failure_does_not_renew_and_checkpoint_tamper_rejected(self):
        checkpoint = copy.deepcopy(self.f.checkpoint)
        checkpoint["target"] = self.f.commit
        with closing(store.connect(self.f.db)) as db:
            with self.assertRaisesRegex(ValueError, "original retained checkpoint"):
                retry.prepared(db, self.value, checkpoint)
        prepared = self.prepare()
        with closing(store.connect(self.f.db)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            retry.reserve(db, self.f.epoch_id, self.next_id)
            row = dict(db.execute("SELECT * FROM epoch_builds WHERE id=?", (self.build_id,)).fetchone())
            row.update(id=self.next_id, build_number=row["build_number"] + 1, branch="card-agent/epoch-retry-failed")
            db.execute(f"INSERT INTO epoch_builds({','.join(row)}) VALUES({','.join('?' for _ in row)})", tuple(row.values()))
            self.assertFalse(patch.can_resume(db, self.f.epoch_id, self.next_id))
            with self.assertRaisesRegex(ValueError, "allowance"):
                retry.reserve(db, self.f.epoch_id, self.next_id + "1")
        with self.assertRaisesRegex(ValueError, "allowance is spent"):
            self.prepare()
        self.assertFalse(prepared["apply"])


if __name__ == "__main__":
    unittest.main()
