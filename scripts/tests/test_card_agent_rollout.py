from contextlib import closing
import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_store as store
from card_agent_rollout import CONTRACT, Rollout

spec = importlib.util.spec_from_file_location("rolling_test_helpers", SCRIPTS / "tests/test_card_agent_canary.py")
support = importlib.util.module_from_spec(spec)
sys.modules[spec.name] = support
spec.loader.exec_module(support)
canary, helpers = support.canary, support.helpers


class RollingTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.repo, self.base = helpers.create_repo(self.root / "repo")
        self.database = self.root / "queue.sqlite"
        self.seed("alpha", helpers.ORACLES[0], self.base)
        support.seed_frozen_review(self.database, self.root, self.base)
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE planner_policy SET horizon_epochs=2, epoch_candidate_limit=1")
        store.set_leasing_paused(self.database, False, "rolling test")
        self.config = {"contract": CONTRACT, "expected_main": self.base, "remote": "origin",
                       "branch": "refs/heads/main", "ledger_dir": str(self.root / "publisher")}
        self.head, self.receipts, self.stages = self.base, {}, []
        self.after_publish = lambda *_: None
        self.fail_publish = False
        self.validation_hook = lambda: None
        for patcher in (
            mock.patch("card_agent_resources.shutil.disk_usage", return_value=mock.Mock(free=64 * 1024**3)),
            mock.patch.object(canary.BUILDER, "materialize_snapshots"),
            mock.patch.object(canary.BUILDER, "review_epoch", return_value={"test_only": True}),
            mock.patch.object(canary.BUILDER, "require_delivery_review"),
            mock.patch("card_agent_publish.remote_head", side_effect=lambda *_: self.head),
            mock.patch("card_agent_publish.verify_receipt", side_effect=lambda _d, build_id, *_a, **_k: self.receipts.get(build_id)),
            mock.patch("card_agent_publish.publish", side_effect=self.publish),
        ):
            patcher.start()
            self.addCleanup(patcher.stop)

    def seed(self, name, oracle, base):
        result = helpers.seed_candidate(self.database, self.root, self.repo, base,
                                       helpers.job("DRK", name, oracle, f"cards/{name}.txt"))
        helpers.run(("git", "checkout", "--quiet", "--detach", self.base), self.repo)
        return result

    def publish(self, _database, build_id, _repo, _ledger, *, expected_main, **_kwargs):
        if self.fail_publish:
            raise ValueError("transport unavailable")
        self.assertEqual(expected_main, self.head)
        with closing(store.connect(self.database)) as db:
            build = db.execute("SELECT * FROM epoch_builds WHERE id=?", (build_id,)).fetchone()
            self.assertEqual(build["status"], "accepted")
            self.assertEqual(db.execute("SELECT status FROM epochs WHERE id=?", (build["epoch_id"],)).fetchone()[0], "completed")
        self.assertEqual(self.stages[-1], "production-gate")
        self.head = build["delivery_commit"]
        receipt = {"binding": {"proof": {"delivery_commit": self.head, "build_id": build_id}},
                   "observed_main": self.head}
        self.receipts[build_id] = receipt
        self.after_publish(len(self.receipts), self.head)
        return receipt

    def run_chain(self, number=0, command_hook=None, **kwargs):
        def stage_runner(_command, _cwd, _log, stage):
            self.stages.append(stage)
            return {"stage": stage, "status": "passed"}
        def validate(*_args):
            self.validation_hook()
            # Trusted validation is stubbed at the existing callback boundary;
            # Git replay and candidate generations remain real in these tests.
            with closing(store.connect(self.database)) as db, db:
                for row in db.execute("SELECT id FROM jobs WHERE status='candidate-unverified'").fetchall():
                    candidate = db.execute("SELECT * FROM candidates WHERE job_id=? AND status='unverified' "
                                           "ORDER BY generation DESC LIMIT 1", (row["id"],)).fetchone()
                    db.execute("UPDATE candidates SET status='verified' WHERE id=?", (candidate["id"],))
                    db.execute("UPDATE jobs SET status='verified-candidate',verification_json=? WHERE id=?",
                               (store.canonical_json({"status": "passed", "candidate_commit": candidate["commit_hash"],
                                                      "bundle_sha256": candidate["bundle_digest"]}), row["id"]))
        return canary.run_canary(
            self.database, "arn-atq-review", self.base, self.root / "state", self.root / "slots",
            self.root / f"run-{number}.json", repo=self.repo, publication_ref=self.base,
            target_epochs=24, max_cards=1, workers=2, validators=1, refresh_workers=1,
            command_runner=command_hook or (lambda *_: None), validation_runner=validate,
            build_stage_runner=stage_runner, rolling_publication=self.config, **kwargs)

    def test_three_batches_publish_without_two_epoch_canary_stop(self):
        cards = [("beta", helpers.ORACLES[1]), ("gamma", "33333333-3333-4333-8333-333333333333")]
        def intake(_db, base, *_args, **_kwargs):
            if cards:
                self.seed(*cards.pop(0), base)
        with mock.patch.object(canary, "frontload_horizon", side_effect=intake):
            result = self.run_chain()
        self.assertEqual(result["status"], "ready-for-publication", result["reason"])
        self.assertEqual(result["completed_epochs"], 3)
        self.assertEqual(result["rolling_publication"]["published_epochs"], 3)
        self.assertEqual(result["rolling_publication"]["stop_reason"], "no-admissible-candidates")
        self.assertEqual(self.stages.count("production-gate"), 3)
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE status='promoted'").fetchone()[0], 3)
            self.assertIsNone(db.execute("SELECT lease_authority FROM queue_control").fetchone()[0])

    def test_push_failure_restarts_from_accepted_tree_without_another_gate(self):
        self.fail_publish = True
        first = self.run_chain()
        self.assertEqual(first["status"], "failed")
        self.assertEqual(first["completed_epochs"], 1)
        stages = list(self.stages)
        self.fail_publish = False
        store.set_leasing_paused(self.database, False, "retry transport")
        second = self.run_chain(1)
        self.assertEqual(second["status"], "ready-for-publication", second["reason"])
        self.assertEqual(second["resumed_epochs"], 1)
        self.assertEqual(second["rolling_publication"]["published_epochs"], 1)
        self.assertEqual(self.stages, stages)

    def test_idle_restart_verifies_published_prefix_without_pushing_twice(self):
        first = self.run_chain()
        with mock.patch("card_agent_publish.publish", side_effect=AssertionError("must reuse receipt")):
            second = self.run_chain(1)
        self.assertEqual(second["status"], "ready-for-publication", second["reason"])
        self.assertEqual(second["resumed_from"], first["canary_id"])
        self.assertEqual(self.stages.count("production-gate"), 1)

    def test_crash_after_publish_classifies_old_base_candidate_on_restart(self):
        self.seed("beta", helpers.ORACLES[1], self.base)
        def fail():
            if self.receipts:
                raise ValueError("validator host disconnected after publication")
        self.validation_hook = fail
        first = self.run_chain()
        self.assertEqual(first["status"], "failed")
        self.assertEqual(first["completed_epochs"], 1)
        self.assertEqual(len(self.receipts), 1)
        self.validation_hook = lambda: None
        store.set_leasing_paused(self.database, False, "resume staged validation")
        second = self.run_chain(1)
        self.assertEqual(second["status"], "ready-for-publication", second["reason"])
        self.assertEqual(second["completed_epochs"], 2)
        self.assertEqual(self.stages.count("production-gate"), 2)
        self.assertEqual(len(self.receipts), 2)
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM candidates").fetchone()[0], 3)

    def test_new_base_candidate_is_not_replayed_by_old_epoch_classifier(self):
        self.after_publish = lambda count, base: self.seed("beta", helpers.ORACLES[1], base) if count == 1 else None
        result = self.run_chain()
        self.assertEqual(result["status"], "ready-for-publication", result["reason"])
        self.assertEqual(result["completed_epochs"], 2)
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM candidates").fetchone()[0], 2)

    def test_external_main_advance_stops_before_next_build(self):
        def advance(_count, _base):
            self.head = "f" * 40
        self.after_publish = advance
        result = self.run_chain()
        self.assertEqual(result["status"], "failed")
        self.assertIn("remote main moved", result["reason"])
        self.assertEqual(len(self.receipts), 1)
        self.assertEqual(self.stages.count("production-gate"), 1)

    def test_stale_initial_remote_does_no_model_or_gate_work(self):
        self.head = "f" * 40
        result = self.run_chain()
        self.assertEqual(result["status"], "failed")
        self.assertEqual(self.stages, [])
        self.assertEqual(self.receipts, {})

    def test_paused_queue_and_wrong_horizon_fail_before_acquiring_authority(self):
        store.set_leasing_paused(self.database, True, "operator pause")
        with self.assertRaisesRegex(ValueError, "explicitly resume"):
            self.run_chain()
        store.set_leasing_paused(self.database, False, "")
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE planner_policy SET horizon_epochs=4")
        with self.assertRaisesRegex(ValueError, "two-epoch policy"):
            self.run_chain()
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM canary_runs").fetchone()[0], 0)

    def test_resume_cannot_change_publication_destination(self):
        self.assertEqual(self.run_chain()["status"], "ready-for-publication")
        self.config = {**self.config, "remote": "different"}
        result = self.run_chain(1)
        self.assertEqual(result["status"], "failed")
        self.assertIn("matching rolling_publication", result["reason"])

    def test_rollout_refuses_unreviewed_main_integration(self):
        rollout = Rollout(self.database, self.repo, self.config, self.base)
        with self.assertRaisesRegex(ValueError, "another main writer"):
            rollout.accept({"frozen_base": self.base, "publication_base": "f" * 40})

    def test_new_canary_still_has_two_epoch_limit(self):
        with self.assertRaisesRegex(ValueError, "one or two epochs"):
            canary.run_canary(self.database, "review", self.base, self.root, self.root,
                              self.root / "report.json", target_epochs=3)

    def test_mixed_astra_plan_is_deferred_without_changing_jobs_or_claims(self):
        with closing(store.connect(self.database)) as db, db:
            row = db.execute("SELECT id,job_json FROM jobs LIMIT 1").fetchone()
            job = json.loads(row["job_json"])
            job["execution_profile"] = "astra-implement"
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(job), row["id"]))
        rollout = Rollout(self.database, self.repo, self.config, self.base)
        self.assertFalse(rollout.plan_guard({"run_id": "plan-test", "base_commit": self.base,
                                             "selected": [{"job_id": row["id"]}]}))
        self.assertIn("dedicated foundation drain", rollout.intake[-1]["deferred"][0]["reason"])
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (row["id"],)).fetchone()[0], "verified-candidate")

    def initial_plan(self):
        self.seed("beta", helpers.ORACLES[1], self.base)
        with closing(store.connect(self.database)) as db, db:
            row = db.execute("SELECT id,job_json FROM jobs WHERE id LIKE '%beta%'").fetchone()
            job = json.loads(row["job_json"])
            job["execution_profile"] = "astra-implement"
            db.execute("UPDATE jobs SET status='queued',job_json=?,automatic_edit_retries=1 WHERE id=?",
                       (store.canonical_json(job), row["id"]))
            plan = {"contract": "card-edit-global-plan-v1", "schema_version": 1,
                    "run_id": "initial-plan", "base_commit": self.base,
                    "selected": [{"job_id": row[0]} for row in db.execute("SELECT id FROM jobs ORDER BY id")]}
            db.execute("INSERT INTO planner_runs(id,status,base_commit,requested_slots,available_slots,input_digest,selection_json,created_at) "
                       "VALUES('initial-plan','activated',?,2,2,'test-snapshot',?,?)",
                       (self.base, store.canonical_json(plan), store.now()))
        return plan, job["job_id"]

    def test_explicit_initial_mixed_prefill_joins_before_freeze_and_retains_partial_results(self):
        plan, astra_id = self.initial_plan()
        calls = []
        def command(command, _cwd):
            if "--initial-prefill" in command:
                calls.append(command)
                self.assertEqual(self.stages, [])
                with closing(store.connect(self.database)) as db, db:
                    self.assertEqual(db.execute("SELECT COUNT(*) FROM epochs").fetchone()[0], 0)
                    db.execute("UPDATE jobs SET status='needs_review',result_json=? WHERE id=?",
                               (store.canonical_json({"decision": "needs_review", "summary": "Owner action required"}), astra_id))
        result = self.run_chain(initial_prefill_plan=plan, command_hook=command)
        self.assertEqual(result["status"], "ready-for-publication", result["reason"])
        self.assertEqual(result["completed_epochs"], 1)
        self.assertEqual(len(calls), 1)
        with closing(store.connect(self.database)) as db:
            event = db.execute("SELECT payload_json FROM events WHERE event_type='initial-prefill-finished'").fetchone()
            retained = next(row for row in json.loads(event[0])["jobs"] if row["job_id"] == astra_id)
            self.assertEqual(retained["result"]["decision"], "needs_review")

    def test_initial_prefill_cannot_skip_queued_astra_when_a_luna_candidate_is_green(self):
        plan, _ = self.initial_plan()
        result = self.run_chain(initial_prefill_plan=plan)
        self.assertEqual(result["status"], "failed")
        self.assertIn("unfinished editors", result["reason"])
        self.assertEqual(self.stages, [])

    def test_wrong_base_queued_work_stops_before_freezing_a_new_epoch(self):
        with closing(store.connect(self.database)) as db, db:
            row = db.execute("SELECT id,job_json FROM jobs LIMIT 1").fetchone()
            job = json.loads(row["job_json"])
            job["base_ref"] = "f" * 40
            db.execute("UPDATE jobs SET status='queued',job_json=? WHERE id=?", (store.canonical_json(job), row["id"]))
        result = self.run_chain()
        self.assertEqual(result["status"], "failed")
        self.assertIn("queued assignment needs base reconciliation", result["reason"])
        self.assertEqual(self.stages, [])


if __name__ == "__main__":
    unittest.main()
