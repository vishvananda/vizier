from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
import importlib.util
import json
import os
from pathlib import Path
import sqlite3
import sys
import tempfile
import time
import unittest
from unittest import mock


SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_store as store
from card_agent_heartbeat import LeaseHeartbeat

COORDINATOR_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_coordinator_store_tests",
    SCRIPTS / "card_agent_coordinator.py",
)
assert COORDINATOR_SPEC is not None and COORDINATOR_SPEC.loader is not None
coordinator = importlib.util.module_from_spec(COORDINATOR_SPEC)
sys.modules[COORDINATOR_SPEC.name] = coordinator
COORDINATOR_SPEC.loader.exec_module(coordinator)

RUNNER_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_runner_store_tests",
    SCRIPTS / "card-agent-runner.py",
)
assert RUNNER_SPEC is not None and RUNNER_SPEC.loader is not None
runner = importlib.util.module_from_spec(RUNNER_SPEC)
sys.modules[RUNNER_SPEC.name] = runner
RUNNER_SPEC.loader.exec_module(runner)

STATE_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_state_tests",
    SCRIPTS / "card-agent-state.py",
)
assert STATE_SPEC is not None and STATE_SPEC.loader is not None
state_tool = importlib.util.module_from_spec(STATE_SPEC)
sys.modules[STATE_SPEC.name] = state_tool
STATE_SPEC.loader.exec_module(state_tool)

CLEANUP_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_cleanup_store_tests",
    SCRIPTS / "card-agent-cleanup.py",
)
assert CLEANUP_SPEC is not None and CLEANUP_SPEC.loader is not None
cleanup = importlib.util.module_from_spec(CLEANUP_SPEC)
sys.modules[CLEANUP_SPEC.name] = cleanup
CLEANUP_SPEC.loader.exec_module(cleanup)


class CardAgentStoreTests(unittest.TestCase):
    def test_aggregate_evidence_is_oracle_scoped_instead_of_path_claimed(self) -> None:
        aggregates = (
            "fixtures/cardpacks/unlimited-playtest.evidence",
            "fixtures/cardpacks/sets/DRK-playtest.evidence",
            "fixtures/cardpacks/sets/PLST-playtest.evidence",
        )
        for aggregate in aggregates:
            with self.subTest(aggregate=aggregate):
                job = parsed_job()
                job["path_grant"]["exact"].append(aggregate)
                requirements = dict(store.job_requirement_rows(job))
                self.assertNotIn("path:" + aggregate, requirements)
                self.assertEqual(
                    requirements["path:compliance/cases/sets/DRK/example.mtg"],
                    "path",
                )

    def test_canary_link_migration_preserves_history_and_one_active_owner(self):
        from test_card_agent_canary import seed_frozen_review
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database)
            seed_frozen_review(database, root, "a" * 40)
            connection = store.connect(database)
            try:
                connection.executescript("""
                    DROP TABLE canary_epochs;
                    CREATE TABLE canary_epochs(
                      canary_id TEXT NOT NULL REFERENCES canary_runs(id), sequence INTEGER NOT NULL,
                      epoch_id TEXT NOT NULL REFERENCES epochs(id), build_id TEXT, delivery_commit TEXT,
                      status TEXT NOT NULL, PRIMARY KEY(canary_id, sequence), UNIQUE(epoch_id)
                    );
                """)
                with connection:
                    connection.execute("INSERT INTO epochs(id,epoch_number,status,base_commit,source_digests_json,cutoff_at,workflow_versions_json,created_at,updated_at) VALUES('epoch-1',1,'frozen',?,'{}',?,'{}',?,?)", ("a" * 40, store.now(), store.now(), store.now()))
                    for name in ("first", "second", "third"):
                        connection.execute("INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,config_json,started_at,updated_at) VALUES(?,'failed','arn-atq-review',?,?,1,'{}',?,?)", (name, "a" * 40, "a" * 40, store.now(), store.now()))
                    connection.execute("INSERT INTO canary_epochs VALUES('first',1,'epoch-1','old-build',NULL,'failed')")
                with self.assertRaisesRegex(ValueError, "pause and drain"):
                    store.create_schema(connection)
                with connection:
                    connection.execute("UPDATE queue_control SET leasing_paused=1")
                store.create_schema(connection)
                store.create_schema(connection)
                self.assertEqual(connection.execute("SELECT build_id FROM canary_epochs WHERE canary_id='first'").fetchone()[0], "old-build")
                with connection:
                    connection.execute("INSERT INTO canary_epochs VALUES('second',1,'epoch-1',NULL,NULL,'building')")
                with self.assertRaises(sqlite3.IntegrityError), connection:
                    connection.execute("INSERT INTO canary_epochs VALUES('third',1,'epoch-1',NULL,NULL,'building')")
                self.assertEqual(connection.execute("PRAGMA foreign_key_check").fetchall(), [])
            finally:
                connection.close()

    def test_failed_validation_logs_survive_bounded_retry(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database, status="candidate-unverified")
            bundle = root / "candidate.bundle"
            bundle.write_bytes(b"immutable candidate")
            candidate = {
                "base_commit": "a" * 40, "bundle": str(bundle),
                "bundle_sha256": store.sha256(bundle), "commit": "b" * 40, "tree": "c" * 40,
            }
            connection = store.connect(database)
            with connection:
                store.record_candidate(connection, "job-1", None, candidate)
                connection.execute("UPDATE jobs SET candidate_json=? WHERE id='job-1'", (json.dumps(candidate),))
            connection.close()
            logs = []
            for number in range(2):
                if number:
                    coordinator.retry_validation(database, "job-1", automatic_limit=1)
                coordinator.claim_validation(database, "validator-1", 300)
                log = root / f"attempt-{number}.log"
                log.write_text(f"check {number}: operational:timeout\n")
                logs.append(log)
                coordinator.fail_validation(
                    database, "job-1", "validator-1", "operational:timeout", logs=[log],
                )
            with self.assertRaisesRegex(ValueError, "retry budget is exhausted"):
                coordinator.retry_validation(database, "job-1", automatic_limit=1)
            connection = store.connect(database)
            try:
                for log in logs:
                    row = connection.execute("SELECT uri FROM artifacts WHERE digest=?", (store.sha256(log),)).fetchone()
                    self.assertEqual(row[0], str(log.resolve()))
                self.assertEqual(connection.execute("SELECT COUNT(*) FROM validations WHERE status='failed'").fetchone()[0], 2)
                self.assertEqual(connection.execute("SELECT status FROM candidates").fetchone()[0], "unverified")
                self.assertEqual(connection.execute("SELECT status FROM jobs").fetchone()[0], "verification-failed")
            finally:
                connection.close()
            self.assertEqual(bundle.read_bytes(), b"immutable candidate")

    def test_schema_migration_is_idempotent_and_complete(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            connection = store.connect(database)
            store.create_schema(connection)
            store.create_schema(connection)
            tables = {
                row[0]
                for row in connection.execute(
                    "SELECT name FROM sqlite_master WHERE type='table'"
                ).fetchall()
            }
            self.assertTrue(
                {
                    "attempts",
                    "artifacts",
                    "canary_comparisons",
                    "candidates",
                    "capability_revisions",
                    "candidate_quarantine",
                    "epochs",
                    "events",
                    "job_supersessions",
                    "outbox",
                    "validations",
                    "workflow_findings",
                    "workflow_reconciliations",
                    "workflow_review_sets",
                }.issubset(tables)
            )
            self.assertEqual(
                [row[0] for row in connection.execute(
                    "SELECT version FROM schema_migrations ORDER BY version"
                )],
                list(range(1, store.SCHEMA_VERSION + 1)),
            )
            connection.close()

    def test_schema_upgrade_backfills_existing_job_requirements(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            connection = sqlite3.connect(database)
            connection.execute(
                "CREATE TABLE schema_migrations(version INTEGER PRIMARY KEY, applied_at TEXT)"
            )
            connection.execute(
                "INSERT INTO schema_migrations VALUES(1, '2026-09-04T00:00:00+00:00')"
            )
            connection.execute(
                "CREATE TABLE waves(id TEXT PRIMARY KEY, set_code TEXT, base_commit TEXT, "
                "green_base INTEGER, created_at TEXT)"
            )
            connection.execute(
                "CREATE TABLE jobs(id TEXT PRIMARY KEY, wave_id TEXT, kind TEXT, route TEXT, "
                "priority INTEGER, status TEXT, job_json TEXT, worker TEXT, "
                "lease_expires_at TEXT, result_json TEXT, candidate_json TEXT, "
                "failure_reason TEXT, validation_worker TEXT, "
                "validation_lease_expires_at TEXT, verification_json TEXT, "
                "created_at TEXT, updated_at TEXT)"
            )
            connection.execute(
                "INSERT INTO waves VALUES('wave-1', 'DRK', ?, 1, ?)",
                ("a" * 40, store.now()),
            )
            job = parsed_job()
            connection.execute(
                "INSERT INTO jobs(id, wave_id, kind, route, priority, status, job_json, "
                "created_at, updated_at) VALUES(?, 'wave-1', 'parsed-consumer', 'A', "
                "30, 'queued', ?, ?, ?)",
                (job["job_id"], json.dumps(job), store.now(), store.now()),
            )
            connection.commit()
            connection.close()

            upgraded = store.connect(database)
            store.create_schema(upgraded)

            requirements = {
                row[0]
                for row in upgraded.execute(
                    "SELECT claim_key FROM job_requirements WHERE job_id=?",
                    (job["job_id"],),
                )
            }
            upgraded.close()
            self.assertIn(f"oracle:{job['cards'][0]['oracle_id']}", requirements)
            self.assertIn("source-domain:compiler.example", requirements)

            upgraded = store.connect(database)
            retry_counts = upgraded.execute(
                "SELECT automatic_edit_retries, automatic_validation_retries "
                "FROM jobs WHERE id=?",
                (job["job_id"],),
            ).fetchone()
            upgraded.close()
            self.assertEqual(tuple(retry_counts), (0, 0))

            state_dir = Path(directory) / "state"
            state_dir.mkdir()
            self.assertEqual(
                state_tool.parity_report(database, state_dir)["status"], "passed"
            )
            changed = store.connect(database)
            with changed:
                changed.execute(
                    "DELETE FROM job_requirements WHERE job_id=?",
                    (job["job_id"],),
                )
            changed.close()
            report = state_tool.parity_report(database, state_dir)
            self.assertEqual(report["status"], "failed")
            self.assertEqual(report["mismatches"][0]["reason"], "requirement-projection")

    def test_set_progress_counts_only_verified_identities(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            connection = store.connect(database)
            store.create_schema(connection)
            stamp = store.now()
            with connection:
                source_id = connection.execute(
                    "INSERT INTO sources(kind, name, digest, uri, created_at) "
                    "VALUES('oracle', 'cards', ?, 'cards.json', ?)",
                    ("a" * 64, stamp),
                ).lastrowid
                for oracle_id, status in (
                    ("card-parsed", "parsed"),
                    ("card-ok", "verified"),
                ):
                    connection.execute(
                        "INSERT INTO card_identities(oracle_id, name, "
                        "implementation_status, source_id, created_at, updated_at) "
                        "VALUES(?, ?, ?, ?, ?, ?)",
                        (oracle_id, oracle_id, status, source_id, stamp, stamp),
                    )
                    connection.execute(
                        "INSERT INTO card_sets(oracle_id, set_code, printing_id, source_id) "
                        "VALUES(?, 'DRK', ?, ?)",
                        (oracle_id, oracle_id, source_id),
                    )
                connection.execute(
                    "INSERT INTO set_inventory(set_code, source_id, total_cards, "
                    "implemented_cards, updated_at) VALUES('DRK', ?, 2, 0, ?)",
                    (source_id, stamp),
                )
                store.refresh_set_implementation_counts(connection, ["DRK"])
            count = connection.execute(
                "SELECT implemented_cards FROM set_inventory WHERE set_code='DRK'"
            ).fetchone()[0]
            connection.close()
            self.assertEqual(count, 1)

    def test_paused_queue_blocks_claims_until_it_is_resumed(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            seed_job(database)
            store.set_leasing_paused(database, True, "cohort cutover")
            self.assertIsNone(coordinator.claim_job(database, "worker-1", None, 300))
            self.assertTrue(store.quiescence(database)["quiescent"])
            store.set_leasing_paused(database, False, "")
            claimed = coordinator.claim_job(database, "worker-1", None, 300)
            self.assertEqual(claimed["job_id"], "job-1")
            store.set_leasing_paused(database, True, "drain")
            status = store.quiescence(database)
            self.assertFalse(status["quiescent"])
            self.assertEqual(status["live_jobs"][0]["id"], "job-1")

    def test_editor_heartbeat_extends_only_its_owned_live_lease(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            seed_job(database)
            coordinator.claim_job(database, "worker-1", None, 300)

            with LeaseHeartbeat(
                database,
                "job",
                "job-1",
                "worker-1",
                300,
                interval_seconds=0.02,
            ):
                time.sleep(0.06)

            connection = store.connect(database)
            heartbeat_count = connection.execute(
                "SELECT COUNT(*) FROM events WHERE entity_type='job' "
                "AND entity_id='job-1' AND event_type='lease-heartbeat'"
            ).fetchone()[0]
            mirrored_count = connection.execute(
                "SELECT COUNT(*) FROM outbox o JOIN events e ON e.id=o.event_id "
                "WHERE e.event_type='lease-heartbeat'"
            ).fetchone()[0]
            connection.close()
            self.assertGreaterEqual(heartbeat_count, 2)
            self.assertEqual(mirrored_count, 0)
            with self.assertRaisesRegex(ValueError, "does not own"):
                store.renew_lease(database, "job", "job-1", "worker-2", 300)

    def test_lease_authority_excludes_old_coordinators_until_drained(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            seed_job(database)
            connection = store.connect(database)
            with connection:
                store.acquire_lease_authority(connection, "canary-one")
            connection.close()

            with self.assertRaisesRegex(ValueError, "another lease authority"):
                coordinator.claim_job(database, "old-worker", None, 300)
            claimed = coordinator.claim_job(
                database,
                "new-worker",
                None,
                300,
                authority="canary-one",
            )
            self.assertEqual(claimed["job_id"], "job-1")
            connection = store.connect(database)
            with self.assertRaisesRegex(ValueError, "leases are live"):
                with connection:
                    store.release_lease_authority(connection, "canary-one")
            with connection:
                connection.execute(
                    "UPDATE jobs SET status='queued', worker=NULL, lease_expires_at=NULL "
                    "WHERE id='job-1'"
                )
                store.release_lease_authority(connection, "canary-one")
            self.assertIsNone(
                connection.execute(
                    "SELECT lease_authority FROM queue_control WHERE singleton=1"
                ).fetchone()[0]
            )
            connection.close()

    def test_expired_edit_lease_closes_attempt_before_requeue(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            seed_job(database)
            coordinator.claim_job(database, "worker-1", None, 300)
            store.start_attempt(
                database,
                "job-1",
                "worker-1",
                "attempt-1",
                kind="investigation",
                base_commit="a" * 40,
            )
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE jobs SET lease_expires_at='2000-01-01T00:00:00+00:00' "
                    "WHERE id='job-1'"
                )
                reclaimed = store.reclaim_expired_leases(
                    connection, at="2026-09-04T00:00:00+00:00"
                )
            job = connection.execute(
                "SELECT status, worker FROM jobs WHERE id='job-1'"
            ).fetchone()
            attempt = connection.execute(
                "SELECT stage, finished_at FROM attempts WHERE id='attempt-1'"
            ).fetchone()
            connection.close()

            self.assertEqual(reclaimed["jobs"], 1)
            self.assertEqual(tuple(job), ("queued", None))
            self.assertEqual(attempt["stage"], "executor-failed")
            self.assertIsNotNone(attempt["finished_at"])

    def test_expired_validation_is_terminal_before_requeue(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database)
            bundle = root / "candidate.bundle"
            bundle.write_bytes(b"candidate")
            candidate = {
                "base_commit": "a" * 40,
                "bundle": str(bundle),
                "bundle_sha256": store.sha256(bundle),
                "commit": "b" * 40,
                "tree": "c" * 40,
            }
            connection = store.connect(database)
            with connection:
                candidate_id = store.record_candidate(
                    connection, "job-1", None, candidate
                )
                connection.execute(
                    "UPDATE jobs SET status='validating', candidate_json=?, "
                    "validation_worker='validator-1', validation_lease_expires_at="
                    "'2000-01-01T00:00:00+00:00' WHERE id='job-1'",
                    (json.dumps(candidate),),
                )
                connection.execute(
                    "INSERT INTO validations(id, candidate_id, validation_number, "
                    "worker, status, lease_expires_at, created_at, updated_at) "
                    "VALUES('validation-1', ?, 1, 'validator-1', 'leased', "
                    "'2000-01-01T00:00:00+00:00', ?, ?)",
                    (candidate_id, store.now(), store.now()),
                )
            connection.close()
            store.set_leasing_paused(database, True, "cutover")
            self.assertFalse(store.quiescence(database)["quiescent"])

            connection = store.connect(database)
            with connection:
                reclaimed = store.reclaim_expired_leases(
                    connection, at="2026-09-04T00:00:00+00:00"
                )
            validation = connection.execute(
                "SELECT status, finished_at FROM validations WHERE id='validation-1'"
            ).fetchone()
            job_status = connection.execute(
                "SELECT status FROM jobs WHERE id='job-1'"
            ).fetchone()[0]
            connection.close()

            self.assertEqual(reclaimed["validations"], 1)
            self.assertEqual(validation["status"], "expired")
            self.assertIsNotNone(validation["finished_at"])
            self.assertEqual(job_status, "candidate-unverified")
            self.assertTrue(store.quiescence(database)["quiescent"])

    def test_attempt_state_is_authoritative_in_sqlite(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database)
            coordinator.claim_job(database, "worker-1", None, 300)
            store.start_attempt(
                database,
                "job-1",
                "worker-1",
                "attempt-1",
                kind="investigation",
                base_commit="a" * 40,
            )
            paths = runner.attempt_paths(root / "attempt", "job-1")
            paths["directory"].mkdir(parents=True)
            with mock.patch.dict(
                os.environ,
                {
                    "VIZIER_CARD_AGENT_DATABASE": str(database),
                    "VIZIER_CARD_AGENT_ATTEMPT_ID": "attempt-1",
                },
            ):
                runner.write_state(paths, "prepared")
                runner.write_state(paths, "editing", {"note": "working"})
                runner.write_state(paths, "investigated", {"result": {"ok": True}})
            self.assertEqual(store.attempt_state(database, "attempt-1")["stage"], "investigated")
            self.assertEqual(store.attempt_state(database, "job-1")["result"], {"ok": True})
            with self.assertRaisesRegex(ValueError, "terminal"):
                store.update_attempt(
                    database,
                    "attempt-1",
                    "editing",
                    {"schema_version": 1, "stage": "editing"},
                )

    def test_concurrent_workers_claim_one_job_once(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            seed_job(database)
            with ThreadPoolExecutor(max_workers=4) as executor:
                results = list(
                    executor.map(
                        lambda worker: coordinator.claim_job(
                            database, f"worker-{worker}", None, 300
                        ),
                        range(4),
                    )
                )
            self.assertEqual(sum(result is not None for result in results), 1)

    def test_quiescent_legacy_import_is_idempotent(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database, status="investigated")
            store.set_leasing_paused(database, True, "migration")
            attempt = root / "state" / "attempts" / "attempt-1" / "jobs" / "job-1"
            attempt.mkdir(parents=True)
            (attempt / "job.json").write_text(
                json.dumps(
                    {
                        "job_id": "job-1",
                        "job_kind": "investigation",
                        "base_ref": "a" * 40,
                    }
                ),
                encoding="utf-8",
            )
            (attempt / "state.json").write_text(
                json.dumps({"schema_version": 1, "stage": "investigated"}),
                encoding="utf-8",
            )
            (attempt / "result.json").write_text("{}\n", encoding="utf-8")
            checkpoint = {
                "contract": "card-agent-phase-checkpoint-v1",
                "schema_version": 1,
                "phase": "investigation",
                "status": "review-required",
                "created_at": "2026-09-04T00:00:00+00:00",
            }
            (root / "state" / "investigation-checkpoint.json").write_text(
                json.dumps(checkpoint), encoding="utf-8"
            )
            first = state_tool.import_legacy(database, root / "state")
            second = state_tool.import_legacy(database, root / "state")
            self.assertEqual(first["attempts"], 1)
            self.assertEqual(first["phases"], 1)
            self.assertEqual(second["attempts"], 0)
            self.assertEqual(second["phases"], 0)
            report = state_tool.parity_report(database, root / "state")
            self.assertEqual(report["status"], "passed")
            self.assertEqual(report["compared_by_kind"]["phases"], 1)

    def test_legacy_import_rejects_a_live_attempt(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database)
            store.set_leasing_paused(database, True, "migration")
            attempt = root / "state" / "attempts" / "attempt-1" / "jobs" / "job-1"
            attempt.mkdir(parents=True)
            (attempt / "job.json").write_text(
                json.dumps(
                    {
                        "job_id": "job-1",
                        "job_kind": "investigation",
                        "base_ref": "a" * 40,
                    }
                ),
                encoding="utf-8",
            )
            (attempt / "state.json").write_text(
                json.dumps({"schema_version": 1, "stage": "editing"}),
                encoding="utf-8",
            )
            with self.assertRaisesRegex(ValueError, "still live"):
                state_tool.import_legacy(database, root / "state")

    def test_legacy_import_recovers_terminal_jobs_with_stale_attempt_state(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database, status="needs_foundation")
            store.set_leasing_paused(database, True, "migration")
            attempts = root / "state" / "attempts"
            stale = attempts / "attempt-1" / "jobs" / "job-1"
            stale.mkdir(parents=True)
            abandoned = attempts / "attempt-2" / "jobs" / "job-1"
            abandoned.mkdir(parents=True)
            job = {
                "job_id": "job-1",
                "job_kind": "investigation",
                "base_ref": "a" * 40,
            }
            for attempt in (stale, abandoned):
                (attempt / "job.json").write_text(json.dumps(job), encoding="utf-8")
            (stale / "state.json").write_text(
                json.dumps({"schema_version": 1, "stage": "correcting-result"}),
                encoding="utf-8",
            )
            (stale / "result.json").write_text(
                json.dumps({"decision": "needs_foundation"}), encoding="utf-8"
            )
            (abandoned / "state.json").write_text(
                json.dumps({"schema_version": 1, "stage": "editing"}),
                encoding="utf-8",
            )

            report = state_tool.import_legacy(database, root / "state")

            self.assertEqual(report["attempts"], 2)
            connection = store.connect(database)
            rows = connection.execute(
                "SELECT id, stage, state_json FROM attempts ORDER BY id"
            ).fetchall()
            connection.close()
            self.assertEqual(
                [(row["id"], row["stage"]) for row in rows],
                [("attempt-1", "needs_foundation"), ("attempt-2", "executor-failed")],
            )
            self.assertEqual(
                json.loads(rows[0]["state_json"])["legacy_recovery"]["from_stage"],
                "correcting-result",
            )
            self.assertEqual(
                json.loads(rows[1]["state_json"])["legacy_recovery"]["reason"],
                "orphaned-live-export",
            )
            self.assertEqual(
                state_tool.parity_report(database, root / "state")["status"], "passed"
            )

    def test_legacy_import_relocates_a_candidate_bundle(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database, status="verified-candidate")
            store.set_leasing_paused(database, True, "migration")
            attempt = root / "state" / "attempts" / "attempt-1" / "jobs" / "job-1"
            attempt.mkdir(parents=True)
            (attempt / "job.json").write_text(
                json.dumps(
                    {
                        "job_id": "job-1",
                        "job_kind": "investigation",
                        "base_ref": "a" * 40,
                    }
                ),
                encoding="utf-8",
            )
            (attempt / "state.json").write_text(
                json.dumps({"schema_version": 1, "stage": "candidate"}),
                encoding="utf-8",
            )
            bundle = attempt / "candidate.bundle"
            bundle.write_bytes(b"candidate")
            candidate = {
                "base_commit": "a" * 40,
                "bundle": "/home/worker/old-state/candidate.bundle",
                "bundle_sha256": store.sha256(bundle),
                "commit": "b" * 40,
                "tree": "c" * 40,
            }
            (attempt / "candidate.json").write_text(
                json.dumps(candidate), encoding="utf-8"
            )
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE jobs SET candidate_json=? WHERE id='job-1'",
                    (json.dumps(candidate),),
                )
            connection.close()

            report = state_tool.import_legacy(database, root / "state")

            self.assertEqual(report["candidates"], 1)
            connection = store.connect(database)
            stored = connection.execute(
                "SELECT metadata_json FROM candidates WHERE job_id='job-1'"
            ).fetchone()
            connection.close()
            self.assertEqual(
                json.loads(stored["metadata_json"])["bundle"], str(bundle.resolve())
            )
            self.assertEqual(
                state_tool.parity_report(database, root / "state")["status"], "passed"
            )

    def test_legacy_import_rejects_an_unknown_attempt_stage(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database)
            store.set_leasing_paused(database, True, "migration")
            attempt = root / "state" / "attempts" / "attempt-1" / "jobs" / "job-1"
            attempt.mkdir(parents=True)
            (attempt / "job.json").write_text(
                json.dumps(
                    {
                        "job_id": "job-1",
                        "job_kind": "investigation",
                        "base_ref": "a" * 40,
                    }
                ),
                encoding="utf-8",
            )
            (attempt / "state.json").write_text(
                json.dumps({"schema_version": 1, "stage": "mystery"}),
                encoding="utf-8",
            )
            with self.assertRaisesRegex(ValueError, "unknown terminal stage"):
                state_tool.import_legacy(database, root / "state")

    def test_backup_and_restore_preserve_database_and_artifacts(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database, status="investigated")
            artifact = root / "result.json"
            artifact.write_text('{"result":"ok"}\n', encoding="utf-8")
            connection = store.connect(database)
            store.create_schema(connection)
            with connection:
                digest = store.register_artifact(connection, artifact, "application/json")
            connection.close()
            store.set_leasing_paused(database, True, "backup")
            backup = state_tool.backup(database, root / "state", root / "backup")
            restored_database = root / "restored" / "queue.sqlite"
            restored_state = root / "restored-state"
            state_tool.restore(backup, restored_database, restored_state)
            restored = store.connect(restored_database)
            row = restored.execute(
                "SELECT uri FROM artifacts WHERE digest=?", (digest,)
            ).fetchone()
            restored.close()
            self.assertIsNotNone(row)
            self.assertEqual(store.sha256(Path(row["uri"])), digest)
            # The normal deployment keeps queue.sqlite inside its state root.
            nested_state = root / "nested"
            state_tool.restore(backup, nested_state / "queue.sqlite", nested_state)
            self.assertTrue((nested_state / "queue.sqlite").is_file())
            self.assertEqual(store.sha256(nested_state / "artifacts" / digest), digest)
            with self.assertRaisesRegex(ValueError, "ancestor"):
                state_tool.restore(backup, root / "invalid", root / "invalid" / "state")

    def test_phase_checkpoint_is_recorded_with_an_outbox_event(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            connection = store.connect(database)
            store.create_schema(connection)
            connection.close()
            checkpoint = {
                "phase": "edit",
                "status": "promotion-review",
                "created_at": "2026-09-04T00:00:00+00:00",
            }
            store.record_phase(database, "phase-1", checkpoint)
            connection = store.connect(database)
            self.assertEqual(
                connection.execute("SELECT COUNT(*) FROM phase_runs").fetchone()[0], 1
            )
            self.assertEqual(
                connection.execute("SELECT COUNT(*) FROM outbox").fetchone()[0], 1
            )
            connection.close()

    def test_candidate_and_validation_lifecycle_is_recorded(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database)
            coordinator.claim_job(database, "worker-1", None, 300)
            store.start_attempt(
                database,
                "job-1",
                "worker-1",
                "attempt-1",
                kind="investigation",
                base_commit="a" * 40,
            )
            store.update_attempt(
                database,
                "attempt-1",
                "candidate",
                {"schema_version": 1, "stage": "candidate"},
            )
            bundle = root / "candidate.bundle"
            bundle.write_bytes(b"candidate")
            candidate = {
                "base_commit": "a" * 40,
                "bundle": str(bundle),
                "bundle_sha256": store.sha256(bundle),
                "commit": "b" * 40,
                "tree": "c" * 40,
            }
            connection = store.connect(database)
            with connection:
                candidate_id = store.record_candidate(
                    connection, "job-1", "attempt-1", candidate
                )
                connection.execute(
                    "UPDATE jobs SET status='candidate-unverified', candidate_json=? "
                    "WHERE id='job-1'",
                    (json.dumps(candidate),),
                )
            connection.close()
            claimed = coordinator.claim_validation(database, "validator-1", 300)
            self.assertIsNotNone(claimed["validation_id"])
            renewed = store.renew_lease(
                database, "validation", "job-1", "validator-1", 600
            )
            connection = store.connect(database)
            self.assertEqual(
                connection.execute(
                    "SELECT validation_lease_expires_at FROM jobs WHERE id='job-1'"
                ).fetchone()[0],
                renewed,
            )
            self.assertEqual(
                connection.execute(
                    "SELECT lease_expires_at FROM validations WHERE id=?",
                    (claimed["validation_id"],),
                ).fetchone()[0],
                renewed,
            )
            connection.close()
            report = root / "verification.json"
            report.write_text(
                json.dumps(
                    {
                        "contract": "card-edit-verification-v1",
                        "status": "passed",
                        "job_id": "job-1",
                        "candidate_commit": "b" * 40,
                        "bundle_sha256": candidate["bundle_sha256"],
                    }
                ),
                encoding="utf-8",
            )
            coordinator.finish_validation(database, "job-1", "validator-1", report)
            connection = store.connect(database)
            self.assertEqual(
                connection.execute(
                    "SELECT status FROM candidates WHERE id=?", (candidate_id,)
                ).fetchone()[0],
                "verified",
            )
            self.assertEqual(
                connection.execute("SELECT status FROM validations").fetchone()[0],
                "passed",
            )
            connection.close()

    def test_cleanup_uses_sql_state_when_database_is_supplied(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed_job(database)
            coordinator.claim_job(database, "worker-1", None, 300)
            store.start_attempt(
                database,
                "job-1",
                "worker-1",
                "attempt-1",
                kind="investigation",
                base_commit="a" * 40,
            )
            store.update_attempt(
                database,
                "attempt-1",
                "candidate",
                {"schema_version": 1, "stage": "candidate"},
            )
            attempt = root / "state" / "attempts" / "attempt-1" / "jobs" / "job-1"
            worktree = attempt / "worktree"
            worktree.mkdir(parents=True)
            (attempt / "state.json").write_text(
                json.dumps({"schema_version": 1, "stage": "editing"}),
                encoding="utf-8",
            )
            with (
                mock.patch.object(cleanup, "remove_worktree") as remove,
                mock.patch.object(cleanup.subprocess, "run"),
            ):
                removed = cleanup.prune_attempt_worktrees(
                    root / "state",
                    stale_seconds=0,
                    now=time.time() + 1,
                    process_commands="",
                    database=database,
                )
            self.assertEqual(removed, [str(worktree.resolve())])
            remove.assert_called_once_with(worktree.resolve())
            self.assertEqual(store.attempt_state(database, "attempt-1")["stage"], "candidate")


def seed_job(database: Path, *, status: str = "queued") -> None:
    connection = store.connect(database)
    store.create_schema(connection)
    stamp = store.now()
    with connection:
        connection.execute(
            "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) "
            "VALUES('wave-1', 'DRK', ?, 1, ?)",
            ("a" * 40, stamp),
        )
        connection.execute(
            "INSERT INTO jobs(id, wave_id, kind, route, priority, status, job_json, "
            "created_at, updated_at) VALUES('job-1', 'wave-1', 'investigation', "
            "'A', 40, ?, ?, ?, ?)",
            (
                status,
                json.dumps({"job_id": "job-1", "path_grant": {"exact": []}}),
                stamp,
                stamp,
            ),
        )
    connection.close()


def parsed_job() -> dict:
    oracle_id = "11111111-1111-4111-8111-111111111111"
    return {
        "contract": "card-edit-job-v1",
        "schema_version": 1,
        "job_id": "drk-parsed-example",
        "base_ref": "a" * 40,
        "set_code": "DRK",
        "job_kind": "parsed-consumer",
        "route": "A",
        "delivery_scope": "card-local",
        "cards": [
            {
                "name": "Example",
                "oracle_id": oracle_id,
                "case_id": "set.DRK.example",
                "case_path": "compliance/cases/sets/DRK/example.mtg",
                "proof": "Resolve the spell and assert its visible result.",
                "source": {
                    "set": "DRK",
                    "collector_number": "1",
                    "mana_cost": "{1}",
                    "type_line": "Sorcery",
                    "oracle_text": "Draw a card.",
                    "power": None,
                    "toughness": None,
                    "keywords": [],
                },
                "blockers": [],
            }
        ],
        "examples": [],
        "capability_id": "drk.parsed.example",
        "contract_spec": "Use the existing parsed operation.",
        "claims": {
            "semantic": [],
            "source_domains": ["compiler.example"],
            "serialized_boundaries": [],
        },
        "path_grant": {
            "exact": ["compliance/cases/sets/DRK/example.mtg"],
            "required": ["compliance/cases/sets/DRK/example.mtg"],
            "max_changed_files": 1,
        },
        "evidence": {
            "compiler_tests": [],
            "foundation_cases": [],
            "set_cases": ["set.DRK.example"],
            "roundtrip_tests": [],
            "runtime_tests": [],
            "performance_workloads": [],
        },
        "dependencies": [],
    }


if __name__ == "__main__":
    unittest.main()
