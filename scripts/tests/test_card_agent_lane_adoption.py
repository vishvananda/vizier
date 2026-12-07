"""Quiescent preparation preserves a pending foundation and disjoint work."""

from contextlib import closing
import copy
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

from test_card_agent_lanes import AUTHORITY, BASE, SOURCES, seed_database, seed_job, seed_epoch, seed_build
import card_agent_lane_adoption as adoption
import card_agent_lanes as lanes
import card_agent_store as store


class LaneAdoptionTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.database = self.root / "queue.sqlite"
        self.db = seed_database(self.database)
        self.addCleanup(self.db.close)
        self.workflows = {"prompt": "retained-v1"}
        config = {"workflow_versions": self.workflows, "workflow_commit": BASE, "workers": 6,
                  "validators": 2, "max_cards": 12}
        with self.db:
            self.db.execute("UPDATE canary_runs SET status='failed',finished_at=?,config_json=? WHERE id=?",
                            (store.now(), json.dumps(config), AUTHORITY))
            self.db.execute("UPDATE queue_control SET leasing_paused=1,lease_authority=NULL")
            self.db.execute("UPDATE planner_policy SET epoch_candidate_limit=12,horizon_epochs=2,updated_at=? WHERE singleton=1",
                            (store.now(),))
        seed_job(self.db, "foundation", status="verified-candidate")
        repair = seed_job(self.db, "repair", status="needs_review", cards=["foundation"], paths=["cards/foundation"])
        peer = seed_job(self.db, "peer", status="verified-candidate", code="FEM")
        bundle = self.root / "peer.bundle"
        bundle.write_bytes(b"retained disjoint candidate fixture")
        with self.db:
            peer_candidate = store.record_candidate(self.db, "peer", None, {
                "base_commit": BASE, "commit": "e" * 40, "tree": "f" * 40,
                "bundle": str(bundle), "bundle_sha256": store.sha256(bundle)})
            self.db.execute("UPDATE candidates SET status='verified' WHERE id=?", (peer_candidate,))
        seed_job(self.db, "peer-source", status="needs_review", code="FEM", cards=["peer"])
        for name, kind, lineage in (("semantic", "semantic-review", "epoch-epoch-a"),
                                    ("supervisor", "supervisor", "epoch-epoch-a"),
                                    ("peer-review", "supervisor", "workset-peer")):
            job = seed_job(self.db, name, status="investigated", cards=[])
            job.update(job_kind=kind, lineage_id=lineage)
            with self.db:
                self.db.execute("UPDATE jobs SET kind=?,job_json=?,result_json=? WHERE id=?",
                    (kind, json.dumps(job), json.dumps({"retained_receipt": name}), name))
        seed_epoch(self.db, "epoch-a", job_id="foundation")
        build = seed_build(self.db, "epoch-a", completed=False)
        manifest = {"epoch_id": "epoch-a", "review_id": "semantic",
                    "replacements": [{"candidate_id": "epoch-a-candidate", "job": repair}]}
        path = self.root / "repair-manifest.json"
        path.write_text(json.dumps(manifest))
        with self.db:
            self.db.execute("UPDATE epochs SET workflow_versions_json=?", (json.dumps(self.workflows),))
            self.db.execute("UPDATE epoch_builds SET status='failed',failure_reason='retained foundation scope failure' WHERE id=?", (build,))
            self.db.execute("INSERT INTO attempts VALUES('foundation-attempt','foundation',1,'edit','candidate','editor',?, ?,?,?,?)",
                (BASE, json.dumps({"stage": "candidate", "charged": 1}), store.now(), store.now(), store.now()))
            self.db.execute("UPDATE candidates SET attempt_id='foundation-attempt' WHERE id='epoch-a-candidate'")
            for job in (repair, peer):
                self.db.executemany("INSERT INTO claims VALUES(?,?,?)",
                                    [(key, job["job_id"], kind) for key, kind in store.job_requirement_rows(job)])
            checksum = store.register_artifact(self.db, path, "application/json")
            store.record_event(self.db, "epoch", "epoch-a", "epoch-repair-admitted", {
                "manifest_digest": checksum, "review_id": "semantic", "failed_build_id": build,
                "supervisor": {"job_id": "supervisor", "receipt_digest": "retained-model-receipt"}})
            self.db.execute("INSERT INTO card_worksets VALUES('peer-source','peer-review','peer',?,'source-proof','admitted','',?,?)",
                            (BASE, store.now(), store.now()))
        self.selection = {"legacy_canary_id": AUTHORITY, "parent_id": "lane-parent", "reason": "Explicit paused cutover",
            "lanes": [
                {"id": "A", "base_commit": BASE, "source_digests": SOURCES, "epoch_id": "epoch-a",
                 "pause_reason": "Retained foundation requires scoped owner approval",
                 "jobs": {"work": ["repair"], "review": ["semantic", "supervisor"], "source": [], "history": ["foundation"]}},
                {"id": "B", "base_commit": BASE, "source_digests": {"FEM": SOURCES["FEM"]}, "epoch_id": None,
                 "pause_reason": "", "jobs": {"work": ["peer"], "review": ["peer-review"], "source": ["peer-source"], "history": []}},
            ]}

    def history(self):
        tables = ("jobs", "attempts", "candidates", "candidate_lifecycle", "validations", "claims", "owner_reservations",
                  "epochs", "epoch_candidates", "epoch_builds", "epoch_build_candidates", "epoch_build_stages", "card_worksets", "artifacts")
        return {name: [tuple(row) for row in self.db.execute("SELECT * FROM " + name)] for name in tables}

    def test_preparation_preserves_legacy_history_and_keeps_new_parent_paused(self):
        before = self.history()
        legacy = dict(self.db.execute("SELECT * FROM canary_runs WHERE id=?", (AUTHORITY,)).fetchone())
        events = [tuple(row) for row in self.db.execute("SELECT * FROM events")]
        manifest = adoption.plan(self.database, self.selection)
        self.assertEqual(before, self.history())
        self.assertEqual(len(events), self.db.execute("SELECT COUNT(*) FROM events").fetchone()[0])
        result = adoption.prepare(self.database, manifest)
        self.assertEqual(result["status"], "prepared")
        self.assertEqual(before, self.history())
        self.assertEqual(legacy, dict(self.db.execute("SELECT * FROM canary_runs WHERE id=?", (AUTHORITY,)).fetchone()))
        self.assertEqual(events, [tuple(row) for row in self.db.execute("SELECT * FROM events ORDER BY id LIMIT ?", (len(events),))])
        control = self.db.execute("SELECT leasing_paused,lease_authority FROM queue_control").fetchone()
        self.assertEqual(tuple(control), (1, "lane-parent"))
        self.assertEqual(lanes.lane(self.db, "A")["active_epoch_id"], "epoch-a")
        self.assertEqual(lanes.lane(self.db, "A")["phase"], "repairing")
        self.assertEqual(lanes.lane(self.db, "B")["phase"], "editing")
        self.assertEqual(lanes.job_membership(self.db, "foundation")["role"], "history")
        self.assertEqual(lanes.job_membership(self.db, "peer")["role"], "work")
        with self.assertRaisesRegex(ValueError, "global emergency pause"):
            lanes.require_job_lane(self.db, "peer", "B", 1, "lane-parent")
        snapshot = adoption.snapshot(self.db)
        self.assertEqual(adoption.prepare(self.database, manifest)["status"], "already-prepared")
        self.assertEqual(adoption.snapshot(self.db), snapshot)

    def test_snapshot_change_and_changed_repeated_selection_are_rejected(self):
        manifest = adoption.plan(self.database, self.selection)
        with self.db:
            self.db.execute("UPDATE jobs SET automatic_edit_retries=1 WHERE id='repair'")
        before = adoption.snapshot(self.db)
        with self.assertRaisesRegex(ValueError, "snapshot changed"):
            adoption.prepare(self.database, manifest)
        self.assertEqual(adoption.snapshot(self.db), before)
        manifest = adoption.plan(self.database, self.selection)
        adoption.prepare(self.database, manifest)
        changed = copy.deepcopy(manifest)
        changed["selection"]["reason"] = "Different selection reason"
        with self.assertRaisesRegex(ValueError, "different adoption selection"):
            adoption.prepare(self.database, changed)

    def test_no_live_authority_attempt_validation_refresh_build_or_publisher_is_adopted(self):
        mutations = (
            "UPDATE queue_control SET leasing_paused=0",
            "UPDATE queue_control SET lease_authority='parent'",
            "UPDATE canary_runs SET status='running'",
            "UPDATE jobs SET status='leased' WHERE id='peer'",
            "UPDATE jobs SET status='validating' WHERE id='peer'",
            "UPDATE attempts SET stage='editing' WHERE id='foundation-attempt'",
            "UPDATE epoch_builds SET status='building'",
        )
        for statement in mutations:
            with self.subTest(statement=statement):
                self.db.execute("BEGIN IMMEDIATE")
                self.db.execute(statement)
                with self.assertRaises(ValueError):
                    adoption._checked(self.db, self.selection)
                self.db.rollback()

    def test_orphan_validator_refresh_and_unresolved_publication_intent_are_not_adopted(self):
        stamp = store.now()
        mutations = (
            ("INSERT INTO validations(id,candidate_id,validation_number,worker,status,created_at,updated_at) "
             "VALUES('orphan-validation','epoch-a-candidate',1,'validator','leased',?,?)", (stamp, stamp)),
            ("INSERT INTO refresh_requests(id,epoch_id,candidate_id,job_id,new_base,classification,context_json,status,created_at,updated_at) "
             "VALUES('orphan-refresh','epoch-a','epoch-a-candidate','foundation',?,'rebase','{}','leased',?,?)", (BASE, stamp, stamp)),
            ("INSERT INTO events(entity_type,entity_id,event_type,payload_json,created_at) "
             "VALUES('epoch-build','epoch-a:build-1','publication-intended','{}',?)", (stamp,)),
        )
        for statement, values in mutations:
            with self.subTest(statement=statement):
                self.db.execute("BEGIN IMMEDIATE")
                self.db.execute(statement, values)
                with self.assertRaises(ValueError):
                    adoption._checked(self.db, self.selection)
                self.db.rollback()

    def test_missing_or_cross_lane_receipt_closure_and_ready_work_are_rejected(self):
        mutations = (
            lambda value: value["lanes"][0]["jobs"]["review"].remove("supervisor"),
            lambda value: value["lanes"][1]["jobs"]["source"].clear(),
            lambda value: value["lanes"][1]["jobs"]["work"].clear(),
            lambda value: value["lanes"][0].update(epoch_id=None),
            lambda value: (value["lanes"][1]["jobs"]["work"].clear(), value["lanes"][1]["jobs"]["history"].append("peer")),
            lambda value: value["lanes"][0]["jobs"]["work"].append("peer"),
        )
        before = adoption.snapshot(self.db)
        for mutate in mutations:
            selected = copy.deepcopy(self.selection)
            mutate(selected)
            with self.subTest(selected=selected), self.assertRaises(ValueError):
                adoption.plan(self.database, selected)
            self.assertEqual(adoption.snapshot(self.db), before)

    def test_claim_loss_and_global_horizon_never_steal_or_reset_work(self):
        for statement in ("DELETE FROM claims WHERE job_id='peer'", "UPDATE planner_policy SET epoch_candidate_limit=1,horizon_epochs=1"):
            with self.subTest(statement=statement):
                self.db.execute("BEGIN IMMEDIATE")
                self.db.execute(statement)
                with self.assertRaises(ValueError):
                    adoption._checked(self.db, self.selection)
                self.db.rollback()

    def test_dependency_conflict_rolls_back_every_preparation_write(self):
        with self.db:
            row = self.db.execute("SELECT job_json FROM jobs WHERE id='peer'").fetchone()
            job = json.loads(row[0])
            job["dependencies"] = ["repair"]
            self.db.execute("UPDATE jobs SET job_json=? WHERE id='peer'", (json.dumps(job),))
            self.db.execute("INSERT INTO dependencies VALUES('peer','repair')")
        manifest = adoption.plan(self.database, self.selection)
        before = adoption.snapshot(self.db)
        with self.assertRaisesRegex(ValueError, "unpublished cross-lane"):
            adoption.prepare(self.database, manifest)
        self.assertEqual(adoption.snapshot(self.db), before)

    def test_source_or_workflow_drift_requires_a_new_explicit_plan(self):
        for key, value in (("base_commit", "d" * 40), ("source_digests", {"FEM": "d" * 64})):
            selected = copy.deepcopy(self.selection)
            selected["lanes"][0][key] = value
            with self.subTest(key=key), self.assertRaises(ValueError):
                adoption.plan(self.database, selected)
        with self.db:
            self.db.execute("UPDATE epochs SET workflow_versions_json='{}'")
        with self.assertRaisesRegex(ValueError, "workflow boundary"):
            adoption.plan(self.database, self.selection)

    def test_late_failure_rolls_back_parent_authority_and_every_membership(self):
        manifest = adoption.plan(self.database, self.selection)
        before = adoption.snapshot(self.db)
        original = store.record_event
        def failing(db, entity, identity, kind, *args, **kwargs):
            if kind == "lane-adoption-prepared":
                raise ValueError("injected commit-boundary failure")
            return original(db, entity, identity, kind, *args, **kwargs)
        with mock.patch.object(store, "record_event", side_effect=failing), self.assertRaisesRegex(ValueError, "injected"):
            adoption.prepare(self.database, manifest)
        self.assertEqual(adoption.snapshot(self.db), before)


if __name__ == "__main__":
    unittest.main()
