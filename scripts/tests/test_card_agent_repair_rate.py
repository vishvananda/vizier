from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import card_agent_dashboard_repair as dashboard
import card_agent_repair_rate as rate
import card_agent_repair_watch as watch
import card_agent_repair_watch_store as store


class RateTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.db = store.connect(self.root/'repair.sqlite')
        self.addCleanup(self.db.close)

    def turn(self, started):
        with self.db:
            self.db.execute("INSERT INTO turns(started,finished,status,incidents,directory) VALUES(?,?,'finished','[]',?)",
                            (started, started+1, str(self.root/'turns'/'test')))

    def test_default_and_explicit_bounded_policy(self):
        self.assertEqual(rate.limit({}), 6)
        self.assertEqual(rate.limit({'max_turns_per_hour': 12}), 12)
        for value in (0, 25, True, 1.5, '12', None):
            with self.assertRaises(ValueError): rate.limit({'max_turns_per_hour': value})

    def test_lowered_limit_uses_correct_expiration(self):
        for started in (2000, 2100, 2200): self.turn(started)
        self.assertEqual(rate.wait(self.db, {'max_turns_per_hour': 2}, 5000),
                         {'limit': 2, 'recent_turns': 3, 'retry_at': 5700})
        self.assertIsNone(rate.wait(self.db, {'max_turns_per_hour': 2}, 5700))
        self.assertEqual(self.db.execute('SELECT COUNT(*) FROM turns').fetchone()[0], 3)

    def test_wait_is_visible_without_spending_attempt_or_resource(self):
        self.turn(4000)
        with self.db:
            store.observe(self.db, {'observed_at': 5000, 'failures': [{'scope':'lane:B','reason':'repair'}],
                                   'progress': {'lane:B': []}})
        with patch.dict(watch.os.environ, {
                'VIZIER_OPENAI_CAPACITY_HOLD': str(self.root/'openai-hold.json')}), \
                patch.object(rate.time, 'time', return_value=5000), \
                patch.object(watch.fleet, 'retry_release') as release, \
                patch.object(watch.fleet, 'acquire') as acquire, \
                patch.object(watch.subprocess, 'Popen') as spawn:
            watch.run_turn(self.db, {'max_turns_per_hour': 1}, self.root, 0)
        release.assert_called_once()
        acquire.assert_not_called()
        spawn.assert_not_called()
        saved = store.status(self.db)
        self.assertEqual(saved['incidents'][0]['tries'], 0)
        self.assertEqual(saved['rate_wait']['retry_at'], 7600)
        with self.db:
            store.set_setting(self.db, 'last_poll', 5000)
            store.set_setting(self.db, 'continuation_allowances', {saved['incidents'][0]['id']: 5})
        with patch.object(dashboard.time, 'time', return_value=5000):
            public = dashboard.read(self.root)
        self.assertEqual(public['status'], 'waiting for hourly turn limit')
        self.assertEqual(public['incidents'][0]['limit'], 5)
        self.assertEqual(public['rate_wait'], saved['rate_wait'])

    def test_no_pending_work_clears_stale_wait(self):
        with self.db: store.set_setting(self.db, 'rate_wait', {'retry_at': 7600})
        with patch.object(watch.fleet, 'retry_release'):
            watch.run_turn(self.db, {}, self.root, 0)
        self.assertIsNone(store.status(self.db)['rate_wait'])

    def test_release_failure_replaces_stale_rate_wait(self):
        with self.db: store.set_setting(self.db, 'rate_wait', {'retry_at': 7600})
        with patch.object(watch.fleet, 'retry_release', side_effect=OSError('transport unavailable')):
            watch.run_turn(self.db, {}, self.root, 0)
        self.assertIsNone(store.status(self.db)['rate_wait'])
        self.assertIn('transport unavailable', store.status(self.db)['fleet_wait'])
