from contextlib import closing
import json
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import card_agent_dashboard_repair as dashboard
import card_agent_repair_watch as watch
import card_agent_repair_watch_read as reader
import card_agent_repair_watch_store as store
import card_agent_fleet_resources as fleet
import card_agent_store as legacy_store
from card_agent_fixtures import OPTIMISTIC_RESOURCES as fixtures


class CapacityWaitTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.db = store.connect(self.root/'repair.sqlite')
        self.addCleanup(self.db.close)
        self.scope = 'optimistic:packet:one'
        self.failure = {'scope': self.scope, 'reason': 'staging packet queued'}
        self.wait = {'stage': 'editor', 'reason': 'waiting for shared capacity: model'}

    def observe(self, waiting=True):
        snapshot = {'failures': [self.failure], 'progress': {self.scope: []},
                    'capacity_waits': {self.scope: self.wait} if waiting else {}}
        with self.db:
            store.observe(self.db, snapshot)
        return snapshot

    def test_waits_preserve_identity_attempts_and_never_resolve_work(self):
        self.observe(False)
        with self.db:
            turn = store.begin(self.db, store.pending(self.db), self.root/'turns'/'one')
            store.finish(self.db, turn, cooldown=0)
        before = dict(self.db.execute('SELECT * FROM incidents').fetchone())
        for _ in range(5):
            self.observe()
            self.assertEqual(store.pending(self.db), [])
        after = dict(self.db.execute('SELECT * FROM incidents').fetchone())
        for key in ('id', 'tries', 'baseline', 'status', 'next_try', 'resolution'):
            self.assertEqual(before[key], after[key])
        self.observe(False)
        self.assertEqual(len(store.pending(self.db)), 1)
        self.assertEqual(store.pending(self.db)[0]['status'], 'verifying')
        self.assertEqual(store.pending(self.db)[0]['tries'], 1)

    def test_waiting_prefix_does_not_starve_repairable_incidents(self):
        failures = [{'scope': 'optimistic:packet:'+str(i), 'reason': 'staging packet queued'} for i in range(9)]
        urgent = {'scope': 'optimistic:resource:retained', 'reason': 'cleanup proof required'}
        with self.db:
            store.observe(self.db, {'failures': failures+[urgent], 'progress': {},
                'capacity_waits': {item['scope']: self.wait for item in failures}})
        self.assertEqual([row['scope'] for row in store.pending(self.db)], [urgent['scope']])

    def test_waiting_work_never_starts_a_turn_or_acquires_supervisor_slot(self):
        self.observe()
        with patch.object(watch.fleet, 'acquire', side_effect=AssertionError('must not spend model slot')):
            watch.run_turn(self.db, {}, self.root, -1)
        self.assertEqual(self.db.execute('SELECT COUNT(*) FROM turns').fetchone()[0], 0)

    def test_release_transport_retries_even_when_all_incidents_wait(self):
        self.observe()
        with patch.object(watch.fleet, 'retry_release') as release, \
                patch.object(watch.fleet, 'acquire', side_effect=AssertionError('do not acquire')):
            watch.run_turn(self.db, {}, self.root, -1)
        release.assert_called_once_with(self.db, {})
        self.assertEqual(self.db.execute('SELECT COUNT(*) FROM turns').fetchone()[0], 0)

    def test_waits_are_visible_in_status_and_dashboard(self):
        self.observe()
        self.assertEqual(store.status(self.db)['capacity_waits'][self.scope], self.wait)
        shown = dashboard.read(self.root)
        self.assertEqual(shown['status'], 'waiting for shared stage capacity')
        self.assertEqual(shown['capacity_waits'][self.scope], self.wait)
        self.assertEqual(shown['incidents'][0]['tries'], 0)

    def test_resource_requirements_include_prospective_supervisor(self):
        staged = {'packets': [{'id': 'one', 'status': 'queued'},
                              {'id': 'review-packet', 'status': 'candidate'}],
                  'batches': [{'id': 'validation', 'status': 'review-required'},
                              {'id': 'review', 'status': 'awaiting-review'},
                              {'id': 'repair', 'status': 'validation-failed'}]}
        capacity = {'usage': {'model': 0, 'astra': 0, 'validator': 0, 'integration': 1},
                    'limits': {'model': 1, 'astra': 3, 'validator': 2, 'integration': 1}, 'paused': False}
        waits = reader.capacity_waits(staged, capacity, {'one': 'astra-implement'})
        self.assertEqual(waits[self.scope]['requested_with_supervisor'], {'model': 2, 'astra': 2})
        self.assertEqual(waits['optimistic:packet:review-packet']['stage'], 'packet-review')
        self.assertEqual(waits['optimistic:packet:review-packet']['requested_with_supervisor'],
                         {'model': 2, 'astra': 2})
        self.assertIn('optimistic:batch:validation', waits)
        self.assertIn('optimistic:batch:review', waits)
        self.assertNotIn('optimistic:batch:repair', waits)
        capacity['limits']['model'] = 12
        capacity['usage']['integration'] = 0
        self.assertEqual(reader.capacity_waits(staged, capacity, {}), {})

    def test_failed_capacity_probe_preserves_waits_and_incidents(self):
        snapshot = self.observe()
        with patch.object(watch, 'probe', side_effect=ValueError('capacity module differs from exact executor pin')):
            watch.poll(self.db, {}, self.root)
        self.assertEqual(store.setting(self.db, 'last_snapshot'), snapshot)
        self.assertIn('exact executor pin', store.setting(self.db, 'poll_error'))
        self.assertEqual(store.pending(self.db), [])

    def test_prior_stage_owner_waits_even_with_free_capacity(self):
        staged = {'packets': [{'id': 'one', 'status': 'queued'}], 'batches': [],
                  'config': {'database': str(self.root/'staging.sqlite')}}
        capacity = {'usage': {'model': 1, 'astra': 0, 'validator': 0, 'integration': 0},
                    'limits': {'model': 12, 'astra': 3, 'validator': 2, 'integration': 1}, 'paused': False,
                    'active': [{'token': 'held-token', 'owner_stage':
                                'optimistic-editor:'+str((self.root/'staging.sqlite').resolve())+':one'}]}
        waits = reader.capacity_waits(staged, capacity, {})
        self.assertEqual(waits[self.scope]['retained_tokens'], ['held-token'])
        self.assertIn('prior stage owner cleanup', waits[self.scope]['reason'])
        failure = {'scope': 'optimistic:resource:held-token', 'reason': 'retained cleanup'}
        with self.db:
            store.observe(self.db, {'failures': [self.failure, failure], 'progress': {}, 'capacity_waits': waits})
        self.assertEqual([row['scope'] for row in store.pending(self.db)], [failure['scope']])


class PinnedCapacityProbeTests(unittest.TestCase):
    setUp = fixtures.OptimisticResourceTests.setUp
    git = fixtures.OptimisticResourceTests.git
    job = fixtures.OptimisticResourceTests.job

    def config(self):
        repo = Path(reader.__file__).resolve().parents[1]
        pin = subprocess.check_output(['git', '-C', str(repo), 'rev-parse', 'HEAD'], text=True).strip()
        return {'worktree': str(repo), 'executor_commit': pin}

    def test_exact_core_reads_capacity_without_database_changes(self):
        before = self.legacy.read_bytes()
        snapshot = reader.fleet_snapshot(self.legacy, self.config())
        self.assertEqual(snapshot['limits']['model'], 1)
        self.assertEqual(snapshot['usage']['model'], 0)
        self.assertEqual(self.legacy.read_bytes(), before)

    def test_wrong_pin_or_modified_source_fails_before_import(self):
        config = self.config()
        with self.assertRaisesRegex(ValueError, 'configured pin'):
            reader.fleet_snapshot(self.legacy, {**config, 'executor_commit': '0'*40})
        with patch.object(Path, 'read_bytes', return_value=b'changed'), \
                patch.object(reader.importlib.util, 'module_from_spec', side_effect=AssertionError('do not import')):
            with self.assertRaisesRegex(ValueError, 'exact executor pin'):
                reader.fleet_snapshot(self.legacy, config)

    def test_committed_timeout_reservation_is_not_counted_twice(self):
        token = 'repair-timeout'
        state = str(self.root.resolve())
        owner = {'stage': 'repair-supervisor:'+state, 'attempt': token, 'executor': 'pin', 'host': 'local'}
        with closing(legacy_store.connect(self.legacy)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            # Three workers: two shared model slots beside the integrator's own.
            db.execute("UPDATE canary_runs SET config_json='{\"workers\":3}'")
            fleet.reserve(db, token, owner, {'model': 1, 'astra': 1}, authority='authority')
        staged = {'packets': [{'id': 'one', 'status': 'queued'}], 'batches': []}
        config = self.config()
        self.assertTrue(reader.capacity_waits(staged, reader.fleet_snapshot(self.legacy, config), {}))
        intent = {'token': token, 'owner': owner, 'state': state}
        capacity = reader.fleet_snapshot(self.legacy, config, intent)
        self.assertTrue(capacity['supervisor_reserved'])
        self.assertEqual(reader.capacity_waits(staged, capacity, {}), {})
        for changed in ({**intent, 'owner': {**owner, 'host': 'different'}},
                        {**intent, 'state': '/different-supervisor'}):
            with self.assertRaises(ValueError):
                reader.fleet_snapshot(self.legacy, config, changed)
        absent = {**intent, 'token': 'missing', 'owner': {**owner, 'attempt': 'missing'}}
        self.assertFalse(reader.fleet_snapshot(self.legacy, config, absent)['supervisor_reserved'])


if __name__ == '__main__':
    unittest.main()
