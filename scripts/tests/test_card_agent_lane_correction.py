"""Real frozen artifacts, Git reconstruction and one-use correction authority."""

import copy
from contextlib import closing
import json
from pathlib import Path
import subprocess
import unittest
from unittest import mock

import test_card_agent_lane_observation as fixtures
import card_agent_lane_correction as correction
import card_agent_lanes as lanes
import card_agent_publish as publisher
import card_agent_semantic_gate as semantic
import card_agent_store as store
from card_agent_profiles import lane_receipt

builder = fixtures.builder
helpers = fixtures.helpers
SOURCE = "crates/vizier-service-protocol/src/lib.rs"
CONSTANT = "EXPLICIT_CREATE_SCHEMA_VERSION"


class LaneCorrectionTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.LaneObservationTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo, self.root = self.fixture.db, self.fixture.repo, self.fixture.root
        self.epoch_id, self.owner = self.fixture.fixture.epoch_id, self.fixture.owner
        external = self.fixture.external
        self.entry = {"id": "explicit-create", "path": SOURCE, "constant": CONSTANT, "baseline": 2,
                      "owner": "explicit creation protocol", "decision": "Bump incompatible requests."}
        self.write(external, SOURCE, f"pub const {CONSTANT}: u32 = 2;\n")
        self.write(external, correction.LEDGER, json.dumps({"schema_version": 1, "boundaries": []}))
        self.write(external, correction.TESTS, "import unittest\nclass Existing(unittest.TestCase):\n    def test_original(self):\n        self.assertTrue(True)\n")
        helpers.run(("git", "add", "."), external)
        helpers.run(("git", "commit", "-qm", "Upstream missing owner"), external)
        self.observed = publisher.git(external, "rev-parse", "HEAD")
        helpers.run(("git", "push", "--quiet", "origin", "HEAD:refs/heads/main"), external)
        self.fixture.prepare()
        self.write(external, correction.LEDGER, json.dumps({"schema_version": 1, "boundaries": [self.entry]}))
        self.write(external, correction.TESTS, (external / correction.TESTS).read_text() +
                   "    def test_added_owner(self):\n        self.assertEqual(2, 2)\n")
        helpers.run(("git", "commit", "-qam", "Correct metadata and add regression"), external)
        self.commit = publisher.git(external, "rev-parse", "HEAD")
        publisher.git(self.repo, "fetch", "--no-tags", "--no-write-fetch-head", str(external), self.commit)
        self.diagnostic = "architecture debt: version declaration has no compatibility owner: " + SOURCE + "::" + CONSTANT
        def fail(command, cwd, log, stage):
            if stage.startswith("rebase-focused:"):
                log.write(self.diagnostic + "\n")
                log.flush()
                raise subprocess.CalledProcessError(2, command)
            return self.fixture.stage(command, cwd, log, stage)
        with mock.patch.object(builder, "materialize_snapshots"), mock.patch.object(builder, "require_capacity"), \
             mock.patch.object(builder, "review_epoch", side_effect=self.fixture.approve):
            self.failed = builder.build_epoch(self.db, self.epoch_id, self.root / "failed-worktree",
                "card-agent/epoch-failed-correction", self.root / "failed.json", repo=self.repo,
                current_main=self.observed, stage_runner=fail)
        self.assertEqual(self.failed["status"], "failed")
        self.assertEqual(self.failed["rebase_count"], 1)
        self.assertTrue(self.failed["stages"][-1]["stage"].startswith("rebase-focused:"))
        with closing(store.connect(self.db)) as db:
            lanes.pause_lane(db, "a", 1, self.failed["reason"], self.owner)
        self.scope = {"lane_id": "a", "generation": 1, "authority": self.owner}

    @staticmethod
    def write(root, name, content):
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content)

    def authorize(self):
        return correction.authorize(self.db, "a", 1, self.owner, self.repo, self.commit,
            self.root / "correction-ledger", approved_by="fixture-owner", reason="Correct one upstream metadata omission.")

    def reserve(self):
        value = self.authorize()
        with closing(store.connect(self.db)) as db:
            lanes.resume_lane(db, "a", 1, self.owner)
        contexts, epoch = builder.epoch_context(self.db, self.epoch_id)
        checkpoint = builder.checkpoints.restore(self.db, epoch, contexts, self.repo)
        prepared = correction.prepare_build(self.db, epoch, contexts, self.repo, self.observed, checkpoint)
        self.assertEqual(prepared["correction"], value)
        number = value["failed_build"]["build_number"] + 1
        build_id = f"{self.epoch_id}:build-{number}"
        with closing(store.connect(self.db)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            correction.reserve_build(db, self.epoch_id, build_id)
            db.execute("INSERT INTO epoch_builds(id,epoch_id,build_number,status,executor,branch,worktree,frozen_base,started_at,updated_at) "
                "VALUES(?,?,?,'building','fixture','card-agent/epoch-corrected',?,?,?,?)",
                (build_id, self.epoch_id, number, str(self.root / "corrected"), epoch["base_commit"], store.now(), store.now()))
        worktree = self.root / "corrected"
        publisher.git(self.repo, "worktree", "add", "-b", "card-agent/epoch-corrected", str(worktree), checkpoint["target"])
        publisher.git(worktree, "rebase", "--onto", self.observed, epoch["base_commit"], "card-agent/epoch-corrected")
        return value, build_id, worktree, contexts, epoch

    def test_authorization_preserves_every_old_row_and_is_idempotent(self):
        with closing(store.connect(self.db)) as db:
            before = {table: [tuple(row) for row in db.execute("SELECT * FROM " + table)]
                      for table in ("jobs", "candidates", "claims", "attempts", "epoch_builds", "epoch_candidates", "pipeline_lanes")}
        value = self.authorize()
        self.assertEqual(self.authorize(), value)
        with closing(store.connect(self.db)) as db:
            for table, rows in before.items():
                self.assertEqual([tuple(row) for row in db.execute("SELECT * FROM " + table)], rows, table)
            self.assertTrue(correction.can_resume(db, self.epoch_id, self.failed["build_id"]))
            self.assertEqual(db.execute("SELECT count(*) FROM events WHERE event_type=?", (correction.EVENT,)).fetchone()[0], 1)
        with self.assertRaisesRegex(ValueError, "superseded"):
            publisher.accepted_proof(self.db, value["accepted_build"]["id"], self.repo)

    def test_one_build_one_exact_review_and_pending_checkpoint_resume(self):
        value, build_id, worktree, contexts, epoch = self.reserve()
        stage = correction.apply_patch(self.db, self.epoch_id, build_id, worktree)
        self.assertEqual(publisher.git(worktree, "rev-parse", "HEAD^{tree}"), value["corrected_tree"])
        with self.assertRaisesRegex(ValueError, "only once"):
            correction.apply_patch(self.db, self.epoch_id, build_id, worktree)
        stages = [stage, {"stage": "rebase-characterization", "status": "passed"}]
        boundary = builder.checkpoints.retain(self.db, epoch, contexts, worktree, self.root / "corrected-boundary", {
            "stages": stages, "semantic_reviews": [], "primary_tree": value["accepted_build"]["delivery_tree"],
            "alternate_tree": value["accepted_build"]["delivery_tree"], "publication_base": self.observed, "rebase_count": 1})
        job = semantic.review_job(worktree, self.observed, boundary["target"], f"Frozen epoch {self.epoch_id}",
            f"epoch-{self.epoch_id}", {"candidate_ids": boundary["candidate_ids"], "stages": stages})
        with closing(store.connect(self.db)) as db, db:
            authorization = correction.review_authorization(db, job, correction.history(db, self.epoch_id))
            self.assertIsNotNone(authorization)
            changed = copy.deepcopy(job)
            changed["base_ref"] = self.observed
            with self.assertRaisesRegex(ValueError, "corrected checkpoint"):
                correction.review_authorization(db, changed, correction.history(db, self.epoch_id))
            correction.require_enqueue(db, job, authorization, correction.review.digest(value), self.scope)
            self.assertIsNone(correction.review_authorization(db, job, correction.history(db, self.epoch_id)))
            db.execute("UPDATE epoch_builds SET status='waiting-review' WHERE id=?", (build_id,))
        restored = builder.checkpoints.restore(self.db, epoch, contexts, self.repo)
        self.assertEqual(restored, boundary)
        self.assertIsNone(correction.prepare_build(self.db, epoch, contexts, self.repo, self.observed, restored))
        with closing(store.connect(self.db)) as db:
            self.assertFalse(correction.can_resume(db, self.epoch_id, self.failed["build_id"]))
            with self.assertRaisesRegex(ValueError, "spent or stale"):
                correction.reserve_build(db, self.epoch_id, build_id + "-again")

    def test_wrong_generation_foreign_claim_live_build_and_publication_intent_reject(self):
        with self.assertRaisesRegex(ValueError, "generation"):
            correction.authorize(self.db, "a", 2, self.owner, self.repo, self.commit, self.root / "bad", approved_by="owner", reason="Fix.")
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO claims(claim_key,job_id,claim_kind) VALUES(?,?,'path')", ("path:" + correction.LEDGER, self.fixture.fixture.job_id))
        with self.assertRaises(ValueError):
            self.authorize()
        with closing(store.connect(self.db)) as db, db:
            db.execute("DELETE FROM claims WHERE claim_key=?", ("path:" + correction.LEDGER,))
            db.execute("UPDATE epoch_builds SET status='building' WHERE id=?", (self.failed["build_id"],))
        with self.assertRaisesRegex(ValueError, "quiescent"):
            self.authorize()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE epoch_builds SET status='failed' WHERE id=?", (self.failed["build_id"],))
            store.record_event(db, "epoch-build", self.failed["build_id"], "publication-intended", {})
        with self.assertRaisesRegex(ValueError, "publisher"):
            self.authorize()

    def test_six_reviews_exhausted_and_five_permits_exactly_one(self):
        with closing(store.connect(self.db)) as db, db:
            original = dict(db.execute("SELECT * FROM jobs WHERE kind='semantic-review' LIMIT 1").fetchone())
            job = json.loads(original["job_json"])
            for index in range(5):
                altered = {**job, "job_id": f"review-budget-{index}"}
                db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                    "VALUES(?,?,'semantic-review','D',1,'reviewed',?,'old','old')", (altered["job_id"], original["wave_id"], json.dumps(altered)))
        with self.assertRaisesRegex(ValueError, "budget exhausted"):
            self.authorize()
        with closing(store.connect(self.db)) as db, db:
            db.execute("DELETE FROM jobs WHERE id='review-budget-4'")
        self.assertEqual(len(self.authorize()["prior_review_ids"]), 5)

    def test_scoped_cas_ignores_peer_event_but_rejects_parent_change(self):
        original = correction.metadata_patch
        def peer(*args):
            value = original(*args)
            with closing(store.connect(self.db)) as db, db:
                store.record_event(db, "lane", "b", "unrelated-heartbeat", {})
            return value
        with mock.patch.object(correction, "metadata_patch", side_effect=peer):
            self.authorize()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET current_base=? WHERE id=?", (self.observed, self.owner))
        with closing(store.connect(self.db)) as db, self.assertRaisesRegex(ValueError, "pin boundary"):
            correction.can_resume(db, self.epoch_id, self.failed["build_id"])

    def test_patch_rejects_runtime_changes_ledger_rewrites_and_modified_existing_test(self):
        self.assertEqual(correction.metadata_patch(self.repo, self.observed, self.commit)["boundary"], self.entry)
        with self.assertRaisesRegex(ValueError, "regression methods"):
            correction._regression("class Tests:\n    def test_old(self):\n        pass\n",
                "class Tests:\n    def test_old(self):\n        raise Exception()\n    def test_new(self):\n        pass\n")
        external = self.fixture.external
        helpers.run(("git", "checkout", "--quiet", "--detach", self.observed), external)
        self.write(external, SOURCE, f"pub const {CONSTANT}: u32 = 3;\n")
        helpers.run(("git", "commit", "-qam", "Change runtime"), external)
        bad = publisher.git(external, "rev-parse", "HEAD")
        publisher.git(self.repo, "fetch", "--no-tags", "--no-write-fetch-head", str(external), bad)
        with self.assertRaisesRegex(ValueError, "only the owner ledger"):
            correction.metadata_patch(self.repo, self.observed, bad)

    def test_real_builder_waits_and_resumes_same_corrected_review_without_second_spend(self):
        value = self.authorize()
        with closing(store.connect(self.db)) as db:
            lanes.resume_lane(db, "a", 1, self.owner)
        self.fixture.stages.clear()
        import card_agent_review_evidence as evidence
        def build(name):
            with mock.patch.object(builder, "materialize_snapshots"), mock.patch.object(builder, "require_capacity"), \
                 mock.patch.object(evidence, "epoch_items", return_value=[]):
                return builder.build_epoch(self.db, self.epoch_id, self.root / name,
                    "card-agent/epoch-" + name, self.root / (name + ".json"), repo=self.repo,
                    current_main=self.observed, review_timeout=0, stage_runner=self.fixture.stage)
        pending = build("correction-review-pending")
        self.assertEqual(pending["status"], "waiting-review", pending["reason"])
        self.assertEqual(pending["rebase_count"], 1)
        self.assertNotIn("production-gate", self.fixture.stages)
        with closing(store.connect(self.db)) as db, db:
            enqueued = correction.event(db, self.epoch_id, correction.REVIEW)
            row = db.execute("SELECT * FROM jobs WHERE id=?", (enqueued["job_id"],)).fetchone()
            job = json.loads(row["job_json"])
            self.assertEqual(row["status"], "queued")
            tree = publisher.exact_commit(self.repo, job["base_ref"])
            receipt = {"policy": correction.review.POLICY, "job_digest": correction.review.digest(job),
                "commit": job["base_ref"], "tree": tree,
                "result": {"decision": "approve", "summary": "Fixture approves this exact corrected tree.",
                           "findings": [], "evidence": [item["label"] for item in job["evidence"]]},
                "execution": lane_receipt("astra-review")}
            db.execute("UPDATE jobs SET status='reviewed',result_json=? WHERE id=?", (json.dumps(receipt), row["id"]))
        ready = build("correction-review-resumed")
        self.assertEqual(ready["status"], "ready", ready["reason"])
        self.assertEqual(ready["rebase_count"], 1)
        self.assertEqual(ready["publication_base"], self.observed)
        self.assertEqual(ready["delivery_commit"], job["base_ref"])
        self.assertEqual(self.fixture.stages.count("rebase-production-gate"), 1)
        builder.accept_build(self.db, ready["build_id"], self.repo)
        self.assertEqual(publisher.accepted_proof(self.db, ready["build_id"], self.repo)["delivery_tree"], tree)
        with closing(store.connect(self.db)) as db:
            for kind in (correction.EVENT, correction.SPENT, correction.APPLIED, correction.REVIEW):
                self.assertEqual(db.execute("SELECT count(*) FROM events WHERE event_type=?", (kind,)).fetchone()[0], 1)
            self.assertEqual(len(correction.history(db, self.epoch_id)), len(value["prior_review_ids"]) + 1)
            self.assertEqual(lanes.lane(db, "b"), self.fixture.peer)

    def test_changed_original_receipts_claims_and_corrupt_artifacts_fail_closed(self):
        value = self.authorize()
        with closing(store.connect(self.db)) as db, db:
            row = value["prior_reviews"][0]
            db.execute("UPDATE jobs SET result_json='{}' WHERE id=?", (row["id"],))
        with closing(store.connect(self.db)) as db, self.assertRaisesRegex(ValueError, "historical review"):
            correction.can_resume(db, self.epoch_id, self.failed["build_id"])
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET result_json=? WHERE id=?", (row["result_json"], row["id"]))
            claim = value["state"]["claims"][0]
            db.execute("DELETE FROM claims WHERE claim_key=?", (claim["claim_key"],))
        with closing(store.connect(self.db)) as db, self.assertRaisesRegex(ValueError, "claims"):
            correction.can_resume(db, self.epoch_id, self.failed["build_id"])
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO claims(claim_key,job_id,claim_kind) VALUES(?,?,?)",
                       (claim["claim_key"], claim["job_id"], claim["claim_kind"]))
            path = correction.checkpoints.artifact(db, value["failure_log_digest"])
        path.write_text("changed retained failure log\n")
        with closing(store.connect(self.db)) as db, self.assertRaisesRegex(ValueError, "corrupt"):
            correction.can_resume(db, self.epoch_id, self.failed["build_id"])

    def test_failed_successor_cannot_acquire_another_build_or_null_review_authorization(self):
        value, build_id, worktree, contexts, epoch = self.reserve()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE epoch_builds SET status='failed',failure_reason='Another deterministic failure' WHERE id=?", (build_id,))
            self.assertFalse(correction.can_resume(db, self.epoch_id, build_id))
            with self.assertRaisesRegex(ValueError, "spent or stale"):
                correction.reserve_build(db, self.epoch_id, build_id + "-retry")
            job = json.loads(value["prior_reviews"][0]["job_json"])
            with self.assertRaisesRegex(ValueError, "one-use ticket"):
                correction.require_enqueue(db, job, None, correction.review.digest(value), self.scope)
        with self.assertRaisesRegex(ValueError, "allowance is spent"):
            correction.prepare_build(self.db, epoch, contexts, self.repo, self.observed, None)

    def test_build_reservation_rollback_and_retained_artifact_restart_do_not_spend(self):
        value = self.authorize()
        with closing(store.connect(self.db)) as db:
            lanes.resume_lane(db, "a", 1, self.owner)
            with self.assertRaisesRegex(RuntimeError, "rollback"):
                with db:
                    db.execute("BEGIN IMMEDIATE")
                    correction.reserve_build(db, self.epoch_id,
                        f"{self.epoch_id}:build-{value['failed_build']['build_number'] + 1}")
                    raise RuntimeError("rollback")
            self.assertTrue(correction.can_resume(db, self.epoch_id, self.failed["build_id"]))
            self.assertIsNone(correction.event(db, self.epoch_id, correction.SPENT))
        path = self.root / "partial-artifact"
        correction._retain(path, b"exact immutable bytes")
        correction._retain(path, b"exact immutable bytes")
        with self.assertRaisesRegex(ValueError, "different bytes"):
            correction._retain(path, b"different bytes")


if __name__ == "__main__":
    unittest.main()
