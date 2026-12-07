from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import copy
import importlib.util
import json
from pathlib import Path
import sqlite3
import sys
import tempfile
import unittest
from unittest import mock


SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
import card_agent_store as store
import card_agent_supersession as supersession
import test_card_agent_global as helpers
import test_card_agent_store as store_helpers

global_queue = helpers.global_queue
LAUNCH_SPEC = importlib.util.spec_from_file_location(
    "vizier_supersession_launch_tests", SCRIPTS / "card-agent-launch.py"
)
assert LAUNCH_SPEC is not None and LAUNCH_SPEC.loader is not None
launcher = importlib.util.module_from_spec(LAUNCH_SPEC)
LAUNCH_SPEC.loader.exec_module(launcher)


class CardAgentSupersessionTests(unittest.TestCase):
    def test_reviewed_floor_spends_remaining_allowance_without_another_retry(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database, old, new = seed(root)
            review = approved_review(database, old, new)
            review["replacements"][0][supersession.RETRY_FLOOR] = 1
            path = write_review(root, review)
            supersession.apply(database, path)
            self.assertEqual(supersession.apply(database, path)["status"], "already-applied")
            with closing(store.connect(database)) as connection, connection:
                row = connection.execute("SELECT * FROM jobs WHERE id=?", (new["job_id"],)).fetchone()
                self.assertEqual(row["status"], "proposed")
                self.assertEqual(row["automatic_edit_retries"], 1)
                self.assertEqual(row["automatic_validation_retries"], 0)
                event = json.loads(connection.execute(
                    "SELECT payload_json FROM events WHERE event_type='job-superseded'"
                ).fetchone()[0])
                self.assertEqual(event["replacement_retry_floors"], [{
                    "job_id": new["job_id"], supersession.RETRY_FLOOR: 1, "previous": 0, "applied": 1,
                }])
                self.assertEqual(event["previous"]["job"]["automatic_edit_retries"], 0)
                connection.execute("UPDATE jobs SET status='failed' WHERE id=?", (new["job_id"],))
            with self.assertRaisesRegex(ValueError, "automatic edit retry budget is exhausted"):
                store_helpers.coordinator.retry_job(database, new["job_id"], automatic_limit=1)
            arguments = ["card-agent-launch.py", str(database), "--state-dir", str(root / "state"),
                         "--workers", "1", "--drain", "--retry-failures", "1"]
            with mock.patch.object(sys, "argv", arguments), \
                 mock.patch.object(launcher.subprocess, "run", return_value=mock.Mock(returncode=0)), \
                 mock.patch.object(launcher, "run_pool", return_value=0), \
                 mock.patch.object(launcher, "retry_jobs") as retry:
                self.assertEqual(launcher.main(), 4)
                retry.assert_not_called()

    def test_floor_never_decrements_existing_consumption(self) -> None:
        for floor in (0, 1):
            with self.subTest(floor=floor), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                database, old, new = seed(root)
                with closing(store.connect(database)) as connection, connection:
                    connection.execute(
                        "UPDATE jobs SET automatic_edit_retries=2, automatic_validation_retries=1 WHERE id=?",
                        (new["job_id"],),
                    )
                review = approved_review(database, old, new)
                review["replacements"][0][supersession.RETRY_FLOOR] = floor
                supersession.apply(database, write_review(root, review))
                with closing(store.connect(database)) as connection:
                    row = connection.execute(
                        "SELECT automatic_edit_retries, automatic_validation_retries FROM jobs WHERE id=?",
                        (new["job_id"],),
                    ).fetchone()
                    self.assertEqual(tuple(row), (2, 1))

    def test_floor_rejects_noninteger_and_out_of_range_values_atomically(self) -> None:
        for floor in (True, False, -1, 2, 0.0, "1", None):
            with self.subTest(floor=floor), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                database, old, new = seed(root)
                review = approved_review(database, old, new)
                review["replacements"][0][supersession.RETRY_FLOOR] = floor
                before = database_snapshot(database)
                with self.assertRaisesRegex(ValueError, "floor must be integer 0 or 1"):
                    supersession.apply(database, write_review(root, review))
                self.assertEqual(database_snapshot(database), before)

    def test_superseded_candidates_and_failed_successor_keep_evidence(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database, old, new = seed(root)
            bundle = root / "candidate.bundle"
            bundle.write_bytes(b"retained candidate evidence")
            candidate = {"base_commit": "a" * 40, "commit": "b" * 40, "tree": "c" * 40,
                         "bundle": str(bundle), "bundle_sha256": store.sha256(bundle)}
            with closing(store.connect(database)) as connection, connection:
                candidate_id = store.record_candidate(connection, old["job_id"], None, candidate)
                connection.execute("UPDATE candidates SET status='verified' WHERE id=?", (candidate_id,))
            review = write_review(root, approved_review(database, old, new))
            bundle.write_bytes(b"corrupted")
            with self.assertRaisesRegex(ValueError, "bundle is missing or corrupt"):
                supersession.apply(database, review)
            bundle.write_bytes(b"retained candidate evidence")
            supersession.apply(database, review)
            with closing(store.connect(database)) as connection, connection:
                row = connection.execute("SELECT status, metadata_json FROM candidates WHERE id=?", (candidate_id,)).fetchone()
                self.assertEqual(row[0], "superseded")
                self.assertEqual(json.loads(row[1]), candidate)
                self.assertEqual(connection.execute("SELECT COUNT(*) FROM candidates WHERE status='verified'").fetchone()[0], 0)
                connection.execute("UPDATE jobs SET status='needs_review' WHERE id=?", (new["job_id"],))
            self.assertEqual(supersession.apply(database, review)["status"], "already-applied")
            with closing(store.connect(database)) as connection:
                self.assertEqual({row[0] for row in connection.execute("SELECT job_id FROM claims")}, {new["job_id"]})
            self.assertEqual(bundle.read_bytes(), b"retained candidate evidence")

    def test_one_old_batch_can_transfer_to_two_reviewed_successors(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database, old, first = seed(root)
            expanded = helpers.append_card(old, "Second", helpers.ORACLES[1], "second")
            second = helpers.implementation_job("DRK", "second", helpers.ORACLES[1], "compiler.shared")
            with closing(store.connect(database)) as connection, connection:
                connection.execute("UPDATE jobs SET job_json=? WHERE id=?", (json.dumps(expanded), old["job_id"]))
                store.record_job_metadata(connection, expanded)
                for key, kind in store.job_requirement_rows(expanded):
                    connection.execute("INSERT OR IGNORE INTO claims VALUES(?, ?, ?)", (key, old["job_id"], kind))
            global_queue.import_drafts(database, [helpers.write_manifest(root / "second", [second])])
            review = supersession.prepare(database, [old["job_id"]], [first["job_id"], second["job_id"]])
            review.update(reviewed_by="test-reviewer", reason="Split the terminal batch into two reviewed jobs.")
            for claim in review["claims"]:
                if claim["target"] is None:
                    claim["target"] = first["job_id"]
            supersession.apply(database, write_review(root, review))
            with closing(store.connect(database)) as connection:
                owners = dict(connection.execute("SELECT claim_key, job_id FROM claims"))
                self.assertEqual(owners[f"oracle:{helpers.ORACLES[0]}"], first["job_id"])
                self.assertEqual(owners[f"oracle:{helpers.ORACLES[1]}"], second["job_id"])

    def test_review_transfers_claims_preserves_history_and_activates(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database, old, new = seed(root)
            with closing(store.connect(database)) as connection:
                previous = dict(connection.execute("SELECT * FROM jobs WHERE id=?", (old["job_id"],)).fetchone())
                claims = dict(connection.execute("SELECT claim_key, claim_kind FROM claims").fetchall())
            before = global_queue.plan(database, root / "blocked.json", slots=2)
            self.assertEqual(before["selected"], [])
            review = approved_review(database, old, new)
            path = write_review(root, review)
            first = supersession.apply(database, path)
            second = supersession.apply(database, path)
            self.assertEqual(first["status"], "applied")
            self.assertEqual(second["status"], "already-applied")
            with closing(store.connect(database)) as connection:
                row = connection.execute("SELECT * FROM jobs WHERE id=?", (old["job_id"],)).fetchone()
                self.assertEqual(row["status"], "superseded")
                for field in ("job_json", "result_json", "failure_reason"):
                    self.assertEqual(row[field], previous[field])
                self.assertEqual({row[0] for row in connection.execute("SELECT job_id FROM claims")}, {new["job_id"]})
                self.assertEqual(dict(connection.execute("SELECT claim_key, claim_kind FROM claims").fetchall()), claims)
                event = json.loads(connection.execute("SELECT payload_json FROM events WHERE event_type='job-superseded'").fetchone()[0])
                self.assertEqual(event["previous"]["job"], previous)
                self.assertNotIn("replacement_retry_floors", event)
                self.assertEqual(connection.execute(
                    "SELECT automatic_edit_retries FROM jobs WHERE id=?", (new["job_id"],)
                ).fetchone()[0], 0)
                self.assertEqual(connection.execute("SELECT COUNT(*) FROM job_supersessions").fetchone()[0], 1)
            selected = global_queue.plan(database, root / "ready.json", slots=2)
            self.assertEqual([row["job_id"] for row in selected["selected"]], [new["job_id"]])
            global_queue.activate(database, root / "ready.json")
            store_helpers.state_tool.backup(database, root, root / "backup")
            restored = root / "restored.sqlite"
            store_helpers.state_tool.restore(root / "backup", restored, root / "restored-state")
            self.assertEqual(supersession.apply(restored, path)["status"], "already-applied")
            with closing(store.connect(restored)) as connection:
                self.assertEqual(connection.execute("PRAGMA foreign_key_check").fetchall(), [])
                self.assertEqual({row[0] for row in connection.execute("SELECT job_id FROM claims")}, {new["job_id"]})

    def test_changed_or_unsigned_review_does_not_release_claims(self) -> None:
        changes = (
            lambda value: value.update(reviewed_by=""),
            lambda value: value["sources"][0].update(snapshot_sha256="0" * 64),
            lambda value: value["replacements"][0].update(job_sha256="0" * 64),
            lambda value: value["claims"].pop(),
            lambda value: value["claims"].append(copy.deepcopy(value["claims"][0])),
            lambda value: value["claims"][0].update(target="unrelated"),
            lambda value: value["claims"][0].update(target=None, release_reason="discard this owner"),
        )
        for change in changes:
            with self.subTest(change=change), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                database, old, new = seed(root)
                review = approved_review(database, old, new)
                before = database_snapshot(database)
                change(review)
                with self.assertRaises(ValueError):
                    supersession.apply(database, write_review(root, review))
                self.assertEqual(database_snapshot(database), before)

    def test_transaction_rollback_restores_claims_after_late_failure(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database, old, new = seed(root)
            review = approved_review(database, old, new)
            review["replacements"][0][supersession.RETRY_FLOOR] = 1
            path = write_review(root, review)
            before = database_snapshot(database)
            with mock.patch.object(store, "record_event", side_effect=sqlite3.OperationalError("write failed")):
                with self.assertRaisesRegex(sqlite3.OperationalError, "write failed"):
                    supersession.apply(database, path)
            self.assertEqual(database_snapshot(database), before)

    def test_replacement_cannot_drop_an_old_card(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database, old, new = seed(root)
            with closing(store.connect(database)) as connection, connection:
                modified = helpers.append_card(old, "Another", helpers.ORACLES[1], "another")
                connection.execute("UPDATE jobs SET job_json=? WHERE id=?", (json.dumps(modified), old["job_id"]))
            review = approved_review(database, old, new)
            with self.assertRaisesRegex(ValueError, "drops cards"):
                supersession.apply(database, write_review(root, review))

    def test_obsolete_claim_requires_explicit_release_reason(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database, old, new = seed(root)
            with closing(store.connect(database)) as connection, connection:
                connection.execute("INSERT INTO claims VALUES('path:retired.rs', ?, 'path')", (old["job_id"],))
            review = approved_review(database, old, new)
            release = next(row for row in review["claims"] if row["claim_key"] == "path:retired.rs")
            self.assertIsNone(release["target"])
            path = write_review(root, review)
            with self.assertRaisesRegex(ValueError, "claim release reason"):
                supersession.apply(database, path)
            release["release_reason"] = "Reviewed target base removed this owner; successor uses the replacement owner."
            path.write_text(json.dumps(review))
            supersession.apply(database, path)
            with closing(store.connect(database)) as connection:
                self.assertFalse(connection.execute("SELECT 1 FROM claims WHERE claim_key='path:retired.rs'").fetchone())

    def test_live_queue_and_foreign_reservation_fail_closed(self) -> None:
        for block in ("unpaused", "live-attempt", "reservation", "non-green", "dependency"):
            with self.subTest(block=block), tempfile.TemporaryDirectory() as directory:
                root = Path(directory)
                database, old, new = seed(root)
                with closing(store.connect(database)) as connection, connection:
                    if block == "unpaused":
                        connection.execute("UPDATE queue_control SET leasing_paused=0")
                    elif block == "live-attempt":
                        connection.execute("UPDATE jobs SET status='leased', worker='other' WHERE id=?", (new["job_id"],))
                    elif block == "reservation":
                        global_queue.reserve_owner(database, f"oracle:{helpers.ORACLES[0]}", "other", "reviewed owner", None)
                    elif block == "non-green":
                        connection.execute("UPDATE waves SET green_base=0")
                    else:
                        replacement = copy.deepcopy(new)
                        replacement["dependencies"] = [old["job_id"]]
                        connection.execute("UPDATE jobs SET job_json=? WHERE id=?", (json.dumps(replacement), new["job_id"]))
                before = database_snapshot(database)
                review = approved_review(database, old, new)
                with self.assertRaises(ValueError):
                    supersession.apply(database, write_review(root, review))
                self.assertEqual(database_snapshot(database), before)

    def test_concurrent_identical_application_is_idempotent(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            database, old, new = seed(root)
            path = write_review(root, approved_review(database, old, new))
            with ThreadPoolExecutor(max_workers=2) as pool:
                outcomes = list(pool.map(lambda _: supersession.apply(database, path), range(2)))
            self.assertEqual({row["status"] for row in outcomes}, {"applied", "already-applied"})
            changed = json.loads(path.read_text())
            changed["reason"] = "changed approval"
            path.write_text(json.dumps(changed))
            with self.assertRaisesRegex(ValueError, "different supersession"):
                supersession.apply(database, path)


def seed(root: Path):
    database = root / "queue.sqlite"
    old = helpers.implementation_job("DRK", "old", helpers.ORACLES[0], "compiler.shared")
    helpers.seed_proposals(database, root / "drafts", [old])
    global_queue.plan(database, root / "old-plan.json", slots=1)
    global_queue.activate(database, root / "old-plan.json")
    with closing(store.connect(database)) as connection, connection:
        connection.execute("UPDATE jobs SET status='needs_foundation', result_json=?, failure_reason='missing owner' WHERE id=?",
                           (json.dumps({"decision": "needs_foundation", "summary": "preserve original handoff"}), old["job_id"]))
    new = copy.deepcopy(old)
    new["job_id"] += "-replacement"
    global_queue.import_drafts(database, [helpers.write_manifest(root / "replacement", [new])])
    store.set_leasing_paused(database, True, "reviewed replacement checkpoint")
    return database, old, new


def approved_review(database: Path, old: dict, new: dict) -> dict:
    value = supersession.prepare(database, [old["job_id"]], [new["job_id"]])
    value.update(reviewed_by="test-reviewer", reason="Reviewed replacement covers the retained cards and owner grants.")
    return value


def write_review(root: Path, value: dict) -> Path:
    path = root / "review.json"
    path.write_text(json.dumps(value))
    return path


def database_snapshot(database: Path) -> list:
    with closing(store.connect(database)) as connection:
        return [list(map(tuple, connection.execute(f"SELECT * FROM {table} ORDER BY 1")))
                for table in ("jobs", "claims", "candidates", "job_supersessions", "events", "outbox", "artifacts")]


if __name__ == "__main__":
    unittest.main()
