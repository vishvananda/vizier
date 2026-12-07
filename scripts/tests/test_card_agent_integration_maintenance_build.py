"""Maintenance repairs a six-review failed delivery without rewriting history."""

from contextlib import closing
import copy
import importlib
import json
from pathlib import Path
import subprocess
import unittest
from unittest import mock

from card_agent_fixtures import RECONCILIATION_PATCH as fixtures
import test_card_agent_reconciliation_review_resume as resumed_fixtures
import card_agent_epoch_checkpoint as checkpoints
import card_agent_lane_observation as observation
import card_agent_lane_publication as publication
import card_agent_reconciliation_patch as original
import card_agent_reconciliation_patch_retry as validation
import card_agent_reconciliation_review_resume as assembly
import card_agent_review as review
import card_agent_review_evidence as evidence
import card_agent_semantic_gate as semantic
import card_agent_store as store
from card_agent_profiles import invocation, lane_receipt

builder, lanes, publisher = fixtures.builder, fixtures.lanes, fixtures.publisher
MAINTAINED = "crates/vizier-magic/src/game/fixture_assets.rs"
MAINTAINED_SOURCE = ('pub const FIXTURE_ROOT: &str = "fixtures";\n#[cfg(test)]\nmod tests {\n'
                     '    #[test]\n    fn resolves_fixture_assets() { assert_eq!(super::FIXTURE_ROOT, "web"); }\n}\n')
MAINTAINED_FIXED = MAINTAINED_SOURCE.replace('"web")', '"fixtures")')
MAINTAINED_TESTS = ["vizier-magic::game::fixture_assets::tests::resolves_fixture_assets"]
OLD_EVENTS = (original.SPENT, original.APPLIED, original.REVIEW, validation.EVENT, assembly.EVENT)


class IntegrationMaintenanceBuildTests(unittest.TestCase):
    def setUp(self):
        real_git, real_reserve = publisher.git, fixtures.ReconciliationPatchTests.reserve

        def observed_test(repo, *args, **kwargs):
            if args == ("commit", "-qm", "Introduce upstream fixture"):
                path = Path(repo) / MAINTAINED
                path.parent.mkdir(parents=True, exist_ok=True)
                path.write_text(MAINTAINED_SOURCE)
                real_git(repo, "add", MAINTAINED)
            return real_git(repo, *args, **kwargs)

        def five_before_snapshot(fixture):
            self.seed_old_reviews(fixture, 5)
            return real_reserve(fixture)

        retained = resumed_fixtures.ReviewAssemblyResumeTests()
        with mock.patch.object(publisher, "git", side_effect=observed_test), \
             mock.patch.object(fixtures.ReconciliationPatchTests, "reserve", five_before_snapshot):
            retained.setUp()
        self.addCleanup(retained.doCleanups)
        self.retained, self.f = retained, retained.f
        with closing(store.connect(self.f.db)) as db:
            lanes.resume_lane(db, "a", 1, self.f.owner)
        waiting = self.build("ordinary-final-await")
        self.assertEqual(waiting["status"], "waiting-review", waiting["reason"])
        self.approve_final(original)
        self.failed = self.build("ordinary-gate-failed", runner=self.fail_gate)
        self.assertEqual(self.failed["status"], "failed", self.failed["reason"])
        self.checkpoint = checkpoints.restore(self.f.db, self.f.epoch, self.f.contexts, self.f.repo)
        self.patchtree = self.f.root / "maintenance-patch"
        publisher.git(self.f.repo, "worktree", "add", "--detach", str(self.patchtree), self.checkpoint["target"])
        (self.patchtree / MAINTAINED).write_text(MAINTAINED_FIXED)
        publisher.git(self.patchtree, "commit", "-qam", "Repair existing Rust test fixture")
        self.commit = publisher.git(self.patchtree, "rev-parse", "HEAD")
        with closing(store.connect(self.f.db)) as db:
            self.assertEqual(len(original.history(db, self.f.epoch_id)), 6)
            self.assertFalse(original.can_resume(db, self.f.epoch_id, self.failed["build_id"]))
            original.checked(db, self.retained.value)
            self.old_events = {name: original.event(db, self.f.epoch_id, name) for name in OLD_EVENTS}
            self.assertTrue(all(self.old_events.values()))
            self.before = {table: [dict(row) for row in db.execute("SELECT * FROM " + table)] for table in
                           ("epoch_builds", "jobs", "attempts", "events", "candidates", "claims", "candidate_lifecycle")}
            lanes.pause_lane(db, "a", 1, "Reviewed delivery failed its workspace test gate", self.f.owner)
        self.f.fixture.stages.clear()

    @staticmethod
    def seed_old_reviews(fixture, total):
        with closing(store.connect(fixture.db)) as db, db:
            count = len(original.history(db, fixture.epoch_id))
            wave = db.execute("SELECT wave_id FROM jobs LIMIT 1").fetchone()[0]
            for number in range(count, total):
                job = semantic.review_job(fixture.repo, fixture.epoch["base_commit"], fixture.checkpoint["target"],
                    f"Retained ordinary fixture review {number}", f"epoch-{fixture.epoch_id}", {"retained_review": number})
                receipt = IntegrationMaintenanceBuildTests.semantic_receipt(job, fixture.repo)
                db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,result_json,created_at,updated_at) "
                    "VALUES(?,?,'semantic-review','D',1,'reviewed',?,?,'old','old')",
                    (job["job_id"], wave, json.dumps(job), json.dumps(receipt)))
                db.execute("INSERT INTO lane_jobs(job_id,lane_id,generation,role,created_at) VALUES(?,'a',1,'review','old')",
                           (job["job_id"],))

    @staticmethod
    def semantic_receipt(job, repo):
        return {"policy": review.POLICY, "job_digest": review.digest(job), "commit": job["base_ref"],
            "tree": publisher.exact_commit(repo, job["base_ref"]),
            "result": {"decision": "approve", "summary": "Fixture approval of the exact integration tree.",
                       "findings": [], "evidence": [item["label"] for item in job["evidence"]]},
            "execution": lane_receipt("astra-review")}

    def build(self, name, *, runner=None):
        with mock.patch.object(builder, "materialize_snapshots"), mock.patch.object(builder, "require_capacity"), \
             mock.patch.object(evidence, "epoch_items", return_value=[]):
            return builder.build_epoch(self.f.db, self.f.epoch_id, self.f.root / name,
                "card-agent/epoch-" + name, self.f.root / (name + ".json"), repo=self.f.repo,
                current_main=self.f.observed, review_timeout=0, stage_runner=runner or self.f.fixture.stage)

    def fail_gate(self, command, cwd, log, name):
        result = self.f.fixture.stage(command, cwd, log, name)
        if name.endswith("production-gate"):
            path = Path(command[command.index("--report") + 1])
            gate = json.loads(path.read_text())
            gate["failed_stage"] = "workspace-tests"
            for stage in gate["stages"]:
                if stage["name"] == "workspace-tests":
                    stage["result_code"] = 1
            # Like live B15, the gate's failures[] is empty; the stage exit and
            # retained log, not a synthetic card verdict, establish failure.
            path.write_text(json.dumps(gate))
            result.update(status="failed", gate_report=fixtures.reports.describe(path))
            log.write("workspace-tests failed: existing fixture asset lookup\n")
            log.flush()
            error = subprocess.CalledProcessError(1, command)
            error.stage_metrics = result
            raise error
        return result

    def approve_final(self, module):
        with closing(store.connect(self.f.db)) as db, db:
            record = original.event(db, self.f.epoch_id, module.REVIEW)
            job = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (record["job_id"],)).fetchone()[0])
            receipt = self.semantic_receipt(job, self.f.repo)
            db.execute("UPDATE jobs SET status='reviewed',result_json=? WHERE id=?", (json.dumps(receipt), job["job_id"]))
        return job

    def maintenance(self):
        return importlib.import_module("card_agent_integration_maintenance")

    def approve_patch(self):
        module = self.maintenance()
        job = module.plan(self.f.db, self.f.epoch_id, self.f.repo, self.f.scope, self.commit, MAINTAINED_TESTS)
        module.enqueue(self.f.db, job, self.f.repo, self.f.root / "maintenance-approval", self.f.scope)
        self.assertEqual(module.enqueue(self.f.db, job, self.f.repo, self.f.root / "maintenance-approval", self.f.scope), job)
        header, _ = module.context(job)
        result = {"decision": "approve", "summary": "Preserve all behavioral assertions; correct fixture-only asset lookup.",
            "subject_digest": header["subject_digest"], "patch_commit": self.commit, "paths": job["scope"],
            "tests": MAINTAINED_TESTS, "compatibility": "unchanged", "evidence": [item["label"] for item in job["evidence"]]}
        receipt = {"policy": module.POLICY, "job_digest": review.digest(job), "commit": self.commit,
            "tree": header["patch"]["tree"], "result": result,
            "execution": lane_receipt(job["execution_profile"])}
        path = self.f.root / "maintenance-approved.json"
        path.write_text(json.dumps(receipt))
        with closing(store.connect(self.f.db)) as db, db:
            db.execute("INSERT INTO attempts(id,job_id,attempt_number,kind,stage,worker,base_commit,state_json,started_at,updated_at,finished_at) "
                "VALUES(?,?,1,'supervisor','investigated','fixture-astra',?,?, 'then','then','then')",
                (job["job_id"] + "-attempt", job["job_id"], self.commit,
                 json.dumps(invocation(job["execution_profile"]))))
            db.execute("UPDATE jobs SET status='investigated',result_json=? WHERE id=?", (json.dumps(receipt), job["job_id"]))
            digest = store.register_artifact(db, path, "application/json")
            store.record_event(db, "job", job["job_id"], "supervisor-finished", {"artifact_digest": digest})
        ticket = module.admit(self.f.db, job["job_id"], self.f.repo, self.f.root / "maintenance-admitted", self.f.scope)
        with closing(store.connect(self.f.db)) as db:
            lanes.resume_lane(db, "a", 1, self.f.owner)
        return ticket

    def assert_history(self):
        with closing(store.connect(self.f.db)) as db:
            self.assertEqual({name: original.event(db, self.f.epoch_id, name) for name in OLD_EVENTS}, self.old_events)
            for table, rows in self.before.items():
                current = [dict(row) for row in db.execute("SELECT * FROM " + table)]
                for row in rows:
                    self.assertIn(row, current, table)
            self.assertEqual(lanes.lane(db, "b"), self.f.fixture.peer)

    def test_retained_fixture_keeps_six_reviews_and_both_spent_continuations(self):
        self.assert_history()
        self.assertEqual(self.failed["stages"][-1]["stage"], "rebase-production-gate")
        gate = json.loads(Path(self.failed["stages"][-1]["gate_report"]["path"]).read_text())
        self.assertEqual(gate["failures"], [])
        self.assertTrue(any(stage["name"] == "workspace-tests" and stage["result_code"] == 1 for stage in gate["stages"]))

    def test_maintenance_review_wait_resume_full_gate_accept_and_publish(self):
        module = self.maintenance()
        ticket = self.approve_patch()
        with mock.patch.object(original, "prepare_build", side_effect=AssertionError("spent v1 ticket must not execute")):
            waiting = self.build("maintenance-await")
            repeated = self.build("maintenance-still-await")
        self.assertEqual(waiting["status"], "waiting-review", waiting["reason"])
        self.assertEqual(repeated["status"], "waiting-review", repeated["reason"])
        final_job = self.approve_final(module)
        with mock.patch.object(module, "apply_patch", side_effect=AssertionError("maintenance must apply once")):
            ready = self.build("maintenance-reviewed")
        self.assertEqual(ready["status"], "ready", ready["reason"])
        self.assertEqual(ready["delivery_commit"], final_job["base_ref"])
        self.assertEqual(ready["publication_base"], self.f.observed)
        self.assertEqual(ready["rebase_count"], 1)
        for stage in ("required-tests", "consolidation", "publication", "test-inventory", "required-test-inventory",
                      "test-budget-policy", "characterization"):
            self.assertEqual(self.f.fixture.stages.count("maintenance-" + stage), 1, stage)
        for context in self.f.contexts:
            self.assertEqual(self.f.fixture.stages.count("maintenance-focused:" + context["candidate"]["id"]), 1)
        self.assertEqual(self.f.fixture.stages.count("rebase-production-gate"), 1)
        builder.accept_build(self.f.db, ready["build_id"], self.f.repo)
        self.assert_history()
        with closing(store.connect(self.f.db)) as db:
            self.assertEqual(len(original.history(db, self.f.epoch_id)), 7)
            self.assertEqual(module.ticket(db, self.f.epoch_id), ticket)
            for name in (module.ENQUEUED, module.ADMITTED, module.SPENT, module.APPLIED, module.REVIEW):
                self.assertEqual(db.execute("SELECT count(*) FROM events WHERE event_type=?", (name,)).fetchone()[0], 1)
            publication.mark_ready(db, "a", 1, ready["build_id"], self.f.owner)
        prepared = observation.prepare(self.f.db, "a", 1, self.f.owner, self.f.repo, self.f.fixture.ledger)
        delivery = importlib.import_module("card-agent-lane-publish")
        receipt = delivery.deliver(self.f.db, prepared["lease"]["token"], prepared["lease"]["owner"],
                                   self.f.observed, self.f.repo, self.f.fixture.ledger)
        self.assertEqual(receipt["status"], "published")
        with closing(store.connect(self.f.db)) as db:
            self.assertEqual(lanes.lane(db, "b"), self.f.fixture.peer)
            self.assertEqual(len(original.history(db, self.f.epoch_id)), 7)
            self.assertEqual({name: original.event(db, self.f.epoch_id, name) for name in OLD_EVENTS}, self.old_events)

    def test_failed_maintenance_full_gate_cannot_accept_or_reapply(self):
        module = self.maintenance()
        self.approve_patch()
        waiting = self.build("maintenance-await-failure")
        self.assertEqual(waiting["status"], "waiting-review", waiting["reason"])
        self.approve_final(module)
        failed = self.build("maintenance-gate-failed", runner=self.fail_gate)
        self.assertEqual(failed["status"], "failed")
        with self.assertRaises(ValueError):
            builder.accept_build(self.f.db, failed["build_id"], self.f.repo)
        with closing(store.connect(self.f.db)) as db:
            self.assertFalse(module.can_resume(db, self.f.epoch_id, failed["build_id"]))
            self.assertEqual(len(original.history(db, self.f.epoch_id)), 7)
            self.assertEqual(db.execute("SELECT count(*) FROM events WHERE event_type='publication-completed'").fetchone()[0], 0)
        self.assert_history()

    def test_failed_required_rust_test_cannot_review_or_accept(self):
        module = self.maintenance()
        self.approve_patch()

        def fail_required(command, cwd, log, name):
            result = self.f.fixture.stage(command, cwd, log, name)
            if name == "maintenance-required-tests":
                result["status"] = "failed"
                error = subprocess.CalledProcessError(1, command)
                error.stage_metrics = result
                raise error
            return result

        failed = self.build("maintenance-required-test-failed", runner=fail_required)
        self.assertEqual(failed["status"], "failed")
        self.assertEqual(failed["stages"][-1]["stage"], "maintenance-required-tests")
        self.assertNotIn("rebase-production-gate", self.f.fixture.stages)
        with self.assertRaises(ValueError):
            builder.accept_build(self.f.db, failed["build_id"], self.f.repo)
        with closing(store.connect(self.f.db)) as db:
            self.assertFalse(module.can_resume(db, self.f.epoch_id, failed["build_id"]))
            self.assertEqual(len(original.history(db, self.f.epoch_id)), 6)
            self.assertIsNone(module.event(db, self.f.epoch_id, module.REVIEW))
        self.assert_history()

    def test_stale_candidate_claim_and_patch_tree_never_start_a_build(self):
        module = self.maintenance()
        job = module.plan(self.f.db, self.f.epoch_id, self.f.repo, self.f.scope, self.commit, MAINTAINED_TESTS)
        with closing(store.connect(self.f.db)) as db, db:
            candidate = self.f.contexts[0]["candidate"]["id"]
            db.execute("INSERT INTO candidate_paths(candidate_id,path) VALUES(?,?)", (candidate, MAINTAINED))
        with self.assertRaises(ValueError):
            module.enqueue(self.f.db, job, self.f.repo, self.f.root / "stale-maintenance", self.f.scope)
        with closing(store.connect(self.f.db)) as db, db:
            db.execute("DELETE FROM candidate_paths WHERE candidate_id=? AND path=?", (candidate, MAINTAINED))
            owner = self.f.contexts[0]["job"]["job_id"]
            db.execute("INSERT INTO claims(claim_key,job_id,claim_kind) VALUES(?,?,'path')", ("path:" + MAINTAINED, owner))
        with self.assertRaises(ValueError):
            module.enqueue(self.f.db, job, self.f.repo, self.f.root / "conflict-maintenance", self.f.scope)
        with closing(store.connect(self.f.db)) as db, db:
            db.execute("DELETE FROM claims WHERE claim_key=?", ("path:" + MAINTAINED,))
        changed = copy.deepcopy(job)
        changed["base_ref"] = self.checkpoint["target"]
        with self.assertRaises(ValueError):
            module.enqueue(self.f.db, changed, self.f.repo, self.f.root / "changed-maintenance", self.f.scope)
        with closing(store.connect(self.f.db)) as db:
            self.assertEqual(db.execute("SELECT count(*) FROM epoch_builds").fetchone()[0], len(self.before["epoch_builds"]))
            self.assertEqual(db.execute("SELECT count(*) FROM events WHERE event_type=?", (module.ENQUEUED,)).fetchone()[0], 0)
        self.assert_history()


if __name__ == "__main__":
    unittest.main()
