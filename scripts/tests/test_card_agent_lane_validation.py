"""Exact validation leases fence reused worker slots without changing receipts."""

import importlib
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

from test_card_agent_lanes import AUTHORITY, BASE, SOURCES, seed_database, seed_epoch, seed_job
import card_agent_heartbeat as heartbeat
import card_agent_lanes as lanes
import card_agent_store as store

coordinator = importlib.import_module("card_agent_coordinator")
worker = importlib.import_module("card-agent-validation-worker")


class LaneValidationTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.database = self.root / "queue.sqlite"
        self.db = seed_database(self.database)
        self.addCleanup(self.db.close)

    def candidate(self, name="a", *, laned=True, durable=True):
        seed_job(self.db, name, status="candidate-unverified")
        if laned:
            lanes.create_lane(self.db, name, AUTHORITY, BASE, SOURCES)
            lanes.assign_jobs(self.db, name, 1, [name], AUTHORITY)
        if durable:
            seed_epoch(self.db, "epoch-" + name, job_id=name)
        candidate = {"base_commit": BASE, "commit": "c" * 40, "tree": "d" * 40,
                     "bundle_sha256": "epoch-" + name + "-bundle"}
        with self.db:
            self.db.execute("UPDATE jobs SET candidate_json=? WHERE id=?", (json.dumps(candidate), name))
        return candidate

    def claim(self, name="a", worker_id="validator", *, laned=True):
        value = coordinator.claim_validation(self.database, worker_id, 600, authority=AUTHORITY,
                    **({"lane_id": name, "generation": 1} if laned else {}))
        self.assertIsNotNone(value)
        self.assertEqual(value["job"]["job_id"], name)
        return value["validation_id"]

    def report(self, name="a"):
        candidate = json.loads(self.db.execute("SELECT candidate_json FROM jobs WHERE id=?", (name,)).fetchone()[0])
        path = self.root / (name + "-report.json")
        path.write_text(json.dumps({"contract": "card-edit-verification-v1", "status": "passed", "job_id": name,
            "candidate_commit": candidate["commit"], "bundle_sha256": candidate["bundle_sha256"], "retained_artifacts": []}))
        return path

    def renew(self, name, validation_id, worker_id="validator"):
        return store.renew_lease(self.database, "validation", name, worker_id, 600,
                                 authority=AUTHORITY, validation_id=validation_id)

    def snapshot(self):
        return {table: [tuple(row) for row in self.db.execute("SELECT * FROM " + table)]
                for table in ("jobs", "candidates", "validations", "artifacts", "events")}

    def reject_mutations(self, name, validation_id, *, worker_id="validator", pattern=None):
        report = self.report(name)
        before = self.snapshot()
        for action in (
            lambda: self.renew(name, validation_id, worker_id),
            lambda: coordinator.finish_validation(self.database, name, worker_id, report, validation_id=validation_id),
            lambda: coordinator.fail_validation(self.database, name, worker_id, "late failure", validation_id=validation_id),
        ):
            with self.subTest(action=action), self.assertRaisesRegex(ValueError, pattern or "."):
                action()
            self.assertEqual(before, self.snapshot())

    def test_lane_validation_requires_identity_for_all_mutations(self):
        original = self.candidate()
        identity = self.claim()
        self.assertEqual(identity, "epoch-a-candidate:v1")
        self.reject_mutations("a", None, pattern="exact validation identity")
        self.renew("a", identity)
        coordinator.finish_validation(self.database, "a", "validator", self.report(), validation_id=identity)
        row = self.db.execute("SELECT * FROM validations WHERE id=?", (identity,)).fetchone()
        self.assertEqual(row["status"], "passed")
        self.assertEqual(json.loads(self.db.execute("SELECT candidate_json FROM jobs WHERE id='a'").fetchone()[0]), original)

    def test_reused_worker_cannot_finish_fail_or_renew_earlier_validation(self):
        self.candidate()
        first = self.claim()
        coordinator.fail_validation(self.database, "a", "validator", "transient executor failure", validation_id=first)
        failed = tuple(self.db.execute("SELECT * FROM validations WHERE id=?", (first,)).fetchone())
        coordinator.retry_validation(self.database, "a", automatic_limit=1)
        second = self.claim()
        self.assertNotEqual(first, second)
        self.reject_mutations("a", first, pattern="exact unexpired candidate lease")
        coordinator.finish_validation(self.database, "a", "validator", self.report(), validation_id=second)
        self.assertEqual(failed, tuple(self.db.execute("SELECT * FROM validations WHERE id=?", (first,)).fetchone()))

    def test_wrong_lane_identity_and_worker_are_rejected(self):
        for name in ("a", "b"):
            self.candidate(name)
        first, second = self.claim("a"), self.claim("b")
        self.reject_mutations("a", second)
        self.reject_mutations("a", first, worker_id="stranger")
        self.renew("b", second)

    def test_expired_job_or_validation_lease_cannot_complete_before_reclaim(self):
        for name in ("a", "b"):
            self.candidate(name)
        first, second = self.claim("a"), self.claim("b")
        with self.db:
            self.db.execute("UPDATE jobs SET validation_lease_expires_at='2000-01-01T00:00:00+00:00' WHERE id='a'")
            self.db.execute("UPDATE validations SET lease_expires_at='2000-01-01T00:00:00+00:00' WHERE id=?", (second,))
        self.reject_mutations("a", first, pattern="unexpired job lease")
        self.reject_mutations("b", second, pattern="exact unexpired candidate lease")

    def test_lane_pause_drains_and_stale_generation_does_not_touch_peer(self):
        for name in ("a", "b"):
            self.candidate(name)
        first, second = self.claim("a"), self.claim("b")
        lanes.pause_lane(self.db, "a", 1, "admission paused", AUTHORITY)
        self.renew("a", first)
        with self.db:
            # Simulate a stale upload after a changed durable generation boundary.
            self.db.execute("UPDATE pipeline_lanes SET generation=2 WHERE id='a'")
        self.reject_mutations("a", first, pattern="generation")
        self.renew("b", second)
        coordinator.finish_validation(self.database, "b", "validator", self.report("b"), validation_id=second)
        self.assertEqual(self.db.execute("SELECT status FROM jobs WHERE id='b'").fetchone()[0], "verified-candidate")

    def test_missing_or_mismatched_durable_candidate_rolls_claim_back(self):
        self.candidate(durable=False)
        before = self.snapshot()
        with self.assertRaisesRegex(ValueError, "durable candidate"):
            self.claim()
        self.assertEqual(before, self.snapshot())
        seed_epoch(self.db, "epoch-a", job_id="a")
        with self.db:
            self.db.execute("UPDATE candidates SET commit_hash=?", ("e" * 40,))
        before = self.snapshot()
        with self.assertRaisesRegex(ValueError, "exact unexpired candidate lease"):
            self.claim()
        self.assertEqual(before, self.snapshot())

    def test_changed_candidate_or_lane_receipt_cannot_complete(self):
        self.candidate()
        identity = self.claim()
        with self.db:
            self.db.execute("UPDATE candidates SET commit_hash=?", ("e" * 40,))
        self.reject_mutations("a", identity, pattern="exact unexpired candidate lease")
        with self.db:
            self.db.execute("UPDATE candidates SET commit_hash=?", ("c" * 40,))
            self.db.execute("UPDATE events SET payload_json='{}' WHERE entity_id=? AND event_type='validation-leased'", (identity,))
        self.reject_mutations("a", identity, pattern="another lane generation")

    def test_unbound_durable_candidate_cannot_fall_back_to_missing_validation(self):
        self.candidate(laned=False)
        identity = self.claim(laned=False)
        with self.db:
            self.db.execute("UPDATE validations SET status='failed' WHERE id=?", (identity,))
        self.reject_mutations("a", None, pattern="exact unexpired candidate lease")

    def test_unbound_legacy_identity_optional_with_or_without_durable_candidate(self):
        for name, durable in (("old", True), ("imported", False)):
            self.candidate(name, laned=False, durable=durable)
            identity = self.claim(name, laned=False)
            self.assertEqual(identity is not None, durable)
            if durable:
                self.renew(name, None)
            coordinator.fail_validation(self.database, name, "validator", "old client", validation_id=None)
            coordinator.retry_validation(self.database, name, automatic_limit=1)
            self.claim(name, laned=False)
            coordinator.finish_validation(self.database, name, "validator", self.report(name))
            self.assertEqual(self.db.execute("SELECT status FROM jobs WHERE id=?", (name,)).fetchone()[0], "verified-candidate")

    def test_heartbeat_and_completion_cli_keep_exact_identity(self):
        value = heartbeat.LeaseHeartbeat(self.database, "validation", "a", "validator", 600, validation_id="candidate:v2")
        with mock.patch.object(heartbeat.store, "renew_lease") as renew, mock.patch.object(heartbeat.threading, "Thread"):
            value.start()
            with mock.patch.object(value._stop, "wait", side_effect=[False, True]):
                value._run()
        self.assertEqual(renew.call_count, 2)
        self.assertEqual([call.kwargs["validation_id"] for call in renew.call_args_list], ["candidate:v2"] * 2)
        for command, proof in (("finish-validation", ["--report", "report.json"]), ("fail-validation", ["--reason", "failure"])):
            args = coordinator.argument_parser().parse_args([command, str(self.database), "a", "--worker", "validator",
                                                           "--validation-id", "candidate:v2", *proof])
            self.assertEqual(args.validation_id, "candidate:v2")

    def test_worker_forwards_claim_identity_for_success_and_failure(self):
        envelope = {"job": {"job_id": "a"}, "candidate": {}, "validation_id": "candidate:v2"}
        for failure in (False, True):
            def run(arguments, **kwargs):
                if "claim-validation" in arguments:
                    Path(arguments[arguments.index("--output") + 1]).write_text(json.dumps(envelope))
                return subprocess.CompletedProcess(arguments, 0)

            argv = ["validation-worker", str(self.database), "--worker", "validator", "--slot", str(self.root / "slot"),
                    "--state-dir", str(self.root / "state"), "--once"]
            with self.subTest(failure=failure), mock.patch.object(sys, "argv", argv), \
                    mock.patch.object(worker, "require_capacity"), mock.patch.object(worker, "LeaseHeartbeat") as lease, \
                    mock.patch.object(worker.subprocess, "run", side_effect=run) as process, \
                    mock.patch.object(worker, "bounded_run", side_effect=OSError("failed validation") if failure else None):
                self.assertEqual(worker.main(), 0)
                self.assertEqual(lease.call_args.kwargs["validation_id"], "candidate:v2")
                command = process.call_args.args[0]
                self.assertIn("fail-validation" if failure else "finish-validation", command)
                self.assertEqual(command[command.index("--validation-id") + 1], "candidate:v2")


if __name__ == "__main__":
    unittest.main()
