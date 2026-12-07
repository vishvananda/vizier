import json
from pathlib import Path
import platform
import tempfile
import unittest
from unittest import mock

import card_agent_dashboard_integrator as dashboard


class IntegratorProjectionTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.round = self.root / 'batches' / ('a' * 24) / 'round-1'
        self.round.mkdir(parents=True)
        self.path = self.round / 'turn-resource.json'
        intent = {'host': platform.node(), 'model': 'gpt-6-astra',
                  'token': 'private-token', 'request': {'batch': 'a' * 24, 'round': 1,
                  'manifest': {'packets': [{'job': {'cards': [{'name': 'One'}, {'name': 'Two'}]}}]}}}
        self.record = {'phase': 'running', 'intent': intent, 'resource': {'intent': intent},
                       'owner_process': {'host': platform.node(), 'boot': 'current-boot', 'pid': 123}}
        (self.round / 'worker-config.json').write_text(json.dumps({'model': 'gpt-6-astra',
            'effort': 'xhigh', 'remote_repo': '/private/repository'}))
        self.save()
        for name, result in [('boot_identity', 'current-boot'), ('owner_alive', True)]:
            patch = mock.patch.object(dashboard, name, return_value=result)
            patch.start()
            self.addCleanup(patch.stop)

    def save(self):
        self.path.write_text(json.dumps(self.record))

    def test_live_turn_exposes_model_and_batch_without_private_payloads(self):
        attempt = self.round / 'attempt-1'
        attempt.mkdir()
        (attempt / 'agent.log').write_text('private transcript')
        result = dashboard.read(self.root)
        self.assertEqual(result['status'], 'running')
        row, = result['executions']
        self.assertEqual((row['model'], row['effort'], row['batch']), ('gpt-6-astra', 'xhigh', 'a' * 24))
        self.assertEqual(row['subject'], 'Card integration · 2 cards')
        self.assertIsNotNone(row['activity_at'])
        self.assertNotIn('private', json.dumps(result))
        self.assertNotIn('manifest', json.dumps(result))

    def test_a_round_in_its_pre_turn_checks_is_live_without_a_worker_config(self):
        # The worker writes worker-config.json when the model turn starts; the narrow gate and preflight run
        # before that with the record already `running`, and the dashboard showed "unavailable" for the
        # whole pre-turn stage (2026-10-11 20:41).
        (self.round / 'worker-config.json').unlink()
        result = dashboard.read(self.root)
        self.assertEqual(result['status'], 'running')
        self.assertEqual(result['unavailable_records'], 0)
        [row] = result['executions']
        self.assertEqual((row['effort'], row['stage'], row['model']), (None, 'Pre-turn checks · round 1', 'gpt-6-astra'))

    def test_released_dead_and_previous_boot_owners_are_not_live(self):
        self.record['phase'] = 'released'
        self.save()
        self.assertEqual(dashboard.read(self.root)['executions'], [])
        self.record['phase'] = 'running'
        self.save()
        with mock.patch.object(dashboard, 'owner_alive', return_value=False):
            self.assertEqual(dashboard.read(self.root)['executions'], [])
        self.record['owner_process']['boot'] = 'previous-boot'
        self.save()
        self.assertEqual(dashboard.read(self.root)['executions'], [])

    def test_a_boot_probe_timeout_reads_as_unavailable_and_is_logged(self):
        import io
        import subprocess
        with mock.patch.object(dashboard, 'boot_identity', side_effect=subprocess.TimeoutExpired('sysctl', 2)), \
                mock.patch.object(dashboard.sys, 'stderr', io.StringIO()) as errors:
            result = dashboard.read(self.root)
        self.assertEqual((result['status'], result['executions']), ('unavailable', []))
        self.assertEqual(result['unavailable_records'], 1)
        line, = errors.getvalue().splitlines()
        self.assertIn('kern.boottime', line)
        self.assertIn('TimeoutExpired', line)

    def test_incomplete_old_record_does_not_hide_the_live_turn(self):
        older = self.round.parent / 'round-2'
        older.mkdir()
        (older / 'turn-resource.json').write_text('{')
        result = dashboard.read(self.root)
        self.assertEqual(result['status'], 'running')
        self.assertEqual(len(result['executions']), 1)
        self.assertEqual(result['unavailable_records'], 1)

    def test_unconfigured_or_missing_state(self):
        self.assertEqual(dashboard.read(None)['status'], 'not configured')
        self.assertEqual(dashboard.read(self.root / 'missing')['status'], 'unavailable')


class RemoteIntegratorTests(unittest.TestCase):
    ROW = {'id': 'integrator-' + 'a' * 24 + '-1', 'kind': 'staging-integrator', 'route': 'staging',
           'role': 'integrator', 'worker': 'staging-host', 'model': 'claude-opus-5', 'effort': 'high',
           'subject': 'Card integration · 8 cards', 'stage': 'Integrating · round 1', 'batch': 'a' * 24,
           'started_at': '2026-09-18T17:00:00+00:00', 'activity_at': None}

    def remote(self, stdout=None, error=None):
        reader = dashboard.RemoteIntegrator('ralph', '/executor', '/state', 15)
        run = mock.Mock(side_effect=error) if error else mock.Mock(return_value=mock.Mock(stdout=stdout))
        with mock.patch.object(dashboard.subprocess, 'run', run):
            return reader.get(), run

    def test_a_worker_on_the_staging_host_is_read_there_and_projected(self):
        value, run = self.remote(json.dumps({'status': 'running', 'unavailable_records': 0,
                                             'executions': [{**self.ROW, 'private': 'dropped'}]}))
        # The row names the placement host it was read from, as every other staging worker does,
        # not the kernel hostname the worker recorded.
        self.assertEqual(value['executions'], [{**self.ROW, 'worker': 'ralph'}])
        argv = run.call_args.args[0]
        self.assertEqual(argv[:5] + argv[5:6], ['ssh', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=5', 'ralph'])
        self.assertIn('/executor/scripts', argv[-1])
        self.assertIn('/state', argv[-1])

    def test_an_unreachable_host_or_an_unbounded_row_reads_as_unavailable(self):
        for stdout, error in ((None, dashboard.subprocess.TimeoutExpired('ssh', 15)), ('not json', None),
                              (json.dumps({'status': 'running', 'executions': [{**self.ROW, 'model': 'x' * 301}]}), None)):
            with self.subTest(stdout=stdout):
                value, _ = self.remote(stdout, error)
                self.assertEqual(value, {'status': 'unavailable', 'executions': []})

    def test_one_view_covers_both_hosts(self):
        idle = {'status': 'idle', 'executions': [], 'unavailable_records': 0}
        running = {'status': 'running', 'executions': [self.ROW], 'unavailable_records': 0}
        self.assertEqual(dashboard.with_remote(idle, running)['status'], 'running')
        self.assertEqual(dashboard.with_remote(idle, running)['executions'], [self.ROW])
        self.assertEqual(dashboard.with_remote(idle, idle)['status'], 'idle')
        self.assertEqual(dashboard.with_remote(idle, {'status': 'unavailable', 'executions': []})['status'],
                         'unavailable')
        # Folded over ralph's and alpha's readers, one host's turn shows whichever host it is on.
        folded = dashboard.with_remote(dashboard.with_remote(idle, idle), {**running, 'executions': [
            {**self.ROW, 'worker': 'alpha'}]})
        self.assertEqual((folded['status'], [row['worker'] for row in folded['executions']]), ('running', ['alpha']))


if __name__ == '__main__':
    unittest.main()
