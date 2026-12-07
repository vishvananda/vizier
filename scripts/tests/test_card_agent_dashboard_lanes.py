"""Lane visibility is additive and uses durable memberships, not worker names."""

import json
from pathlib import Path
import sqlite3
import tempfile
import unittest

from test_card_agent_dashboard import snapshot, summarize, read, SCRIPTS


class DashboardLaneTests(unittest.TestCase):
    def lane_snapshot(self):
        data = snapshot()
        tables = data["tables"]
        tables["jobs"][0].update(status="leased", worker="shared-worker",
            lease_expires_at="2026-09-07T13:00:00+00:00")
        tables["pipeline_lanes"] = [
            {"id": "a", "generation": 2, "base_commit": "a" * 40, "phase": "repairing",
             "pause_reason": "Exact foundation owner required", "active_epoch_id": "opaque-epoch"},
            {"id": "b", "generation": 1, "base_commit": "b" * 40, "phase": "editing", "pause_reason": ""},
        ]
        tables["lane_jobs"] = [{"job_id": "batch", "lane_id": "b", "generation": 1, "role": "work"}]
        tables["lane_epochs"] = [{"epoch_id": "opaque-epoch", "lane_id": "a", "generation": 2}]
        return data

    def test_edit_review_validation_and_build_use_their_recorded_memberships(self):
        data = self.lane_snapshot()
        tables = data["tables"]
        tables["jobs"] += [
            {"id": "review", "kind": "supervisor", "status": "leased", "cards": [],
             "worker": "shared-worker", "lease_expires_at": "2026-09-07T13:00:00+00:00"},
            {"id": "validate", "kind": "parsed-consumer", "status": "validating", "cards": [],
             "validation_worker": "a-looking-worker", "validation_lease_expires_at": "2026-09-07T13:00:00+00:00"},
        ]
        tables["candidates"] = [{"id": "candidate", "job_id": "validate"}]
        tables["validations"] = [{"id": "validation", "candidate_id": "candidate", "worker": "a-looking-worker",
                                   "status": "leased", "created_at": "2026-09-07T11:50:00+00:00"}]
        tables["lane_jobs"] += [
            {"job_id": "review", "lane_id": "a", "generation": 2, "role": "review"},
            {"job_id": "validate", "lane_id": "b", "generation": 1, "role": "work"},
        ]
        tables["epoch_builds"] = [{"id": "build", "epoch_id": "opaque-epoch", "status": "building"}]
        result = summarize(data)
        actual = {entry["id"]: entry for entry in result["executions"]}
        self.assertEqual({key: entry["lane"]["id"] for key, entry in actual.items()},
                         {"batch": "b", "review": "a", "validation": "b", "build": "a"})
        self.assertTrue(all(entry["lane"]["current"] for entry in actual.values()))
        self.assertEqual(actual["review"]["lane"]["role"], "review")
        self.assertEqual(actual["validation"]["role"], "validator")
        self.assertEqual([(lane["id"], lane["execution_count"]) for lane in result["lanes"]], [("a", 2), ("b", 2)])
        self.assertEqual(result["lanes"][0]["status"], "paused")
        self.assertEqual(result["lanes"][0]["phase"], "repairing")
        self.assertEqual(result["lanes"][0]["base_commit"], "a" * 40)
        self.assertEqual(result["lanes"][0]["pause_reason"], "Exact foundation owner required")

    def test_stale_execution_does_not_count_as_current_generation(self):
        data = self.lane_snapshot()
        data["tables"]["lane_jobs"][0].update(lane_id="a", generation=1)
        result = summarize(data)
        self.assertEqual(result["jobs"][0]["lane"], {"id": "a", "generation": 1, "role": "work", "current": False})
        self.assertFalse(result["executions"][0]["lane"]["current"])
        self.assertEqual(result["lanes"][0]["execution_count"], 0)
        self.assertEqual(result["lanes"][0]["stale_execution_count"], 1)

    def test_missing_membership_or_lane_state_is_explicit_not_guessed(self):
        data = self.lane_snapshot()
        data["tables"]["lane_jobs"] = None
        data["tables"]["lane_epochs"] = None
        data["tables"]["epoch_builds"] = [{"id": "build", "epoch_id": "opaque-epoch", "status": "building"}]
        self.assertTrue(all("lane" not in entry for entry in summarize(data)["executions"]))
        data["tables"]["lane_jobs"] = [{"job_id": "batch", "lane_id": "missing", "generation": 1, "role": "work"}]
        self.assertIsNone(summarize(data)["jobs"][0]["lane"]["current"])

    def test_schema_19_read_remains_byte_identical_without_lane_migration(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "legacy.sqlite"
            with sqlite3.connect(path) as db:
                db.execute("PRAGMA user_version=19")
                db.execute("CREATE TABLE jobs(id TEXT, job_json TEXT, kind TEXT, status TEXT)")
                db.execute("INSERT INTO jobs VALUES('job','{}','parsed-consumer','queued')")
            original = path.read_bytes()
            raw = read(path)
            for table in ("pipeline_lanes", "lane_jobs", "lane_epochs"):
                self.assertIsNone(raw["tables"][table])
            result = summarize(raw)
            self.assertIsNone(result["lanes"])
            self.assertNotIn("lane", result["jobs"][0])
            self.assertEqual(path.read_bytes(), original)
            self.assertFalse(path.with_name("legacy.sqlite-wal").exists())

    def test_lane_reader_exports_only_dashboard_fields_without_proof_or_authority(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "lanes.sqlite"
            with sqlite3.connect(path) as db:
                db.execute("CREATE TABLE jobs(id TEXT, job_json TEXT)")
                db.execute("INSERT INTO jobs VALUES('job','{}')")
                db.execute("CREATE TABLE pipeline_lanes(id TEXT, base_commit TEXT, generation INTEGER, phase TEXT, "
                           "pause_reason TEXT, authority TEXT, ready_proof_json TEXT, source_digests_json TEXT)")
                db.execute("INSERT INTO pipeline_lanes VALUES('a',?,2,'repairing','Need proof','PRIVATE-AUTHORITY',"
                           "'PRIVATE-PROOF','PRIVATE-SOURCE')", ("a" * 40,))
                db.execute("CREATE TABLE lane_jobs(job_id TEXT, lane_id TEXT, generation INTEGER, role TEXT)")
                db.execute("INSERT INTO lane_jobs VALUES('job','a',2,'work')")
                db.execute("CREATE TABLE lane_epochs(epoch_id TEXT, lane_id TEXT, generation INTEGER)")
                db.execute("INSERT INTO lane_epochs VALUES('epoch','a',2)")
            original = path.read_bytes()
            raw = read(path)
            self.assertNotIn("PRIVATE", json.dumps(raw))
            self.assertEqual(raw["tables"]["pipeline_lanes"], [{"id": "a", "base_commit": "a" * 40,
                "generation": 2, "phase": "repairing", "pause_reason": "Need proof"}])
            self.assertEqual(raw["tables"]["lane_epochs"], [{"epoch_id": "epoch", "lane_id": "a", "generation": 2}])
            self.assertEqual(path.read_bytes(), original)

    def test_the_page_shows_one_pipeline_and_nothing_of_the_retired_lanes(self):
        html = (SCRIPTS / "card-dashboard/index.html").read_text()
        javascript = (SCRIPTS / "card-dashboard/dashboard.js").read_text()
        for retired in ("lane-summary", "lane-panel", "Legacy lanes", "epochs", "quarantine-table", "job-table"):
            self.assertNotIn(retired, html)
        self.assertNotIn("snapshot.lanes", javascript)
        self.assertNotIn("innerHTML", javascript)
        # One flow view: the stage strip and packet table sit in the pipeline section, before the card ledger.
        self.assertEqual(html.count('id="stages"'), 1)
        self.assertLess(html.index('id="pipeline"'), html.index('id="packet-table"'))
        self.assertLess(html.index('id="packet-table"'), html.index('id="cards"'))

    def test_ownership_wait_is_current_scope_only_and_not_an_execution(self):
        data = self.lane_snapshot()
        tables = data["tables"]
        lane = tables["pipeline_lanes"][0]
        lane["pause_reason"] = ""
        wait = {"generation": 2, "epoch_id": "opaque-epoch", "job_id": "approved-review",
                "claim_key": "path:crates/compiler/src/lib.rs", "claim_owner": "batch",
                "reservation_owner": None, "retry_after_seconds": 30}
        event = {"id": 80, "entity_type": "lane", "entity_id": "a",
                 "event_type": "lane-repair-ownership-wait", "ownership_wait": wait,
                 "created_at": "2026-09-07T11:59:00+00:00"}
        tables["events"].extend([event, {**event, "id": 81,
                                         "ownership_wait": {**wait, "generation": 1}}])
        result = summarize(data)
        actual = result["lanes"][0]
        self.assertEqual(actual["status"], "waiting-claims")
        self.assertEqual(actual["ownership_wait"]["owner_lanes"], ["b"])
        self.assertEqual(actual["ownership_wait"]["since"], event["created_at"])
        self.assertEqual(actual["execution_count"], 0)
        self.assertEqual(len(result["executions"]), 1)
        lane["pause_reason"] = "Operator pause"
        self.assertEqual(summarize(data)["lanes"][0]["status"], "paused")
        lane["pause_reason"] = ""
        tables["events"].insert(0, {**event, "id": 82, "event_type": "lane-repair-ownership-cleared"})
        self.assertIsNone(summarize(data)["lanes"][0]["ownership_wait"])
        self.assertEqual(summarize(data)["lanes"][0]["status"], "open")
        tables["events"].pop(0)
        for change in ({"phase": "published"}, {"active_epoch_id": "next-epoch"}, {"generation": 3}):
            old = lane.copy()
            lane.update(change)
            self.assertIsNone(summarize(data)["lanes"][0]["ownership_wait"])
            lane.clear()
            lane.update(old)

    def test_reader_exports_only_ownership_display_fields(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "wait.sqlite"
            with sqlite3.connect(path) as db:
                db.execute("CREATE TABLE jobs(id TEXT, job_json TEXT)")
                db.execute("CREATE TABLE events(id INTEGER, entity_type TEXT, entity_id TEXT, event_type TEXT, payload_json TEXT)")
                payload = {"generation": 2, "epoch_id": "epoch", "job_id": "review",
                           "claim_key": "path:compiler.rs", "claim_owner": "peer",
                           "reservation_owner": None, "retry_after_seconds": 30,
                           "manifest": "PRIVATE", "authority": "PRIVATE", "admission_event_id": 100}
                for number, kind in enumerate(("lane-repair-ownership-wait", "lane-repair-ownership-cleared")):
                    db.execute("INSERT INTO events VALUES(?, 'lane', 'a', ?, ?)", (number, kind, json.dumps(payload)))
            before = path.read_bytes()
            raw = read(path)
            self.assertEqual(path.read_bytes(), before)
            self.assertNotIn("PRIVATE", json.dumps(raw))
            for event in raw["tables"]["events"]:
                self.assertEqual(set(event["ownership_wait"]), set(payload) - {"manifest", "authority", "admission_event_id"})


if __name__ == "__main__":
    unittest.main()
