"""Actual disposable executor commits and isolated prepared SQLite queues."""

import copy
import importlib
import importlib.util
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import unittest
from unittest import mock

import test_card_agent_lane_adoption as adoption_tests
from test_card_agent_lanes import AUTHORITY, SOURCES
import card_agent_lane_adoption as adoption
import card_agent_lane_claims as claims
import card_agent_lane_publication as publication
import card_agent_lanes as lanes
import card_agent_store as store

SCRIPTS = Path(__file__).resolve().parents[1]


class LaneActivationTests(unittest.TestCase):
    def setUp(self):
        adoption_tests.LaneAdoptionTests.setUp(self)
        self.repo = self.root / "executor"
        (self.repo / "scripts").mkdir(parents=True)
        (self.repo / "design").mkdir()
        (self.repo / ".gitignore").write_text("__pycache__/\n")
        (self.repo / "engine.rs").write_text("retained engine\n")
        (self.repo / "scripts" / "previous.py").write_text("# old executor\n")
        self.git("init", "-q")
        self.git("config", "user.name", "Lane activation test")
        self.git("config", "user.email", "lane@example.invalid")
        self.git("add", ".")
        self.git("commit", "-qm", "Retained executor")
        self.old = self.git("rev-parse", "HEAD").strip()
        for name in ("card_agent_lane_activation.py", "card-agent-lane-activate.py", "card_agent_paths.py"):
            shutil.copyfile(SCRIPTS / name, self.repo / "scripts" / name)
        (self.repo / "design" / "lanes.md").write_text("Exact workflow upgrade\n")
        self.git("add", ".")
        self.git("commit", "-qm", "Independent lane executor")
        self.new = self.git("rev-parse", "HEAD").strip()
        spec = importlib.util.spec_from_file_location("activation_fixture", self.repo / "scripts" / "card_agent_lane_activation.py")
        self.activation = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.activation)
        self.activation.ROOT = self.repo.resolve()
        with self.db:
            config = json.loads(self.db.execute("SELECT config_json FROM canary_runs WHERE id=?", (AUTHORITY,)).fetchone()[0])
            config["workflow_commit"] = self.old
            self.db.execute("UPDATE canary_runs SET config_json=? WHERE id=?", (json.dumps(config), AUTHORITY))
        adoption.prepare(self.database, adoption.plan(self.database, self.selection))

    def git(self, *args):
        return subprocess.check_output(("git", *args), cwd=self.repo, text=True, stderr=subprocess.PIPE)

    def plan(self):
        return self.activation.plan(self.database, "lane-parent", self.new, "queue owner", "Explicit prepared executor cutover")

    def preserved(self):
        names = [row[0] for row in self.db.execute("SELECT name FROM sqlite_master WHERE type='table' "
            "AND name NOT LIKE 'sqlite_%' ORDER BY name") if row[0] not in {"queue_control", "canary_runs", "events", "outbox"}]
        return {name: [tuple(row) for row in self.db.execute("SELECT * FROM " + name)] for name in names}

    def test_activation_only_upgrades_executor_and_preserves_lane_local_pause(self):
        before = self.preserved()
        snapshot = adoption.snapshot(self.db)
        parent = dict(self.db.execute("SELECT * FROM canary_runs WHERE id='lane-parent'").fetchone())
        legacy = dict(self.db.execute("SELECT * FROM canary_runs WHERE id=?", (AUTHORITY,)).fetchone())
        events = [tuple(row) for row in self.db.execute("SELECT * FROM events ORDER BY id")]
        manifest = self.plan()
        self.assertEqual(snapshot, adoption.snapshot(self.db))
        self.assertEqual(manifest["checkout"], str(self.repo.resolve()))
        result = self.activation.activate(self.database, manifest)
        self.assertEqual(result["status"], "activated")
        self.assertEqual(before, self.preserved())
        self.assertEqual(legacy, dict(self.db.execute("SELECT * FROM canary_runs WHERE id=?", (AUTHORITY,)).fetchone()))
        after = dict(self.db.execute("SELECT * FROM canary_runs WHERE id='lane-parent'").fetchone())
        config = json.loads(parent.pop("config_json"))
        config["workflow_commit"] = self.new
        self.assertEqual(config, json.loads(after.pop("config_json")))
        parent.pop("updated_at")
        after.pop("updated_at")
        self.assertEqual(parent, after)
        self.assertEqual(events, [tuple(row) for row in self.db.execute("SELECT * FROM events ORDER BY id LIMIT ?", (len(events),))])
        self.assertEqual(tuple(self.db.execute("SELECT leasing_paused,lease_authority FROM queue_control").fetchone()), (0, "lane-parent"))
        with self.assertRaisesRegex(ValueError, "paused"):
            lanes.require_lane(self.db, "A", 1, "lane-parent")
        self.assertEqual(lanes.require_job_lane(self.db, "peer", "B", 1, "lane-parent")["source_digests"], {"FEM": SOURCES["FEM"]})
        row = self.db.execute("SELECT * FROM jobs WHERE id='peer'").fetchone()
        self.assertTrue(claims.ready(self.db, row, "lane-parent", lane_id="B", generation=1))
        self.assertFalse(claims.ready(self.db, row, "lane-parent", lane_id="A", generation=1))
        receipt = json.loads(self.db.execute("SELECT payload_json FROM events WHERE event_type='lane-activation-completed'").fetchone()[0])
        self.assertFalse(receipt["publication_authorized"])

    def test_repeat_is_read_only_and_cannot_clear_a_later_emergency_pause(self):
        manifest = self.plan()
        self.activation.activate(self.database, manifest)
        store.set_leasing_paused(self.database, True, "Later operator pause")
        before = adoption.snapshot(self.db)
        result = self.activation.activate(self.database, manifest)
        self.assertEqual(result["status"], "already-activated")
        self.assertTrue(result["leasing_paused"])
        self.assertEqual(before, adoption.snapshot(self.db))
        changed = copy.deepcopy(manifest)
        changed["reason"] = "Another authorization"
        with self.assertRaisesRegex(ValueError, "different executor proof"):
            self.activation.activate(self.database, changed)

    def test_stale_database_and_changed_proof_leave_pause_and_config_untouched(self):
        manifest = self.plan()
        with self.db:
            self.db.execute("UPDATE jobs SET automatic_edit_retries=1 WHERE id='repair'")
        before = adoption.snapshot(self.db)
        with self.assertRaisesRegex(ValueError, "snapshot changed"):
            self.activation.activate(self.database, manifest)
        self.assertEqual(before, adoption.snapshot(self.db))
        manifest = self.plan()
        for key, value in (("changed_paths", ["design/fiction.md"]), ("old_commit", "c" * 40),
                           ("database", str(self.root / "another.sqlite")), ("checkout", str(SCRIPTS.parent))):
            changed = copy.deepcopy(manifest)
            changed[key] = value
            with self.subTest(key=key), self.assertRaises(ValueError):
                self.activation.activate(self.database, changed)
            self.assertEqual(before, adoption.snapshot(self.db))

    def test_exact_checkout_cleanliness_descendant_and_script_design_only_scope(self):
        with self.assertRaisesRegex(ValueError, "HEAD"):
            self.activation.plan(self.database, "lane-parent", "f" * 40, "owner", "reason")
        dirty = self.repo / "scripts" / "untracked.py"
        dirty.write_text("# uncommitted\n")
        with self.assertRaisesRegex(ValueError, "not clean"):
            self.plan()
        dirty.unlink()
        (self.repo / "engine.rs").write_text("changed source\n")
        self.git("add", "engine.rs")
        self.git("commit", "-qm", "Forbidden engine change")
        bad = self.git("rev-parse", "HEAD").strip()
        with self.assertRaisesRegex(ValueError, "cannot change engine"):
            self.activation.plan(self.database, "lane-parent", bad, "owner", "reason")
        self.git("checkout", "-q", self.new)
        with self.assertRaises(ValueError):
            self.activation._checkout(bad, self.new)
        self.assertTrue(store.leasing_paused(self.db))

    def test_moved_head_after_plan_and_busy_canary_lock_refuse_activation(self):
        manifest = self.plan()
        canary = importlib.import_module("card_agent_canary")
        with canary.canary_lock(self.database), self.assertRaisesRegex(ValueError, "another canary"):
            self.activation.activate(self.database, manifest)
        (self.repo / "design" / "later.md").write_text("later executor\n")
        self.git("add", ".")
        self.git("commit", "-qm", "Another workflow commit")
        before = adoption.snapshot(self.db)
        with self.assertRaisesRegex(ValueError, "HEAD"):
            self.activation.activate(self.database, manifest)
        self.assertEqual(before, adoption.snapshot(self.db))

    def test_wrong_authority_live_work_unknown_build_and_membership_changes_refuse(self):
        statements = (
            "UPDATE queue_control SET lease_authority='parent'",
            "UPDATE queue_control SET leasing_paused=0",
            "UPDATE jobs SET status='validating' WHERE id='peer'",
            "UPDATE attempts SET stage='editing'",
            "UPDATE epoch_builds SET status='building'",
            "UPDATE canary_runs SET status='running' WHERE id='parent'",
            "UPDATE lane_jobs SET generation=2 WHERE job_id='peer'",
            "UPDATE pipeline_lanes SET base_commit='changed' WHERE id='B'",
            "UPDATE pipeline_lanes SET authority='parent' WHERE id='B'",
            "DELETE FROM claims WHERE job_id='peer'",
            "UPDATE lane_jobs SET role='history' WHERE job_id='peer'",
            "UPDATE pipeline_lanes SET source_digests_json='{}' WHERE id='B'",
        )
        for statement in statements:
            self.db.execute("BEGIN IMMEDIATE")
            self.db.execute(statement)
            with self.subTest(statement=statement), self.assertRaises(ValueError):
                self.activation._prepared(self.db, "lane-parent")
            self.db.rollback()
        with self.db:
            store.record_event(self.db, "epoch-build", "epoch-a:build-1", "publication-intended", {})
        with self.assertRaisesRegex(ValueError, "publication intent"):
            self.plan()

    def test_final_event_failure_rolls_back_executor_change_and_resume(self):
        manifest = self.plan()
        before = adoption.snapshot(self.db)
        with mock.patch.object(store, "record_event", side_effect=ValueError("injected audit failure")):
            with self.assertRaisesRegex(ValueError, "injected audit failure"):
                self.activation.activate(self.database, manifest)
        self.assertEqual(before, adoption.snapshot(self.db))
        self.assertEqual(self.activation.activate(self.database, manifest)["status"], "activated")

    def test_main_drift_does_not_rebase_lanes_or_authorize_publication(self):
        manifest = self.plan()
        self.git("update-ref", "refs/remotes/origin/main", self.new)
        self.activation.activate(self.database, manifest)
        self.assertEqual(lanes.lane(self.db, "B")["base_commit"], self.selection["lanes"][1]["base_commit"])
        with self.assertRaisesRegex(ValueError, "accepted build"):
            publication._ready_proof(self.db, lanes.lane(self.db, "A"), "epoch-a:build-1")
        self.assertEqual(self.db.execute("SELECT COUNT(*) FROM lane_publications").fetchone()[0], 0)

    def test_cli_uses_its_actual_checkout_without_repo_override_or_worker_launch(self):
        output = self.root / "activation.json"
        command = [sys.executable, str(self.repo / "scripts" / "card-agent-lane-activate.py")]
        environment = {**os.environ, "PYTHONPATH": str(SCRIPTS)}
        subprocess.run(command + ["plan", str(self.database), "--authority", "lane-parent", "--new-commit", self.new,
            "--approved-by", "owner", "--reason", "explicit upgrade", "--output", str(output)],
            env=environment, check=True, capture_output=True, text=True)
        before = self.preserved()
        result = subprocess.run(command + ["activate", str(self.database), str(output)], env=environment,
                                capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(json.loads(result.stdout)["status"], "activated")
        self.assertEqual(self.preserved(), before)
        self.assertEqual(store.live_lease_count(self.db), 0)
        rejected = subprocess.run(command + ["activate", str(self.database), str(output), "--repo", str(SCRIPTS.parent)],
                                  env=environment, capture_output=True, text=True)
        self.assertNotEqual(rejected.returncode, 0)


if __name__ == "__main__":
    unittest.main()
