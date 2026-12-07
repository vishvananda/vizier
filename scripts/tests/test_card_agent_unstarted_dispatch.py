"""A worker that dies before registering must not cost its slot forever.

`worker()` closed its dispatch only on an explicit refusal. Any other failure
before registration left an intent with no `started` event, and no checked path
can reach that: `binding()` refuses a pre-registration launch on purpose,
because recovery is built from a registration. The launch then counts against
max_workers and pins the lane at repair-required for the life of the state
directory -- the code's own comment says exactly that about the refusal case.

On 2026-09-19 a review worker for ice-cap-ad473fc1 died 11s in with
`sqlite3.OperationalError: database is locked` at its `BEGIN IMMEDIATE`, and the
driver reported `status: repair-required` with `held_count: 0` because
`recover_failed` skipped it for having no registration.
"""

from pathlib import Path
import sqlite3
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_optimistic_dispatch as dispatch


class CloseUnstartedTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.intent = {'token': 't', 'job_id': 'ice-cap-test', 'directory': str(self.root),
                       'launch_mode': 'systemd-user', 'unit': 'vizier-test.service'}

    def test_a_close_failure_never_replaces_the_reason_the_worker_stopped(self):
        with patch.object(dispatch, 'record', side_effect=sqlite3.OperationalError('database is locked')), \
                patch.object(dispatch, 'process_identity', return_value={'pid': 1}):
            self.assertIsNone(dispatch.close_unstarted('/db', 't', self.intent, 'boom'))

    def test_a_close_records_recovered_then_completed(self):
        calls = []
        with patch.object(dispatch, 'record', side_effect=lambda db, kind, value: calls.append(kind)), \
                patch.object(dispatch, 'process_identity', return_value={'pid': 1}):
            result = dispatch.close_unstarted('/db', 't', self.intent, 'boom')
        self.assertEqual(calls, ['recovered', 'completed'])
        self.assertEqual(result['refused'], 'boom')
        self.assertEqual(result['job_id'], 'ice-cap-test')


class CloseUnregisteredTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.intent = {'token': 't', 'job_id': 'ice-cap-test', 'directory': str(self.root),
                       'launch_mode': 'systemd-user', 'unit': 'vizier-test.service'}

    def close(self, active='failed', current=None, closed=None):
        state = {'ActiveState': active, 'SubState': active}
        launches = {'t': {'intent': self.intent}} if current is None else current
        with patch.object(dispatch.systemd, 'properties', return_value=state), \
                patch.object(dispatch.staging, 'connect'), \
                patch.object(dispatch, 'launches', return_value=launches), \
                patch.object(dispatch, 'close_unstarted',
                             side_effect=lambda *a, **k: (closed.append(a[3]) if closed is not None else None) or {'ok': 1}):
            return dispatch.close_unregistered('/db', 't', self.intent)

    def test_a_failed_unit_with_a_free_lock_is_closed(self):
        reasons = []
        self.assertIsNotNone(self.close(closed=reasons))
        self.assertIn('never registered', reasons[0])

    def test_an_active_unit_is_left_alone(self):
        self.assertIsNone(self.close(active='active'))

    def test_a_held_worker_lock_is_left_alone(self):
        from card_agent_process import flock
        with flock(self.root / 'worker.lock', blocking=False):
            self.assertIsNone(self.close())

    def test_a_launch_that_registered_meanwhile_is_left_alone(self):
        registered = {'t': {'intent': self.intent, 'started': {'token': 't'}}}
        self.assertIsNone(self.close(current=registered))

    def test_a_direct_launch_without_a_unit_is_left_alone(self):
        self.intent = {**self.intent, 'launch_mode': 'direct', 'unit': None}
        self.assertIsNone(self.close())


class DriverRecoversUnregisteredTests(unittest.TestCase):
    def test_the_driver_tries_to_close_a_pre_registration_launch(self):
        import card_agent_optimistic_driver as driver

        source = Path(driver.__file__).read_text()
        start = source.index("for token, value in launches.items():")
        block = source[start:start + 1200]
        self.assertIn("if 'started' not in value:", block)
        self.assertIn("dispatch.close_unregistered(database, token, value['intent'])", block)
        # A registered launch still needs its own failure marker before recovery.
        self.assertIn("if 'failed' not in value:", block)


if __name__ == '__main__':
    unittest.main()
