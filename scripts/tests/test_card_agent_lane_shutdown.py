"""Stopped child ownership and paused dispatch retain exact queue identities."""

from contextlib import closing
import importlib
import threading
import unittest
from unittest import mock

import test_card_agent_lane_launcher as launcher
import test_card_agent_lane_validation as validation
import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_workset_dispatch as dispatch
from card_agent_lane_runner import Parent
from card_agent_process import OperationalFailure


class LaneValidatorShutdownTests(unittest.TestCase):
    def setUp(self):
        self.fixture = validation.LaneValidationTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.root = self.fixture.database, self.fixture.root
        self.fixture.candidate("a")
        self.fixture.candidate("b")
        self.parent = Parent(self.db, validation.AUTHORITY, self.root, self.root / "state", self.root / "slots",
                             self.root / "ledger", launcher.Child)
        self.parent.launch_validators()
        self.owned = self.parent.validators[1]
        self.identity = self.fixture.claim("a", self.owned["worker"])
        self.peer = self.fixture.claim("b", "external-validator")

    def release_command(self, command, **kwargs):
        args = validation.coordinator.argument_parser().parse_args(command[2:])
        self.assertEqual(args.command, "release")
        self.assertTrue(args.validation)
        self.assertEqual(args.validation_id, self.identity)
        validation.coordinator.release_lease(args.database, args.job_id, args.worker,
                                            validation=True, validation_id=args.validation_id)

    def test_orphaned_validator_releases_only_exact_receipt_after_pool_quiescence(self):
        self.parent.poll_children()
        self.assertEqual(self.owned["validation"]["validation_id"], self.identity)
        with closing(store.connect(self.db)) as db:
            peer_before = tuple(db.execute("SELECT * FROM validations WHERE id=?", (self.peer,)).fetchone())
            original = db.execute("SELECT candidate_json FROM jobs WHERE id='a'").fetchone()[0]
        self.owned["child"].code = 0
        with mock.patch("subprocess.run") as release:
            with self.assertRaises(OperationalFailure):
                self.parent.poll_children()
            release.assert_not_called()  # Leader exit is not process-tree quiescence.
        with mock.patch("subprocess.run", side_effect=self.release_command) as release:
            self.parent.release_stopped()  # The trusted pool has now stopped.
            self.assertEqual(release.call_count, 1)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT status FROM jobs WHERE id='a'").fetchone()[0], "candidate-unverified")
            self.assertEqual(db.execute("SELECT status FROM validations WHERE id=?", (self.identity,)).fetchone()[0], "released")
            self.assertEqual(tuple(db.execute("SELECT * FROM validations WHERE id=?", (self.peer,)).fetchone()), peer_before)
            self.assertEqual(db.execute("SELECT candidate_json FROM jobs WHERE id='a'").fetchone()[0], original)
        # A restarted parent sees the candidate immediately; no expiry-triggering claim is needed.
        restarted = Parent(self.db, validation.AUTHORITY, self.root, self.root / "new-state", self.root / "slots",
                           self.root / "ledger", launcher.Child)
        restarted.launch_validators()
        self.assertTrue(restarted.validators)
        self.assertNotEqual(restarted.validators[1]["worker"], self.owned["worker"])

    def test_active_validator_is_found_even_if_shutdown_precedes_first_poll(self):
        self.assertIsNone(self.owned["validation"])
        with mock.patch("subprocess.run", side_effect=self.release_command) as release:
            self.parent.release_stopped()
            self.assertEqual(release.call_count, 1)

    def test_collected_validator_is_not_released_during_shutdown(self):
        self.parent.poll_children()
        validation.coordinator.finish_validation(self.db, "a", self.owned["worker"], self.fixture.report(),
                                                validation_id=self.identity)
        before = self.fixture.snapshot()
        self.owned["child"].code = 0
        self.parent.poll_children()
        with mock.patch("subprocess.run") as release:
            self.parent.release_stopped()
            release.assert_not_called()
        self.assertEqual(self.fixture.snapshot(), before)

    def test_exact_release_rejects_omitted_foreign_and_reused_id_without_mutation(self):
        for identity in (None, self.peer):
            before = self.fixture.snapshot()
            with self.assertRaises(ValueError):
                validation.coordinator.release_lease(self.db, "a", self.owned["worker"], validation=True, validation_id=identity)
            self.assertEqual(self.fixture.snapshot(), before)
        validation.coordinator.release_lease(self.db, "a", self.owned["worker"], validation=True, validation_id=self.identity)
        newer = self.fixture.claim("a", self.owned["worker"])
        before = self.fixture.snapshot()
        with self.assertRaises(ValueError):
            validation.coordinator.release_lease(self.db, "a", self.owned["worker"], validation=True, validation_id=self.identity)
        self.assertNotEqual(newer, self.identity)
        self.assertEqual(self.fixture.snapshot(), before)

    def test_expired_identity_can_release_after_stop_but_cannot_deliver(self):
        lanes.pause_lane(self.fixture.db, "a", 1, "stop lane admission", validation.AUTHORITY)
        with self.fixture.db:
            self.fixture.db.execute("UPDATE jobs SET validation_lease_expires_at='2000-01-01T00:00:00+00:00' WHERE id='a'")
            self.fixture.db.execute("UPDATE validations SET lease_expires_at='2000-01-01T00:00:00+00:00' WHERE id=?", (self.identity,))
        with self.assertRaises(ValueError):
            self.fixture.renew("a", self.identity, self.owned["worker"])
        validation.coordinator.release_lease(self.db, "a", self.owned["worker"], validation=True, validation_id=self.identity)
        self.assertEqual(self.fixture.db.execute("SELECT status FROM jobs WHERE id='a'").fetchone()[0], "candidate-unverified")

    def test_changed_lane_receipt_cannot_be_released(self):
        with self.fixture.db:
            self.fixture.db.execute("UPDATE events SET payload_json='{}' WHERE entity_id=? AND event_type='validation-leased'",
                                    (self.identity,))
        before = self.fixture.snapshot()
        with self.assertRaisesRegex(ValueError, "another lane generation"):
            validation.coordinator.release_lease(self.db, "a", self.owned["worker"], validation=True,
                                                validation_id=self.identity)
        self.assertEqual(self.fixture.snapshot(), before)

    def test_release_failure_rolls_back_both_job_and_validation(self):
        before = self.fixture.snapshot()
        original = store.record_event
        def fail_final(db, entity, entity_id, kind, payload, **kwargs):
            if entity == "job" and kind == "validation-lease-released":
                raise ValueError("retention failed")
            return original(db, entity, entity_id, kind, payload, **kwargs)
        with mock.patch.object(store, "record_event", side_effect=fail_final), self.assertRaises(ValueError):
            validation.coordinator.release_lease(self.db, "a", self.owned["worker"], validation=True, validation_id=self.identity)
        self.assertEqual(self.fixture.snapshot(), before)


class LanePoolCleanupTests(unittest.TestCase):
    def test_failed_pool_quiescence_never_releases_parent_ownership(self):
        cli = importlib.import_module("card-agent-lanes")
        canary = importlib.import_module("card_agent_canary")
        runner = mock.Mock()
        runner.tick.side_effect = KeyboardInterrupt
        args = ["card-agent-lanes.py", "run", "queue.sqlite", "--authority", "parent",
                "--repo", "/executor", "--state-dir", "state", "--slot-root", "slots", "--ledger", "ledger"]
        with (mock.patch("sys.argv", args), mock.patch.object(cli.store, "connect"),
              mock.patch.object(cli.lanes, "_parent", return_value={"initial_base": "a" * 40,
                  "config_json": '{"workflow_commit":"executor"}'}),
              mock.patch.object(canary, "canary_lock"), mock.patch.object(canary, "require_execution_checkout"),
              mock.patch.object(cli, "Parent", return_value=runner), mock.patch.object(cli, "process_pool") as pool):
            pool.return_value.__exit__.side_effect = OperationalFailure("cleanup", (), "process group remains live")
            with self.assertRaises(KeyboardInterrupt) as stopped:
                cli.main()
        self.assertTrue(any("process group remains live" in note for note in stopped.exception.__notes__))
        runner.close_claims.assert_called_once()
        runner.release_stopped.assert_not_called()


class LaneDispatchResumeTests(unittest.TestCase):
    def test_unpaused_cycle_error_remains_visible(self):
        fixture = launcher.fixtures.LaneIntakeTests()
        fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        with mock.patch.object(dispatch, "cycle", side_effect=ValueError("invalid retained admission receipt")):
            pump = dispatch.Dispatcher(fixture.db, None, fixture.base, fixture.root / "state", 2,
                fixture.owner, fixture.repo, launcher.Child, lane_id="a", generation=1,
                launch_workers=False, resume=True)
            try:
                pump.thread.join(5)
                self.assertFalse(pump.thread.is_alive())
                with self.assertRaisesRegex(ValueError, "invalid retained admission receipt"):
                    pump.tick()
            finally:
                pump.close_claims()

    def test_pause_inside_cycle_keeps_same_dispatcher_alive_for_resume(self):
        fixture = launcher.fixtures.LaneIntakeTests()
        fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        paused, resumed = threading.Event(), threading.Event()
        calls = []
        original_state = dispatch.Dispatcher.dispatch_state
        def observed_state(pump):
            value = original_state(pump)
            if value[1]:
                paused.set()  # The error handler retained this paused snapshot.
            return value
        def cycle(*args, **kwargs):
            calls.append(kwargs)
            if len(calls) == 1:
                with closing(store.connect(fixture.db)) as db:
                    lanes.pause_lane(db, "a", 1, "pause at admission boundary", fixture.owner)
                raise ValueError("lane is paused or parked")
            resumed.set()
            return {"status": "admission-closed"}
        with mock.patch.object(dispatch, "cycle", side_effect=cycle), \
             mock.patch.object(dispatch.Dispatcher, "dispatch_state", observed_state):
            pump = dispatch.Dispatcher(fixture.db, None, fixture.base, fixture.root / "state", 2,
                fixture.owner, fixture.repo, launcher.Child, lane_id="a", generation=1,
                launch_workers=False, resume=True)
            try:
                self.assertTrue(paused.wait(5))
                self.assertTrue(pump.thread.is_alive())
                event = pump.event
                with closing(store.connect(fixture.db)) as db:
                    lanes.resume_lane(db, "a", 1, fixture.owner)
                self.assertTrue(resumed.wait(5))
                self.assertEqual(pump.event, event)
                self.assertFalse(pump.closed)
                self.assertIsNone(pump.error)
            finally:
                pump.close_claims()
        with closing(store.connect(fixture.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='workset-dispatch-started'").fetchone()[0], 1)


if __name__ == "__main__":
    unittest.main()
