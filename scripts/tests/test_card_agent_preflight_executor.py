"""The model invokes checks; only observed successful execution is signed."""

import json
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import card_agent_preflight_executor as executor
from card_agent_process import bounded_run, observe_groups


class ExecutorTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        self.runner = executor.Executor({}, {}, self.root, self.root, 'integrator-' + 'a' * 32, b'private fixture')

    def test_model_can_only_run_checks_and_worker_journal_retains_processes(self):
        def check(*args, **options):
            bounded_run([sys.executable, '-c', 'pass'], check=True, timeout=10)
            return {'status': 'passed', 'directory': str(self.root), 'report': args[3]}
        with observe_groups() as worker_groups, patch.object(executor.preflight, 'full', side_effect=check), \
                patch.object(executor.bundle, 'create', return_value={'proof': 'retained'}) as create:
            with executor.serve(self.runner) as endpoint:
                self.assertNotIn('private fixture', json.dumps(endpoint))
                value = executor.call(endpoint, {'target': 'checked commit'})
                self.assertEqual(value['status'], 'passed')
                self.assertEqual(create.call_count, 1)
                groups = create.call_args.args[6]
                self.assertEqual(len(groups), 1)
                self.assertTrue(groups[0]['stopped'])
                with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as connection:
                    connection.connect(endpoint['socket'])
                    connection.sendall(json.dumps({'token': endpoint['token'], 'report': {},
                                                   'sign': {'status': 'passed'}}).encode() + b'\n')
                    with connection.makefile('rb') as stream:
                        self.assertIn('error', json.loads(stream.readline()))
                self.assertEqual(create.call_count, 1)
        self.assertEqual(len(worker_groups), 1)
        self.assertTrue(worker_groups[0]['stopped'])

    def test_a_failed_attempts_owned_groups_stay_with_the_turn_for_the_stage_a_later_attempt_adopts(self):
        outcomes = iter(('failed', 'passed'))
        offered = []   # the census each attempt may adopt retained normalization stages from
        def check(*args, **options):
            offered.append(options['owned_groups'])
            bounded_run([sys.executable, '-c', 'pass'], check=True, timeout=10)
            return {'status': next(outcomes), 'directory': str(self.root), 'report': args[3]}
        with patch.object(executor.preflight, 'full', side_effect=check), \
                patch.object(executor.bundle, 'create', return_value={'proof': 'retained'}) as create, \
                executor.serve(self.runner) as endpoint:
            self.assertEqual(executor.call(endpoint, {'target': 'first'})['status'], 'failed')
            create.assert_not_called()
            self.assertEqual(executor.call(endpoint, {'target': 'second'})['status'], 'passed')
            self.assertEqual(len(create.call_args.args[6]), 2)
            self.assertTrue(all(group['stopped'] for group in create.call_args.args[6]))
        self.assertEqual(offered[0], [])
        self.assertEqual(offered[1], create.call_args.args[6][:1], 'the second attempt may adopt only from the first')
        self.assertTrue(offered[1][0]['stopped'])

    def test_narrow_runs_in_the_executor_and_its_groups_join_the_census_a_full_attempt_adopts_from(self):
        """Narrow normalizes the tree (2026-10-16); a full attempt adopts that normalization only when its process
        groups are the executor's own, the pre-turn narrow's included."""
        seeded = [{'pgid': 1, 'command': ['pre-turn-narrow'], 'stopped': True}]
        runner = executor.Executor({}, {}, self.root, self.root, 'integrator-' + 'a' * 32, b'k', observed=seeded)
        def narrow(root, output_parent, *, request, report, live, owned_groups):
            bounded_run([sys.executable, '-c', 'pass'], check=True, timeout=10)
            return {'status': 'failed', 'offered': owned_groups, 'report': report, 'live': live}
        def check(*args, **options):
            return {'status': 'failed', 'offered': options['owned_groups']}
        with patch.object(executor.preflight, 'narrow', side_effect=narrow), \
                patch.object(executor.preflight, 'live_context', return_value={'vocabulary': None}), \
                patch.object(executor.preflight, 'full', side_effect=check), executor.serve(runner) as endpoint:
            first = executor.call(endpoint, None, checks='narrow')
            self.assertEqual((first['offered'], first['report'], first['live']), (seeded, None, {'vocabulary': None}))
            full = executor.call(endpoint, {'target': 'x'})
        self.assertEqual(len(full['offered']), 2)
        self.assertEqual(full['offered'][0], seeded[0])
        self.assertEqual(full['offered'][1]['command'][1:], ['-c', 'pass'])
        self.assertTrue(full['offered'][1]['stopped'])

    def test_failed_held_or_interrupted_work_is_not_signed(self):
        for outcome in ({'status': 'failed'}, {'status': 'held'}, subprocess.CalledProcessError(1, ['fixture'])):
            with self.subTest(outcome=outcome), patch.object(executor.bundle, 'create') as create:
                options = {'side_effect': outcome} if isinstance(outcome, Exception) else {'return_value': outcome}
                with patch.object(executor.preflight, 'full', **options), executor.serve(self.runner) as endpoint:
                    if isinstance(outcome, Exception):
                        with self.assertRaisesRegex(ValueError, 'preflight executor'):
                            executor.call(endpoint, {})
                    else:
                        self.assertEqual(executor.call(endpoint, {}), outcome)
                create.assert_not_called()

    def test_other_turn_cannot_use_endpoint(self):
        with executor.serve(self.runner) as endpoint, patch.object(executor.preflight, 'full') as full:
            with self.assertRaisesRegex(ValueError, 'access token'):
                executor.call({**endpoint, 'token': 'wrong'}, {})
            full.assert_not_called()

    def test_export_failure_retries_transport_without_reexecuting_checks(self):
        value = {'status': 'passed', 'directory': str(self.root), 'report': {'target': 'checked'}, 'binding': {}}
        with patch.object(executor.preflight, 'full', return_value=value) as full, \
                patch.object(executor.preflight, 'check_report'), patch.object(executor.attestation, 'inspect'), \
                patch.object(executor.rebinding, 'require_prior'), \
                patch.object(executor.bundle, 'create', side_effect=[OSError('disk full'), {'proof': 'retained'}]):
            with executor.serve(self.runner) as endpoint:
                with self.assertRaisesRegex(ValueError, 'disk full'):
                    executor.call(endpoint, value['report'])
                self.assertEqual(executor.call(endpoint, value['report'])['status'], 'passed')
            self.assertEqual(full.call_count, 1)


if __name__ == '__main__':
    unittest.main()
