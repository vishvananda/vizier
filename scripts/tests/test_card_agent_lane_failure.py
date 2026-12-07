"""A dead parent leaves a durable authority-fenced stop, including during cleanup."""

from contextlib import closing
import importlib
import json
from pathlib import Path
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

from test_card_agent_lanes import AUTHORITY, BASE, SOURCES, seed_database, seed_job
import card_agent_lane_failure as failure
import card_agent_lanes as lanes
import card_agent_store as store
from card_agent_process import OperationalFailure

cli = importlib.import_module("card-agent-lanes")
canary = importlib.import_module("card_agent_canary")
coordinator = importlib.import_module("card_agent_coordinator")
SCRIPTS = Path(__file__).resolve().parents[1]


class LaneParentFailureTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.database = self.root / "queue.sqlite"
        self.db = seed_database(self.database)
        self.addCleanup(self.db.close)
        for name in ("a", "b"):
            seed_job(self.db, name)
            lanes.create_lane(self.db, name, AUTHORITY, BASE, SOURCES)
            lanes.assign_jobs(self.db, name, 1, [name], AUTHORITY)
        lanes.pause_lane(self.db, "a", 1, "original foundation failure", AUTHORITY)
        with self.db:
            self.db.execute("UPDATE canary_runs SET config_json=?", (json.dumps({"workflow_commit": BASE}),))
        self.preserved = self.snapshot(("pipeline_lanes", "lane_jobs", "canary_runs", "jobs", "claims", "attempts", "candidates"))
        self.args = ["lanes", "run", str(self.database), "--authority", AUTHORITY, "--repo", str(self.root),
                     "--state-dir", str(self.root / "state"), "--slot-root", str(self.root / "slots"), "--ledger", str(self.root / "ledger")]

    def snapshot(self, tables):
        return {name: [tuple(row) for row in self.db.execute("SELECT * FROM " + name)] for name in tables}

    def control(self):
        return dict(self.db.execute("SELECT * FROM queue_control").fetchone())

    def events(self):
        return [json.loads(row[0]) for row in self.db.execute("SELECT payload_json FROM events WHERE event_type=?", (failure.EVENT,))]

    def assert_paused_and_preserved(self):
        self.assertEqual(self.control()["leasing_paused"], 1)
        self.assertEqual(self.control()["lease_authority"], AUTHORITY)
        self.assertEqual(self.snapshot(self.preserved), self.preserved)

    def test_exact_parent_failure_blocks_late_mac_claim_without_changing_lane_history(self):
        error = OperationalFailure("disk", ("validator",), "disk reserve exhausted")
        for _ in range(2):
            self.assertTrue(failure.pause_parent(self.database, AUTHORITY, error, failure_id="invocation", stage="run"))
        self.assert_paused_and_preserved()
        self.assertEqual(len(self.events()), 1)
        self.assertEqual(self.events()[0]["message"], str(error))
        self.assertEqual(self.events()[0]["kind"], "disk")
        self.assertIsNone(coordinator.claim_job(self.database, "late-mac-worker", None, 600, authority=AUTHORITY,
                                               job_ids=["b"], base_commit=BASE, lane_id="b", generation=1))
        self.assert_paused_and_preserved()

    def test_existing_operator_pause_reason_and_timestamp_are_preserved(self):
        store.set_leasing_paused(self.database, True, "operator: retain evidence before restart")
        before = self.control()
        failure.pause_parent(self.database, AUTHORITY, OSError("x" * 5000), failure_id="invocation", stage="run")
        self.assertEqual(self.control(), before)
        self.assertEqual(len(self.events()[0]["message"]), 2000)
        self.assertEqual(len(self.events()[0]["message_sha256"]), 64)
        self.assertTrue(self.events()[0]["already_paused"])

    def test_changed_authority_or_inactive_parent_is_untouched(self):
        for authority, status in (("replacement", "running"), (AUTHORITY, "completed")):
            with self.db:
                self.db.execute("UPDATE queue_control SET lease_authority=?", (authority,))
                self.db.execute("UPDATE canary_runs SET status=?", (status,))
            before = self.snapshot(("queue_control", "canary_runs", "events", "outbox"))
            self.assertFalse(failure.pause_parent(self.database, AUTHORITY, OSError("stale parent"), failure_id="invocation", stage="run"))
            self.assertEqual(self.snapshot(before), before)

    def test_pause_persistence_failure_keeps_the_original_exception(self):
        original = OperationalFailure("disk", (), "original failure")
        retained = failure.FailurePause(self.database, AUTHORITY)
        with mock.patch.object(failure, "pause_parent", side_effect=sqlite3.OperationalError("database is full")):
            retained.capture(original, "run")
        with self.assertRaises(OperationalFailure) as caught:
            retained.raise_if_failed()
        self.assertIs(caught.exception, original)
        self.assertTrue(any("Could not durably pause" in note for note in original.__notes__))

    def test_cleanup_failure_preserves_original_error_and_never_releases(self):
        original = OperationalFailure("disk", (), "original disk stop")
        runner = mock.Mock()
        runner.tick.side_effect = original
        with (mock.patch.object(sys, "argv", self.args), mock.patch.object(canary, "require_execution_checkout"),
              mock.patch.object(cli, "Parent", return_value=runner), mock.patch.object(cli, "process_pool") as pool):
            def cleanup(*args):
                self.assert_paused_and_preserved()
                raise OSError("process census unavailable")
            pool.return_value.__exit__.side_effect = cleanup
            with self.assertRaises(OperationalFailure) as caught:
                cli.main()
        self.assertIs(caught.exception, original)
        self.assertTrue(any("process census unavailable" in note for note in original.__notes__))
        runner.release_stopped.assert_not_called()
        self.assertEqual([event["stage"] for event in self.events()], ["run", "pool-stop"])

    def test_failed_admission_thread_close_prevents_release_after_pool_exit(self):
        runner = mock.Mock()
        runner.tick.side_effect = KeyboardInterrupt
        runner.close_claims.side_effect = OSError("admission thread did not stop")
        with (mock.patch.object(sys, "argv", self.args), mock.patch.object(canary, "require_execution_checkout"),
              mock.patch.object(cli, "Parent", return_value=runner), mock.patch.object(cli, "process_pool")):
            with self.assertRaises(KeyboardInterrupt):
                cli.main()
        self.assert_paused_and_preserved()
        runner.release_stopped.assert_not_called()

    def test_checkout_or_pool_start_failure_pauses_before_any_parent_starts(self):
        for stage in ("startup", "pool-start"):
            with self.db:
                self.db.execute("UPDATE queue_control SET leasing_paused=0,reason='' WHERE singleton=1")
            with (mock.patch.object(sys, "argv", self.args), mock.patch.object(canary, "require_execution_checkout") as checkout,
                  mock.patch.object(cli, "Parent") as parent, mock.patch.object(cli, "process_pool") as pool):
                if stage == "startup":
                    checkout.side_effect = ValueError("wrong executor")
                else:
                    pool.return_value.__enter__.side_effect = ValueError("pool unavailable")
                with self.assertRaises(ValueError):
                    cli.main()
                parent.assert_not_called()
            self.assert_paused_and_preserved()
            self.assertEqual(self.events()[-1]["stage"], stage)

    def test_lock_contention_does_not_pause_another_live_coordinator(self):
        before = self.snapshot(("queue_control", "events", "canary_runs"))
        with canary.canary_lock(self.database), mock.patch.object(sys, "argv", self.args):
            with self.assertRaisesRegex(ValueError, "another canary coordinator"):
                cli.main()
        self.assertEqual(self.snapshot(before), before)

    def subprocess_failure(self, mode):
        child = """
import json,signal,sqlite3,sys,time
from pathlib import Path
database,root=sys.argv[1:]; root=Path(root)
def stopped(*args):
    with sqlite3.connect(database) as db:
        paused=db.execute('SELECT leasing_paused FROM queue_control').fetchone()[0]
    (root/'cleanup.json').write_text(json.dumps({'paused':paused}))
    raise SystemExit(0)
signal.signal(signal.SIGTERM,stopped)
(root/'child-ready').touch()
while True: time.sleep(.01)
"""
        harness = """
import importlib,sqlite3,sys,time
from pathlib import Path
scripts,database,root,mode,child=sys.argv[1:]; root=Path(root); sys.path.insert(0,scripts)
cli=importlib.import_module('card-agent-lanes')
canary=importlib.import_module('card_agent_canary')
from card_agent_process import OperationalFailure
canary.require_execution_checkout=lambda *args,**kwargs: None
class Parent:
    def __init__(self,*args,**kwargs):
        self.child=args[6]((sys.executable,'-c',child,database,str(root)))
        deadline=time.monotonic()+5
        while not (root/'child-ready').exists():
            assert time.monotonic()<deadline,'fixture child did not start'
            time.sleep(.01)
        if mode=='constructor': raise OSError('constructor disk stop')
    def tick(self): raise OperationalFailure('disk',(), 'retained disk stop')
    def close_claims(self):
        with sqlite3.connect(database) as db:
            paused=db.execute('SELECT leasing_paused FROM queue_control').fetchone()[0]
        (root/'claims-closed').write_text(str(paused))
    def release_stopped(self):
        assert self.child.poll() is not None
        (root/'released').touch()
cli.Parent=Parent
sys.argv=['lanes','run',database,'--authority','parent','--repo',str(root),
          '--state-dir',str(root/'state'),'--slot-root',str(root/'slots'),'--ledger',str(root/'ledger')]
cli.main()
"""
        result = subprocess.run((sys.executable, "-c", harness, str(SCRIPTS), str(self.database), str(self.root), mode, child),
                                text=True, capture_output=True, timeout=20)
        self.assertNotEqual(result.returncode, 0)
        self.assertIn("disk stop", result.stderr)
        self.assertEqual(json.loads((self.root / "cleanup.json").read_text()), {"paused": 1})
        self.assert_paused_and_preserved()
        return result

    def test_real_process_group_observes_pause_before_runtime_cleanup(self):
        self.subprocess_failure("run")
        self.assertEqual((self.root / "claims-closed").read_text(), "1")
        self.assertTrue((self.root / "released").is_file())
        self.assertEqual(self.events()[0]["stage"], "run")

    def test_real_constructor_failure_pauses_before_its_child_is_stopped(self):
        self.subprocess_failure("constructor")
        self.assertFalse((self.root / "released").exists())
        self.assertEqual(self.events()[0]["stage"], "parent-start")


if __name__ == "__main__":
    unittest.main()
