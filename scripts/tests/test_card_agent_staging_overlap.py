from contextlib import closing, contextmanager
import copy
import importlib.util
import json
from pathlib import Path
import subprocess
import sys
import time
import unittest
from unittest import mock

import test_card_agent_epoch_repair as repair_tests
from test_card_agent_epoch_build import epoch, job
import card_agent_staging as staging
import card_agent_store as store
from card_agent_pool import process_pool, live_groups
from card_agent_process import OperationalFailure


spec = importlib.util.spec_from_file_location("overlap_coordinator_tests", staging.ROOT / "scripts/card_agent_coordinator.py")
coordinator = importlib.util.module_from_spec(spec)
spec.loader.exec_module(coordinator)


DRAIN_EDITOR = """
import argparse,importlib.util,sqlite3,subprocess,sys,time
from pathlib import Path
scripts,database,root,*arguments=sys.argv[1:]
sys.path.insert(0,scripts)
spec=importlib.util.spec_from_file_location('coordinator',Path(scripts)/'card_agent_coordinator.py')
coordinator=importlib.util.module_from_spec(spec)
spec.loader.exec_module(coordinator)
parser=argparse.ArgumentParser()
parser.add_argument('--state-dir')
parser.add_argument('--worker')
parser.add_argument('--job-id',action='append')
parser.add_argument('--base-commit')
parser.add_argument('--drain',action='store_true')
parser.add_argument('--max-jobs',type=int)
args=parser.parse_args(arguments)
assert args.drain
if Path(root,'spawn-descendant').exists():
    child=subprocess.Popen((sys.executable,'-c','import time; time.sleep(60)'))
    Path(root,'descendant-pid').write_text(str(child.pid))
for _ in range(args.max_jobs):
    job=coordinator.claim_job(Path(database),args.worker,None,3600,
                              job_ids=args.job_id,base_commit=args.base_commit)
    if job is None:
        break
    assert job['base_ref']==args.base_commit
    name=job['job_id']
    assert Path(root,'build-active').exists()
    Path(root,name+'.started').touch()
    deadline=time.monotonic()+10
    while not Path(root,'continue').exists():
        assert time.monotonic()<deadline
        time.sleep(.01)
    with sqlite3.connect(database) as db:
        db.execute("UPDATE jobs SET status='candidate-unverified',worker=NULL WHERE id=?",(name,))
    Path(root,name+'.finished').touch()
"""


class FrozenOverlapTests(unittest.TestCase):
    def setUp(self):
        self.fixture = repair_tests.EpochRepairTests()
        self.addCleanup(self.fixture.doCleanups)
        self.fixture.setUp()  # Frozen original, but no retained repair admitted.
        self.db, self.base, self.epoch = self.fixture.db, self.fixture.base, self.fixture.epoch
        self.names = []
        store.set_leasing_paused(self.db, False, "")
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE planner_policy SET epoch_candidate_limit=6,horizon_epochs=2")

    def queued(self, name, *, dependencies=()):
        value = job("FEM", name, f"00000000-0000-0000-0000-{500 + len(self.names):012d}", f"cards/{name}.txt")
        value.update(base_ref=self.base, dependencies=list(dependencies))
        with closing(store.connect(self.db)) as db, db:
            coordinator.insert_job(db, "fem-wave", value)
        self.names.append(value["job_id"])
        return value

    def context(self, *, workers=3, timeout=10, authority=None):
        return staging.overlap(self.db, self.epoch, self.base, self.fixture.root / "state", workers, 6,
                               timeout=timeout, authority=authority, repo=self.fixture.repo)

    def selected(self):
        with closing(store.connect(self.db)) as db:
            return staging.selection(db, self.epoch, self.base, 6, require_repair=False)

    def frozen(self):
        with closing(store.connect(self.db)) as db:
            return [tuple(row) for row in db.execute("SELECT * FROM epoch_candidates ORDER BY candidate_id")]

    def wait_for(self, predicate):
        deadline = time.monotonic() + 10
        while not predicate():
            self.assertLess(time.monotonic(), deadline, "child did not reach test barrier")
            time.sleep(.01)

    def adapter(self, script, processes, commands):
        @contextmanager
        def pool(cwd):
            with process_pool(cwd) as start:
                def launch(command):
                    commands.append(command)
                    process = start((sys.executable, "-c", script, str(staging.ROOT / "scripts"),
                                     str(self.db), str(self.fixture.root), *command[3:]))
                    processes.append(process)
                    return process
                yield launch
        return pool

    def test_scoped_lanes_replenish_while_parent_build_remains_blocked(self):
        jobs = [self.queued(name) for name in ("first", "second", "third")]
        frozen = self.frozen()
        (self.fixture.root / "build-active").touch()
        processes, commands = [], []
        with mock.patch.object(staging, "process_pool", self.adapter(DRAIN_EDITOR, processes, commands)):
            with self.context() as pump:
                self.assertEqual(len(pump.running), 2)  # Third slot reserved for repair.
                self.wait_for(lambda: len(list(self.fixture.root.glob("*.started"))) == 2)
                (self.fixture.root / "continue").touch()
                # No pump.tick() while the synchronous parent build is blocked.
                self.wait_for(lambda: len(list(self.fixture.root.glob("*.finished"))) == 3)
                self.assertTrue(pump.has_candidates())
                self.assertEqual(self.frozen(), frozen)
                (self.fixture.root / "build-active").unlink()
        self.assertEqual(len(processes), 2)
        self.assertTrue(all(process.poll() == 0 for process in processes))
        scopes = [[command[index + 1] for index, value in enumerate(command) if value == "--job-id"]
                  for command in commands]
        self.assertEqual(sorted(item for scope in scopes for item in scope), sorted(job["job_id"] for job in jobs))
        for command, scope in zip(commands, scopes):
            self.assertEqual(command[command.index("--base-commit") + 1], self.base)
            self.assertEqual(command[command.index("--max-jobs") + 1], str(len(scope)))
            self.assertNotIn("--once", command)
            self.assertNotIn("--slot-root", command)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE status='candidate-unverified'").fetchone()[0], 3)

    def test_scope_excludes_frozen_claims_stale_sources_and_unintegrated_dependencies(self):
        safe = self.queued("safe")
        stale = self.queued("stale")
        conflict = self.queued("conflict")
        self.queued("dependent", dependencies=[self.fixture.original["job_id"]])
        with closing(store.connect(self.db)) as db, db:
            changed = copy.deepcopy(stale)
            changed["base_ref"] = "f" * 40
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (json.dumps(changed), stale["job_id"]))
            changed = copy.deepcopy(conflict)
            changed["path_grant"]["exact"].extend(self.fixture.original["path_grant"]["exact"])
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (json.dumps(changed), conflict["job_id"]))
        self.assertEqual(self.selected()[0], [safe["job_id"]])
        with closing(store.connect(self.db)) as db:
            self.assertEqual(staging.selection(db, self.epoch, self.base, 6), ([], 0))
            with self.assertRaisesRegex(ValueError, "exact retained frozen base"):
                staging.selection(db, self.epoch, "f" * 40, 6, require_repair=False)

    def test_epoch_can_complete_before_pinned_editor_lane_drains(self):
        first, second = self.queued("first"), self.queued("second")
        processes, commands = [], []
        with closing(store.connect(self.db)) as db:
            delivery = db.execute("SELECT commit_hash FROM candidates WHERE id=?", (self.fixture.candidate,)).fetchone()[0]
        (self.fixture.root / "build-active").touch()
        with mock.patch.object(staging, "process_pool", self.adapter(DRAIN_EDITOR, processes, commands)):
            with self.context(workers=2):  # One draining lane plus one reserved slot.
                self.wait_for(lambda: (self.fixture.root / (first["job_id"] + ".started")).exists())
                epoch.complete_epoch(self.db, self.epoch, delivery, self.fixture.repo)
                with closing(store.connect(self.db)) as db:
                    self.assertEqual(db.execute("SELECT status FROM epochs WHERE id=?", (self.epoch,)).fetchone()[0], "completed")
                    self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (first["job_id"],)).fetchone()[0], "leased")
                    self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (second["job_id"],)).fetchone()[0], "queued")
                (self.fixture.root / "continue").touch()
                self.wait_for(lambda: (self.fixture.root / (second["job_id"] + ".finished")).exists())
        with closing(store.connect(self.db)) as db:
            for value in (first, second):
                row = db.execute("SELECT job_json,status FROM jobs WHERE id=?", (value["job_id"],)).fetchone()
                self.assertEqual(row["status"], "candidate-unverified")
                self.assertEqual(json.loads(row["job_json"])["base_ref"], self.base)
        self.assertTrue(all(process.poll() == 0 for process in processes))

    def test_horizon_active_workers_and_repair_reserve_limit_startup(self):
        active = self.queued("active")
        for name in ("next", "later", "last"):
            self.queued(name)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE planner_policy SET epoch_candidate_limit=3")
            db.execute("UPDATE jobs SET status='leased',worker='existing' WHERE id=?", (active["job_id"],))
        self.assertEqual(len(self.selected()[0]), 2)
        with mock.patch.object(staging, "process_pool") as pool:
            with self.context(workers=2) as pump:
                self.assertIsNone(pump)
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE planner_policy SET horizon_epochs=1")
            with self.context() as pump:
                self.assertIsNone(pump)
        pool.assert_not_called()

    def test_empty_paused_and_wrong_authority_start_no_pool(self):
        with mock.patch.object(staging, "process_pool") as pool:
            with self.context() as pump:
                self.assertIsNone(pump)
            self.queued("next")
            store.set_leasing_paused(self.db, True, "operator pause")
            with self.context() as pump:
                self.assertIsNone(pump)
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE queue_control SET lease_authority='parent'")
            with self.assertRaisesRegex(ValueError, "another lease authority"):
                with self.context(authority="other"):
                    self.fail("authority mismatch entered context")
        pool.assert_not_called()

    def test_build_failure_cancels_groups_before_releasing_exact_editor_lease(self):
        target = self.queued("next")
        processes, commands = [], []
        frozen = self.frozen()
        run = staging.subprocess.run

        def release_after_stop(command, **kwargs):
            if "release" in command:
                self.assertFalse(live_groups(processes))
                self.assertTrue(all(process.poll() is not None for process in processes))
            return run(command, **kwargs)

        (self.fixture.root / "build-active").touch()
        (self.fixture.root / "spawn-descendant").touch()
        with mock.patch.object(staging, "process_pool", self.adapter(DRAIN_EDITOR, processes, commands)), \
             mock.patch.object(staging.subprocess, "run", side_effect=release_after_stop):
            with self.assertRaisesRegex(ValueError, "frozen gate failed"):
                with self.context():
                    self.wait_for(lambda: (self.fixture.root / (target["job_id"] + ".started")).exists())
                    raise ValueError("frozen gate failed")
        with closing(store.connect(self.db)) as db:
            self.assertEqual(tuple(db.execute("SELECT status,worker FROM jobs WHERE id=?", (target["job_id"],)).fetchone()),
                             ("queued", None))
        self.assertEqual(self.frozen(), frozen)
        pid = (self.fixture.root / "descendant-pid").read_text()
        census = run(("ps", "-p", pid, "-o", "stat="), text=True, stdout=subprocess.PIPE)
        self.assertTrue(census.returncode == 1 or census.stdout.strip().startswith("Z"))

    def test_child_operational_failure_propagates_after_pool_cleanup(self):
        self.queued("next")
        processes, commands = [], []
        with mock.patch.object(staging, "process_pool", self.adapter("raise SystemExit(75)", processes, commands)):
            with self.assertRaisesRegex(OperationalFailure, "operational failure"):
                with self.context():
                    pass
        self.assertTrue(all(process.poll() == 75 for process in processes))

    def test_normal_exit_has_bounded_drain_and_cancels_on_timeout(self):
        target = self.queued("next")
        processes, commands = [], []
        (self.fixture.root / "build-active").touch()
        with mock.patch.object(staging, "process_pool", self.adapter(DRAIN_EDITOR, processes, commands)):
            with self.assertRaisesRegex(OperationalFailure, "overlap deadline"):
                with self.context(timeout=.05):
                    self.wait_for(lambda: (self.fixture.root / (target["job_id"] + ".started")).exists())
        self.assertTrue(all(process.poll() is not None for process in processes))
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (target["job_id"],)).fetchone()[0], "queued")


if __name__ == "__main__":
    unittest.main()
