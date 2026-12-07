"""Completed validation can resume one diagnosed pre-model assembly failure."""

import copy
from contextlib import closing
import json
import unittest
from unittest import mock

from test_card_agent_reconciliation_patch_retry import ReconciliationValidationRetryTests
from card_agent_fixtures import RECONCILIATION_PATCH as fixtures
import card_agent_epoch_checkpoint as checkpoints
import card_agent_reconciliation_patch as patch
import card_agent_reconciliation_patch_retry as validation
import card_agent_reconciliation_review_resume as resume
import card_agent_store as store


class ReviewAssemblyResumeTests(unittest.TestCase):
    def setUp(self):
        self.original = ReconciliationValidationRetryTests()
        self.original.setUp()
        self.addCleanup(self.original.doCleanups)
        self.f, self.value = self.original.f, self.original.value
        self.build_id = fixtures.builder.start_build(self.f.db, self.f.epoch, self.f.contexts,
            "card-agent/epoch-assembly-failed", self.f.root / "assembly-tree", "fixture",
            reconciliation_validation_retry=True)
        proof = self.f.root / "assembly-proof.json"
        proof.write_text('{"fixture": "full semantic proof checked by review assembly"}')
        self.record = {"contract": "card-characterization-refresh-v1", "status": "proven",
            "base_commit": self.f.observed, "source_commit": self.f.commit,
            "changed_state_hashes": 0, "proof": fixtures.reports.describe(proof)}
        record_path = self.f.root / "characterization-refresh.json"
        record_path.write_text(json.dumps(self.record))
        names = ["reconciliation-required-tests",
            *("reconciliation-focused:" + c["candidate"]["id"] for c in self.f.contexts),
            "reconciliation-consolidation", "reconciliation-publication", "reconciliation-test-inventory",
            "reconciliation-required-test-inventory", "reconciliation-test-budget-policy", "reconciliation-characterization"]
        stages = copy.deepcopy(self.f.checkpoint["stages"]) + [self.original.applied]
        stages += [{"stage": name, "status": "passed"} for name in names]
        stages[-1]["characterization_artifacts"] = [fixtures.reports.describe(record_path), self.record["proof"]]
        with closing(store.connect(self.f.db)) as db, db:
            fixtures.reports.register(db, stages[-1]["characterization_artifacts"])
        state = {key: copy.deepcopy(self.f.checkpoint[key]) for key in
                 ("semantic_reviews", "primary_tree", "alternate_tree", "publication_base", "rebase_count")}
        self.checkpoint = checkpoints.retain(self.f.db, self.f.epoch, self.f.contexts,
            self.f.patchtree, self.f.root / "assembly-boundary", {**state, "stages": stages})
        try:
            with fixtures.builder.build_step(self.f.db, self.build_id, "semantic-review", mode="review"):
                raise ValueError(resume.DIAGNOSTIC)
        except ValueError:
            pass
        self.path = self.f.root / "assembly-failure.json"
        self.path.with_suffix(".log").write_text("Completed reconciliation characterization\n")
        self.report = {**copy.deepcopy(self.original.report), "build_id": self.build_id,
            "reason": resume.DIAGNOSTIC, "stages": stages,
            "log_sha256": store.sha256(self.path.with_suffix(".log"))}
        self.path.write_text(json.dumps(self.report))
        fixtures.builder.finish_build(self.f.db, self.build_id, self.path, self.report)
        self.next_id = f"{self.f.epoch_id}:build-{int(self.build_id.rsplit('-', 1)[1]) + 1}"

    def prepare(self, checkpoint=None):
        return patch.prepare_build(self.f.db, self.f.epoch, self.f.contexts, self.f.repo,
                                   self.f.observed, self.checkpoint if checkpoint is None else checkpoint)

    def test_exact_restore_once_preserves_validation_patch_and_job_history(self):
        prepared = self.prepare()
        self.assertEqual(prepared["checkpoint"], self.checkpoint)
        self.assertFalse(prepared["apply"])
        self.assertTrue(prepared["resume_review_assembly"])
        self.assertNotIn("validate", prepared)
        with closing(store.connect(self.f.db)) as db, db:
            before = {table: [tuple(r) for r in db.execute("SELECT * FROM " + table)] for table in
                      ("epoch_builds", "jobs", "attempts", "candidates", "claims", "lane_jobs", "candidate_lifecycle")}
            events = {name: patch.event(db, self.f.epoch_id, name) for name in
                      (patch.SPENT, patch.APPLIED, validation.EVENT)}
            self.assertTrue(patch.can_resume(db, self.f.epoch_id, self.build_id))
            db.execute("BEGIN IMMEDIATE")
            resume.reserve(db, self.f.epoch_id, self.next_id)
            patch.checked(db, self.value)
            self.assertFalse(patch.can_resume(db, self.f.epoch_id, self.build_id))
            self.assertIsNone(patch.event(db, self.f.epoch_id, patch.REVIEW))
            with self.assertRaisesRegex(ValueError, "allowance"):
                resume.reserve(db, self.f.epoch_id, self.next_id)
            for table, old in before.items():
                self.assertEqual([tuple(r) for r in db.execute("SELECT * FROM " + table)], old)
            self.assertEqual({name: patch.event(db, self.f.epoch_id, name) for name in events}, events)

    def test_failed_check_wrong_diagnostic_and_later_review_cannot_resume(self):
        with closing(store.connect(self.f.db)) as db:
            for change in (lambda r: r.update(reason="actual proof failure"),
                           lambda r: r["stages"][-2].update(status="failed"),
                           lambda r: r["stages"].append({"stage": "rebase-production-gate", "status": "failed"}),
                           lambda r: r["semantic_reviews"].append({"job_id": "new-review"})):
                db.execute("SAVEPOINT negative")
                report = copy.deepcopy(self.report)
                change(report)
                path = self.f.root / (fixtures.review.digest(report) + ".json")
                path.write_text(json.dumps(report))
                checksum = store.register_artifact(db, path, "application/json")
                db.execute("UPDATE epoch_builds SET report_digest=?,failure_reason=? WHERE id=?",
                           (checksum, report["reason"], self.build_id))
                self.assertIsNone(resume.proof(db, self.value, self.build_id))
                db.execute("ROLLBACK TO negative")
                db.execute("RELEASE negative")
            with mock.patch.object(patch, "history", return_value=self.value["subject"]["prior_review_ids"] + ["another"]):
                self.assertIsNone(resume.proof(db, self.value, self.build_id))

    def test_checkpoint_target_artifact_and_build_lifetime_fenced(self):
        wrong = {**self.checkpoint, "target": "f" * 40}
        with self.assertRaisesRegex(ValueError, "exact completed checkpoint"):
            self.prepare(wrong)
        with closing(store.connect(self.f.db)) as db:
            for sql, args in (
                ("DELETE FROM artifacts WHERE digest=?", (self.record["proof"]["sha256"],)),
                ("UPDATE epoch_builds SET started_at='9999' WHERE id=?", (self.build_id,)),
                ("UPDATE events SET payload_json='{}' WHERE entity_id=? AND event_type='epoch-build-step-finished'",
                 (self.build_id,)),
            ):
                db.execute("SAVEPOINT negative")
                db.execute(sql, args)
                self.assertIsNone(resume.proof(db, self.value, self.build_id))
                db.execute("ROLLBACK TO negative")
                db.execute("RELEASE negative")

    def test_reservation_rollback_scope_and_retained_failure_remain_fenced(self):
        with closing(store.connect(self.f.db)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            with self.assertRaisesRegex(ValueError, "exact next build"):
                resume.reserve(db, self.f.epoch_id, self.next_id + "9")
            self.assertIsNone(patch.event(db, self.f.epoch_id, resume.EVENT))
            db.execute("SAVEPOINT reservation")
            resume.reserve(db, self.f.epoch_id, self.next_id)
            db.execute("ROLLBACK TO reservation")
            db.execute("RELEASE reservation")
            self.assertTrue(patch.can_resume(db, self.f.epoch_id, self.build_id))
            resume.reserve(db, self.f.epoch_id, self.next_id)
            db.execute("UPDATE epoch_builds SET failure_reason='changed' WHERE id=?", (self.build_id,))
            with self.assertRaisesRegex(ValueError, "exact failed validation"):
                patch.checked(db, self.value)


if __name__ == "__main__":
    unittest.main()
