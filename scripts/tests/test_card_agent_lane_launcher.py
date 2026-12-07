"""The parent starts only claim-eligible jobs and retains stopped ownership."""

from contextlib import closing
import json
import unittest
from unittest import mock

import test_card_agent_lane_intake as fixtures
from test_card_agent_staging import coordinator
import card_agent_claim_ready as eligibility
import card_agent_lanes as lanes
import card_agent_store as store
from card_agent_lane_runner import Parent
from card_agent_process import OperationalFailure


class Child:
    def __init__(self, args):
        self.args, self.code = args, None

    def poll(self):
        return self.code


class LaneLauncherTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.LaneIntakeTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo, self.root = self.fixture.db, self.fixture.repo, self.fixture.root
        self.owner, self.base = self.fixture.owner, self.fixture.base
        self.blocked, self.dependency = self.fixture.first, self.fixture.second
        self.ready = self.fixture.fixture.seed("ready-peer", "00000000-0000-4000-8000-000000000003")
        with closing(store.connect(self.db)) as db, db:
            config = {"workers": 2, "validators": 1, "workflow_versions": {"prompt": "test"}}
            db.execute("UPDATE canary_runs SET config_json=? WHERE id=?", (json.dumps(config), self.owner))
            self.blocked["dependencies"] = [self.dependency["job_id"]]
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(self.blocked), self.blocked["job_id"]))
            db.execute("INSERT INTO dependencies(job_id,dependency_id) VALUES(?,?)", (self.blocked["job_id"], self.dependency["job_id"]))
            for priority, lane_id, job in ((0, "a", self.blocked), (20, "a", self.dependency), (10, "b", self.ready)):
                db.execute("UPDATE jobs SET status='queued',priority=? WHERE id=?", (priority, job["job_id"]))
                for key, kind in store.job_requirement_rows(job):
                    db.execute("INSERT OR REPLACE INTO claims(claim_key,claim_kind,job_id) VALUES(?,?,?)", (key, kind, job["job_id"]))
                lanes.bind_jobs(db, lane_id, 1, [job["job_id"]], self.owner)
        self.children = []
        def start(command):
            child = Child(command)
            self.children.append(child)
            return child
        self.parent = Parent(self.db, self.owner, self.repo, self.root / "state", self.root / "slots",
                             self.root / "ledger", start)

    def claim_peer(self):
        owned = self.parent.editors[self.ready["job_id"]]
        job = coordinator.claim_job(self.db, owned["worker"], None, 3600, authority=self.owner,
            job_ids=[self.ready["job_id"]], base_commit=self.base, lane_id="b", generation=1)
        self.assertEqual(job["job_id"], self.ready["job_id"])
        return owned

    def test_unclaimable_high_priority_lane_cannot_starve_ready_peer(self):
        for status in ("queued", "verified-candidate"):
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE jobs SET status=? WHERE id=?", (status, self.dependency["job_id"]))
                blocked = db.execute("SELECT * FROM jobs WHERE id=?", (self.blocked["job_id"],)).fetchone()
                self.assertFalse(eligibility.ready(db, blocked, self.owner, scoped_base=self.base))
            self.assertIsNone(coordinator.claim_job(self.db, "blocked-editor", None, 3600, authority=self.owner,
                job_ids=[self.blocked["job_id"]], base_commit=self.base, lane_id="a", generation=1))
        self.parent.launch_editors()
        self.assertEqual(set(self.parent.editors), {self.ready["job_id"]})
        self.claim_peer()
        self.parent.poll_children()
        self.parent.launch_editors()
        self.assertEqual(len(self.children), 1)

    def test_exited_leased_editor_is_retained_until_trusted_pool_cleanup(self):
        self.parent.launch_editors()
        owned = self.claim_peer()
        owned["child"].code = 2
        with mock.patch("subprocess.run") as release:
            with self.assertRaises(OperationalFailure):
                self.parent.poll_children()
            release.assert_not_called()
            self.assertIn((self.ready["job_id"], owned["worker"]), self.parent.exited_editors)
            with closing(store.connect(self.db)) as db:
                self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.ready["job_id"],)).fetchone()[0], "leased")
            # The caller invokes this only after process_pool proves quiescence.
            self.parent.release_stopped()
            command = release.call_args.args[0]
            self.assertIn("release", command)
            self.assertEqual(command[-3:], (self.ready["job_id"], "--worker", owned["worker"]))

    def test_code_zero_editor_with_live_lease_triggers_quiescent_cleanup(self):
        self.parent.launch_editors()
        owned = self.claim_peer()
        owned["child"].code = 0
        with self.assertRaisesRegex(OperationalFailure, "still-live owned job lease"):
            self.parent.poll_children()
        self.assertIn((self.ready["job_id"], owned["worker"]), self.parent.exited_editors)

    def test_failed_exit_ownership_read_retains_editor_for_shutdown(self):
        self.parent.launch_editors()
        owned = self.claim_peer()
        owned["child"].code = 0
        with mock.patch.object(store, "connect", side_effect=OSError("queue read unavailable")):
            with self.assertRaises(OSError):
                self.parent.poll_children()
        self.assertIs(self.parent.editors[self.ready["job_id"]], owned)

    def test_collected_exit_and_reassigned_lease_are_not_released(self):
        self.parent.launch_editors()
        owned = self.claim_peer()
        owned["child"].code = 0
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='verified-candidate',worker=NULL WHERE id=?", (self.ready["job_id"],))
        self.parent.poll_children()
        self.assertEqual(self.parent.exited_editors, {})
        self.parent.exited_editors[(self.ready["job_id"], owned["worker"])] = owned
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='leased',worker='different-owner' WHERE id=?", (self.ready["job_id"],))
        with mock.patch("subprocess.run") as release:
            self.parent.release_stopped()
            release.assert_not_called()

    def test_workset_without_retained_dispatch_scope_cannot_take_peer_launch_slot(self):
        from test_card_agent_lane_dispatch import LaneDispatchTests
        fixture = LaneDispatchTests()
        fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        with closing(store.connect(fixture.db)) as db, db:
            db.execute("UPDATE canary_runs SET config_json=? WHERE id=?", (json.dumps({"workers": 2}), fixture.owner))
            db.execute("UPDATE jobs SET priority=0 WHERE id=?", (fixture.jobs["a"],))
            db.execute("UPDATE jobs SET priority=10 WHERE id=?", (fixture.jobs["b"],))
            store.record_event(db, "lane", "a", "workset-dispatch-closed", {"started_event": fixture.pumps["a"].event})
        parent = Parent(fixture.db, fixture.owner, fixture.fixture.repo, self.root / "workset-state",
                        self.root / "slots", self.root / "ledger", Child)
        self.assertIsNone(coordinator.claim_job(fixture.db, "closed-editor", None, 3600, authority=fixture.owner,
            job_ids=[fixture.jobs["a"]], base_commit=fixture.base, lane_id="a", generation=1))
        parent.launch_editors()
        self.assertEqual(set(parent.editors), {fixture.jobs["b"]})


if __name__ == "__main__":
    unittest.main()
