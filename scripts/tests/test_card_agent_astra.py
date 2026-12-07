from __future__ import annotations

import base64
from contextlib import closing
import hashlib
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_contract as contract
import card_agent_store as store
from card_agent_profiles import escalation, invocation, lane_receipt, resolve
from card_agent_review import parse_job, parse_result, gate, digest, POLICY
from test_card_agent_store import parsed_job, seed_job
from test_card_agent_workflow import investigation_job, investigation_result


def module(name, path):
    spec = importlib.util.spec_from_file_location(name, SCRIPTS / path)
    result = importlib.util.module_from_spec(spec)
    sys.modules[name] = result
    spec.loader.exec_module(result)
    return result


bridge = module("astra_bridge_tests", "card-agent-bridge.py")
review = module("astra_review_tests", "card-agent-review.py")
runner = module("astra_runner_tests", "card-agent-runner.py")


def review_job():
    content = (
        "Focused checks passed on the pinned tree; two consumers exercise the owner."
    )
    return {
        "contract": "card-semantic-review-job-v1",
        "job_id": "review-token-owner",
        "base_ref": "a" * 40,
        "execution_profile": "astra-review",
        "job_kind": "semantic-review",
        "subject": "Token ability ownership",
        "scope": ["crates/vizier-engine/src/lib.rs"],
        "questions": ["Is ability ownership independent of a card face?"],
        "evidence": [
            {
                "label": "focused-checks",
                "content": content,
                "sha256": hashlib.sha256(content.encode()).hexdigest(),
            }
        ],
        "lineage_id": "token-owner",
        "failure_fingerprint": "face-only-owner",
    }


def approved():
    return {
        "decision": "approve",
        "summary": "One shared owner with both consumers covered.",
        "findings": [],
        "evidence": ["focused-checks"],
    }


class AstraTests(unittest.TestCase):
    def test_exact_lane_receipt_preserves_exact_tree_checks(self):
        job = review_job()
        receipt = dict(policy=POLICY, job_digest=digest(job), commit=job["base_ref"],
                       tree="b" * 40, result=approved(), execution=lane_receipt("astra-review"))
        gate(job, receipt, job["base_ref"], "b" * 40)
        with self.assertRaises(ValueError):
            gate(job, receipt, job["base_ref"], "c" * 40)
        for execution in ({"model": "gpt-6-astra", "reasoning_effort": "xhigh"},
                          {**lane_receipt("astra-review"), "host": "legacy-host"},
                          lane_receipt("astra-supervise")):
            receipt["execution"] = execution
            with self.assertRaises(ValueError):
                gate(job, receipt, job["base_ref"], "b" * 40)
        self.assertEqual(resolve("luna-edit").reasoning_effort, "max")

    def test_prompt_cites_the_evidence_labels_accepted_by_the_parser(self):
        prompt = (SCRIPTS / "card-agent-astra-review-prompt-v1.txt").read_text()
        self.assertIn('"evidence":["task evidence label"]', prompt)
        self.assertIn("not file paths", prompt)
        job = review_job()
        result = dict(approved(), evidence=[item["label"] for item in job["evidence"]])
        self.assertEqual(parse_result(result, job), result)

    def test_canary_timeout_revokes_mac_lease_and_releases_authority(self):
        from test_card_agent_canary import canary, seed_frozen_review
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database)
            seed_frozen_review(database, root, "a" * 40)
            with store.connect(database) as db:
                store.acquire_lease_authority(db, "canary-timeout")
                db.execute(
                    "INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,config_json,started_at,updated_at) "
                    "VALUES('canary-timeout','running','arn-atq-review',?,?,2,'{}',?,?)",
                    ("a" * 40, "a" * 40, store.now(), store.now()),
                )
            artifacts = root / "artifacts"
            bridge.dispatch(database, artifacts, {"operation": "enqueue-review", "wave_id": "wave-1", "job": review_job()})
            claim = bridge.dispatch(database, artifacts, {"operation": "claim", "worker": "mac-1", "follow_canary": True})
            report = dict(status="failed", reason="review remains pending", current_base="a" * 40, completed_epochs=0)
            report_path = root / "canary.json"
            report_path.write_text(json.dumps(report))
            canary.finish_canary(database, "canary-timeout", report_path, report)
            with store.connect(database) as db:
                self.assertEqual(db.execute("SELECT status FROM canary_runs").fetchone()[0], "failed")
                self.assertIsNone(db.execute("SELECT lease_authority FROM queue_control").fetchone()[0])
                self.assertTrue(store.leasing_paused(db))
                self.assertEqual(store.live_lease_count(db), 0)
                self.assertEqual(db.execute("SELECT status FROM jobs WHERE kind='semantic-review'").fetchone()[0], "queued")
            with self.assertRaisesRegex(ValueError, "own"):
                bridge.dispatch(database, artifacts, dict(operation="heartbeat", worker="mac-1", job_id=review_job()["job_id"], attempt_id=claim["attempt_id"], authority="canary-timeout"))

    def test_expired_slot_is_reclaimed_and_old_attempt_cannot_mutate_replacement(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database)
            artifacts = root / "artifacts"
            job = review_job()
            bridge.dispatch(database, artifacts, {"operation": "enqueue-review", "wave_id": "wave-1", "job": job})
            first = bridge.dispatch(database, artifacts, {"operation": "claim", "worker": "mac-1"})
            with store.connect(database) as db:
                db.execute("UPDATE jobs SET lease_expires_at='2000-01-01T00:00:00+00:00' WHERE id=?", (job["job_id"],))
            replacement = bridge.dispatch(database, artifacts, {"operation": "claim", "worker": "mac-1"})
            self.assertIsNotNone(replacement)
            self.assertNotEqual(first["attempt_id"], replacement["attempt_id"])
            old = dict(job_id=job["job_id"], worker="mac-1", attempt_id=first["attempt_id"])
            for operation in ("heartbeat", "put", "finish", "fail"):
                with self.subTest(operation=operation), self.assertRaisesRegex(ValueError, "attempt"):
                    bridge.dispatch(database, artifacts, dict(old, operation=operation, reason="delayed failure"))
            # Bypass the bridge's pre-read to exercise each mutation's fence.
            with self.assertRaisesRegex(ValueError, "attempt"):
                store.renew_lease(database, "job", job["job_id"], "mac-1", 3600, attempt_id=first["attempt_id"])
            with self.assertRaisesRegex(ValueError, "attempt"):
                bridge.coordinator.fail_job(database, job["job_id"], "mac-1", "delayed failure", first["attempt_id"])
            with self.assertRaisesRegex(ValueError, "attempt"):
                bridge.coordinator.finish_job(database, job["job_id"], "mac-1", root / "missing.json", attempt_id=first["attempt_id"])
            with store.connect(database) as db:
                self.assertEqual(db.execute("SELECT stage FROM attempts WHERE id=?", (replacement["attempt_id"],)).fetchone()[0], "leased")
                self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (job["job_id"],)).fetchone()[0], "leased")

    def test_legacy_resolved_investigation_metadata_still_drafts(self):
        source = investigation_job()
        resolved = runner.resolve_job(source, source["base_ref"])
        resolved.pop("execution")
        result = bridge.coordinator.draft_implementation_values(
            resolved, investigation_result()
        )
        self.assertEqual(result["job_kind"], "typed-foundation")

    def test_timeout_terminates_the_owned_process_group(self):
        process = subprocess.Popen(
            [
                sys.executable,
                "-c",
                "import time; print('ready',flush=True); time.sleep(30)",
            ],
            stdout=subprocess.PIPE,
            text=True,
            start_new_session=True,
        )
        try:
            self.assertEqual(process.stdout.readline().strip(), "ready")
            timed_out = threading.Event()
            runner.terminate_process_group(process, timed_out)
            self.assertTrue(timed_out.is_set())
            self.assertIsNotNone(process.poll())
        finally:
            if process.poll() is None:
                process.kill()
            process.wait()
            process.stdout.close()

    def sleeping_deadline(self, grace=30.0):
        process = subprocess.Popen(
            [sys.executable, "-c", "import time; print('ready',flush=True); time.sleep(30)"],
            stdout=subprocess.PIPE, text=True, start_new_session=True,
        )
        self.addCleanup(process.stdout.close)
        self.addCleanup(process.wait)
        self.addCleanup(lambda: process.poll() is None and process.kill())
        self.assertEqual(process.stdout.readline().strip(), "ready")
        timed_out = threading.Event()
        paths = {"runtime_tool_state": Path("tool-state.json"), "worktree": Path(".")}
        deadline = runner.Deadline(process, timed_out, 30.0, paths, parsed_job(), grace=grace)
        self.addCleanup(deadline.cancel)
        return deadline, process, timed_out

    def stages(self, check, gates):
        return mock.patch.object(runner.check_status, "status",
                                 side_effect=lambda root, job, kind="check", **kw:
                                 {"status": check if kind == "check" else gates})

    def test_the_ceiling_grants_one_extension_to_a_certifying_gates_run(self):
        """Finished work must not die inside the run that would certify it.

        ice-cap-69d62d6d passed its check and was killed fifteen minutes into
        that gates run with gate budget still unspent, three attempts running.
        """
        deadline, process, timed_out = self.sleeping_deadline()

        with self.stages("passed", "running"):
            deadline._fire()
            self.assertTrue(deadline.extended)
            self.assertFalse(timed_out.is_set())
            self.assertIsNone(process.poll())

            deadline._fire()

        self.assertTrue(timed_out.is_set())
        self.assertIsNotNone(process.poll())

    def test_the_ceiling_lands_when_no_certifying_run_is_in_flight(self):
        for check, gates in (("passed", "passed"), ("failed", "running"), ("stale", "running")):
            with self.subTest(check=check, gates=gates):
                deadline, process, timed_out = self.sleeping_deadline()

                with self.stages(check, gates):
                    deadline._fire()

                self.assertFalse(deadline.extended)
                self.assertTrue(timed_out.is_set())
                self.assertIsNotNone(process.poll())

    def test_an_unreadable_tool_state_never_extends_the_ceiling(self):
        deadline, process, timed_out = self.sleeping_deadline()

        with mock.patch.object(runner.check_status, "status", side_effect=ValueError("corrupt")):
            deadline._fire()

        self.assertFalse(deadline.extended)
        self.assertTrue(timed_out.is_set())

    def test_review_finish_is_not_candidate_validation(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database)
            job = review_job()
            bridge.dispatch(
                database,
                root / "artifacts",
                {"operation": "enqueue-review", "wave_id": "wave-1", "job": job},
            )
            envelope = bridge.dispatch(
                database, root / "artifacts", {"operation": "claim", "worker": "mac-1"}
            )
            lease = {
                "job_id": job["job_id"],
                "worker": "mac-1",
                "attempt_id": envelope["attempt_id"],
            }
            receipt = {
                "policy": POLICY,
                "job_digest": digest(job),
                "commit": job["base_ref"],
                "tree": "b" * 40,
                "execution": lane_receipt("astra-review"),
                "wall_seconds": 12,
                "result": approved(),
            }
            data = json.dumps(receipt).encode()
            bridge.dispatch(
                database,
                root / "artifacts",
                {
                    "operation": "put",
                    **lease,
                    "name": "review.json",
                    "data": base64.b64encode(data).decode(),
                    "sha256": hashlib.sha256(data).hexdigest(),
                },
            )
            state = json.dumps({**invocation("astra-review"), "stage": "editing"}).encode()
            bridge.dispatch(
                database,
                root / "artifacts",
                {
                    "operation": "put",
                    **lease,
                    "name": "state.json",
                    "data": base64.b64encode(state).decode(),
                    "sha256": hashlib.sha256(state).hexdigest(),
                },
            )
            outcome = bridge.dispatch(
                database, root / "artifacts", {"operation": "finish", **lease}
            )
            self.assertEqual(outcome["status"], "reviewed")
            connection = store.connect(database)
            try:
                row = connection.execute(
                    "SELECT status,verification_json FROM jobs WHERE id=?",
                    (job["job_id"],),
                ).fetchone()
                self.assertEqual(row["status"], "reviewed")
                self.assertIsNone(row["verification_json"])
            finally:
                connection.close()

    def test_profiles_pin_model_effort_and_placement(self):
        for name in ("astra-review", "astra-implement", "astra-optimize"):
            profile = resolve(name)
            self.assertEqual(
                (profile.model, profile.reasoning_effort, profile.placement),
                ("gpt-6-astra", "low", "local"),
            )
        self.assertEqual(resolve().model, "gpt-6-luna")
        with self.assertRaises(ValueError):
            resolve("gpt-6-astra/max")

    def test_card_jobs_accept_trusted_profiles_only(self):
        job = parsed_job()
        job["execution_profile"] = "astra-implement"
        self.assertEqual(contract.parse_job(job), job)
        resolved = runner.resolve_job(job, "a" * 40)
        self.assertEqual(resolved["reasoning_effort"], "low")
        job["execution_profile"] = "astra-review"
        with self.assertRaisesRegex(ValueError, "review contract"):
            contract.parse_job(job)
        job["execution_profile"] = "arbitrary-model"
        with self.assertRaises(ValueError):
            contract.parse_job(job)

    def test_ralph_cannot_claim_astra(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            db = root / "queue.sqlite"
            seed_job(db)
            connection = store.connect(db)
            job = parsed_job()
            job["job_id"] = "job-1"
            job["execution_profile"] = "astra-implement"
            with connection:
                connection.execute("UPDATE jobs SET job_json=?", (json.dumps(job),))
            connection.close()
            self.assertIsNone(bridge.coordinator.claim_job(db, "ralph-1", None, 3600))
            self.assertIsNone(
                bridge.coordinator.claim_job(db, "ralph-1", "parsed-consumer", 3600)
            )
            claim = bridge.dispatch(
                db, root / "artifacts", {"operation": "claim", "worker": "mac-1"}
            )
            self.assertEqual(claim["job"]["execution_profile"], "astra-implement")
            self.assertIsNone(
                bridge.dispatch(
                    db, root / "artifacts", {"operation": "claim", "worker": "mac-2"}
                )
            )

    def test_three_fixed_astra_slots_block_fourth_and_hand_off_released_capacity(self):
        with tempfile.TemporaryDirectory() as directory, mock.patch.object(
            bridge.coordinator, "retained_draft_continuation", return_value=None, create=True
        ):
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database)
            for number in range(4):
                job = review_job()
                job.update(job_id=f"review-owner-{number}", lineage_id=f"owner-{number}",
                           failure_fingerprint=f"failure-{number}", subject=f"Owner {number}")
                bridge.dispatch(database, root / "artifacts", {
                    "operation": "enqueue-review", "wave_id": "wave-1", "job": job,
                })
            first = bridge.dispatch(database, root / "artifacts", {"operation": "claim", "worker": "mac-1"})
            second = bridge.dispatch(database, root / "artifacts", {"operation": "claim", "worker": "mac-2"})
            third = bridge.dispatch(database, root / "artifacts", {"operation": "claim", "worker": "mac-3"})
            self.assertEqual(len({item["job"]["job_id"] for item in (first, second, third)}), 3)
            self.assertEqual(len({item["attempt_id"] for item in (first, second, third)}), 3)
            for extra in ({}, {"slots": 12}, {"slots": 999}):
                self.assertIsNone(bridge.dispatch(database, root / "artifacts", {
                    "operation": "claim", "worker": "mac-4", **extra,
                }))
            bridge.dispatch(database, root / "artifacts", {
                "operation": "fail", "worker": "mac-1", "job_id": first["job"]["job_id"],
                "attempt_id": first["attempt_id"], "reason": "test terminal slot release",
            })
            fourth = bridge.dispatch(database, root / "artifacts", {"operation": "claim", "worker": "mac-4"})
            self.assertEqual(len({item["job"]["job_id"] for item in (first, second, third, fourth)}), 4)
            with closing(store.connect(database)) as db:
                self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE status='leased'").fetchone()[0], 3)
                self.assertEqual(db.execute("SELECT stage FROM attempts WHERE id=?", (first["attempt_id"],)).fetchone()[0], "executor-failed")
                self.assertEqual(db.execute("SELECT SUM(automatic_edit_retries) FROM jobs").fetchone()[0], 0)

    def test_astra_claim_keeps_twelve_total_model_slots_with_luna_leases(self):
        # Twelve in all: eleven shared and the integrator's own (card_agent_fleet_resources.INTEGRATOR_MODEL).
        shared = 11
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database)
            with closing(store.connect(database)) as db, db:
                for number in range(shared):
                    db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,worker,lease_expires_at,created_at,updated_at) "
                               "VALUES(?,'wave-1','parsed-consumer','A',40,'leased',?,?,'2999-01-01T00:00:00+00:00',?,?)",
                               (f"luna-{number}", store.canonical_json(dict(parsed_job(), job_id=f"luna-{number}")),
                                f"ralph-{number}", store.now(), store.now()))
            for number in range(2):
                job = dict(review_job(), job_id=f"review-{number}", lineage_id=f"owner-{number}", subject=f"Owner {number}")
                bridge.dispatch(database, root / "artifacts", {"operation": "enqueue-review", "wave_id": "wave-1", "job": job})
            request = {"operation": "claim", "worker": "mac-1", "slots": 999}
            self.assertIsNone(bridge.dispatch(database, root / "artifacts", request))
            bridge.coordinator.release_lease(database, "luna-0", "ralph-0")
            self.assertIsNotNone(bridge.dispatch(database, root / "artifacts", request))
            self.assertIsNone(bridge.dispatch(database, root / "artifacts", dict(request, worker="mac-2")))
            with closing(store.connect(database)) as db:
                self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE status='leased'").fetchone()[0], shared)

    def test_three_admitted_foundations_lease_disjoint_owners_without_retry_grants(self):
        from datetime import datetime, timezone
        from test_card_agent_global import global_queue, implementation_job, seed_proposals, ORACLES
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            jobs = [implementation_job(code, f"owner-{number}", oracle, f"compiler.owner-{number}")
                    for number, (code, oracle) in enumerate(zip(("DRK", "FEM", "HML"), ORACLES))]
            for number, job in enumerate(jobs):
                job.update(job_kind="compiler-cluster", execution_profile="astra-implement", delivery_scope="engine-local")
                job["claims"]["semantic"] = [f"typed.owner-{number}"]
                job["evidence"]["compiler_tests"] = ["vizier-content-magic-compiler::tests::owner_compile"]
                job["evidence"]["roundtrip_tests"] = ["vizier-content-magic-compiler::tests::owner_roundtrip"]
                contract.parse_job(job)
            seed_proposals(database, root, jobs)
            plan = root / "plan.json"
            selected = global_queue.plan(database, plan, slots=3, at=datetime(2026, 9, 4, tzinfo=timezone.utc))
            self.assertEqual({item["job_id"] for item in selected["selected"]}, {job["job_id"] for job in jobs})
            global_queue.activate(database, plan)
            claims = [bridge.dispatch(database, root / "artifacts", {"operation": "claim", "worker": f"mac-{number}"})
                      for number in range(3)]
            self.assertEqual({item["job"]["job_id"] for item in claims}, {job["job_id"] for job in jobs})
            with closing(store.connect(database)) as db:
                owners = db.execute("SELECT claim_key,job_id FROM claims WHERE claim_kind='source-domain'").fetchall()
                self.assertEqual(len({row["claim_key"] for row in owners}), 3)
                self.assertEqual(len({row["job_id"] for row in owners}), 3)
                self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts").fetchone()[0], 3)
                self.assertEqual(db.execute("SELECT SUM(automatic_edit_retries) FROM jobs").fetchone()[0], 0)

    def test_escalation_distinguishes_operations_and_limits_rounds(self):
        self.assertEqual(
            escalation("outage", informed_repairs=1, lineage_rounds=0), "operations"
        )
        self.assertEqual(
            escalation("semantic-test-failure", informed_repairs=0, lineage_rounds=0),
            "luna-repair",
        )
        self.assertEqual(
            escalation("semantic-test-failure", informed_repairs=1, lineage_rounds=0),
            "astra-review",
        )
        self.assertEqual(
            escalation("nested-runtime", informed_repairs=0, lineage_rounds=0),
            "astra-review",
        )
        self.assertEqual(
            escalation("nested-runtime", informed_repairs=0, lineage_rounds=2),
            "owner-review",
        )

    def test_local_executor_can_join_only_a_running_canary_authority(self):
        from test_card_agent_canary import seed_frozen_review

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database)
            seed_frozen_review(database, root, "a" * 40)
            request = {"operation": "claim", "worker": "mac-1", "follow_canary": True}
            self.assertIsNone(bridge.dispatch(database, root / "artifacts", request))
            db = store.connect(database)
            job = parsed_job()
            job.update(job_id="job-1", execution_profile="astra-implement")
            with db:
                db.execute("UPDATE jobs SET job_json=?", (json.dumps(job),))
                store.acquire_lease_authority(db, "canary-test")
                db.execute(
                    "INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,config_json,started_at,updated_at) "
                    "VALUES('canary-test','running','arn-atq-review',?,?,2,'{}',?,?)",
                    ("a" * 40, "a" * 40, store.now(), store.now()),
                )
            db.close()
            with self.assertRaisesRegex(ValueError, "another lease authority"):
                bridge.dispatch(
                    database,
                    root / "artifacts",
                    {"operation": "claim", "worker": "mac-1"},
                )
            claimed = bridge.dispatch(database, root / "artifacts", request)
            self.assertEqual(claimed["authority"], "canary-test")
            bridge.dispatch(
                database,
                root / "artifacts",
                {
                    "operation": "heartbeat",
                    "worker": "mac-1",
                    "job_id": "job-1",
                    "attempt_id": claimed["attempt_id"],
                    "authority": claimed["authority"],
                },
            )

    def test_review_contract_and_stale_evidence_gate(self):
        job = parse_job(review_job())
        result = parse_result(approved(), job)
        receipt = {
            "policy": POLICY,
            "job_digest": digest(job),
            "commit": "a" * 40,
            "tree": "b" * 40,
            "execution": lane_receipt("astra-review"),
            "result": result,
        }
        gate(job, receipt, "a" * 40, "b" * 40)
        with self.assertRaisesRegex(ValueError, "stale"):
            gate(job, receipt, "a" * 40, "c" * 40)
        job["questions"].append("What about replay?")
        with self.assertRaisesRegex(ValueError, "stale"):
            gate(job, receipt, "a" * 40, "b" * 40)
        result["findings"] = [
            {
                "owner": "src/lib.rs",
                "severity": "blocking",
                "counterexample": "Copy loses ability.",
                "repair": "Share the owner.",
            }
        ]
        with self.assertRaisesRegex(ValueError, "blocking"):
            parse_result(result, job)

    def test_review_enqueue_deduplicates_and_keeps_lineage_budget(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            db = root / "queue.sqlite"
            seed_job(db)
            job = review_job()
            request = {"operation": "enqueue-review", "wave_id": "wave-1", "job": job}
            bridge.dispatch(db, root / "artifacts", request)
            with self.assertRaisesRegex(ValueError, "duplicate"):
                bridge.dispatch(db, root / "artifacts", request)
            job = dict(job, job_id="review-token-owner-two", base_ref="b" * 40)
            bridge.dispatch(db, root / "artifacts", dict(request, job=job))
            job = dict(job, job_id="review-token-owner-three", base_ref="c" * 40)
            with self.assertRaisesRegex(ValueError, "budget"):
                bridge.dispatch(db, root / "artifacts", dict(request, job=job))

    def test_owner_authorization_retains_history_and_allows_only_one_review(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database)
            jobs = [dict(review_job(), job_id=f"review-owner-{i}", base_ref=str(i) * 40)
                    for i in range(1, 5)]
            request = dict(operation="enqueue-review", wave_id="wave-1")
            for job in jobs[:2]:
                bridge.dispatch(database, root / "artifacts", dict(request, job=job))
            authorization = dict(
                approved_by="Integration owner", reason="User approved the repaired restart review.",
                prior_review_ids=[job["job_id"] for job in jobs[:2]],
            )
            for invalid in ({}, dict(authorization, reason=""),
                            dict(authorization, prior_review_ids=[])):
                with self.assertRaises(ValueError):
                    bridge.dispatch(database, root / "artifacts",
                                    dict(request, job=jobs[2], owner_authorization=invalid))
            bridge.dispatch(database, root / "artifacts",
                            dict(request, job=jobs[2], owner_authorization=authorization))
            with self.assertRaisesRegex(ValueError, "current lineage history"):
                bridge.dispatch(database, root / "artifacts",
                                dict(request, job=jobs[3], owner_authorization=authorization))
            with self.assertRaisesRegex(ValueError, "budget"):
                bridge.dispatch(database, root / "artifacts", dict(request, job=jobs[3]))
            with closing(store.connect(database)) as db:
                retained = [json.loads(row[0]) for row in db.execute(
                    "SELECT job_json FROM jobs WHERE kind='semantic-review' ORDER BY id")]
                self.assertEqual(retained, jobs[:3])
                event = db.execute(
                    "SELECT payload_json FROM events WHERE event_type='review-owner-authorized'"
                ).fetchone()
                self.assertEqual(json.loads(event[0]), dict(
                    authorization, lineage_id=jobs[2]["lineage_id"], job_digest=digest(jobs[2])))

    def test_artifacts_are_immutable_and_late_or_wrong_owner_is_rejected(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            db = root / "queue.sqlite"
            seed_job(db)
            bridge.dispatch(
                db,
                root / "artifacts",
                {
                    "operation": "enqueue-review",
                    "wave_id": "wave-1",
                    "job": review_job(),
                },
            )
            envelope = bridge.dispatch(
                db, root / "artifacts", {"operation": "claim", "worker": "mac-1"}
            )
            lease = {
                "job_id": envelope["job"]["job_id"],
                "attempt_id": envelope["attempt_id"],
                "worker": "mac-1",
            }
            data = b"{}"
            request = {
                "operation": "put",
                **lease,
                "name": "result.json",
                "sha256": hashlib.sha256(data).hexdigest(),
                "data": base64.b64encode(data).decode(),
            }
            bridge.dispatch(db, root / "artifacts", request)
            bridge.dispatch(db, root / "artifacts", request)
            with self.assertRaisesRegex(ValueError, "own"):
                bridge.dispatch(db, root / "artifacts", dict(request, worker="mac-2"))
            different = b"[]"
            with self.assertRaisesRegex(ValueError, "immutable"):
                bridge.dispatch(
                    db,
                    root / "artifacts",
                    dict(
                        request,
                        data=base64.b64encode(different).decode(),
                        sha256=hashlib.sha256(different).hexdigest(),
                    ),
                )
            connection = store.connect(db)
            with connection:
                connection.execute(
                    "UPDATE jobs SET lease_expires_at='2000-01-01T00:00:00+00:00' WHERE id=?",
                    (lease["job_id"],),
                )
            connection.close()
            with self.assertRaisesRegex(ValueError, "expired"):
                bridge.dispatch(db, root / "artifacts", request)

    def test_real_review_process_retains_receipt_and_cleans_only_its_tree(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo = root / "repo"
            repo.mkdir()
            (repo / "scripts").mkdir()
            (repo / "scripts/card-agent-astra-review-prompt-v1.txt").write_text(
                "Review the task."
            )
            subprocess.run(["git", "init", "-q", str(repo)], check=True)
            subprocess.run(["git", "add", "."], cwd=repo, check=True)
            subprocess.run(
                [
                    "git",
                    "-c",
                    "user.name=Test",
                    "-c",
                    "user.email=test@example.invalid",
                    "commit",
                    "-qm",
                    "Initial",
                ],
                cwd=repo,
                check=True,
            )
            base = subprocess.check_output(
                ["git", "rev-parse", "HEAD"], cwd=repo, text=True
            ).strip()
            fake = root / "fake-agent"
            fake.write_text(
                "#!/usr/bin/env python3\nimport json,sys\nfrom pathlib import Path\nPath(sys.argv[2]).write_text("
                + repr(json.dumps(approved()))
                + ")\n"
            )
            fake.chmod(0o700)
            job = dict(review_job(), base_ref=base)
            with (
                mock.patch.object(review, "ROOT", repo),
                mock.patch.object(
                    review,
                    "git",
                    side_effect=lambda checkout, *args: subprocess.check_output(
                        ["git", *args], cwd=checkout, text=True
                    ).strip(),
                ),
            ):
                receipt = review.run(job, root / "attempt", agent=fake)
            gate(job, receipt, base, receipt["tree"])
            self.assertTrue((root / "attempt/review.json").is_file())
            self.assertFalse((root / "attempt/source").exists())
            self.assertTrue(repo.is_dir())


if __name__ == "__main__":
    unittest.main()
