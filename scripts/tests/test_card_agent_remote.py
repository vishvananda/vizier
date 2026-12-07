from __future__ import annotations

import importlib.util
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

from scripts.tests import test_card_agent_refresh as refresh_helpers


SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_store as store

REMOTE_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_remote_tests", SCRIPTS / "card-agent-remote.py"
)
assert REMOTE_SPEC is not None and REMOTE_SPEC.loader is not None
remote = importlib.util.module_from_spec(REMOTE_SPEC)
sys.modules[REMOTE_SPEC.name] = remote
REMOTE_SPEC.loader.exec_module(remote)


class CardAgentRemoteTests(unittest.TestCase):
    def test_outage_keeps_event_pending_and_retry_is_idempotent(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            seed(database)
            with mock.patch.object(remote, "request_json", side_effect=RuntimeError("offline")):
                with self.assertRaisesRegex(RuntimeError, "offline"):
                    remote.push(database, "https://queue.example", "x" * 32)
            connection = store.connect(database)
            failed = connection.execute(
                "SELECT status, attempts, last_error FROM outbox ORDER BY id"
            ).fetchall()
            connection.close()
            self.assertTrue(all(row["status"] == "pending" for row in failed))
            self.assertTrue(all(row["attempts"] == 1 for row in failed))

            batches = []

            def accept(_url, _token, payload=None):
                batches.append(payload)
                return {"accepted": len(payload["events"])}

            with mock.patch.object(remote, "request_json", side_effect=accept):
                result = remote.push(database, "https://queue.example", "x" * 32)
            self.assertGreater(result["sent"], 0)
            self.assertTrue(all(
                event["idempotency_key"].startswith(result["coordinator_id"] + ":")
                for event in batches[0]["events"]
            ))
            connection = store.connect(database)
            delivered = connection.execute(
                "SELECT status, attempts FROM outbox ORDER BY id"
            ).fetchall()
            connection.close()
            self.assertTrue(all(row["status"] == "delivered" for row in delivered))
            self.assertTrue(all(row["attempts"] == 2 for row in delivered))

    def test_duplicate_operator_request_applies_once(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            seed(database)
            request = operator_request("pause", "queue", "global", {"reason": "review"})
            first = remote.import_and_apply(database, request)
            second = remote.import_and_apply(database, request)

            self.assertEqual(first["status"], "applied")
            self.assertFalse(first["duplicate"])
            self.assertTrue(second["duplicate"])
            connection = store.connect(database)
            self.assertEqual(
                connection.execute(
                    "SELECT COUNT(*) FROM remote_operator_requests"
                ).fetchone()[0],
                1,
            )
            self.assertEqual(
                connection.execute(
                    "SELECT leasing_paused FROM queue_control WHERE singleton=1"
                ).fetchone()[0],
                1,
            )
            applied = connection.execute(
                "SELECT COUNT(*) FROM events WHERE entity_type='operator-request'"
            ).fetchone()[0]
            connection.close()
            self.assertEqual(applied, 1)

    def test_invalid_request_is_rejected_without_changing_queue(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            seed(database)
            result = remote.import_and_apply(
                database,
                operator_request("prioritize", "job", "job-1", {"priority": -1}),
            )
            self.assertEqual(result["status"], "rejected")
            connection = store.connect(database)
            self.assertEqual(
                connection.execute("SELECT priority FROM jobs WHERE id='job-1'").fetchone()[0],
                40,
            )
            connection.close()

    def test_remote_retry_requires_an_operator_reason(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            seed(database)
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE jobs SET status='failed' WHERE id='job-1'"
                )
            connection.close()

            result = remote.import_and_apply(
                database,
                operator_request("retry", "job", "job-1", {}),
            )

            self.assertEqual(result["status"], "rejected")
            connection = store.connect(database)
            self.assertEqual(
                connection.execute(
                    "SELECT status FROM jobs WHERE id='job-1'"
                ).fetchone()[0],
                "failed",
            )
            connection.close()

    def test_remote_retry_preserves_an_exhausted_refresh(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database, _, candidate_id, new_base = refresh_helpers.refresh_fixture(root)
            queued = refresh_helpers.refresh.enqueue(
                database, "epoch-0001", candidate_id, new_base, None
            )
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE refresh_requests SET status='failed', retry_count=1, "
                    "failure_reason='fixture' WHERE id=?",
                    (queued["refresh_id"],),
                )
            connection.close()
            refresh_helpers.refresh.exhaust(
                database,
                queued["refresh_id"],
                "automatic retry failed",
                automatic_limit=1,
            )
            connection = store.connect(database)
            job_id = connection.execute(
                "SELECT job_id FROM candidates WHERE id=?", (candidate_id,)
            ).fetchone()[0]
            connection.close()

            result = remote.import_and_apply(
                database,
                operator_request(
                    "retry",
                    "job",
                    job_id,
                    {"reason": "operator approved another attempt"},
                ),
            )

            self.assertEqual(result["status"], "applied")
            self.assertEqual(
                result["result"],
                {"status": "pending", "refresh_id": queued["refresh_id"]},
            )
            connection = store.connect(database)
            request = connection.execute(
                "SELECT status, retry_count FROM refresh_requests WHERE id=?",
                (queued["refresh_id"],),
            ).fetchone()
            candidate_status = connection.execute(
                "SELECT status FROM candidates WHERE id=?", (candidate_id,)
            ).fetchone()[0]
            job_status = connection.execute(
                "SELECT status FROM jobs WHERE id=?", (job_id,)
            ).fetchone()[0]
            connection.close()
            self.assertEqual(dict(request), {"status": "pending", "retry_count": 1})
            self.assertEqual(candidate_status, "semantic-stale")
            self.assertEqual(job_status, "verified-candidate")

    def test_remote_retry_rejects_unresolved_semantic_review(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            seed(database)
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE jobs SET status='needs_review', "
                    "failure_reason='conflict-review' WHERE id='job-1'"
                )
            connection.close()

            result = remote.import_and_apply(
                database,
                operator_request(
                    "retry",
                    "job",
                    "job-1",
                    {"reason": "try again"},
                ),
            )

            self.assertEqual(result["status"], "rejected")
            self.assertIn("must be replanned", result["result"]["error"])

    def test_push_sends_head_even_when_outbox_is_empty(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            database = Path(directory) / "queue.sqlite"
            seed(database)
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE outbox SET status='delivered', delivered_at=?, updated_at=?",
                    (store.now(), store.now()),
                )
            head = connection.execute("SELECT MAX(id) FROM events").fetchone()[0]
            connection.close()
            payloads = []

            def accept(_url, _token, payload=None):
                payloads.append(payload)
                return {"accepted": 0}

            with mock.patch.object(remote, "request_json", side_effect=accept):
                result = remote.push(database, "https://queue.example", "x" * 32)
            self.assertEqual(result["sent"], 0)
            self.assertEqual(payloads[0]["source_head_event_id"], head)
            self.assertEqual(payloads[0]["events"], [])

    def test_operational_snapshots_include_review_rebase_build_and_canary_state(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database = root / "queue.sqlite"
            seed(database)
            evidence = root / "evidence.json"
            evidence.write_text("{}\n", encoding="utf-8")
            connection = store.connect(database)
            digest = store.register_artifact(connection, evidence, "application/json")
            stamp = store.now()
            commits = {name: letter * 40 for name, letter in (
                ("start", "a"), ("end", "b"), ("rebase", "c"),
                ("dark_base", "d"), ("dark_head", "e"), ("rebased", "f"),
            )}
            with connection:
                connection.execute(
                    "INSERT INTO workflow_reviews(id, start_commit, end_commit, review_digest, "
                    "status, workflow_versions_json, created_at, updated_at) "
                    "VALUES('review-1', ?, ?, ?, 'reviewed', '{}', ?, ?)",
                    (commits["start"], commits["end"], digest, stamp, stamp),
                )
                connection.execute(
                    "INSERT INTO workflow_reconciliations(review_id, rebase_base_commit, "
                    "dark_base_commit, dark_head_commit, rebased_commit, report_digest, "
                    "measurements_json, created_at) VALUES('review-1', ?, ?, ?, ?, ?, '{}', ?)",
                    (
                        commits["rebase"], commits["dark_base"], commits["dark_head"],
                        commits["rebased"], digest, stamp,
                    ),
                )
                connection.executemany(
                    "INSERT INTO workflow_review_sets(review_id, set_code) "
                    "VALUES('review-1', ?)",
                    (("ARN",), ("ATQ",)),
                )
                connection.execute(
                    "INSERT INTO workflow_findings(id, source, finding_class, summary, "
                    "decision, reason, owner, adopted_version, created_at, updated_at) "
                    "VALUES('finding-1', 'review-1', 'throughput', 'fixture', 'accepted', "
                    "'measured', 'planner', 'v2', ?, ?)",
                    (stamp, stamp),
                )
                connection.execute(
                    "INSERT INTO epochs(id, epoch_number, status, base_commit, "
                    "source_digests_json, workflow_versions_json, created_at, updated_at) "
                    "VALUES('epoch-1', 1, 'frozen', ?, '{}', '{}', ?, ?)",
                    (commits["rebased"], stamp, stamp),
                )
                connection.execute(
                    "INSERT INTO epoch_builds(id, epoch_id, build_number, status, executor, "
                    "branch, worktree, frozen_base, rebase_count, started_at, updated_at) "
                    "VALUES('build-1', 'epoch-1', 1, 'building', 'builder-1', "
                    "'delivery/epoch-1', '/tmp/fixture', ?, 0, ?, ?)",
                    (commits["rebased"], stamp, stamp),
                )
                connection.execute(
                    "INSERT INTO canary_runs(id, status, review_id, initial_base, current_base, "
                    "target_epochs, completed_epochs, config_json, started_at, updated_at) "
                    "VALUES('canary-1', 'ready-for-publication', 'review-1', ?, ?, 2, 2, "
                    "'{}', ?, ?)",
                    (commits["rebased"], commits["rebased"], stamp, stamp),
                )
                connection.execute(
                    "INSERT INTO canary_comparisons(canary_id, baseline_review_id, status, "
                    "report_digest, created_at) VALUES('canary-1', 'review-1', "
                    "'passed', ?, ?)",
                    (digest, stamp),
                )

            review = remote.entity_snapshot(connection, "workflow-review", "review-1")
            finding = remote.entity_snapshot(connection, "workflow-finding", "finding-1")
            build = remote.entity_snapshot(connection, "epoch-build", "build-1")
            canary = remote.entity_snapshot(connection, "canary", "canary-1")
            connection.close()

            self.assertEqual(review["status"], "reviewed")
            self.assertEqual(review["sets"], ["ARN", "ATQ"])
            self.assertEqual(review["rebased_commit"], commits["rebased"])
            self.assertEqual(finding["status"], "accepted")
            self.assertEqual(build["status"], "building")
            self.assertEqual(canary["status"], "ready-for-publication")
            self.assertEqual(canary["run_status"], "ready-for-publication")
            self.assertEqual(canary["comparison_status"], "passed")

            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE canary_comparisons SET status='failed' WHERE canary_id='canary-1'"
                )
            failed = remote.entity_snapshot(connection, "canary", "canary-1")
            connection.close()
            self.assertEqual(failed["status"], "comparison-failed")
            self.assertEqual(failed["run_status"], "ready-for-publication")


def seed(database: Path) -> None:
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
            "'A', 40, 'queued', ?, ?, ?)",
            (json.dumps({"job_id": "job-1", "path_grant": {"exact": []}}), stamp, stamp),
        )
        store.record_event(
            connection, "job", "job-1", "job-created", {"status": "queued"}
        )
    connection.close()


def operator_request(action: str, target_type: str, target_id: str, payload: dict) -> dict:
    return {
        "id": "11111111-1111-4111-8111-111111111111",
        "idempotency_key": "operator-request-111111111111",
        "action": action,
        "target_type": target_type,
        "target_id": target_id,
        "payload": payload,
        "actor": "test-operator",
        "created_at": "2026-09-04T00:00:00+00:00",
    }


if __name__ == "__main__":
    unittest.main()
