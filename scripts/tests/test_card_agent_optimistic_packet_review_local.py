import importlib.util
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import card_agent_profiles as profiles

spec = importlib.util.spec_from_file_location(
    'packet_review_local',
    Path(__file__).resolve().parents[1] / 'card-agent-optimistic-packet-review-local.py')
local = importlib.util.module_from_spec(spec)
spec.loader.exec_module(local)


class ForwardBindingTests(unittest.TestCase):
    def binding(self, directory, value):
        path = Path(directory) / 'bindings.json'
        path.write_text(json.dumps(value))
        return path

    def test_the_staging_host_gets_the_reviewers_own_binding(self):
        """The gate runs where the reservation is built, so it needs this file."""
        value = {'contract': 'card-agent-execution-bindings-v1', 'bindings': {
            'opus-packet-review': {'backend': 'claude-openrouter',
                                   'model': '~deepseek/deepseek-flash-latest',
                                   'reasoning_effort': 'high', 'placement': 'local'}}}
        calls = []

        def fake_ssh(host, argv, *, input=None, text=True, timeout=300, check=True):
            calls.append((host, argv, input))
            return type('R', (), {'stdout': ''})()

        with tempfile.TemporaryDirectory() as directory:
            path = self.binding(directory, value)
            with patch.dict(local.os.environ, {profiles.BINDINGS_ENV: str(path)}), \
                    patch.object(local, 'ssh_command', fake_ssh):
                remote = local.forward_binding('ralph')
        self.assertTrue(remote.startswith('/tmp/vizier-card-agent-bindings-'))
        self.assertTrue(remote.endswith('.json'))
        self.assertEqual(calls[0][0], 'ralph')
        # The bytes forwarded are this service's binding, not a re-serialization.
        self.assertEqual(json.loads(calls[0][2]), value)

    def test_two_different_bindings_do_not_share_a_remote_name(self):
        with tempfile.TemporaryDirectory() as directory:
            first = self.binding(directory, {'contract': 'x', 'bindings': {}})
            other = Path(directory) / 'second.json'
            other.write_text(json.dumps({'contract': 'y', 'bindings': {}}))
            names = []
            with patch.object(local, 'ssh_command', return_value=type('R', (), {'stdout': ''})()):
                for path in (first, other):
                    with patch.dict(local.os.environ, {profiles.BINDINGS_ENV: str(path)}):
                        names.append(local.forward_binding('ralph'))
        self.assertNotEqual(names[0], names[1])

    def test_no_binding_configured_forwards_nothing(self):
        environ = {k: v for k, v in local.os.environ.items() if k != profiles.BINDINGS_ENV}
        with patch.dict(local.os.environ, environ, clear=True), \
                patch.object(local, 'ssh_command', side_effect=AssertionError('must not connect')):
            self.assertIsNone(local.forward_binding('ralph'))

    def test_a_relative_or_symlinked_binding_is_refused(self):
        with tempfile.TemporaryDirectory() as directory:
            path = self.binding(directory, {'contract': 'x', 'bindings': {}})
            link = Path(directory) / 'link.json'
            link.symlink_to(path)
            for value in ('relative.json', str(link)):
                with self.subTest(value=value):
                    with patch.dict(local.os.environ, {profiles.BINDINGS_ENV: value}), \
                            patch.object(local, 'ssh_command', side_effect=AssertionError('must not connect')):
                        with self.assertRaisesRegex(ValueError, 'absolute regular file'):
                            local.forward_binding('ralph')

    def test_prepare_next_names_the_binding_to_the_staging_host(self):
        seen = {}

        def fake_ssh(host, argv, *, input=None, text=True, timeout=300, check=True):
            seen['argv'] = argv
            return type('R', (), {'stdout': json.dumps({'status': 'idle'})})()

        with patch.object(local, 'ssh_command', fake_ssh):
            result = local.prepare_next('ralph', '/exec', '/db', '/state', binding='/tmp/b.json')
        self.assertEqual(result, {'status': 'idle'})
        self.assertEqual(seen['argv'][:2], ['env', f'{profiles.BINDINGS_ENV}=/tmp/b.json'])

    def test_prepare_next_without_a_binding_keeps_the_plain_command(self):
        seen = {}

        def fake_ssh(host, argv, *, input=None, text=True, timeout=300, check=True):
            seen['argv'] = argv
            return type('R', (), {'stdout': json.dumps({'status': 'idle'})})()

        with patch.object(local, 'ssh_command', fake_ssh):
            local.prepare_next('ralph', '/exec', '/db', '/state')
        self.assertEqual(seen['argv'][:2], ['python3', '-c'])


class PlacementTests(unittest.TestCase):
    def run_main(self, directory, placement):
        path = Path(directory) / 'bindings.json'
        path.write_text(json.dumps({'contract': 'card-agent-execution-bindings-v1', 'bindings': {
            'opus-packet-review': {'backend': 'claude', 'model': 'claude-opus-5',
                                   'reasoning_effort': 'high', 'placement': placement}}}))
        argv = ['reviewer', '--ssh', 'ralph', '--executor', '/executor', '--database', '/staging.sqlite',
                '--remote-state', '/transports', '--state-dir', str(Path(directory) / 'state')]
        with patch.dict(local.os.environ, {profiles.BINDINGS_ENV: str(path), profiles.HOST_ENV: 'local'}), \
                patch.object(local.sys, 'argv', argv), \
                patch.object(local, 'forward_binding', return_value=None), \
                patch.object(local.remote_host, 'sync_capacity_holds', return_value={}), \
                patch.object(local, 'prepare_next', return_value={'status': 'idle'}) as prepare, \
                patch('builtins.print') as printed:
            local.main()
        return prepare, json.loads(printed.call_args.args[0])

    def test_a_role_placed_on_the_other_host_is_not_claimed_here(self):
        with tempfile.TemporaryDirectory() as directory:
            prepare, output = self.run_main(directory, 'ralph')
        prepare.assert_not_called()
        self.assertEqual(output, {'status': 'idle', 'reason': 'packet review is placed on ralph'})

    def test_a_role_placed_here_still_claims(self):
        with tempfile.TemporaryDirectory() as directory:
            prepare, output = self.run_main(directory, 'local')
        prepare.assert_called_once()
        self.assertEqual(output, {'status': 'idle'})


class BlockedOutcomeTests(unittest.TestCase):
    """2026-10-01: the alpha review of corpus-ev-8f12a9d0 returned needs_foundation, and the staging host recorded
    only a FileNotFoundError for candidate.json, which neither the driver's draft continuation nor release-failed
    recognizes."""

    def run_review(self, decision, reason):
        prepared = {'job_id': 'corpus-ev-x', 'job_digest': 'd' * 64, 'attempt': '/staging/attempt',
                    'attempt_id': 'corpus-ev-x-review', 'implementation': {'bundle': '/remote/x.bundle'},
                    'job': {'job_id': 'corpus-ev-x'},
                    'fleet_resource': {'reservation': {'token': 't', 'owner': {'stage': 's'}}}}

        def runner(argv, **kwargs):
            self.bounds = {key: kwargs.get(key) for key in ('timeout', 'stop_grace_seconds')}
            output = Path(argv[argv.index('--state-dir') + 1]) / 'jobs' / 'corpus-ev-x'
            output.mkdir(parents=True)
            (output / 'result.json').write_text(json.dumps({'decision': decision, 'reason': reason}))

        class Mirror:
            def __init__(self, *args, **kwargs):
                pass

            def __enter__(self):
                return self

            def __exit__(self, *args):
                return False

        class Groups:
            def __enter__(self):
                return []

            def __exit__(self, *args):
                return False

        with tempfile.TemporaryDirectory() as directory, \
                patch.object(local, 'fetch_bundle'), patch.object(local, 'bounded_run', side_effect=runner), \
                patch.object(local.remote_host, 'StateMirror', Mirror), \
                patch.object(local, 'observe_groups', return_value=Groups()), \
                patch.object(local.staging, 'git', return_value='e' * 40):
            return local.run_local(prepared, Path(directory) / 'review', host='ralph')

    def test_a_blocked_review_reports_its_decision_instead_of_a_missing_candidate(self):
        value = self.run_review('needs_foundation', 'checkpoint_validation.rs needs snapshot-codec')
        self.assertIsNone(value['candidate'])
        self.assertEqual(value['error'],
                         'packet review returned needs_foundation: checkpoint_validation.rs needs snapshot-codec')
        value = self.run_review('needs_review', 'time limit')
        self.assertTrue(value['error'].startswith('packet review returned needs_review: time limit'))


    def test_the_remote_review_outlives_the_runners_ceiling_as_the_local_one_does(self):
        """corpus-cap-8014a25a's alpha reviews (2026-10-04, 10-05) were killed at a fixed three hours inside their
        final gates, after check had passed; the runner gives an open-grant review six and the kill kept no draft."""
        self.run_review('needs_review', 'time limit')
        self.assertEqual(self.bounds, {'timeout': local.execution.PACKET_REVIEW_WRAPPER_TIMEOUT_SECONDS,
                                       'stop_grace_seconds': local.execution.RUNNER_STOP_GRACE_SECONDS})
        self.assertGreater(local.execution.PACKET_REVIEW_WRAPPER_TIMEOUT_SECONDS, 6 * 60 * 60)

    def test_a_review_without_a_candidate_delivers_its_draft_at_the_staging_path(self):
        import subprocess
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            attempt, staged = root / 'review' / 'attempt', root / 'staging' / 'transport'
            job = attempt / 'jobs' / 'corpus-ev-x'
            (job / 'worktree').mkdir(parents=True)
            (job / 'worktree' / 'scratch.rs').write_text('left behind\n')
            (job / 'draft-checkpoint.json').write_text('{"files": []}')
            (job / 'state.json').write_text(json.dumps({'draft_checkpoint': {
                'path': str(job / 'draft-checkpoint.json'), 'sha256': 'a' * 64}}))

            def unpack(host, argv, *, input, **_):
                staged.mkdir(parents=True, exist_ok=True)
                subprocess.run(['tar', '-C', str(staged), '-xf', '-'], input=input, check=True)

            with patch.object(local, 'ssh_command', side_effect=unpack):
                local.deliver_attempt(attempt, str(staged), host='ralph')
            state = json.loads((staged / 'jobs' / 'corpus-ev-x' / 'state.json').read_text())
            self.assertEqual(state['draft_checkpoint']['path'],
                             str(staged / 'jobs' / 'corpus-ev-x' / 'draft-checkpoint.json'))
            self.assertTrue((staged / 'jobs' / 'corpus-ev-x' / 'draft-checkpoint.json').is_file())
            self.assertFalse((staged / 'jobs' / 'corpus-ev-x' / 'worktree').exists())

    def test_send_delivers_the_attempt_only_when_there_is_no_candidate(self):
        prepared = {'job_id': 'corpus-ev-x', 'job_digest': 'd' * 64, 'attempt': '/staging/transport'}
        with tempfile.TemporaryDirectory() as directory:
            transport = {'job_id': 'corpus-ev-x', 'job_digest': 'd' * 64, 'candidate': None, 'result': None,
                         'error': 'packet review returned needs_review: time limit',
                         'stopped_evidence': {'stopped': True}}
            (Path(directory) / 'transport.json').write_text(json.dumps(transport))
            response = type('R', (), {'stdout': json.dumps({'status': 'review-failed'})})()
            with patch.object(local.remote_host, 'sync_capacity_holds'), \
                    patch.object(local, 'deliver_attempt') as deliver, \
                    patch.object(local, 'ssh_command', return_value=response):
                local.send(prepared, directory, host='ralph', executor='/exec', database='/db')
            deliver.assert_called_once_with(Path(directory) / 'attempt', '/staging/transport', host='ralph')

    def test_a_failed_delivery_names_the_staging_hosts_own_error(self):
        """2026-10-17: a delivery failed on the staging host and the journal kept only its exit status."""
        prepared = {'job_id': 'corpus-ev-x', 'job_digest': 'd' * 64, 'attempt': '/staging/transport'}
        stderr = ('noise\n' * 1000 + 'Traceback (most recent call last):\n'
                  '  File "card_agent_optimistic_remote_packet_review.py", in complete_resource\n'
                  'sqlite3.OperationalError: database is locked\n')
        with tempfile.TemporaryDirectory() as directory:
            transport = {'job_id': 'corpus-ev-x', 'job_digest': 'd' * 64, 'candidate': None, 'result': None,
                         'error': 'runner failed', 'stopped_evidence': {'stopped': True}}
            (Path(directory) / 'transport.json').write_text(json.dumps(transport))
            failed = subprocess.CompletedProcess(['ssh', 'ralph', 'python3 -c ...'], 1, stdout='', stderr=stderr)
            with patch.object(local.remote_host, 'sync_capacity_holds'), patch.object(local, 'deliver_attempt'), \
                    patch.object(local.remote_host.subprocess, 'run', return_value=failed):
                with self.assertRaises(subprocess.CalledProcessError) as caught:
                    local.send(prepared, directory, host='ralph', executor='/exec', database='/db')
            self.assertFalse((Path(directory) / 'delivered.json').exists())
        message = str(caught.exception)
        self.assertIn('returned non-zero exit status 1', message)
        self.assertTrue(message.endswith('sqlite3.OperationalError: database is locked'))
        tail = message.split('Remote stderr tail:\n', 1)[1]
        self.assertEqual(tail, stderr.strip()[-local.remote_host.STDERR_TAIL:])


if __name__ == '__main__':
    unittest.main()
