from contextlib import closing, contextmanager
import copy
import importlib.util
import json
import sys
import time
import unittest
from unittest import mock

import test_card_agent_epoch_repair as repair_tests
from test_card_agent_epoch_build import job
import card_agent_epoch_repair as repair
import card_agent_staging as staging
import card_agent_store as store
from card_agent_pool import process_pool
from card_agent_process import OperationalFailure


spec = importlib.util.spec_from_file_location("staging_coordinator_tests", staging.ROOT / "scripts/card_agent_coordinator.py")
coordinator = importlib.util.module_from_spec(spec)
spec.loader.exec_module(coordinator)


class IndependentStagingTests(unittest.TestCase):
    def setUp(self):
        self.fixture = repair_tests.EpochRepairTests()
        self.addCleanup(self.fixture.doCleanups)
        self.fixture.setUp()
        self.fixture.admit()
        self.db, self.base, self.epoch = self.fixture.db, self.fixture.base, self.fixture.epoch
        store.set_leasing_paused(self.db, False, "")

    def queued(self, name, *, dependencies=(), path=None):
        value = job("FEM", name, f"00000000-0000-0000-0000-{len(name):012d}", path or f"cards/{name}.txt")
        value.update(base_ref=self.base, dependencies=list(dependencies))
        with closing(store.connect(self.db)) as db, db:
            coordinator.insert_job(db, "fem-wave", value)
        return value

    def select(self, max_cards=2):
        with closing(store.connect(self.db)) as db:
            return staging.selection(db, self.epoch, self.base, max_cards)

    def context(self, workers=4):
        return staging.implementation(self.db, self.epoch, self.base, self.fixture.root / "state", workers, 2,
                                      repo=self.fixture.repo)

    def frozen_ids(self):
        with closing(store.connect(self.db)) as db:
            return [r[0] for r in db.execute("SELECT candidate_id FROM epoch_candidates WHERE disposition='selected'")]

    def test_selection_rejects_stale_dependent_and_conflicting_jobs(self):
        safe = self.queued("safe")
        dependent = self.queued("dependent", dependencies=[self.fixture.original["job_id"]])
        stale = self.queued("stale")
        reserved = self.queued("reserved")
        conflict = self.queued("conflicting")
        with closing(store.connect(self.db)) as db, db:
            value = copy.deepcopy(stale)
            value["base_ref"] = "f" * 40
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (json.dumps(value), stale["job_id"]))
            db.execute("INSERT INTO owner_reservations VALUES(?,?,?,?,?,?)", (
                f"path:{reserved['path_grant']['exact'][0]}", "another-owner", "reserved", None, store.now(), store.now()))
            # Even a queued row cannot replace the retained repair's grant.
            value = copy.deepcopy(conflict)
            value["path_grant"]["exact"].append("crates/example/src/state.rs")
            db.execute("UPDATE jobs SET job_json=? WHERE id=?", (json.dumps(value), conflict["job_id"]))
        self.assertEqual(self.select()[0], [safe["job_id"]])
        self.assertEqual(self.frozen_ids(), [self.fixture.candidate])
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (dependent["job_id"],)).fetchone()[0], "queued")

    def test_horizon_and_repair_model_slot_are_bounded(self):
        first = self.queued("a")
        self.queued("bb")
        third = self.queued("ccc")
        self.assertEqual(len(self.select()[0]), 2)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='candidate-unverified' WHERE id=?", (third["job_id"],))
        self.assertEqual(self.select()[0], [first["job_id"]])
        with self.context(workers=1) as pump:
            self.assertIsNone(pump)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE planner_policy SET epoch_candidate_limit=1")
        self.assertEqual(self.select()[0], [])
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE planner_policy SET horizon_epochs=1")
        self.assertEqual(self.select()[0], [])

    def test_empty_and_paused_intake_start_no_children(self):
        with mock.patch.object(staging, "process_pool") as pool:
            with self.context() as pump:
                self.assertIsNone(pump)
            self.queued("safe")
            store.set_leasing_paused(self.db, True, "paused")
            with self.context() as pump:
                self.assertIsNone(pump)
        pool.assert_not_called()

    def process_adapter(self, script, processes, commands):
        @contextmanager
        def pool(cwd):
            with process_pool(cwd) as start:
                def launch(command):
                    commands.append(command)
                    process = start((sys.executable, "-c", script, str(self.db),
                                     command[command.index("--job-id") + 1],
                                     command[command.index("--worker") + 1], str(self.fixture.root)))
                    processes.append(process)
                    return process
                yield launch
        return pool

    def test_unrelated_candidate_validates_while_repair_is_waiting(self):
        unrelated = self.queued("independent")
        script = """
import sqlite3,sys,time
from pathlib import Path
database,job,worker,root=sys.argv[1:]
with sqlite3.connect(database) as db:
    db.execute("UPDATE jobs SET status='candidate-unverified' WHERE id=?", (job,))
deadline=time.monotonic()+10
while True:
    with sqlite3.connect(database) as db:
        status=db.execute('SELECT status FROM jobs WHERE id=?',(job,)).fetchone()[0]
        repair=db.execute("SELECT status FROM jobs WHERE id='repair-knights-one'").fetchone()[0]
    if status=='verified-candidate':
        assert repair=='queued', repair
        Path(root,'validated-during-repair').touch()
        break
    assert time.monotonic()<deadline
    time.sleep(.01)
"""
        processes, commands, validations = [], [], []
        original_complete = repair.complete

        def complete(*args, **kwargs):
            if (self.fixture.root / "validated-during-repair").exists():
                with closing(store.connect(self.db)) as db, db:
                    db.execute("UPDATE jobs SET status='candidate-unverified' WHERE id='repair-knights-one' AND status='queued'")
            return original_complete(*args, **kwargs)

        def validate():
            # The same synchronous callback owns both kinds of validation.
            with (self.fixture.root / "validator.lock").open("x"):
                self.assertEqual(self.frozen_ids(), [self.fixture.candidate])
                with closing(store.connect(self.db)) as db, db:
                    status = db.execute("SELECT status FROM jobs WHERE id='repair-knights-one'").fetchone()[0]
                    db.execute("UPDATE jobs SET status='verified-candidate' WHERE id=?", (unrelated["job_id"],))
                validations.append(status)
                if status == "candidate-unverified":
                    self.fixture.validated_replacement()
            (self.fixture.root / "validator.lock").unlink()

        with mock.patch.object(staging, "process_pool", self.process_adapter(script, processes, commands)), \
             mock.patch.object(repair, "complete", side_effect=complete):
            repair.finish_pending(self.db, self.base, {"prompt": "test"}, validate, timeout=10, poll=.01,
                                  implementation=lambda _: self.context())
        self.assertEqual(validations, ["queued", "candidate-unverified"])
        self.assertEqual(len(processes), 1)
        self.assertEqual(processes[0].poll(), 0)
        self.assertEqual(commands[0][commands[0].index("--job-id") + 1], unrelated["job_id"])
        self.assertEqual(commands[0][commands[0].index("--base-commit") + 1], self.base)
        self.assertEqual(len(self.frozen_ids()), 1)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT j.id FROM epoch_candidates e JOIN candidates c ON c.id=e.candidate_id "
                                        "JOIN jobs j ON j.id=c.job_id WHERE e.disposition='selected'").fetchone()[0], "repair-knights-one")

    def test_timeout_stops_child_before_releasing_its_exact_lease(self):
        unrelated = self.queued("independent")
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='leased',worker='repair-peer' WHERE id='repair-knights-one'")
        script = """
import sqlite3,sys,time,os
from pathlib import Path
database,job,worker,root=sys.argv[1:]
with sqlite3.connect(database) as db:
    db.execute("UPDATE jobs SET status='leased',worker=? WHERE id=?",(worker,job))
Path(root,'editor-pid').write_text(str(os.getpid()))
time.sleep(60)
"""
        processes, commands = [], []
        run = staging.subprocess.run

        def release_stopped(command, **kwargs):
            if "release" in command:
                self.assertTrue(all(process.poll() is not None for process in processes))
            return run(command, **kwargs)

        with mock.patch.object(staging, "process_pool", self.process_adapter(script, processes, commands)), \
             mock.patch.object(staging.subprocess, "run", side_effect=release_stopped):
            with self.assertRaisesRegex(ValueError, "timed out"):
                repair.finish_pending(self.db, self.base, {"prompt": "test"}, mock.Mock(), timeout=.5, poll=.01,
                                      implementation=lambda _: self.context())
        self.assertEqual(len(processes), 1)
        self.assertIsNotNone(processes[0].poll())
        with closing(store.connect(self.db)) as db:
            self.assertEqual(tuple(db.execute("SELECT status,worker FROM jobs WHERE id=?", (unrelated["job_id"],)).fetchone()),
                             ("queued", None))
            self.assertEqual(tuple(db.execute("SELECT status,worker FROM jobs WHERE id='repair-knights-one'").fetchone()),
                             ("leased", "repair-peer"))
        self.assertEqual(self.frozen_ids(), [self.fixture.candidate])

    def test_semantic_refusal_joins_and_validates_unrelated_editor(self):
        unrelated = self.queued("independent")
        script = """
import sqlite3,sys,time
from pathlib import Path
database,job,worker,root=sys.argv[1:]
Path(root,'editor-started').touch()
time.sleep(.15)
with sqlite3.connect(database) as db:
    db.execute("UPDATE jobs SET status='candidate-unverified' WHERE id=?", (job,))
Path(root,'editor-delivered').touch()
"""
        processes, commands, validations = [], [], []
        original_complete = repair.complete

        def complete(*args, **kwargs):
            if (self.fixture.root / "editor-started").exists():
                with closing(store.connect(self.db)) as db, db:
                    db.execute("UPDATE jobs SET status='needs_review' WHERE id='repair-knights-one'")
            return original_complete(*args, **kwargs)

        def validate():
            self.assertTrue((self.fixture.root / "editor-delivered").exists())
            self.assertEqual(processes[0].poll(), 0)
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE jobs SET status='verified-candidate' WHERE id=?", (unrelated["job_id"],))
            validations.append(unrelated["job_id"])

        with mock.patch.object(staging, "process_pool", self.process_adapter(script, processes, commands)), \
             mock.patch.object(repair, "complete", side_effect=complete):
            with self.assertRaisesRegex(ValueError, "requires owner action"):
                repair.finish_pending(self.db, self.base, {"prompt": "test"}, validate, timeout=10, poll=.01,
                                      implementation=lambda _: self.context())
        self.assertEqual(validations, [unrelated["job_id"]])
        self.assertEqual(processes[0].poll(), 0)
        self.assertEqual(self.frozen_ids(), [self.fixture.candidate])

    def test_success_drains_active_process_without_starting_remaining_snapshot(self):
        commands = []
        with process_pool(self.fixture.repo) as start:
            def command(job_id):
                commands.append(job_id)
                return (sys.executable, "-c", "import time; time.sleep(.1)")
            pump = staging.EditorPump(["first", "second"], start, command, lambda *_: None, 1, lambda: False)
            pump.tick()
            active = list(pump.running.values())
            pump.drain(time.monotonic() + 5)
        self.assertEqual(commands, ["first"])
        self.assertEqual(active[0].poll(), 0)

    def test_failed_cleanup_retains_lease_fencing(self):
        unrelated = self.queued("independent")

        @contextmanager
        def failed_pool(cwd):
            def start(command):
                worker = command[command.index("--worker") + 1]
                with closing(store.connect(self.db)) as db, db:
                    db.execute("UPDATE jobs SET status='leased',worker=? WHERE id=?", (worker, unrelated["job_id"]))
                return mock.Mock(poll=mock.Mock(return_value=None))
            yield start
            raise OperationalFailure("cleanup", (), "group remains live")

        with mock.patch.object(staging, "process_pool", failed_pool):
            with self.assertRaisesRegex(OperationalFailure, "group remains live"):
                with self.context() as pump:
                    pump.tick()
                    raise ValueError("repair wait failed")
        with closing(store.connect(self.db)) as db:
            row = db.execute("SELECT status,worker FROM jobs WHERE id=?", (unrelated["job_id"],)).fetchone()
        self.assertEqual(row["status"], "leased")
        self.assertTrue(row["worker"].startswith("staging-"))


if __name__ == "__main__":
    unittest.main()
