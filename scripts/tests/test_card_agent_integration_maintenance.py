"""Versioned maintenance scope, real leases and two-cycle exhaustion."""

import base64
from contextlib import closing
import copy
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from unittest import mock

import card_agent_integration_maintenance as maintenance
import card_agent_integration_maintenance_proof as proof
import card_agent_reconciliation_dispatch as dispatch
import card_agent_publish as publisher
import card_agent_review as review
import card_agent_store as store
from card_agent_profiles import invocation, lane_receipt
import test_card_agent_integration_maintenance_build as fixtures


class MaintenanceScopeTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.repo = Path(self.temp.name)
        publisher.git(self.repo, "init", "-q")
        publisher.git(self.repo, "config", "user.name", "Fixture")
        publisher.git(self.repo, "config", "user.email", "fixture@example.invalid")
        self.path = "crates/vizier-magic/src/game/fixture_assets.rs"
        self.before = ('pub const FIXTURE_ROOT: &str = "fixtures";\n#[cfg(test)]\nmod tests {\n'
                       '    #[test]\n    fn retains_behavior() { assert_eq!(super::FIXTURE_ROOT, "web"); }\n}\n')
        self.tests = ["vizier-magic::game::fixture_assets::tests::retains_behavior"]
        self.write(self.path, self.before)
        self.base = self.commit()
        self.saved = {"checkpoint": {"target": self.base, "tree": publisher.exact_commit(self.repo, self.base)},
            "state": {"paths": []}, "reconciliation": {"observation": {"observed_main": self.base}}}

    def write(self, path, source):
        target = self.repo / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(source)

    def commit(self):
        publisher.git(self.repo, "add", ".")
        publisher.git(self.repo, "commit", "-qm", "Retain exact test fixture")
        return publisher.git(self.repo, "rev-parse", "HEAD")

    def test_positive_exact_rust_test_scope(self):
        self.write(self.path, self.before.replace('"web")', '"fixtures")'))
        commit = self.commit()
        value = maintenance.patch_proof(self.repo, self.saved, commit, self.tests)
        self.assertEqual(value["capability"], maintenance.POLICY)
        self.assertEqual(value["tests"], self.tests)
        self.assertEqual(set(value["files"][self.path]), {"before", "after"})
        with self.assertRaises(ValueError):
            maintenance.patch_proof(self.repo, self.saved, commit, ["npm test"])

    def test_deleted_test_and_production_changes_fail_closed(self):
        self.write(self.path, self.before.replace('    #[test]\n    fn retains_behavior() { assert_eq!(super::FIXTURE_ROOT, "web"); }\n', ""))
        with self.assertRaisesRegex(ValueError, "deletes"):
            maintenance.patch_proof(self.repo, self.saved, self.commit(), self.tests)
        publisher.git(self.repo, "reset", "-q", "--hard", self.base)
        self.write(self.path, self.before.replace('= "fixtures";', '= "web";'))
        with self.assertRaisesRegex(ValueError, "outside cfg\\(test\\)"):
            maintenance.patch_proof(self.repo, self.saved, self.commit(), self.tests)

    def test_web_tests_are_no_longer_granted(self):
        # Browser tests left with the hosted service; neither their stage nor their files are a maintenance scope.
        self.write(self.path, self.before.replace('"web")', '"fixtures")'))
        commit = self.commit()
        with self.assertRaisesRegex(ValueError, "invalid declared Rust test filter"):
            maintenance.patch_proof(self.repo, self.saved, commit, ["web-tests"])
        publisher.git(self.repo, "reset", "-q", "--hard", self.base)
        self.write("web/tests/fixture.test.ts", "import {it} from 'vitest';\nit('retains behavior',()=>{});\n")
        base = self.commit()
        self.saved["checkpoint"] = {"target": base, "tree": publisher.exact_commit(self.repo, base)}
        self.write("web/tests/fixture.test.ts", "import {it} from 'vitest';\nit('retains behavior',()=>{ });\n")
        with self.assertRaisesRegex(ValueError, "delegated Rust test owners"):
            maintenance.patch_proof(self.repo, self.saved, self.commit(), self.tests)


class MaintenanceLifecycleTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.IntegrationMaintenanceBuildTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.f = self.fixture.f

    def enqueue(self, directory):
        job = maintenance.plan(self.f.db, self.f.epoch_id, self.f.repo, self.f.scope,
                               self.fixture.commit, fixtures.MAINTAINED_TESTS)
        return maintenance.enqueue(self.f.db, job, self.f.repo, self.f.root / directory, self.f.scope)

    def approve_through_bridge(self, job, directory):
        from test_card_agent_astra import bridge, review as executor
        self.assertIs(executor.contract_for(job), maintenance)
        target = self.f.root / directory
        with mock.patch.object(dispatch, "ROOT", self.f.repo):
            envelope = bridge.dispatch(self.f.db, target,
                {"operation": "claim", "worker": "maintenance-astra", "authority": self.f.owner})
            self.assertEqual(envelope["job"], job)
            lease = {"job_id": job["job_id"], "worker": "maintenance-astra", "authority": self.f.owner,
                     "attempt_id": envelope["attempt_id"]}
            header, _ = maintenance.context(job)
            result = {"decision": "approve", "summary": "Retain the original test behavior.",
                "subject_digest": header["subject_digest"], "patch_commit": job["base_ref"], "paths": job["scope"],
                "tests": fixtures.MAINTAINED_TESTS, "compatibility": "unchanged", "evidence": [item["label"] for item in job["evidence"]]}
            receipt = {"policy": maintenance.POLICY, "job_digest": review.digest(job), "commit": job["base_ref"],
                "tree": header["patch"]["tree"], "wall_seconds": 1, "result": result,
                "execution": lane_receipt(job["execution_profile"])}
            data = store.canonical_json(receipt).encode()
            bridge.dispatch(self.f.db, target, {"operation": "heartbeat", **lease})
            bridge.dispatch(self.f.db, target, {"operation": "put", **lease, "name": "review.json",
                "data": base64.b64encode(data).decode(), "sha256": hashlib.sha256(data).hexdigest()})
            state = store.canonical_json({**invocation(job["execution_profile"]), "stage": "editing"}).encode()
            bridge.dispatch(self.f.db, target, {"operation": "put", **lease, "name": "state.json",
                "data": base64.b64encode(state).decode(), "sha256": hashlib.sha256(state).hexdigest()})
            bridge.dispatch(self.f.db, target, {"operation": "finish", **lease})
        return maintenance.admit(self.f.db, job["job_id"], self.f.repo, self.f.root / (directory + "-admitted"), self.f.scope)

    def test_actual_paused_lane_lease_authorization_and_wrong_scope(self):
        job = self.enqueue("cycle-one")
        summary = maintenance.context(job)[0]["failure"]
        self.assertIn({"name": "workspace-tests", "result_code": 1}, summary["failed_stages"])
        self.assertIn("existing fixture asset lookup", summary["log_tail"])
        with closing(store.connect(self.f.db)) as db:
            row = db.execute("SELECT * FROM jobs WHERE id=?", (job["job_id"],)).fetchone()
            self.assertFalse(dispatch.ready(db, row, self.f.owner, lane_id="b", generation=1))
            self.assertFalse(dispatch.ready(db, row, self.f.owner, lane_id="a", generation=2))
            from card_agent_workset_claim import background_astra_available
            from card_agent_foundation_intake_contract import CONTRACT
            db.execute("SAVEPOINT background_slots")
            for index, contract in enumerate((maintenance.CONTRACT, CONTRACT)):
                db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                    "VALUES(?,?,'supervisor','D',1,'leased',?,'then','then')", ("background-" + str(index), row["wave_id"],
                        json.dumps({"contract": contract, "execution_profile": "astra-supervise"})))
            self.assertFalse(background_astra_available(db))
            db.execute("ROLLBACK TO background_slots")
            db.execute("RELEASE background_slots")
        value = self.approve_through_bridge(job, "cycle-one-result")
        self.assertEqual(value["subject"]["cycle"], 1)
        with closing(store.connect(self.f.db)) as db:
            self.assertTrue(fixtures.lanes.lane(db, "a")["pause_reason"])
            self.assertEqual(fixtures.lanes.lane(db, "b"), self.f.fixture.peer)
            self.assertTrue(maintenance.can_resume(db, self.f.epoch_id, self.fixture.failed["build_id"]))

    def test_atomic_second_cycle_handoff_eighth_review_and_exhaustion(self):
        first = self.fixture.approve_patch()
        self.assertEqual(self.fixture.build("cycle-one-wait")["status"], "waiting-review")
        self.fixture.approve_final(maintenance)
        self.assertEqual(self.fixture.build("cycle-one-failed", runner=self.fixture.fail_gate)["status"], "failed")
        checkpoint = fixtures.checkpoints.restore(self.f.db, self.f.epoch, self.f.contexts, self.f.repo)
        publisher.git(self.fixture.patchtree, "checkout", "--detach", checkpoint["target"])
        path = self.fixture.patchtree / fixtures.MAINTAINED
        path.write_text(path.read_text().replace("    #[test]\n", "    // Further exact test-only correction.\n    #[test]\n"))
        publisher.git(self.fixture.patchtree, "commit", "-qam", "Refine the same test fixture")
        self.fixture.commit = publisher.git(self.fixture.patchtree, "rev-parse", "HEAD")
        job = maintenance.plan(self.f.db, self.f.epoch_id, self.f.repo, self.f.scope, self.fixture.commit, fixtures.MAINTAINED_TESTS)
        with closing(store.connect(self.f.db)) as db, db:
            db.execute("UPDATE owner_reservations SET owner='foreign-owner' WHERE claim_key=?", ("path:" + fixtures.MAINTAINED,))
        with self.assertRaisesRegex(ValueError, "foreign owner"):
            maintenance.enqueue(self.f.db, job, self.f.repo, self.f.root / "cycle-two", self.f.scope)
        with closing(store.connect(self.f.db)) as db, db:
            db.execute("UPDATE owner_reservations SET owner=? WHERE claim_key=?", (first["job_id"], "path:" + fixtures.MAINTAINED))
        maintenance.enqueue(self.f.db, job, self.f.repo, self.f.root / "cycle-two", self.f.scope)
        from card_agent_lane_epoch import LaneEpoch
        controller = LaneEpoch(self.f.db, "a", 1, self.f.owner, self.f.repo, self.f.root / "controller",
                               json.loads(self.f.epoch["workflow_versions_json"]), 12)
        self.assertEqual(controller.tick()["status"], "waiting-integration-approval")
        with closing(store.connect(self.f.db)) as db:
            self.assertEqual(db.execute("SELECT owner FROM owner_reservations WHERE claim_key=?", ("path:" + fixtures.MAINTAINED,)).fetchone()[0], job["job_id"])
            receipt = db.execute("SELECT payload_json FROM events WHERE entity_id=? AND event_type='integration-maintenance-reservations-transferred'", (job["job_id"],)).fetchone()
            self.assertEqual(json.loads(receipt[0])["previous"][0]["owner"], first["job_id"])
        second = self.approve_through_bridge(job, "cycle-two-result")
        self.assertEqual(second["subject"]["cycle"], 2)
        self.assertEqual(self.fixture.build("cycle-two-wait")["status"], "waiting-review")
        self.fixture.approve_final(maintenance)
        failed = self.fixture.build("cycle-two-failed", runner=self.fixture.fail_gate)
        self.assertEqual(failed["status"], "failed")
        with closing(store.connect(self.f.db)) as db:
            self.assertEqual(len(maintenance.history(db, self.f.epoch_id)), 8)
            self.assertEqual(len(proof.cycle_events(db, self.f.epoch_id)), 2)
            self.assertFalse(maintenance.can_resume(db, self.f.epoch_id, failed["build_id"]))
        with self.assertRaisesRegex(ValueError, "cycle allowance exhausted"):
            maintenance.plan(self.f.db, self.f.epoch_id, self.f.repo, self.f.scope, self.fixture.commit, fixtures.MAINTAINED_TESTS)
        self.fixture.assert_history()

    def test_enqueue_rollback_keeps_cycle_and_reservation_unspent(self):
        job = maintenance.plan(self.f.db, self.f.epoch_id, self.f.repo, self.f.scope, self.fixture.commit, fixtures.MAINTAINED_TESTS)
        original = store.record_event
        def fail(db, kind, identity, event, payload):
            if event == maintenance.ENQUEUED:
                raise ValueError("injected final event failure")
            return original(db, kind, identity, event, payload)
        with mock.patch.object(store, "record_event", side_effect=fail), self.assertRaises(ValueError):
            maintenance.enqueue(self.f.db, job, self.f.repo, self.f.root / "rolled-back", self.f.scope)
        with closing(store.connect(self.f.db)) as db:
            self.assertFalse(proof.cycle_events(db, self.f.epoch_id))
            self.assertIsNone(db.execute("SELECT 1 FROM jobs WHERE id=?", (job["job_id"],)).fetchone())
            self.assertIsNone(db.execute("SELECT 1 FROM owner_reservations WHERE owner=?", (job["job_id"],)).fetchone())


if __name__ == "__main__":
    unittest.main()
