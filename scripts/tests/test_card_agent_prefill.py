from contextlib import closing
from datetime import datetime, timezone
import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_prefill as prefill
import card_agent_store as store
from test_card_agent_global import global_queue, implementation_job, seed_proposals, ORACLES
from test_card_agent_astra import bridge, review_job
from test_card_agent_pipeline import pipeline
from test_card_agent_canary import seed_frozen_review
from card_agent_process import OperationalFailure


def script(name):
    spec = importlib.util.spec_from_file_location(name.replace('-', '_'), SCRIPTS / name)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


class InitialPrefillTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.database = self.root / "queue.sqlite"
        self.work = [implementation_job(code, f"card-{index}", oracle, f"compiler.owner-{index}")
                     for index, (code, oracle) in enumerate(zip(("DRK", "FEM", "HML"), ORACLES))]
        for job in self.work:
            job["execution_profile"] = "astra-implement"
        seed_proposals(self.database, self.root, self.work)
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET automatic_edit_retries=1")
        self.plan_path = self.root / "plan.json"
        self.plan = global_queue.plan(self.database, self.plan_path, slots=3,
                                     at=datetime(2026, 9, 4, tzinfo=timezone.utc))
        global_queue.activate(self.database, self.plan_path)
        self.scope = prefill.prepare(self.database, self.plan, "a" * 40, 3)
        self.authority = "canary-prefill-test"
        seed_frozen_review(self.database, self.root, "a" * 40)
        self.install_canary()

    def install_canary(self):
        # No fake authority in production: fixture mirrors start_canary's row.
        with closing(store.connect(self.database)) as db, db:
            store.acquire_lease_authority(db, self.authority)
            db.execute("INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,"
                       "config_json,started_at,updated_at) VALUES(?,'running','arn-atq-review',?,?,2,?,?,?)",
                       (self.authority, "a" * 40, "a" * 40,
                        store.canonical_json({"rolling_publication": {"contract": "test"}, "initial_prefill": self.scope}),
                        store.now(), store.now()))

    def claim(self, worker):
        return bridge.dispatch(self.database, self.root / "artifacts",
                               {"operation": "claim", "worker": worker, "follow_canary": True})

    def add_prior_identity(self, job_id):
        with closing(store.connect(self.database)) as db, db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
            old = json.loads(row["job_json"])
            old["job_id"] = "old-" + job_id
            db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                       "VALUES(?,?,?,?,?,'needs_review',?,?,?)",
                       (old["job_id"], row["wave_id"], row["kind"], row["route"], row["priority"],
                        store.canonical_json(old), store.now(), store.now()))

    def test_claims_wait_for_prefill_start_then_three_disjoint_owners_run(self):
        self.assertIsNone(self.claim("mac-one"))
        prefill.start(self.database, self.scope, self.authority)
        claims = [self.claim(worker) for worker in ("mac-one", "mac-two", "mac-three")]
        self.assertEqual({item["job"]["job_id"] for item in claims}, set(self.scope["jobs"]))
        self.assertEqual(len({item["attempt_id"] for item in claims}), 3)
        self.assertEqual(len({owner for item in claims for owner in item["job"]["claims"]["source_domains"]}), 3)
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE status='leased'").fetchone()[0], 3)
            self.assertEqual(db.execute("SELECT SUM(automatic_edit_retries) FROM jobs").fetchone()[0], 3)

    def test_missing_scope_blocks_implementation_but_not_semantic_review(self):
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE canary_runs SET config_json=?", (store.canonical_json({"rolling_publication": {"contract": "test"}}),))
        self.assertIsNone(self.claim("mac-one"))
        bridge.dispatch(self.database, self.root / "artifacts",
                        {"operation": "enqueue-review", "wave_id": "drk-wave", "job": review_job()})
        self.assertEqual(self.claim("mac-one")["job"]["job_kind"], "semantic-review")

    def test_exact_reviewed_repair_keeps_ordinary_dependency_claim_semantics(self):
        job_id = next(iter(self.scope["jobs"]))
        with mock.patch.object(prefill, "repair_scope", return_value=([job_id], "a" * 40)), \
                mock.patch.object(bridge.coordinator, "claim_job", wraps=bridge.coordinator.claim_job) as claim:
            self.assertEqual(self.claim("mac-one")["job"]["job_id"], job_id)
        implementation = next(call for call in claim.call_args_list if call.kwargs["execution_profile"] == "astra-implement")
        self.assertEqual(implementation.kwargs["job_ids"], [job_id])
        self.assertNotIn("base_commit", implementation.kwargs)

    def test_changed_job_and_late_claim_transaction_drift_are_rejected(self):
        prefill.start(self.database, self.scope, self.authority)
        job_id = next(iter(self.scope["jobs"]))
        with closing(store.connect(self.database)) as db, db:
            job = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (job_id,)).fetchone()[0])
            job["contract_spec"] = "Changed after review"
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(job), job_id))
        with self.assertRaisesRegex(ValueError, "job changed"):
            self.claim("mac-one")
        with self.assertRaisesRegex(ValueError, "job changed"):
            bridge.coordinator.claim_job(self.database, "mac-one", None, 3600,
                authority=self.authority, execution_profile="astra-implement", job_ids=list(self.scope["jobs"]),
                base_commit="a" * 40, job_digests=self.scope["jobs"])
        with self.assertRaisesRegex(ValueError, "retained restart scope"):
            prefill.prepare(self.database, self.plan, "a" * 40, 3)

    def test_started_astra_cannot_be_silently_redispatched_after_lease_reclaim(self):
        prefill.start(self.database, self.scope, self.authority)
        claimed = self.claim("mac-one")
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET status='queued',worker=NULL,lease_expires_at=NULL WHERE id=?", (claimed["job"]["job_id"],))
            store.fail_attempt_if_live(db, claimed["attempt_id"], "lost lease")
        with self.assertRaisesRegex(ValueError, "cannot redispatch"):
            self.claim("mac-two")

    def test_luna_claim_rechecks_retained_digest_after_observe_without_extra_cli_fields(self):
        job_id = next(iter(self.scope["jobs"]))
        with closing(store.connect(self.database)) as db, db:
            job = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (job_id,)).fetchone()[0])
            job["execution_profile"] = "luna-edit"
            self.scope["jobs"][job_id] = prefill.digest(job)
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(job), job_id))
            config = json.loads(db.execute("SELECT config_json FROM canary_runs").fetchone()[0])
            config["initial_prefill"] = self.scope
            db.execute("UPDATE canary_runs SET config_json=?", (store.canonical_json(config),))
        prefill.start(self.database, self.scope, self.authority)
        prefill.observe(self.database, self.scope, self.authority)
        with self.assertRaisesRegex(ValueError, "exact scoped Luna claim"):
            bridge.coordinator.claim_job(self.database, "luna-one", None, 3600, authority=self.authority)
        with closing(store.connect(self.database)) as db, db:
            job["path_grant"]["max_changed_files"] += 1
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(job), job_id))
        with self.assertRaisesRegex(ValueError, "job changed"):
            bridge.coordinator.claim_job(self.database, "luna-one", None, 3600, authority=self.authority,
                                         job_ids=[job_id], base_commit="a" * 40)
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (job_id,)).fetchone()[0], "queued")

    def test_operational_failure_blocks_partial_publication_but_semantic_results_are_retained(self):
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET status='needs_review',result_json=?", (store.canonical_json({"decision": "needs_review"}),))
        report = prefill.finish(self.database, self.scope, self.authority)
        self.assertEqual(len(report["jobs"]), 3)
        self.assertTrue(all(row["result"]["decision"] == "needs_review" for row in report["jobs"]))
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET status='failed',failure_reason='executor exited 75' WHERE id=?", (self.work[0]["job_id"],))
        with self.assertRaisesRegex(ValueError, "failed operationally"):
            prefill.finish(self.database, self.scope, self.authority)

    def test_scoped_retry_queries_do_not_touch_old_or_astra_failures(self):
        launch, validation = script("card-agent-launch.py"), script("card-agent-validation-launch.py")
        ids = list(self.scope["jobs"])
        with closing(store.connect(self.database)) as db, db:
            for index, job_id in enumerate(ids):
                job = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (job_id,)).fetchone()[0])
                if index != 1:
                    job["execution_profile"] = "luna-edit"
                db.execute("UPDATE jobs SET status='failed',job_json=? WHERE id=?", (store.canonical_json(job), job_id))
        self.assertEqual(launch.failed_jobs(self.database, None, ids[:2]), [ids[0]])
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET status='verification-failed'")
        self.assertEqual(set(validation.failed_jobs(self.database, ids[:2])), set(ids[:2]))

    def test_plan_source_budget_and_changed_selection_fail_closed(self):
        with self.assertRaisesRegex(ValueError, "exact activated plan"):
            prefill.prepare(self.database, self.plan, "b" * 40, 3)
        with self.assertRaisesRegex(ValueError, "exact activated plan"):
            prefill.prepare(self.database, {**self.plan, "selected": self.plan["selected"][:-1]}, "a" * 40, 3)
        for workers in (6, 9):
            self.assertEqual(prefill.prepare(self.database, self.plan, "a" * 40, 3, workers=workers), self.scope)
        for workers in (10, 12):
            with self.assertRaisesRegex(ValueError, "3 of the 12 model slots"):
                prefill.prepare(self.database, self.plan, "a" * 40, 3, workers=workers)
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET automatic_edit_retries=0 WHERE id=?", (self.work[0]["job_id"],))
        self.add_prior_identity(self.work[0]["job_id"])
        with self.assertRaisesRegex(ValueError, "one-dispatch retry floor"):
            prefill.prepare(self.database, self.plan, "a" * 40, 3)

    def test_fresh_astra_spends_no_counter_and_retry_cannot_grant_a_second_dispatch(self):
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET automatic_edit_retries=0")
        self.assertEqual(prefill.prepare(self.database, self.plan, "a" * 40, 3), self.scope)
        prefill.start(self.database, self.scope, self.authority)
        first = self.claim("mac-one")
        job_id = first["job"]["job_id"]
        bridge.coordinator.fail_job(self.database, job_id, "mac-one", "operational: test failure", first["attempt_id"])
        bridge.coordinator.retry_job(self.database, job_id, automatic_limit=1)
        with self.assertRaisesRegex(ValueError, "cannot redispatch"):
            self.claim("mac-two")
        # Re-preparing/restarting does not discard the old attempt either.
        restarted = prefill.prepare(self.database, self.plan, "a" * 40, 3)
        with self.assertRaisesRegex(ValueError, "cannot redispatch"):
            prefill.start(self.database, restarted, self.authority)
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE job_id=?", (job_id,)).fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT automatic_edit_retries FROM jobs WHERE id=?", (job_id,)).fetchone()[0], 1)
            untouched = db.execute("SELECT automatic_edit_retries FROM jobs WHERE id!=?", (job_id,)).fetchall()
            self.assertTrue(all(row[0] == 0 for row in untouched))

    def test_prior_investigation_is_allowed_but_unattempted_implementation_is_not_fresh(self):
        job = self.work[0]
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET automatic_edit_retries=0 WHERE id=?", (job["job_id"],))
        prefill.start(self.database, self.scope, self.authority)
        self.add_prior_identity(job["job_id"])
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET kind='investigation',status='investigated' WHERE id=?", ("old-" + job["job_id"],))
            self.assertTrue(prefill.fresh_identity(db, job))
            self.assertTrue(prefill.claim_scope(db, self.authority)[0])
            db.execute("UPDATE jobs SET kind='parsed-consumer',status='proposed' WHERE id=?", ("old-" + job["job_id"],))
            self.assertFalse(prefill.fresh_identity(db, job))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts").fetchone()[0], 0)
            db.execute("UPDATE jobs SET automatic_edit_retries=0 WHERE id=?", (job["job_id"],))
        with self.assertRaisesRegex(ValueError, "one-dispatch retry floor"):
            prefill.prepare(self.database, self.plan, "a" * 40, 3)
        with self.assertRaisesRegex(ValueError, "one-dispatch retry floor"):
            self.claim("mac-one")

    def test_fresh_astra_expiry_is_rechecked_inside_the_claim_transaction(self):
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET automatic_edit_retries=0")
        prefill.start(self.database, self.scope, self.authority)
        first = self.claim("mac-one")
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET lease_expires_at='2000-01-01T00:00:00+00:00' WHERE id=?", (first["job"]["job_id"],))
            # Simulate the bridge's earlier read, before transactional reclaim.
            self.assertTrue(prefill.claim_scope(db, self.authority)[0])
        with self.assertRaisesRegex(ValueError, "cannot redispatch"):
            bridge.coordinator.claim_job(self.database, "mac-two", None, 3600, authority=self.authority,
                execution_profile="astra-implement", job_ids=list(self.scope["jobs"]),
                base_commit="a" * 40, job_digests=self.scope["jobs"])
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts").fetchone()[0], 1)

    def test_fresh_terminal_retry_and_success_do_not_restore_a_dispatch(self):
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET automatic_edit_retries=0")
        prefill.start(self.database, self.scope, self.authority)
        first = self.claim("mac-one")
        job_id = first["job"]["job_id"]
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET status='verified-candidate',worker=NULL,lease_expires_at=NULL WHERE id=?", (job_id,))
            db.execute("UPDATE attempts SET stage='candidate' WHERE id=?", (first["attempt_id"],))
        with self.assertRaisesRegex(ValueError, "only failed jobs"):
            bridge.coordinator.retry_job(self.database, job_id, automatic_limit=1)
        # A classified terminal path needs an explicit owner command, but that
        # command still cannot recycle this prefill's already-used identity.
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET status='needs_review' WHERE id=?", (job_id,))
            store.release_lease_authority(db, self.authority)
        store.set_leasing_paused(self.database, True, "test owner boundary")
        bridge.coordinator.retry_terminal(self.database, job_id, "Test explicit terminal retry remains outside one-shot scope")
        with closing(store.connect(self.database)) as db, db:
            store.acquire_lease_authority(db, self.authority)
        store.set_leasing_paused(self.database, False, "test restart")
        with self.assertRaisesRegex(ValueError, "cannot redispatch"):
            self.claim("mac-two")
        with closing(store.connect(self.database)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts WHERE job_id=?", (job_id,)).fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT automatic_edit_retries FROM jobs WHERE id=?", (job_id,)).fetchone()[0], 0)

    def test_nonintegrated_dependencies_and_foreign_candidate_base_are_blocked(self):
        with closing(store.connect(self.database)) as db, db:
            job = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (self.work[0]["job_id"],)).fetchone()[0])
            job["dependencies"] = ["not-published"]
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(job), job["job_id"]))
        with self.assertRaisesRegex(ValueError, "dependency is not integrated"):
            prefill.prepare(self.database, self.plan, "a" * 40, 3)
        job["dependencies"] = []
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE jobs SET job_json=?,candidate_json=? WHERE id=?",
                       (store.canonical_json(job), store.canonical_json({"base_commit": "b" * 40}), job["job_id"]))
        with self.assertRaisesRegex(ValueError, "another source base"):
            prefill.observe(self.database, self.scope, self.authority)


class MixedPipelineLifecycleTests(unittest.TestCase):
    def test_late_external_candidate_is_validated_after_luna_exits_with_one_validator(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            external = subprocess.Popen((sys.executable, "-c", """
import time
from pathlib import Path
while not Path('verified-1').exists(): time.sleep(.01)
Path('candidate-2').touch()
Path('external-done').touch()
"""), cwd=root)
            try:
                validator = """
import time
from pathlib import Path
with Path('validator.lock').open('x'):
    time.sleep(.03)
    for path in Path('.').glob('candidate-*'):
        path.rename(str(path).replace('candidate-', 'verified-'))
Path('validator.lock').unlink()
"""
                pipeline.drain((sys.executable, "-c", "from pathlib import Path; Path('candidate-1').touch()"),
                    (sys.executable, "-c", validator), cwd=root,
                    has_candidates=lambda: bool(list(root.glob('candidate-*'))),
                    check=lambda _role, process: self.assertIn(process.poll(), (None, 0)),
                    external_pending=lambda: not (root / "external-done").exists(), timeout_seconds=5, poll_seconds=.01)
                self.assertEqual(external.wait(timeout=2), 0)
                self.assertTrue((root / "verified-2").exists())
                self.assertFalse((root / "validator.lock").exists())
            finally:
                if external.poll() is None:
                    external.terminate()
                    external.wait(timeout=2)

    def test_deadline_cleans_owned_editor_child_and_does_not_start_validator(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            command = (sys.executable, "-c", "import os,time; from pathlib import Path; "
                       "p=Path('pid.pending'); p.write_text(str(os.getpid())); p.replace('pid'); time.sleep(60)")
            with self.assertRaises(OperationalFailure):
                pipeline.drain(command, ("must-not-run",), cwd=root, has_candidates=lambda: False,
                               check=lambda *_: None, external_pending=lambda: True, timeout_seconds=1, poll_seconds=.01)
            with self.assertRaises(ProcessLookupError):
                os.kill(int((root / "pid").read_text()), 0)


if __name__ == "__main__":
    unittest.main()
