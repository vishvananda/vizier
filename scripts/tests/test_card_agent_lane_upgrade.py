"""Paused same-parent upgrades preserve activity and exact executor authority."""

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

import test_card_agent_lane_activation as activation_tests
from test_card_agent_lanes import seed_epoch, seed_job
import card_agent_lane_adoption as adoption
import card_agent_lanes as lanes
import card_agent_store as store

SCRIPTS = Path(__file__).resolve().parents[1]


class LaneUpgradeTests(unittest.TestCase):
    git = activation_tests.LaneActivationTests.git

    def setUp(self):
        activation_tests.LaneActivationTests.setUp(self)
        manifest = self.activation.plan(self.database, "lane-parent", self.new, "owner", "initial activation")
        self.activation.activate(self.database, manifest)
        self.activated_commit = self.new
        # Real post-activation lane operations, absent from the adoption selection.
        seed_epoch(self.db, "epoch-b")
        candidate = store.latest_candidate(self.db, "peer")["id"]
        review = seed_job(self.db, "later-review", cards=[], status="investigated")
        review["job_kind"] = "semantic-review"
        with self.db:
            self.db.execute("UPDATE jobs SET kind='semantic-review',job_json=? WHERE id='later-review'", (json.dumps(review),))
            self.db.execute("INSERT INTO epoch_candidates(epoch_id,candidate_id,position,disposition) VALUES('epoch-b',?,0,'selected')", (candidate,))
        lanes.bind_jobs(self.db, "B", 1, ["later-review"], "lane-parent", role="review")
        lanes.attach_epoch(self.db, "B", 1, "epoch-b", "lane-parent")
        lanes.set_phase(self.db, "B", 1, "validating", "lane-parent")
        store.set_leasing_paused(self.database, True, "Drain completed for reviewed workflow upgrade")
        for name in ("card_agent_lane_upgrade.py", "card-agent-lane-upgrade.py"):
            shutil.copyfile(SCRIPTS / name, self.repo / "scripts" / name)
        self.git("add", ".")
        self.git("commit", "-qm", "Paused workflow upgrade command")
        self.new = self.git("rev-parse", "HEAD").strip()
        spec = importlib.util.spec_from_file_location("upgrade_fixture", self.repo / "scripts" / "card_agent_lane_upgrade.py")
        self.upgrade = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(self.upgrade)
        self.upgrade.activation = self.activation
        self.upgrade.ROOT = self.repo.resolve()

    def plan(self, upgrade_id="upgrade-one"):
        return self.upgrade.plan(self.database, "lane-parent", self.new, upgrade_id, "owner", "Test reviewed workflow fix")

    def preserved(self):
        names = [row[0] for row in self.db.execute("SELECT name FROM sqlite_master WHERE type='table' "
            "AND name NOT LIKE 'sqlite_%' ORDER BY name") if row[0] not in {"canary_runs", "events", "outbox"}]
        return {name: [tuple(row) for row in self.db.execute("SELECT * FROM " + name)] for name in names}

    def test_upgrade_preserves_post_activation_membership_and_stays_paused(self):
        before = self.preserved()
        parent = dict(self.db.execute("SELECT * FROM canary_runs WHERE id='lane-parent'").fetchone())
        snapshot = adoption.snapshot(self.db)
        manifest = self.plan()
        self.assertEqual(snapshot, adoption.snapshot(self.db))
        result = self.upgrade.apply(self.database, manifest)
        self.assertEqual(result["status"], "upgraded")
        self.assertTrue(result["leasing_paused"])
        self.assertEqual(before, self.preserved())
        self.assertEqual(lanes.lane(self.db, "B")["active_epoch_id"], "epoch-b")
        self.assertEqual(lanes.job_membership(self.db, "later-review")["lane_id"], "B")
        after = dict(self.db.execute("SELECT * FROM canary_runs WHERE id='lane-parent'").fetchone())
        expected = json.loads(parent.pop("config_json"))
        expected["workflow_commit"] = self.new
        self.assertEqual(expected, json.loads(after.pop("config_json")))
        parent.pop("updated_at")
        after.pop("updated_at")
        self.assertEqual(parent, after)
        event = json.loads(self.db.execute("SELECT payload_json FROM events WHERE event_type=?", (self.upgrade.EVENT,)).fetchone()[0])
        self.assertFalse(event["publication_authorized"])

    def test_same_identifier_is_idempotent_and_different_manifest_cannot_replace_it(self):
        manifest = self.plan()
        self.upgrade.apply(self.database, manifest)
        before = adoption.snapshot(self.db)
        self.assertEqual(self.upgrade.apply(self.database, manifest)["status"], "already-upgraded")
        self.assertEqual(before, adoption.snapshot(self.db))
        changed = copy.deepcopy(manifest)
        changed["reason"] = "different requested operation"
        with self.assertRaisesRegex(ValueError, "identifier already"):
            self.upgrade.apply(self.database, changed)
        self.assertEqual(before, adoption.snapshot(self.db))

    def test_second_upgrade_has_an_exact_receipt_chain(self):
        first = self.plan()
        self.upgrade.apply(self.database, first)
        previous = self.new
        (self.repo / "design" / "another.md").write_text("Second reviewed workflow change\n")
        self.git("add", ".")
        self.git("commit", "-qm", "Another workflow fix")
        self.new = self.git("rev-parse", "HEAD").strip()
        second = self.plan("upgrade-two")
        self.assertEqual(second["old_commit"], previous)
        self.assertEqual(second["previous_manifest_sha256"], self.activation._digest(first))
        self.upgrade.apply(self.database, second)
        self.upgrade._state(self.db, "lane-parent")
        self.assertEqual(self.db.execute("SELECT COUNT(*) FROM events WHERE event_type=?", (self.upgrade.EVENT,)).fetchone()[0], 2)

    def test_snapshot_authority_and_old_receipt_changes_fail_closed(self):
        manifest = self.plan()
        with self.db:
            self.db.execute("UPDATE jobs SET automatic_validation_retries=1 WHERE id='peer'")
        before = adoption.snapshot(self.db)
        with self.assertRaisesRegex(ValueError, "snapshot changed"):
            self.upgrade.apply(self.database, manifest)
        self.assertEqual(before, adoption.snapshot(self.db))
        statements = (
            "UPDATE queue_control SET lease_authority='parent'",
            "UPDATE canary_runs SET config_json=json_set(config_json,'$.workflow_commit','changed') WHERE id='lane-parent'",
            "UPDATE events SET payload_json=json_set(payload_json,'$.manifest.new_commit','changed') WHERE event_type='lane-activation-completed'",
            "UPDATE pipeline_lanes SET authority='parent' WHERE id='B'",
        )
        for statement in statements:
            self.db.execute("BEGIN IMMEDIATE")
            self.db.execute(statement)
            with self.subTest(statement=statement), self.assertRaises(ValueError):
                self.upgrade._state(self.db, "lane-parent")
            self.db.rollback()

    def test_live_work_unknown_build_publisher_and_intent_prevent_upgrade(self):
        statements = (
            "UPDATE queue_control SET leasing_paused=0",
            "UPDATE jobs SET status='leased' WHERE id='peer'",
            "UPDATE attempts SET stage='editing'",
            "UPDATE epoch_builds SET status='building'",
            "INSERT INTO lane_publications(token,lane_id,generation,build_id,owner,expected_main,status,lease_expires_at,created_at,updated_at) "
            "SELECT 'publisher','A',1,id,'owner',frozen_base,'leased','expired','then','then' FROM epoch_builds LIMIT 1",
        )
        for statement in statements:
            self.db.execute("BEGIN IMMEDIATE")
            self.db.execute(statement)
            with self.subTest(statement=statement), self.assertRaises(ValueError):
                self.upgrade._state(self.db, "lane-parent")
            self.db.rollback()
        with self.db:
            store.record_event(self.db, "epoch-build", "epoch-a:build-1", "publication-intended", {})
        with self.assertRaisesRegex(ValueError, "publication intent"):
            self.plan()

    def test_unused_queued_or_blocked_candidate_retry_cannot_be_stranded(self):
        for status in ("queued", "blocked-base"):
            self.db.execute("BEGIN IMMEDIATE")
            self.db.execute("UPDATE jobs SET status=? WHERE id='peer'", (status,))
            store.record_event(self.db, "job", "peer", "candidate-retry-authorized", {
                "executor_commit": self.activated_commit, "parent_attempt": {"attempt_number": 1}, "next_attempt_number": 2})
            with self.subTest(status=status), self.assertRaisesRegex(ValueError, "unused candidate retry"):
                self.upgrade._state(self.db, "lane-parent")
            self.db.rollback()
        with self.db:
            store.record_event(self.db, "job", "peer", "candidate-retry-authorized", {
                "executor_commit": self.activated_commit, "parent_attempt": {"attempt_number": 1}, "next_attempt_number": 2})
        # The completed candidate's historical receipt is retained, not reopened.
        self.assertEqual(self.plan()["old_commit"], self.activated_commit)

    def test_changed_checkout_lock_and_late_audit_failure_do_not_mutate_queue(self):
        manifest = self.plan()
        before = adoption.snapshot(self.db)
        canary = importlib.import_module("card_agent_canary")
        with canary.canary_lock(self.database), self.assertRaisesRegex(ValueError, "another canary"):
            self.upgrade.apply(self.database, manifest)
        with mock.patch.object(store, "record_event", side_effect=ValueError("injected upgrade failure")):
            with self.assertRaisesRegex(ValueError, "injected upgrade failure"):
                self.upgrade.apply(self.database, manifest)
        self.assertEqual(before, adoption.snapshot(self.db))
        (self.repo / "engine.rs").write_text("forbidden source edit\n")
        with self.assertRaisesRegex(ValueError, "not clean"):
            self.upgrade.apply(self.database, manifest)
        self.git("add", "engine.rs")
        self.git("commit", "-qm", "Forbidden engine change")
        self.new = self.git("rev-parse", "HEAD").strip()
        with self.assertRaisesRegex(ValueError, "cannot change engine"):
            self.plan()
        self.assertEqual(before, adoption.snapshot(self.db))

    def test_cli_runs_from_actual_checkout_and_keeps_queue_paused(self):
        path = self.root / "upgrade.json"
        command = [sys.executable, str(self.repo / "scripts" / "card-agent-lane-upgrade.py")]
        environment = {**os.environ, "PYTHONPATH": str(SCRIPTS)}
        subprocess.run(command + ["plan", str(self.database), "--authority", "lane-parent", "--new-commit", self.new,
            "--upgrade-id", "cli-upgrade", "--approved-by", "owner", "--reason", "reviewed workflow fix", "--output", str(path)],
            env=environment, capture_output=True, text=True, check=True)
        before = self.preserved()
        result = subprocess.run(command + ["apply", str(self.database), str(path)], env=environment,
                                capture_output=True, text=True, check=True)
        self.assertEqual(json.loads(result.stdout)["status"], "upgraded")
        self.assertEqual(before, self.preserved())
        self.assertTrue(store.leasing_paused(self.db))


if __name__ == "__main__":
    unittest.main()
