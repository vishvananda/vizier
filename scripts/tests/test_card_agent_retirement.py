from __future__ import annotations

from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import copy
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

from test_card_agent_epoch_build import builder, create_repo, epoch, job, ORACLES, seed_candidate
import card_agent_retirement as retirement
import card_agent_store as store

state = builder.load_script("card_retirement_state_tests", Path(__file__).resolve().parents[1] / "card-agent-state.py")


def seed(root: Path) -> dict:
    repo, base = create_repo(root / "repo")
    case_path = "compliance/cases/sets/DRK/first.mtg"
    value = job("DRK", "first", ORACLES[0], case_path)
    support_path = f"fixtures/card-support/DRK/cards/{ORACLES[0][:2]}/{ORACLES[0]}.json"
    sources = {
        case_path: 'id = "set.DRK.first";\n',
        str(Path(case_path).with_suffix(".check")): "legal;\n",
        support_path: json.dumps({
            "oracle_id": ORACLES[0], "import_status": "compiled", "verification_status": "verified",
            "set_cases": ["set.DRK.first"], "foundation_cases": ["foundation.effects.example"],
        }),
    }
    for path, text in sources.items():
        destination = repo / path
        destination.parent.mkdir(parents=True, exist_ok=True)
        destination.write_text(text)
    builder.git(repo, *("add", "."))
    builder.git(repo, *("commit", "-m", "Deliver historical card"))
    historical = builder.git(repo, *("rev-parse", "HEAD"))
    tree = builder.git(repo, *("rev-parse", "HEAD^{tree}"))
    (repo / "README.md").write_text("later baseline\n")
    builder.git(repo, *("commit", "-am", "Advance baseline"))
    delivery = builder.git(repo, *("rev-parse", "HEAD"))
    database = root / "queue.sqlite"
    candidate_id = seed_candidate(database, root, repo, delivery, value)
    store.set_leasing_paused(database, True, "retirement test")
    archived_extra = {**copy.deepcopy(value), "job_id": "already-in-base"}
    archived_extra["cards"][0]["oracle_id"] = ORACLES[1]
    manifest = {
        "contract": "card-edit-cohort-v1", "schema_version": 1, "base_commit": base, "set_code": "DRK",
        "jobs": [{"job": value}, {"job": archived_extra}],
    }
    manifest_path = root / "manifest.json"
    manifest_path.write_text(json.dumps(manifest))
    log_path = root / "cohort.log"
    log_path.write_text("test fixture: historical gate passed\n")
    report_path = root / "cohort.json"
    report_path.write_text(json.dumps({
        "contract": "card-edit-cohort-report-v1", "schema_version": 1, "status": "passed",
        "base_commit": base, "head_commit": historical, "tree": tree, "set_code": "DRK",
        "job_ids": [value["job_id"], archived_extra["job_id"]], "log_sha256": store.sha256(log_path),
    }))
    return {
        "database": database, "job_ids": [value["job_id"]], "cohort_report": report_path,
        "cohort_manifest": manifest_path, "cohort_log": log_path, "delivery_commit": delivery, "repo": repo,
        "candidate_id": candidate_id, "case_path": case_path, "historical": historical,
    }


def prepare(fixture: dict) -> dict:
    return retirement.prepare(**{key: value for key, value in fixture.items() if key not in {
        "candidate_id", "case_path", "historical",
    }})


def review(root: Path, fixture: dict) -> Path:
    value = prepare(fixture)
    value.update(reviewed_by="test-reviewer", reason="Keep the delivered case and retire the later duplicate.")
    path = root / "retirement.json"
    path.write_text(store.canonical_json(value))
    return path


class CardAgentRetirementTests(unittest.TestCase):
    def test_retirement_records_delivery_separately_and_survives_backup(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            fixture = seed(root)
            database, repo = fixture["database"], fixture["repo"]
            path = review(root, fixture)
            with closing(store.connect(database)) as connection:
                previous = retirement.snapshot(connection, fixture["job_ids"][0])
            self.assertNotEqual(previous["candidates"][0]["commit_hash"], fixture["historical"])
            self.assertEqual(retirement.apply(database, path, repo)["status"], "applied")
            with closing(store.connect(database)) as connection:
                after = retirement.snapshot(connection, fixture["job_ids"][0])
                for field in ("job_json", "candidate_json", "verification_json", "automatic_edit_retries", "automatic_validation_retries"):
                    self.assertEqual(after["job"][field], previous["job"][field])
                self.assertEqual(after["job"]["status"], "absorbed")
                self.assertEqual(after["candidates"][0]["status"], "absorbed")
                self.assertEqual(after["candidates"][0]["metadata_json"], previous["candidates"][0]["metadata_json"])
                recorded = json.loads(connection.execute(
                    "SELECT payload_json FROM events WHERE event_type=?", (retirement.EVENT,),
                ).fetchone()[0])
                self.assertEqual(recorded["previous"], previous)
                self.assertEqual(recorded["historical_delivery"], fixture["historical"])
                self.assertEqual(recorded["fresh_cards"], 0)
                self.assertEqual(connection.execute("SELECT COUNT(*) FROM candidates WHERE status='verified'").fetchone()[0], 0)
            state.backup(database, root, root / "backup")
            state.restore(root / "backup", root / "restored.sqlite", root / "restored-state")
            # An idempotent rerun uses the durable event, not old absolute archive paths.
            fixture["cohort_log"].unlink()
            self.assertEqual(retirement.apply(root / "restored.sqlite", path, repo)["status"], "already-applied")
            with closing(store.connect(root / "restored.sqlite")) as connection:
                self.assertEqual(connection.execute("PRAGMA foreign_key_check").fetchall(), [])
                for row in connection.execute("SELECT digest,uri FROM artifacts"):
                    self.assertEqual(store.sha256(Path(row["uri"])), row["digest"])

    def test_wrong_report_log_identity_or_delivery_is_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            fixture = seed(root)
            report = json.loads(fixture["cohort_report"].read_text())
            for changed in (
                {**report, "status": "failed"}, {**report, "tree": "a" * 40},
                {**report, "log_sha256": "b" * 64}, {**report, "set_code": "FEM"},
                {**report, "job_ids": list(reversed(report["job_ids"]))},
            ):
                fixture["cohort_report"].write_text(json.dumps(changed))
                with self.assertRaises((ValueError, subprocess.CalledProcessError)):
                    prepare(fixture)
            fixture["cohort_report"].write_text(json.dumps(report))
            with self.assertRaises(subprocess.CalledProcessError):
                prepare({**fixture, "delivery_commit": report["base_commit"]})
            manifest = json.loads(fixture["cohort_manifest"].read_text())
            manifest["jobs"][0]["job"]["cards"][0]["oracle_id"] = ORACLES[1]
            fixture["cohort_manifest"].write_text(json.dumps(manifest))
            with self.assertRaisesRegex(ValueError, "Oracle identities"):
                prepare(fixture)

    def test_changed_delivered_path_or_invalid_case_is_rejected(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            fixture = seed(root)
            repo = fixture["repo"]
            (repo / fixture["case_path"]).write_text('id = "set.DRK.changed";\n')
            builder.git(repo, *("commit", "-am", "Change delivered case"))
            new_delivery = builder.git(repo, *("rev-parse", "HEAD"))
            with self.assertRaisesRegex(ValueError, "changed since"):
                prepare({**fixture, "delivery_commit": new_delivery})
            with self.assertRaisesRegex(ValueError, "assigned identity"):
                retirement.delivered_paths(
                    json.loads(fixture["cohort_manifest"].read_text())["jobs"][0]["job"],
                    new_delivery, new_delivery, repo,
                )

    def test_stale_review_and_missing_bundle_do_not_retire(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            fixture = seed(root)
            path = review(root, fixture)
            saved_review = path.read_bytes()
            unsigned = json.loads(saved_review)
            unsigned["reviewed_by"] = ""
            path.write_text(json.dumps(unsigned))
            with self.assertRaisesRegex(ValueError, "reviewer"):
                retirement.apply(fixture["database"], path, fixture["repo"])
            path.write_bytes(saved_review)
            with closing(store.connect(fixture["database"])) as connection, connection:
                row = connection.execute("SELECT metadata_json FROM candidates").fetchone()
                bundle = Path(json.loads(row[0])["bundle"])
                connection.execute("UPDATE jobs SET automatic_edit_retries=1")
            with self.assertRaisesRegex(ValueError, "changed since review"):
                retirement.apply(fixture["database"], path, fixture["repo"])
            bundle.write_bytes(b"corrupt")
            with self.assertRaisesRegex(ValueError, "bundle is missing or corrupt"):
                prepare(fixture)
            with closing(store.connect(fixture["database"])) as connection:
                self.assertEqual(connection.execute("SELECT status FROM jobs").fetchone()[0], "verified-candidate")
                self.assertEqual(connection.execute("SELECT COUNT(*) FROM events WHERE event_type=?", (retirement.EVENT,)).fetchone()[0], 0)

    def test_claims_or_shared_file_edits_need_separate_review(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            fixture = seed(root)
            with closing(store.connect(fixture["database"])) as connection, connection:
                connection.execute("INSERT INTO claims VALUES('compiler.owner', ?, 'compiler')", (fixture["job_ids"][0],))
            with self.assertRaisesRegex(ValueError, "retained claims"):
                prepare(fixture)
            with closing(store.connect(fixture["database"])) as connection, connection:
                connection.execute("DELETE FROM claims")
                connection.execute("INSERT INTO candidate_paths(candidate_id,path) VALUES(?, 'crates/shared.rs')", (fixture["candidate_id"],))
            with self.assertRaisesRegex(ValueError, "outside its delivered"):
                prepare(fixture)

    def test_unpaused_live_or_frozen_state_cannot_be_changed(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            fixture = seed(root)
            path = review(root, fixture)
            store.set_leasing_paused(fixture["database"], False, "admission resumed")
            with self.assertRaisesRegex(ValueError, "paused, quiescent"):
                retirement.apply(fixture["database"], path, fixture["repo"])
            store.set_leasing_paused(fixture["database"], True, "pause")
            with closing(store.connect(fixture["database"])) as connection, connection:
                connection.execute("UPDATE jobs SET status='validating', validation_worker='other'")
            with self.assertRaisesRegex(ValueError, "paused, quiescent"):
                retirement.apply(fixture["database"], path, fixture["repo"])
            with closing(store.connect(fixture["database"])) as connection, connection:
                connection.execute("UPDATE jobs SET status='verified-candidate', validation_worker=NULL")
            epoch.freeze_epoch(
                fixture["database"], fixture["delivery_commit"], {"prompt": "test"}, root / "epoch.json",
                candidate_ids=[fixture["candidate_id"]], max_cards=2,
            )
            with self.assertRaisesRegex(ValueError, "frozen epoch"):
                retirement.apply(fixture["database"], path, fixture["repo"])

    def test_late_failure_rolls_back_and_concurrent_rerun_is_idempotent(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            fixture = seed(root)
            path = review(root, fixture)
            with closing(store.connect(fixture["database"])) as connection:
                previous = retirement.snapshot(connection, fixture["job_ids"][0])
                count = connection.execute("SELECT COUNT(*) FROM artifacts").fetchone()[0]
            with mock.patch.object(store, "record_event", side_effect=RuntimeError("late failure")), self.assertRaisesRegex(RuntimeError, "late failure"):
                retirement.apply(fixture["database"], path, fixture["repo"])
            with closing(store.connect(fixture["database"])) as connection:
                self.assertEqual(retirement.snapshot(connection, fixture["job_ids"][0]), previous)
                self.assertEqual(connection.execute("SELECT COUNT(*) FROM artifacts").fetchone()[0], count)
            with ThreadPoolExecutor(max_workers=2) as pool:
                results = list(pool.map(lambda _: retirement.apply(fixture["database"], path, fixture["repo"]), range(2)))
            self.assertEqual({result["status"] for result in results}, {"applied", "already-applied"})
            changed = json.loads(path.read_text())
            changed["reason"] = "Another review"
            path.write_text(json.dumps(changed))
            with self.assertRaisesRegex(ValueError, "different historical retirement"):
                retirement.apply(fixture["database"], path, fixture["repo"])


if __name__ == "__main__":
    unittest.main()
