from __future__ import annotations

import importlib.util
import json
import os
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

from scripts.tests import test_card_agent_epoch as epoch_helpers


SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_store as store

REFRESH_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_refresh_tests", SCRIPTS / "card-agent-refresh.py"
)
assert REFRESH_SPEC is not None and REFRESH_SPEC.loader is not None
refresh = importlib.util.module_from_spec(REFRESH_SPEC)
sys.modules[REFRESH_SPEC.name] = refresh
REFRESH_SPEC.loader.exec_module(refresh)

LAUNCH_SPEC = importlib.util.spec_from_file_location(
    "vizier_card_agent_refresh_launch_tests",
    SCRIPTS / "card-agent-refresh-launch.py",
)
assert LAUNCH_SPEC is not None and LAUNCH_SPEC.loader is not None
refresh_launch = importlib.util.module_from_spec(LAUNCH_SPEC)
sys.modules[LAUNCH_SPEC.name] = refresh_launch
LAUNCH_SPEC.loader.exec_module(refresh_launch)


class CardAgentRefreshTests(unittest.TestCase):
    def test_result_contract_accepts_all_six_outcomes(self) -> None:
        job = epoch_helpers.parsed_job(
            "card",
            epoch_helpers.ORACLES[0],
            shared_path="compliance/cases/sets/DRK/card.mtg",
        )
        request = {"id": "refresh-one", "candidate_id": "candidate-one"}
        cases = job["evidence"]["set_cases"]
        for decision in sorted(refresh.DECISIONS):
            patch = decision in refresh.PATCH_DECISIONS
            value = refresh_result(
                request,
                decision,
                changed_paths=job["path_grant"]["exact"] if patch else [],
                case_ids=cases if patch else [],
            )
            self.assertEqual(
                refresh.validate_result(value, request, job)["decision"], decision
            )

    def test_result_contract_rejects_patch_claims_for_a_classification(self) -> None:
        job = epoch_helpers.parsed_job(
            "card",
            epoch_helpers.ORACLES[0],
            shared_path="compliance/cases/sets/DRK/card.mtg",
        )
        request = {"id": "refresh-one", "candidate_id": "candidate-one"}
        value = refresh_result(
            request,
            "semantic-conflict",
            changed_paths=job["path_grant"]["exact"],
        )
        with self.assertRaisesRegex(ValueError, "cannot claim patch evidence"):
            refresh.validate_result(value, request, job)

    def test_refresh_lease_is_atomic_and_respects_pause(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database, _, candidate_id, new_base = refresh_fixture(root)
            queued = refresh.enqueue(
                database, "epoch-0001", candidate_id, new_base, None
            )

            self.assertIsNone(
                refresh.claim(
                    database, "wrong-epoch-worker", 300, epoch_id="epoch-9999"
                )
            )
            claimed = refresh.claim(
                database, "refresh-worker-1", 300, epoch_id="epoch-0001"
            )
            renewed = store.renew_lease(
                database,
                "refresh",
                queued["refresh_id"],
                "refresh-worker-1",
                600,
            )
            connection = store.connect(database)
            self.assertEqual(
                connection.execute(
                    "SELECT lease_expires_at FROM refresh_requests WHERE id=?",
                    (queued["refresh_id"],),
                ).fetchone()[0],
                renewed,
            )
            connection.close()

            self.assertEqual(claimed["id"], queued["refresh_id"])
            self.assertIsNone(refresh.claim(database, "refresh-worker-2", 300))
            attempt_id = refresh.start_refresh_attempt(
                database, claimed, "refresh-worker-1"
            )
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE refresh_requests SET lease_expires_at="
                    "'2000-01-01T00:00:00+00:00' WHERE id=?",
                    (queued["refresh_id"],),
                )
            connection.close()
            reclaimed = refresh.claim(database, "refresh-worker-2", 300)
            self.assertEqual(reclaimed["id"], queued["refresh_id"])
            connection = store.connect(database)
            self.assertEqual(
                connection.execute(
                    "SELECT stage FROM attempts WHERE id=?", (attempt_id,)
                ).fetchone()[0],
                "executor-failed",
            )
            with connection:
                connection.execute(
                    "UPDATE refresh_requests SET status='pending', worker=NULL, "
                    "lease_expires_at=NULL WHERE id=?",
                    (queued["refresh_id"],),
                )
            connection.close()
            store.set_leasing_paused(database, True, "test")
            self.assertIsNone(refresh.claim(database, "refresh-worker-2", 300))

    def test_enqueue_enforces_one_refresh_and_two_generations(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database, _, candidate_id, new_base = refresh_fixture(root)
            refresh.enqueue(database, "epoch-0001", candidate_id, new_base, None)
            with self.assertRaises(sqlite_integrity_error()):
                refresh.enqueue(database, "epoch-0001", candidate_id, new_base, None)

        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database, _, candidate_id, new_base = refresh_fixture(root)
            connection = store.connect(database)
            with connection:
                connection.execute(
                    "UPDATE candidate_lifecycle SET refresh_generation=2 "
                    "WHERE candidate_id=?",
                    (candidate_id,),
                )
            connection.close()
            result = refresh.enqueue(
                database, "epoch-0001", candidate_id, new_base, None
            )
            self.assertEqual(result["status"], "needs-review")
            self.assertEqual(result["reason"], "refresh-generation-limit")
            connection = store.connect(database)
            self.assertEqual(
                connection.execute(
                    "SELECT status FROM jobs WHERE id=("
                    "SELECT job_id FROM candidates WHERE id=?)",
                    (candidate_id,),
                ).fetchone()[0],
                "needs_review",
            )
            self.assertEqual(
                connection.execute(
                    "SELECT status FROM candidates WHERE id=?", (candidate_id,)
                ).fetchone()[0],
                "conflict-review",
            )
            self.assertEqual(
                connection.execute(
                    "SELECT COUNT(*) FROM refresh_requests"
                ).fetchone()[0],
                0,
            )
            connection.close()

    def test_reused_refresh_returns_to_fixed_validation(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database, repo, candidate_id, new_base = refresh_fixture(root)
            queued = refresh.enqueue(
                database, "epoch-0001", candidate_id, new_base, None
            )
            claimed = refresh.claim(database, "refresh-worker", 300)
            agent = root / "fake-agent.py"
            agent.write_text(
                """#!/usr/bin/env python3
import json
import sys
job=json.load(open(sys.argv[1]))
contract=job['result_contract']
result={
  'contract':'card-edit-refresh-result-v1',
  'schema_version':1,
  'refresh_id':contract['refresh_id'],
  'candidate_id':contract['candidate_id'],
  'decision':'reused',
  'summary':'The existing patch applies unchanged.',
  'changed_paths':contract['allowed_paths'],
  'case_ids':contract['case_ids'],
  'test_filters':contract['test_filters'],
  'reason':'',
}
open(sys.argv[2], 'w').write(json.dumps(result))
""",
                encoding="utf-8",
            )
            agent.chmod(0o755)

            with (
                mock.patch.object(refresh, "materialize_snapshots"),
                mock.patch.object(refresh, "run_tools"),
            ):
                result = refresh.run_refresh(
                    database,
                    queued["refresh_id"],
                    "refresh-worker",
                    root / "state",
                    agent,
                    repo,
                    keep_worktree=False,
                )

            self.assertEqual(result["decision"], "reused")
            self.assertEqual(result["validation"], "pending")
            connection = store.connect(database)
            new_candidate = connection.execute(
                "SELECT c.status, c.base_commit, l.refresh_generation, "
                "l.origin_candidate_id FROM candidates c JOIN candidate_lifecycle l "
                "ON l.candidate_id=c.id WHERE c.id=?",
                (result["candidate_id"],),
            ).fetchone()
            request = connection.execute(
                "SELECT status, result_candidate_id FROM refresh_requests WHERE id=?",
                (claimed["id"],),
            ).fetchone()
            job_status = connection.execute(
                "SELECT status FROM jobs WHERE id=?", (claimed["job_id"],)
            ).fetchone()[0]
            connection.close()
            self.assertEqual(new_candidate["status"], "unverified")
            self.assertEqual(new_candidate["base_commit"], new_base)
            self.assertEqual(new_candidate["refresh_generation"], 1)
            self.assertEqual(new_candidate["origin_candidate_id"], candidate_id)
            self.assertEqual(request["status"], "completed")
            self.assertEqual(request["result_candidate_id"], result["candidate_id"])
            self.assertEqual(job_status, "candidate-unverified")

    def test_adapted_refresh_returns_to_fixed_validation(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            result, database, candidate_id = run_patch_refresh(root, "adapted")
            connection = store.connect(database)
            lifecycle = connection.execute(
                "SELECT refresh_generation, origin_candidate_id FROM candidate_lifecycle "
                "WHERE candidate_id=?",
                (result["candidate_id"],),
            ).fetchone()
            connection.close()
            self.assertEqual(result["decision"], "adapted")
            self.assertEqual(lifecycle["refresh_generation"], 1)
            self.assertEqual(lifecycle["origin_candidate_id"], candidate_id)

    def test_non_patch_outcomes_record_their_distinct_terminal_state(self) -> None:
        expected = {
            "absorbed": ("absorbed", "absorbed"),
            "semantic-conflict": ("conflict-review", "needs_review"),
            "needs-review": ("conflict-review", "needs_review"),
            "refused": ("refused", "refused"),
        }
        for decision, (candidate_status, job_status) in expected.items():
            with self.subTest(decision=decision), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                database, _, candidate_id, new_base = refresh_fixture(root)
                queued = refresh.enqueue(
                    database, "epoch-0001", candidate_id, new_base, None
                )
                request = refresh.claim(database, "refresh-worker", 300)
                attempt_id = refresh.start_refresh_attempt(
                    database, request, "refresh-worker"
                )
                store.update_attempt(
                    database,
                    attempt_id,
                    "editing",
                    {"schema_version": 1, "stage": "editing"},
                )
                paths = refresh.refresh_paths(
                    root / "state", queued["refresh_id"], attempt_id
                )
                paths["directory"].mkdir(parents=True)
                result = refresh_result(request, decision)

                if decision == "absorbed":
                    connection = store.connect(database)
                    job = json.loads(
                        connection.execute(
                            "SELECT job_json FROM jobs WHERE id=?", (request["job_id"],)
                        ).fetchone()[0]
                    )
                    with connection:
                        connection.execute(
                            "INSERT INTO card_identities(oracle_id, name, "
                            "implementation_status, created_at, updated_at) "
                            "VALUES(?, 'Card', 'unsupported', ?, ?)",
                            (job["cards"][0]["oracle_id"], store.now(), store.now()),
                        )
                        connection.execute(
                            "INSERT INTO claims(claim_key, job_id, claim_kind) "
                            "VALUES('path:absorbed', ?, 'path')", (request["job_id"],),
                        )
                    connection.close()

                refresh.persist_classification_outcome(
                    database, request, attempt_id, result, paths
                )

                connection = store.connect(database)
                stored_candidate = connection.execute(
                    "SELECT status FROM candidates WHERE id=?", (candidate_id,)
                ).fetchone()[0]
                stored_job = connection.execute(
                    "SELECT status FROM jobs WHERE id=?", (request["job_id"],)
                ).fetchone()[0]
                attempt_stage = connection.execute(
                    "SELECT stage FROM attempts WHERE id=?", (attempt_id,)
                ).fetchone()[0]
                connection.close()
                self.assertEqual(stored_candidate, candidate_status)
                self.assertEqual(stored_job, job_status)
                self.assertEqual(attempt_stage, decision)
                if decision == "absorbed":
                    connection = store.connect(database)
                    self.assertEqual(
                        connection.execute(
                            "SELECT implementation_status FROM card_identities"
                        ).fetchone()[0],
                        "verified",
                    )
                    self.assertEqual(
                        connection.execute("SELECT COUNT(*) FROM claims").fetchone()[0], 0
                    )
                    connection.close()

    def test_retry_uses_a_new_retained_attempt_directory(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database, _, candidate_id, new_base = refresh_fixture(root)
            queued = refresh.enqueue(
                database, "epoch-0001", candidate_id, new_base, None
            )
            request = refresh.claim(database, "refresh-worker-1", 300)
            first_attempt = refresh.start_refresh_attempt(
                database, request, "refresh-worker-1"
            )
            first_paths = refresh.refresh_paths(
                root / "state", queued["refresh_id"], first_attempt
            )
            first_paths["directory"].mkdir(parents=True)
            refresh.fail_refresh(
                database, queued["refresh_id"], first_attempt, "transport outage"
            )

            refresh.retry(
                database,
                queued["refresh_id"],
                "transport recovered",
                automatic_limit=1,
            )
            second_request = refresh.claim(database, "refresh-worker-2", 300)
            second_attempt = refresh.start_refresh_attempt(
                database, second_request, "refresh-worker-2"
            )
            second_paths = refresh.refresh_paths(
                root / "state", queued["refresh_id"], second_attempt
            )

            self.assertNotEqual(first_attempt, second_attempt)
            self.assertNotEqual(first_paths["directory"], second_paths["directory"])
            self.assertFalse(second_paths["directory"].exists())
            refresh.fail_refresh(
                database, queued["refresh_id"], second_attempt, "second outage"
            )
            refresh.exhaust(
                database,
                queued["refresh_id"],
                "automatic retry failed",
                automatic_limit=1,
            )
            with self.assertRaisesRegex(ValueError, "automatic retry budget"):
                refresh.retry(
                    database,
                    queued["refresh_id"],
                    "retry past the bound",
                    automatic_limit=1,
                )
            refresh.retry(
                database, queued["refresh_id"], "operator approved another attempt"
            )
            connection = store.connect(database)
            request_status = connection.execute(
                "SELECT status, retry_count FROM refresh_requests WHERE id=?",
                (queued["refresh_id"],),
            ).fetchone()
            job_status = connection.execute(
                "SELECT status FROM jobs WHERE id=?", (request["job_id"],)
            ).fetchone()[0]
            candidate_status = connection.execute(
                "SELECT status FROM candidates WHERE id=?", (candidate_id,)
            ).fetchone()[0]
            connection.close()
            self.assertEqual(dict(request_status), {"status": "pending", "retry_count": 1})
            self.assertEqual(job_status, "verified-candidate")
            self.assertEqual(candidate_status, "semantic-stale")

    def test_launcher_moves_exhausted_refresh_out_of_the_horizon(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database, repo, candidate_id, new_base = refresh_fixture(root)
            queued = refresh.enqueue(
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

            status = refresh_launch.drain(
                database,
                root / "state",
                1,
                repo,
                None,
                "epoch-0001",
                1,
            )

            self.assertEqual(status, 4)
            connection = store.connect(database)
            job_status = connection.execute(
                "SELECT status FROM jobs WHERE id=("
                "SELECT job_id FROM candidates WHERE id=?)",
                (candidate_id,),
            ).fetchone()[0]
            candidate_status = connection.execute(
                "SELECT status FROM candidates WHERE id=?", (candidate_id,)
            ).fetchone()[0]
            connection.close()
            self.assertEqual(job_status, "needs_review")
            self.assertEqual(candidate_status, "refresh-failed")


def refresh_fixture(root: Path) -> tuple[Path, Path, str, str]:
    path = "compliance/cases/sets/DRK/card.mtg"
    repo, base = epoch_helpers.create_repo(root / "repo", extra={path: "base\n"})
    candidate = epoch_helpers.make_git_candidate(root, repo, base, path, "candidate\n")
    job = epoch_helpers.parsed_job(
        "card", epoch_helpers.ORACLES[0], shared_path=path
    )
    job["base_ref"] = base
    database = root / "queue.sqlite"
    candidate_id = epoch_helpers.seed_stored_candidate(database, job, candidate)
    epoch_helpers.seed_completed_epoch(database, candidate_id, base, "semantic-stale")
    connection = store.connect(database)
    with connection:
        connection.execute(
            "UPDATE candidates SET status='semantic-stale' WHERE id=?",
            (candidate_id,),
        )
    connection.close()
    new_base = epoch_helpers.commit_change(repo, base, "README.md", "new base\n")
    return database, repo, candidate_id, new_base


def run_patch_refresh(
    root: Path, decision: str
) -> tuple[dict, Path, str]:
    database, repo, candidate_id, new_base = refresh_fixture(root)
    queued = refresh.enqueue(database, "epoch-0001", candidate_id, new_base, None)
    refresh.claim(database, "refresh-worker", 300)
    agent = root / "fake-agent.py"
    agent.write_text(
        f"""#!/usr/bin/env python3
import json
import sys
with open(sys.argv[1]) as source:
    job=json.load(source)
contract=job['result_contract']
path=contract['allowed_paths'][0]
if '{decision}' == 'adapted':
    with open(path, 'a') as target:
        target.write('adapted\\n')
result={{
  'contract':'card-edit-refresh-result-v1',
  'schema_version':1,
  'refresh_id':contract['refresh_id'],
  'candidate_id':contract['candidate_id'],
  'decision':'{decision}',
  'summary':'The refreshed patch passed.',
  'changed_paths':contract['allowed_paths'],
  'case_ids':contract['case_ids'],
  'test_filters':contract['test_filters'],
  'reason':'',
}}
with open(sys.argv[2], 'w') as target:
    target.write(json.dumps(result))
""",
        encoding="utf-8",
    )
    agent.chmod(0o755)
    with (
        mock.patch.object(refresh, "materialize_snapshots"),
        mock.patch.object(refresh, "run_tools"),
    ):
        result = refresh.run_refresh(
            database,
            queued["refresh_id"],
            "refresh-worker",
            root / "state",
            agent,
            repo,
            keep_worktree=False,
        )
    return result, database, candidate_id


def refresh_result(
    request: dict,
    decision: str,
    *,
    changed_paths: list[str] | None = None,
    case_ids: list[str] | None = None,
) -> dict:
    return {
        "contract": "card-edit-refresh-result-v1",
        "schema_version": 1,
        "refresh_id": request["id"],
        "candidate_id": request["candidate_id"],
        "decision": decision,
        "summary": "Refresh result.",
        "changed_paths": changed_paths or [],
        "case_ids": case_ids or [],
        "test_filters": [],
        "reason": "",
    }


def sqlite_integrity_error():
    import sqlite3

    return sqlite3.IntegrityError


if __name__ == "__main__":
    unittest.main()
