from __future__ import annotations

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
import card_agent_dashboard as dashboard
from card_agent_dashboard import summarize, stats
from card_agent_dashboard_read import read
import card_agent_store as store

spec = importlib.util.spec_from_file_location(
    "dashboard_server", SCRIPTS / "card-agent-dashboard.py"
)
server = importlib.util.module_from_spec(spec)
spec.loader.exec_module(server)


def snapshot():
    return {
        "read_at": "2026-09-07T12:00:00+00:00",
        "tables": {
            "jobs": [
                {
                    "id": "batch",
                    "kind": "parsed-consumer",
                    "status": "promoted",
                    "set_code": "DRK",
                    "created_at": "2026-09-07T10:00:00+00:00",
                    "updated_at": "2026-09-07T11:59:00+00:00",
                    "cards": [
                        {"name": "One", "oracle_id": "one"},
                        {"name": "Two", "oracle_id": "two"},
                    ],
                }
            ],
            "events": [
                {
                    "id": 1,
                    "entity_type": "job",
                    "entity_id": "batch",
                    "created_at": "2026-09-07T10:30:00+00:00",
                    "transition": {"from": "queued", "to": "leased"},
                },
                {
                    "id": 2,
                    "entity_type": "job",
                    "entity_id": "batch",
                    "created_at": "2026-09-07T11:00:00+00:00",
                    "transition": {"from": "verified-candidate", "to": "promoted"},
                },
            ],
            "attempts": [
                {
                    "id": "attempt",
                    "job_id": "batch",
                    "stage": "candidate",
                    "kind": "parsed-consumer",
                    "worker": "ralph-1",
                    "started_at": "2026-09-07T10:30:00+00:00",
                    "finished_at": "2026-09-07T10:45:00+00:00",
                    "execution": {"model": "gpt-5.6-luna", "profile": "luna-edit"},
                }
            ],
        },
    }


class DashboardTests(unittest.TestCase):
    def test_active_workset_intake_counts_source_cards_as_review_not_blocked(self):
        data = snapshot()
        source = data["tables"]["jobs"][0]
        source["status"] = "needs_review"
        review = {"id": "intake", "kind": "supervisor", "status": "leased", "cards": [],
                  "worker": "reviewer", "created_at": "2026-09-07T11:30:00+00:00",
                  "lease_expires_at": "2026-09-07T13:00:00+00:00"}
        data["tables"]["jobs"].append(review)
        entry = {"source_id": "batch", "review_job_id": "intake", "status": "reviewing"}
        data["tables"]["card_worksets"] = [entry]
        result = summarize(data)
        self.assertEqual([(c["phase"], c["job_id"]) for c in result["cards"]], [("Review", "intake")] * 2)
        self.assertTrue(all(c["jobs"] == ["batch", "intake"] for c in result["cards"]))
        self.assertEqual(result["jobs"][1]["phase"], "Review")
        for status in ("queued", "failed", "investigated"):
            review["status"] = status
            self.assertEqual({c["phase"] for c in summarize(data)["cards"]}, {"Blocked"})
        review["status"] = "leased"
        review["lease_expires_at"] = "2026-09-07T11:59:00+00:00"
        self.assertEqual({c["phase"] for c in summarize(data)["cards"]}, {"Blocked"})
        review["lease_expires_at"] = "2026-09-07T13:00:00+00:00"
        entry["status"] = "parked"
        self.assertEqual({c["phase"] for c in summarize(data)["cards"]}, {"Blocked"})

    def test_execution_uses_current_attempt_not_old_finished_attempt(self):
        data = snapshot()
        job = data["tables"]["jobs"][0]
        job.update(status="leased", worker="mac-1", lease_expires_at="2026-09-07T13:00:00+00:00")
        data["tables"]["attempts"].append({
            "id": "current", "job_id": "batch", "worker": "mac-1", "stage": "editing",
            "started_at": "2026-09-07T11:30:00+00:00", "updated_at": "2026-09-07T11:35:00+00:00",
            "execution": {"model": "gpt-6-astra", "reasoning_effort": "xhigh"}})
        result = summarize(data)["executions"]
        self.assertEqual(len(result), 1)
        self.assertEqual(result[0]["id"], "current")
        self.assertEqual(result[0]["started_at"], "2026-09-07T11:30:00+00:00")
        self.assertEqual(result[0]["activity_at"], "2026-09-07T11:35:00+00:00")
        self.assertEqual(result[0]["heartbeat_at"], job["updated_at"])
        self.assertEqual(result[0]["subject"], "One, Two")
        self.assertEqual(result[0]["model"], "gpt-6-astra")
        job["status"] = "verification-failed"
        self.assertEqual(summarize(data)["executions"], [])

    def test_validation_does_not_resurrect_old_editor_lease(self):
        data = snapshot()
        job = data["tables"]["jobs"][0]
        job.update(status="validating", worker="old-editor", validation_worker="validator-1",
                   lease_expires_at="2026-09-07T10:00:00+00:00",
                   validation_lease_expires_at="2026-09-07T13:00:00+00:00")
        data["tables"]["candidates"] = [{"id": "candidate", "job_id": "batch"}]
        data["tables"]["validations"] = [{"id": "validation", "candidate_id": "candidate",
            "worker": "validator-1", "status": "leased", "created_at": "2026-09-07T11:50:00+00:00"}]
        result = summarize(data)
        self.assertEqual(len(result["executions"]), 1)
        self.assertEqual(result["executions"][0]["role"], "validator")
        self.assertFalse(result["executions"][0]["expired"])
        self.assertEqual(result["executions"][0]["started_at"], "2026-09-07T11:50:00+00:00")
        self.assertEqual(result["worker_metrics"][-1]["active"], 1)

    def test_an_attempt_without_a_model_says_why(self):
        """The Unrecorded rows of 2026-09-22: attempts failed before launch and imported history."""
        data = snapshot()
        tables = data["tables"]
        tables["attempts"] += [
            {"id": "claim", "job_id": "batch", "stage": "executor-failed", "worker": "astra",
             "started_at": "2026-09-07T10:50:00+00:00", "finished_at": "2026-09-07T10:50:01+00:00",
             "timing_source": "recorded", "execution": {"model": None, "profile": None}},
            {"id": "imported", "job_id": "batch", "stage": "agent-failed", "worker": "legacy",
             "started_at": None, "finished_at": None, "timing_source": "legacy-file-mtime",
             "execution": {"model": None}},
            {"id": "lost", "job_id": "batch", "stage": "executor-failed", "worker": "astra",
             "started_at": "2026-09-07T10:51:00+00:00", "finished_at": "2026-09-07T10:59:00+00:00",
             "timing_source": "recorded", "execution": {"model": None}}]
        tables["events"] += [
            {"id": 3, "entity_type": "attempt", "entity_id": "claim", "created_at": "2026-09-07T10:50:01+00:00",
             "transition": {"from": "leased", "to": "executor-failed"}},
            {"id": 4, "entity_type": "attempt", "entity_id": "lost", "created_at": "2026-09-07T10:51:01+00:00",
             "transition": {"from": "leased", "to": "editing"}}]
        result = summarize(data)
        models = {row["model"]: row["attempts"] for row in result["worker_metrics"]}
        self.assertEqual(models, {"gpt-5.6-luna": 1, "No model (failed before launch)": 1,
                                  "Unrecorded model (imported history)": 1, "Unrecorded model": 1})
        roles = {(row["role"], row["model"]): row for row in result["cost"]["roles"]}
        self.assertEqual(roles[("luna-edit", "gpt-5.6-luna")]["attempts"], 1)
        self.assertEqual(roles[("parsed-consumer", "No model (failed before launch)")]["route"], "earlier")
        # Without the event history nothing proves an attempt never launched.
        tables["events"] = None
        self.assertNotIn("No model (failed before launch)",
                         {row["model"] for row in summarize(data)["worker_metrics"]})

    def test_reserved_lease_keeps_execution_start_unknown(self):
        data = snapshot()
        data["tables"]["jobs"][0].update(status="leased", worker="new-worker", lease_expires_at="2026-09-07T13:00:00+00:00")
        execution = summarize(data)["executions"][0]
        self.assertIsNone(execution["started_at"])
        self.assertIn("awaiting execution", execution["stage"])

    def test_running_build_and_latest_stopped_coordinator_remain_visible(self):
        data = snapshot()
        data["tables"]["epoch_builds"] = [
            {"id": "old", "epoch_id": "epoch", "status": "failed", "finished_at": "2026-09-07T10:00:00+00:00"},
            {"id": "current", "epoch_id": "epoch", "status": "building", "executor": "builder",
             "started_at": "2026-09-07T11:00:00+00:00"}]
        data["tables"]["epoch_build_stages"] = [{"build_id": "current", "position": 0, "stage": "publication", "status": "passed"}]
        data["tables"]["canary_runs"] = [{"id": "old", "status": "running", "started_at": "2026-09-06"},
                                            {"id": "new", "status": "failed", "started_at": "2026-09-07"}]
        result = summarize(data)
        self.assertEqual([r["id"] for r in result["executions"]], ["current"])
        self.assertIn("last completed: publication", result["executions"][0]["stage"])
        self.assertIsNone(result["executions"][0]["activity_at"])
        self.assertIsNone(result["executions"][0]["stage_started_at"])
        self.assertEqual(result["canary"]["id"], "new")

    def test_resumed_build_without_stage_records_does_not_claim_preparation(self):
        data = snapshot()
        data["tables"]["epoch_builds"] = [{"id": "resumed", "epoch_id": "epoch",
            "status": "building", "started_at": "2026-09-07T11:00:00+00:00"}]
        current = summarize(data)["executions"][0]
        self.assertEqual(current["stage"], "Current step not recorded")
        self.assertEqual(current["model"], "Coordinator")
        self.assertIsNone(current["stage_started_at"])

    def test_build_total_and_current_step_have_separate_clocks(self):
        data = snapshot()
        start = "2026-09-07T11:00:00+00:00"
        step_start = "2026-09-07T11:30:00+00:00"
        data["tables"]["epoch_builds"] = [{"id": "current", "epoch_id": "epoch",
            "status": "building", "started_at": start}]
        event = {"id": 3, "entity_type": "epoch-build", "entity_id": "current",
                 "event_type": "epoch-build-step-started", "created_at": step_start,
                 "build_step": {"step_id": "s", "step": "semantic-review", "mode": "review", "status": "running"}}
        # A different build's later events must not affect this build's clock.
        data["tables"]["events"].extend([event, {**event, "id": 100, "entity_id": "other"}])
        current = summarize(data)["executions"][0]
        self.assertEqual(current["started_at"], start)
        self.assertEqual(current["stage_started_at"], step_start)
        self.assertEqual(current["stage"], "semantic-review")
        self.assertEqual(current["model"], "Review wait")
        data["tables"]["events"].append({**event, "id": 4, "event_type": "epoch-build-step-finished",
            "build_step": {**event["build_step"], "status": "completed"}})
        current = summarize(data)["executions"][0]
        self.assertIsNone(current["stage_started_at"])
        self.assertIn("last step: semantic-review (completed)", current["stage"])
        self.assertEqual(current["model"], "Coordinator")

    def test_lan_host_allowlist_preserves_rebinding_protection(self):
        allowed = {"localhost", "127.0.0.1", "10.0.0.126", "::1", "2001:db8::1"}
        for host in ("localhost:8840", "10.0.0.126:8840", "127.0.0.1", "[::1]:8840", "[2001:db8::1]:8840"):
            self.assertTrue(server.host_allowed(host, allowed))
        for host in ("evil.example:8840", "10.0.0.126.evil.example", "localhost:8840:evil", "localhost:abc", "", "[::2]:8840", "[::1", "evil@localhost:8840"):
            self.assertFalse(server.host_allowed(host, allowed))
        self.assertEqual(server.url("2001:db8::1", 8840), "http://[2001:db8::1]:8840/")

    def test_semantic_review_lease_is_not_labelled_as_an_editor(self):
        data = snapshot()
        data["tables"]["jobs"][0].update(kind="semantic-review", status="leased", worker="mac-1", lease_expires_at="2026-09-07T13:00:00+00:00")
        data["tables"]["attempts"][0].update(kind="semantic-review", stage="editing", worker="mac-1", finished_at=None)
        result = summarize(data)
        self.assertEqual(result["workers"][0]["role"], "reviewer")
        self.assertEqual(result["executions"][0]["stage"], "semantic review")

    def test_deduplicates_cards_and_counts_worker_time_once_per_batch(self):
        data = snapshot()
        historical = dict(
            data["tables"]["jobs"][0],
            id="old",
            status="superseded",
            created_at="2026-09-07T09:00:00+00:00",
        )
        data["tables"]["jobs"].insert(0, historical)
        result = summarize(data)
        self.assertEqual(len(result["cards"]), 2)
        self.assertEqual(result["daily"], [{"day": "2026-09-07", "cards": 2}])
        self.assertEqual(result["closure"]["p50"], 7200)
        self.assertEqual(result["worker_metrics"][0]["total"], 900)
        self.assertEqual(result["worker_metrics"][0]["attempts"], 1)
        self.assertTrue(all(card["shared_batch"] for card in result["cards"]))

    def test_unknown_history_is_not_zero_or_updated_at(self):
        data = snapshot()
        data["tables"]["events"] = None
        data["tables"]["attempts"] = None
        result = summarize(data)
        self.assertEqual(
            result["closure"], {"n": 0, "p50": None, "p95": None, "total": None}
        )
        self.assertIsNone(result["jobs"][0]["retry_count"])
        self.assertEqual(result["cards"][0]["phase"], "Closed")
        self.assertEqual(result["daily"], [])

    def test_verified_is_not_closed_and_queued_dependencies_are_blocked(self):
        data = snapshot()
        data["tables"]["jobs"][0]["status"] = "candidate-unverified"
        child = dict(
            data["tables"]["jobs"][0],
            id="child",
            status="queued",
            cards=[{"name": "Three", "oracle_id": "three"}],
        )
        data["tables"]["jobs"].append(child)
        data["tables"]["dependencies"] = [{"job_id": "child", "dependency_id": "batch"}]
        result = summarize(data)
        self.assertEqual(
            [card["phase"] for card in result["cards"]],
            ["Validation", "Validation", "Blocked"],
        )
        self.assertEqual(result["closure"]["n"], 0)

    def test_percentiles(self):
        self.assertEqual(stats([0, 10, 20])["p50"], 10)
        self.assertEqual(stats([0, 10, 20])["p95"], 19)

    def test_inventory_and_retired_duplicates_are_not_new_closures(self):
        data = snapshot()
        data["tables"]["jobs"][0]["status"] = "absorbed"
        data["tables"]["card_identities"] = [
            {"oracle_id": "existing", "name": "Existing", "implementation_status": "verified"},
            {"oracle_id": "future", "name": "Future", "implementation_status": "unknown"},
        ]
        result = summarize(data)
        self.assertEqual([card["phase"] for card in result["cards"]],
                         ["Baseline", "Unscheduled", "Baseline", "Baseline"])
        self.assertEqual(result["closure"]["n"], 0)
        self.assertEqual(result["daily"], [])
        self.assertTrue(all(card["age_seconds"] is None for card in result["cards"]))

    def test_imported_mtime_is_not_a_zero_second_attempt(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "queue.sqlite"
            with sqlite3.connect(path) as db:
                db.execute("CREATE TABLE jobs(id TEXT, job_json TEXT, status TEXT, kind TEXT)")
                db.execute("INSERT INTO jobs VALUES('job', '{}', 'leased', 'typed-foundation')")
                db.execute("CREATE TABLE attempts(id TEXT, job_id TEXT, stage TEXT, started_at TEXT, updated_at TEXT, finished_at TEXT)")
                db.execute("INSERT INTO attempts VALUES('old', 'job', 'candidate', '2026-09-01', '2026-09-01', '2026-09-01')")
                db.execute("CREATE TABLE events(id INTEGER, entity_type TEXT, entity_id TEXT, event_type TEXT)")
                db.execute("INSERT INTO events VALUES(1, 'attempt', 'old', 'attempt-imported')")
                db.execute("CREATE TABLE candidates(id TEXT, job_id TEXT)")
                db.execute("INSERT INTO candidates VALUES('candidate', 'job')")
                db.execute("CREATE TABLE validations(id TEXT, candidate_id TEXT, worker TEXT, status TEXT, created_at TEXT, finished_at TEXT)")
                db.execute("INSERT INTO validations VALUES('candidate:legacy-v1', 'candidate', 'legacy', 'passed', '2026-09-07', '2026-09-07')")
            result = summarize(read(path))
            attempt = result["jobs"][0]["attempts"][0]
            self.assertEqual(attempt["observed_at"], "2026-09-01")
            self.assertEqual(attempt["timing_source"], "legacy-file-mtime")
            self.assertIsNone(attempt["duration_seconds"])
            self.assertEqual(result["worker_metrics"][0]["n"], 0)
            self.assertEqual(result["worker_metrics"][0]["active"], 0)
            validation = result["jobs"][0]["validations"][0]
            self.assertEqual(validation["timing_source"], "legacy-import-time")
            self.assertEqual(result["worker_metrics"][1]["n"], 0)

    def test_legacy_sqlite_read_does_not_migrate_or_leak_prompts(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "legacy.sqlite"
            with sqlite3.connect(path) as db:
                db.execute("CREATE TABLE jobs(id TEXT, job_json TEXT)")
                db.execute(
                    "INSERT INTO jobs VALUES(?, ?)",
                    (
                        "job",
                        json.dumps(
                            {"cards": [], "prompt": "PRIVATE PROMPT", "token": "SECRET"}
                        ),
                    ),
                )
            original = path.read_bytes()
            result = read(path)
            self.assertNotIn("SECRET", json.dumps(result))
            self.assertNotIn("PRIVATE PROMPT", json.dumps(result))
            self.assertIsNone(result["tables"]["attempts"])
            self.assertEqual(path.read_bytes(), original)
            self.assertFalse(path.with_name("legacy.sqlite-wal").exists())

    def test_real_coordinator_event_forms_measure_phase_and_epoch_closure(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "queue.sqlite"
            with sqlite3.connect(path) as db:
                db.execute("CREATE TABLE jobs(id TEXT, job_json TEXT, status TEXT, kind TEXT, created_at TEXT)")
                db.execute("INSERT INTO jobs VALUES('job', ?, 'promoted', 'parsed-consumer', '2026-09-07T09:00:00+00:00')",
                           (json.dumps({"set_code": "FEM", "cards": [{"oracle_id": "one", "name": "One"}]}),))
                db.execute("CREATE TABLE events(id INTEGER, entity_type TEXT, entity_id TEXT, event_type TEXT, payload_json TEXT, created_at TEXT)")
                for index, (entity, key, kind, payload, at) in enumerate([
                    ("job", "job", "job-leased", {"worker": "ralph-1"}, "10:00:00"),
                    ("job", "job", "job-finished", {"status": "candidate-unverified"}, "10:15:00"),
                    ("job", "job", "job-verified", {"worker": "validator-1"}, "11:00:00"),
                    ("epoch", "epoch-1", "epoch-completed", {"promoted_jobs": ["job"]}, "11:30:00"),
                ]):
                    db.execute("INSERT INTO events VALUES(?,?,?,?,?,?)", (index, entity, key, kind, json.dumps(payload), f"2026-09-07T{at}+00:00"))
            result = summarize(read(path))
            self.assertEqual(result["closure"]["p50"], 9000)
            self.assertEqual(result["daily"], [{"day": "2026-09-07", "cards": 1}])
            phases = result["jobs"][0]["phase_durations"]
            self.assertEqual(phases["Editing"], 900)
            self.assertEqual(phases["Validation"], 2700)
            self.assertEqual(phases["Consolidation"], 1800)
            self.assertIsNone(phases["Queued"])

    def test_current_schema_and_absent_file(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "queue.sqlite"
            with self.assertRaises(sqlite3.OperationalError):
                read(path)
            self.assertFalse(path.exists())
            db = store.connect(path)
            store.create_schema(db)
            db.close()
            result = summarize(read(path))
            self.assertEqual(result["cards"], [])
            self.assertTrue(result["coverage"]["attempts"])

    def test_unscheduled_inventory_is_counted_not_listed(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "queue.sqlite"
            db = store.connect(path)
            store.create_schema(db)
            db.execute("PRAGMA foreign_keys=OFF")  # rows only; the reader does not follow job keys
            with db:
                for oracle, name, status in (("verified-id", "Verified", "verified"),
                                             ("assigned-id", "Assigned", "unknown"),
                                             ("idle-id", "Idle", "unknown")):
                    db.execute("INSERT INTO card_identities(oracle_id,name,implementation_status,created_at,updated_at) "
                               "VALUES(?,?,?,'t','t')", (oracle, name, status))
                    db.execute("INSERT INTO card_sets(oracle_id,set_code,printing_id,source_id) VALUES(?,?,?,NULL)",
                               (oracle, "TST", oracle))
                db.execute("INSERT INTO job_cards(job_id,oracle_id,set_code) VALUES('job','assigned-id','TST')")
            db.close()
            raw = read(path)
            self.assertEqual(sorted(row["oracle_id"] for row in raw["tables"]["card_identities"]),
                             ["assigned-id", "verified-id"])
            self.assertEqual(sorted(row["oracle_id"] for row in raw["tables"]["card_sets"]),
                             ["assigned-id", "verified-id"])
            self.assertEqual(raw["inventory"]["sets"], {"TST": {"unknown": 2, "verified": 1}})
            self.assertEqual(summarize(raw)["inventory"]["statuses"], {"unknown": 2, "verified": 1})

    def test_source_failure_retains_last_snapshot(self):
        cache = server.SnapshotCache(Path("/missing"), None, 5)
        with mock.patch.object(server, "read", return_value=snapshot()):
            first = cache.get()
        cache.checked = 0
        with mock.patch.object(server, "read", side_effect=OSError("secret/path")):
            failed = cache.get()
        self.assertEqual(first["data"], failed["data"])
        self.assertNotIn("secret/path", failed["error"])

    def test_a_host_probe_timeout_still_produces_a_snapshot(self):
        import io
        import subprocess
        import card_agent_dashboard_integrator as integrator
        cache = server.SnapshotCache(Path("/missing"), None, 5)
        with tempfile.TemporaryDirectory() as state, \
                mock.patch.object(server, "read", return_value=snapshot()), \
                mock.patch.object(server.Printings, "get", return_value={}), \
                mock.patch.object(integrator, "boot_identity",
                                  side_effect=subprocess.TimeoutExpired("sysctl", 2)), \
                mock.patch.object(integrator.sys, "stderr", io.StringIO()) as errors:
            (Path(state) / "batches").mkdir()
            value = server.handler(cache, integrator_state=Path(state)).snapshot()
        self.assertIsNone(value["error"])
        self.assertEqual([job["id"] for job in value["data"]["jobs"]], ["batch"])
        self.assertEqual(value["integrator"]["status"], "unavailable")
        self.assertIn("kern.boottime", errors.getvalue())

    def test_the_snapshot_carries_the_discovery_panel_when_one_is_configured(self):
        cache = server.SnapshotCache(Path("/missing"), None, 5)
        panel = {"status": "ok", "families": [], "fixes": []}
        source = mock.Mock(get=mock.Mock(return_value=panel))
        with mock.patch.object(server, "read", return_value=snapshot()), \
                mock.patch.object(server.Printings, "get", return_value={}):
            self.assertEqual(server.handler(cache, discovery=source).snapshot()["discovery"], panel)
            self.assertIsNone(server.handler(cache).snapshot()["discovery"])

    def test_html_does_not_inject_queue_strings(self):
        javascript = (SCRIPTS / "card-dashboard/dashboard.js").read_text()
        self.assertNotIn("innerHTML", javascript)
        html = (SCRIPTS / "card-dashboard/index.html").read_text()
        self.assertIn("chart.js@4.5.1", html)
        self.assertIn('integrity="sha384-', html)


if __name__ == "__main__":
    unittest.main()
