from concurrent.futures import ThreadPoolExecutor
from contextlib import closing, contextmanager
import json
from pathlib import Path
import subprocess
import sys
import time
import unittest
from unittest import mock

from card_agent_fixtures import WORKSETS as workset_tests
from test_card_agent_canary import seed_frozen_review
from test_card_agent_staging import coordinator
from test_card_agent_astra import bridge
import card_agent_store as store
import card_agent_worksets as intake
import card_agent_workset_claim as claims
import card_agent_workset_dispatch as dispatch
from card_agent_workset_admission import admit
from card_agent_workset_refill import cycle
from card_agent_review import digest
from card_agent_pool import process_pool


class DispatchTests(unittest.TestCase):
    def setUp(self):
        self.fixture = workset_tests.WorksetTests()
        self.addCleanup(self.fixture.doCleanups)
        self.fixture.setUp()
        self.db, self.base, self.repo, self.root = (self.fixture.db, self.fixture.base, self.fixture.repo, self.fixture.root)
        self.owner, self.epoch = "workset-canary", "workset-epoch"

    def admitted(self, name=None):
        source = self.fixture.source if name is None else self.fixture.seed(
            name, f"00000000-0000-4000-8000-{sum(map(ord, name)):012d}")
        plan = self.fixture.plan(source)
        self.fixture.finish(plan, self.fixture.result(plan))
        intake.collect(self.db, source["job_id"], self.repo)
        result = admit(self.db, source["job_id"], self.repo, self.root / "receipts")
        return result["job_id"]

    def activate(self):
        seed_frozen_review(self.db, self.root, self.base)
        with closing(store.connect(self.db)) as db, db:
            store.acquire_lease_authority(db, self.owner)
            stamp = store.now()
            db.execute("INSERT INTO epochs(id,epoch_number,status,base_commit,source_digests_json,"
                       "workflow_versions_json,created_at,updated_at) VALUES(?,1,'frozen',?,'{}','{}',?,?)",
                       (self.epoch, self.base, stamp, stamp))
            db.execute("INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,"
                       "config_json,started_at,updated_at) VALUES(?,'running','arn-atq-review',?,?,2,?,?,?)",
                       (self.owner, self.base, self.base, json.dumps({"rolling_publication": {"contract": "test"}}), stamp, stamp))
            db.execute("UPDATE planner_policy SET epoch_candidate_limit=6,horizon_epochs=2")
            db.execute("UPDATE queue_control SET leasing_paused=0")

    def phase(self):
        with closing(store.connect(self.db)) as db, db:
            return store.record_event(db, "canary", self.owner, "workset-dispatch-started",
                {"epoch_id": self.epoch, "base_commit": self.base, "workers": 6})

    def context(self):
        return dispatch.running(self.db, self.epoch, self.base, self.root / "state", 6,
                                authority=self.owner, repo=self.repo)

    def claim(self, name):
        return coordinator.claim_job(self.db, name, None, 3600, authority=self.owner)

    def test_competing_claims_lease_exactly_once_and_recheck_ownership(self):
        first, second = self.admitted(), self.admitted("second")
        self.activate()
        self.phase()
        with ThreadPoolExecutor(max_workers=4) as pool:
            results = list(pool.map(self.claim, ["a", "b", "c", "d"]))
        self.assertEqual({j["job_id"] for j in results if j}, {first, second})
        self.assertEqual(len([j for j in results if j]), 2)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='queued' WHERE id=?", (first,))
            db.execute("DELETE FROM claims WHERE job_id=? AND claim_kind='path'", (first,))
        self.assertIsNone(self.claim("missing-owner"))

    def test_one_batch_supplies_four_disjoint_luna_editors(self):
        from card_agent_workset_batch import enqueue
        import card_agent_workset_batch_contract as batch
        sources = [self.fixture.source, *[self.fixture.seed(name, f"00000000-0000-4000-8000-{i:012d}")
                   for i, name in enumerate(("second", "third", "fourth"), 2)]]
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET failure_reason=? WHERE id=?",
                       ("The source couldn’t finish its check", sources[0]["job_id"]))
        plan = enqueue(self.db, [source["job_id"] for source in sources], self.base, self.repo)
        result = {"decision": "planned", "summary": "Four independent current-owner consumers.", "items": [
            {"source_id": key, "result": self.fixture.result(child)} for key, child in batch.items(plan).items()]}
        for item in result["items"]:
            item["result"]["assignment"]["contract_spec"] += " Preserve the card’s exact proof."
        self.fixture.finish(plan, result)
        for source in sources:
            intake.collect(self.db, source["job_id"], self.repo)
            admit(self.db, source["job_id"], self.repo, self.root / "receipts")
        self.activate()
        self.phase()
        with ThreadPoolExecutor(max_workers=8) as pool:
            claimed = list(pool.map(self.claim, [f"luna-{i}" for i in range(8)]))
        claimed = [job for job in claimed if job]
        self.assertEqual(len({job["job_id"] for job in claimed}), 4)
        self.assertEqual(len(claimed), 4)
        self.assertTrue(all(job["execution_profile"] == "luna-edit" for job in claimed))

    def test_claim_fences_base_and_phase_without_touching_an_existing_lease(self):
        first, second = self.admitted(), self.admitted("second")
        self.activate()
        event = self.phase()
        leased = self.claim("existing")
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET current_base=?", ("f" * 40,))
        self.assertIsNone(self.claim("stale"))
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE canary_runs SET current_base=?", (self.base,))
            store.record_event(db, "canary", self.owner, "workset-dispatch-closed", {"started_event": event})
        self.assertIsNone(self.claim("closed"))
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (leased["job_id"],)).fetchone()[0], "leased")

    def test_batched_intake_leaves_astra_slots_for_the_critical_path(self):
        self.fixture.seed("second", "00000000-0000-4000-8000-000000000002")
        self.activate()
        self.phase()
        cycle(self.db, self.base, self.repo, self.root / "receipts", owner=self.owner)
        def claim(name):
            return bridge.dispatch(self.db, self.root / "artifacts", {"operation": "claim", "worker": name, "follow_canary": True})
        with ThreadPoolExecutor(max_workers=3) as pool:
            results = list(pool.map(claim, ["mac-1", "mac-2", "mac-3"]))
        self.assertEqual(sum(value is not None for value in results), 1)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE status='leased'").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT status FROM epochs").fetchone()[0], "frozen")

    def test_finite_staging_and_refill_share_the_background_astra_limit(self):
        self.activate()
        self.phase()
        cycle(self.db, self.base, self.repo, self.root / "receipts", owner=self.owner)
        with closing(store.connect(self.db)) as db, db:
            value = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (self.fixture.source["job_id"],)).fetchone()[0])
            value["execution_profile"] = "astra-implement"
            db.execute("UPDATE jobs SET status='leased',job_json=? WHERE id=?", (json.dumps(value), self.fixture.source["job_id"]))
        first = bridge.dispatch(self.db, self.root / "artifacts", {"operation": "claim", "worker": "review-1", "follow_canary": True})
        self.assertIsNotNone(first)
        with closing(store.connect(self.db)) as db:
            self.assertFalse(claims.background_astra_available(db))

    def test_parked_peer_does_not_stop_disjoint_review_intake(self):
        plan = self.fixture.plan()
        self.fixture.finish(plan, self.fixture.result(plan, "refused"))
        self.fixture.seed("second", "00000000-0000-4000-8000-000000000002")
        self.activate()
        self.phase()
        cycle(self.db, self.base, self.repo, self.root / "receipts", owner=self.owner)
        with closing(store.connect(self.db)) as db:
            states = {row[0] for row in db.execute("SELECT status FROM card_worksets")}
        self.assertEqual(states, {"parked", "reviewing"})

    def test_late_review_admits_astra_editor_without_a_finite_staging_snapshot(self):
        self.activate()
        self.phase()
        cycle(self.db, self.base, self.repo, self.root / "receipts", owner=self.owner)
        with closing(store.connect(self.db)) as db:
            plan = json.loads(db.execute("SELECT job_json FROM jobs WHERE kind='supervisor'").fetchone()[0])
        result = self.fixture.result(plan)
        result["assignment"]["job_kind"] = "compiler-cluster"
        result["assignment"]["claims"]["semantic"] = ["card-local-compiler"]
        result["assignment"]["evidence"]["compiler_tests"] = ["compiler::tests::workset"]
        result["assignment"]["evidence"]["roundtrip_tests"] = ["compiler::tests::workset_roundtrip"]
        result["risk"] = {"kind": "shared-foundation", "hazards": ["duplicate-owner"],
                          "owners": [], "reason": "Consolidate the shared semantic owner before handing off consumers."}
        self.fixture.finish(plan, result, authority=self.owner)
        cycle(self.db, self.base, self.repo, self.root / "receipts", owner=self.owner)
        claimed = bridge.dispatch(self.db, self.root / "artifacts", {
            "operation": "claim", "worker": "late-astra", "follow_canary": True})
        self.assertIsNotNone(claimed)
        self.assertEqual(claimed["job"]["execution_profile"], "astra-implement")
        self.assertEqual(claimed["job"]["job_kind"], "compiler-cluster")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='implementation-staging-started'").fetchone()[0], 0)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM job_supersessions").fetchone()[0], 1)

    def test_admission_receipt_and_job_digest_are_rechecked_at_claim(self):
        first = self.admitted()
        self.activate()
        self.phase()
        with closing(store.connect(self.db)) as db, db:
            value = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (first,)).fetchone()[0])
            value["contract_spec"] += " Unauthorized scope change"
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (json.dumps(value), first))
        self.assertIsNone(self.claim("changed"))

    def test_same_base_phase_end_defers_unstarted_work_without_another_review(self):
        first = self.admitted()
        self.activate()
        with mock.patch.object(dispatch.Dispatcher, "launch"):
            with self.context() as pump:
                pump.drain(time.monotonic() + 5)
            with closing(store.connect(self.db)) as db:
                self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (first,)).fetchone()[0], "blocked-base")
            with self.context() as pump:
                claimed = self.claim("later")
                self.assertEqual(claimed["job_id"], first)
                with closing(store.connect(self.db)) as db, db:
                    db.execute("UPDATE jobs SET status='candidate-unverified',worker=NULL WHERE id=?", (first,))
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM card_worksets").fetchone()[0], 1)
            self.assertEqual(db.execute("SELECT automatic_edit_retries FROM jobs WHERE id=?", (first,)).fetchone()[0], 1)

    def test_paused_dispatcher_stays_alive_and_refills_after_resume(self):
        self.activate()
        store.set_leasing_paused(self.db, True, "temporary pause")
        with self.context() as pump:
            with closing(store.connect(self.db)) as db:
                self.assertEqual(db.execute("SELECT COUNT(*) FROM card_worksets").fetchone()[0], 0)
                self.assertIsNone(claims.scope(db, self.owner))
            store.set_leasing_paused(self.db, False, "resume")
            deadline = time.monotonic() + 6
            while True:
                pump.tick()
                with closing(store.connect(self.db)) as db:
                    count = db.execute("SELECT COUNT(*) FROM card_worksets").fetchone()[0]
                if count:
                    break
                self.assertLess(time.monotonic(), deadline)
                time.sleep(.05)

    def test_background_refill_runs_two_editors_while_validator_subprocess_blocks(self):
        first, second = self.admitted(), self.admitted("second")
        self.activate()
        started = []
        script = """
import sqlite3,sys,time
from pathlib import Path
database,job,worker,root=sys.argv[1:]
with sqlite3.connect(database) as db:
    db.execute("UPDATE jobs SET status='leased',worker=? WHERE id=?", (worker,job))
Path(root,job+'.started').touch()
while not Path(root,'validator-finished').exists():
    time.sleep(.01)
with sqlite3.connect(database) as db:
    db.execute("UPDATE jobs SET status='candidate-unverified',worker=NULL WHERE id=?", (job,))
"""
        @contextmanager
        def pool(repo):
            with process_pool(repo) as start:
                def launch(command):
                    started.append(command)
                    return start((sys.executable, "-c", script, str(self.db), command[command.index("--job-id") + 1],
                                  command[command.index("--worker") + 1], str(self.root)))
                yield launch
        validator = """
from pathlib import Path
import sys,time
root=Path(sys.argv[1]); deadline=time.monotonic()+10
while len(list(root.glob('*.started'))) != 2:
    assert time.monotonic()<deadline, 'editors did not overlap the blocked validator'
    time.sleep(.01)
(root/'validator-finished').touch()
"""
        with mock.patch.object(dispatch, "process_pool", pool):
            with self.context() as pump:
                subprocess.run((sys.executable, "-c", validator, str(self.root)), check=True, timeout=15)
                pump.drain(time.monotonic() + 5)
                self.assertTrue(pump.has_candidates())
        self.assertEqual(len(started), 2)
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(claims.scope(db, self.owner))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM candidates").fetchone()[0], 2)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM epoch_candidates").fetchone()[0], 0)

    def test_failure_stops_child_before_releasing_its_owned_lease(self):
        first = self.admitted()
        self.activate()
        processes = []
        @contextmanager
        def pool(repo):
            with process_pool(repo) as start:
                def launch(command):
                    process = start((sys.executable, "-c", "import time; time.sleep(60)"))
                    with closing(store.connect(self.db)) as db, db:
                        db.execute("UPDATE jobs SET status='leased',worker=? WHERE id=?",
                                   (command[command.index("--worker") + 1], first))
                    processes.append(process)
                    return process
                yield launch
        # Patch only the lease-release call, not subprocess used by git/pool.
        def release():
            self.assertTrue(processes and all(p.poll() is not None for p in processes))
        with mock.patch.object(dispatch, "process_pool", pool), mock.patch.object(dispatch.Dispatcher, "release_stopped", side_effect=release) as released:
            with self.assertRaisesRegex(ValueError, "parent failed"):
                with self.context():
                    deadline = time.monotonic() + 5
                    while not processes and time.monotonic() < deadline:
                        time.sleep(.01)
                    raise ValueError("parent failed")
            released.assert_called_once()
        self.assertTrue(processes and all(p.poll() is not None for p in processes))
        with closing(store.connect(self.db)) as db:
            self.assertIsNone(claims.scope(db, self.owner))


if __name__ == "__main__":
    unittest.main()
