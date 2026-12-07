"""The patch pilot uses normal review checkpoints, gate and acceptance."""

from contextlib import closing
import base64
import hashlib
import json
import unittest
from unittest import mock

from card_agent_fixtures import RECONCILIATION_PATCH as fixtures
import card_agent_lane_epoch as epoch_controller
import card_agent_lane_claims as claims
import card_agent_reconciliation_dispatch as dispatch
import card_agent_reconciliation_patch as patch
import card_agent_review as review
import card_agent_review_evidence as evidence
import card_agent_store as store
from card_agent_profiles import invocation, lane_receipt

builder, lanes = fixtures.builder, fixtures.lanes


class ReconciliationBuildTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.ReconciliationPatchTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.f = self.fixture

    def build(self, name, *, assembly=None, runner=None):
        with mock.patch.object(builder, "materialize_snapshots"), mock.patch.object(builder, "require_capacity"), \
             mock.patch.object(evidence, "epoch_items", side_effect=assembly, return_value=[]):
            return builder.build_epoch(self.f.db, self.f.epoch_id, self.f.root / name,
                "card-agent/epoch-" + name, self.f.root / (name + ".json"), repo=self.f.repo,
                current_main=self.f.observed, review_timeout=0, stage_runner=runner or self.f.fixture.stage)

    def test_real_review_wait_reuses_patch_then_accepts_exact_gate(self):
        ticket = self.f.admit()
        self.review_wait_then_accept(ticket)

    def test_validation_continuation_reaches_review_and_gate_without_reapplication(self):
        from test_card_agent_reconciliation_patch_retry import ReconciliationValidationRetryTests
        import card_agent_reconciliation_patch_retry as retry

        retained = ReconciliationValidationRetryTests()
        retained.setUp()
        self.addCleanup(retained.doCleanups)
        self.f = retained.f
        with mock.patch.object(patch, "apply_patch", side_effect=AssertionError("patch is already applied")):
            self.review_wait_then_accept(retained.value)
        with closing(store.connect(self.f.db)) as db:
            patch.checked(db, retained.value)
            event = patch.event(db, self.f.epoch_id, retry.EVENT)
            self.assertEqual(event["build_id"], retained.next_id)
            self.assertEqual(event["evidence"]["failed_build"]["id"], retained.build_id)
            self.assertEqual(db.execute("SELECT status FROM epoch_builds WHERE id=?", (retained.build_id,)).fetchone()[0], "failed")

    def test_review_assembly_resume_uses_completed_validation_checkpoint(self):
        import card_agent_reconciliation_review_resume as resume
        from test_card_agent_reconciliation_patch_retry import ReconciliationValidationRetryTests

        retained = ReconciliationValidationRetryTests()
        retained.setUp()
        self.addCleanup(retained.doCleanups)
        self.f = retained.f
        ticket = retained.value
        with closing(store.connect(self.f.db)) as db:
            lanes.resume_lane(db, "a", 1, self.f.owner)

        def stage(command, cwd, log, name):
            result = self.f.fixture.stage(command, cwd, log, name)
            if name == "reconciliation-characterization":
                proof = self.f.root / "assembly-paired-proof.json"
                proof.write_text('{"fixture": "proof bytes checked by evidence tests"}')
                proof_metadata = fixtures.reports.describe(proof)
                path = self.f.root / "characterization-refresh.json"
                path.write_text(json.dumps({"contract": "card-characterization-refresh-v1", "status": "proven",
                    "base_commit": self.f.observed, "source_commit": fixtures.publisher.git(cwd, "rev-parse", "HEAD"),
                    "changed_state_hashes": 0, "proof": proof_metadata}))
                result["characterization_artifacts"] = [fixtures.reports.describe(path), proof_metadata]
            return result

        failure = self.build("assembly-failed", runner=stage,
                             assembly=ValueError("characterization proof is stale for the current source tree"))
        self.assertEqual(failure["status"], "failed")
        self.assertTrue(all(stage["status"] == "passed" for stage in failure["stages"]))
        with closing(store.connect(self.f.db)) as db:
            self.assertIsNone(patch.event(db, self.f.epoch_id, patch.REVIEW))
            self.assertTrue(patch.can_resume(db, self.f.epoch_id, failure["build_id"]))
        with mock.patch.object(patch, "apply_patch", side_effect=AssertionError("patch is already applied")):
            self.review_wait_then_accept(ticket, required_runs=0)
        with closing(store.connect(self.f.db)) as db:
            patch.checked(db, ticket)
            self.assertIsNotNone(patch.event(db, self.f.epoch_id, resume.EVENT))
            self.assertEqual(db.execute("SELECT status FROM epoch_builds WHERE id=?", (failure["build_id"],)).fetchone()[0], "failed")

    def review_wait_then_accept(self, ticket, *, required_runs=1):
        with closing(store.connect(self.f.db)) as db:
            lanes.resume_lane(db, "a", 1, self.f.owner)
        self.f.fixture.stages.clear()
        with mock.patch("card_agent_lane_correction.prepare_build", side_effect=AssertionError("spent old ticket must not run")):
            waiting = self.build("patch-await-review")
            repeated = self.build("patch-still-await-review")
        self.assertEqual(waiting["status"], "waiting-review", waiting["reason"])
        self.assertEqual(repeated["status"], "waiting-review", repeated["reason"])
        with closing(store.connect(self.f.db)) as db, db:
            review_id = patch.event(db, self.f.epoch_id, patch.REVIEW)["job_id"]
            row = db.execute("SELECT * FROM jobs WHERE id=?", (review_id,)).fetchone()
            job = json.loads(row["job_json"])
            tree = fixtures.publisher.exact_commit(self.f.repo, job["base_ref"])
            receipt = {"policy": review.POLICY, "job_digest": review.digest(job), "commit": job["base_ref"], "tree": tree,
                "result": {"decision": "approve", "summary": "Approve the exact repaired tree.", "findings": [],
                           "evidence": [item["label"] for item in job["evidence"]]},
                "execution": lane_receipt("astra-review")}
            db.execute("UPDATE jobs SET status='reviewed',result_json=? WHERE id=?", (json.dumps(receipt), job["job_id"]))
        ready = self.build("patch-reviewed")
        self.assertEqual(ready["status"], "ready", ready["reason"])
        self.assertEqual(ready["delivery_commit"], job["base_ref"])
        self.assertEqual(ready["rebase_count"], 1)
        self.assertEqual(ready["publication_base"], self.f.observed)
        self.assertEqual(self.f.fixture.stages.count("reconciliation-required-tests"), required_runs)
        self.assertEqual(self.f.fixture.stages.count("rebase-production-gate"), 1)
        builder.accept_build(self.f.db, ready["build_id"], self.f.repo)
        with closing(store.connect(self.f.db)) as db:
            for name in (patch.SPENT, patch.APPLIED, patch.REVIEW):
                self.assertEqual(db.execute("SELECT count(*) FROM events WHERE event_type=?", (name,)).fetchone()[0], 1)
            self.assertEqual(len(patch.history(db, self.f.epoch_id)), len(ticket["subject"]["prior_review_ids"]) + 1)
            self.assertEqual(lanes.lane(db, "b"), self.f.fixture.peer)

    def test_pending_approval_routes_without_unpausing_unrelated_work(self):
        job = patch.enqueue(self.f.db, self.f.plan(), self.f.repo, self.f.root / "queued", self.f.scope)
        with closing(store.connect(self.f.db)) as db, mock.patch.object(dispatch, "ROOT", self.f.repo):
            row = db.execute("SELECT * FROM jobs WHERE id=?", (job["job_id"],)).fetchone()
            self.assertTrue(claims.ready(db, row, self.f.owner))
            self.assertEqual(claims.context(db, job["job_id"])["id"], "a")
            self.assertFalse(claims.ready(db, row, self.f.owner, lane_id="b", generation=1))
            self.assertTrue(lanes.lane(db, "a")["pause_reason"])
            lanes.resume_lane(db, "a", 1, self.f.owner)
            saved = lanes.lane(db, "a")
        engine = epoch_controller.LaneEpoch(self.f.db, "a", 1, self.f.owner, self.f.repo,
            self.f.root / "controller", json.loads(self.f.epoch["workflow_versions_json"]), 12)
        result = engine.plan_repair(saved, self.f.failed)
        self.assertEqual(result["status"], "waiting-integration-approval")
        self.assertEqual(result["job_id"], job["job_id"])

    def test_shared_bridge_records_real_approval_lifecycle(self):
        from test_card_agent_astra import bridge, review as executor
        job = patch.enqueue(self.f.db, self.f.plan(), self.f.repo, self.f.root / "queued", self.f.scope)
        self.assertIs(executor.contract_for(job), patch)
        directory = self.f.root / "transport"
        with mock.patch.object(dispatch, "ROOT", self.f.repo):
            envelope = bridge.dispatch(self.f.db, directory,
                {"operation": "claim", "worker": "patch-reviewer", "authority": self.f.owner})
            self.assertEqual(envelope["job"], job)
            lease = {"job_id": job["job_id"], "worker": "patch-reviewer", "authority": self.f.owner,
                     "attempt_id": envelope["attempt_id"]}
            bridge.dispatch(self.f.db, directory, {"operation": "heartbeat", **lease})
            header, _ = patch.context(job)
            result = {"decision": "approve", "summary": "Approve unchanged production code and complete fixture assertions.",
                "subject_digest": header["subject_digest"], "patch_commit": job["base_ref"],
                "paths": job["scope"], "tests": fixtures.TESTS, "compatibility": "unchanged",
                "evidence": [item["label"] for item in job["evidence"]]}
            receipt = {"policy": patch.POLICY, "job_digest": review.digest(job), "commit": job["base_ref"],
                "tree": header["patch"]["tree"], "wall_seconds": 1, "result": result,
                "execution": lane_receipt(job["execution_profile"])}
            encoded = store.canonical_json(receipt).encode()
            bridge.dispatch(self.f.db, directory, {"operation": "put", **lease, "name": "review.json",
                "data": base64.b64encode(encoded).decode(), "sha256": hashlib.sha256(encoded).hexdigest()})
            state = store.canonical_json({**invocation(job["execution_profile"]), "stage": "editing"}).encode()
            bridge.dispatch(self.f.db, directory, {"operation": "put", **lease, "name": "state.json",
                "data": base64.b64encode(state).decode(), "sha256": hashlib.sha256(state).hexdigest()})
            bridge.dispatch(self.f.db, directory, {"operation": "finish", **lease})
        ticket = patch.admit(self.f.db, job["job_id"], self.f.repo, self.f.root / "admitted", self.f.scope)
        self.assertEqual(ticket["job_id"], job["job_id"])
        with closing(store.connect(self.f.db)) as db:
            self.assertTrue(lanes.lane(db, "a")["pause_reason"])
            self.assertFalse(patch.pending_status(db, self.f.epoch_id))
