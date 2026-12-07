"""Backend changes preserve work without sending a session to the wrong provider."""

import json
from pathlib import Path
import sys
import tempfile
import tomllib
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_integrator_session as sessions
import card_agent_optimistic_integrator_worker as worker
from card_agent_process import OperationalFailure

CLAUDE = '11111111-1111-1111-1111-111111111111'
CODEX = '22222222-2222-2222-2222-222222222222'


class SessionTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)

    def test_backend_change_keeps_legacy_and_provider_records_separate(self):
        legacy = self.root / 'thread.json'
        legacy.write_text(json.dumps({'thread_id': CLAUDE, 'backend': 'claude'}))
        self.assertEqual(worker.thread(self.root, 'claude'), CLAUDE)
        self.assertIsNone(worker.thread(self.root, 'codex'))
        handoff = sessions.inherit(self.root, {'manifest': {}}, 'codex')
        self.assertEqual(handoff['reason'], 'backend-change')
        sessions.save(self.root, 'codex', {'thread_id': CODEX})
        self.assertEqual(worker.thread(self.root, 'codex'), CODEX)
        self.assertEqual(worker.thread(self.root, 'claude'), CLAUDE)
        self.assertEqual(json.loads(legacy.read_text())['thread_id'], CLAUDE)

    def test_retarget_carries_a_matching_backend_session_and_new_target_instructions(self):
        prior = self.root / ('a' * 24)
        current = self.root / ('b' * 24)
        current.mkdir()
        sessions.save(prior, 'codex', {'thread_id': CODEX})
        request = {'manifest': {'target_reconciliation': {'prior_batch': prior.name, 'prior_commit': 'c' * 40}}}
        handoff = sessions.inherit(current, request, 'codex')
        self.assertEqual(worker.thread(current, 'codex'), CODEX)
        self.assertIn('current TASK replaces', handoff['instructions'])
        self.assertEqual(handoff['prior_commit'], 'c' * 40)
        self.assertIsNone(worker.thread(current, 'claude'))

    def test_unknown_legacy_provider_is_not_guessed(self):
        (self.root / 'thread.json').write_text(json.dumps({'thread_id': CLAUDE}))
        self.assertIsNone(worker.thread(self.root, 'claude'))
        self.assertIsNone(worker.thread(self.root, 'codex'))

    def test_resumed_successor_prompt_contains_its_complete_new_manifest(self):
        request = {'batch': 'b' * 24, 'round': 1, 'cause': 'merge', 'head': 'c' * 40,
                   'target': 'd' * 40, 'candidates': [], 'manifest_digest': 'e' * 64, 'feedback': ''}
        for key in ('scope_amendment', 'target_reconciliation'):
            manifest = {'obligations': {}, 'overlaps': {}, key: {
                'prior_batch': 'a' * 24, 'prior_commit': 'f' * 40}}
            # No transient handoff field: startup may have persisted the
            # inherited session before it reached the provider invocation.
            with self.subTest(key=key):
                prompt = worker.prompt({**request, 'manifest': manifest}, resumed=True)
                task = json.loads(prompt.split('\nTASK\n')[1])
                self.assertEqual(task['manifest'], manifest)
                self.assertEqual(task['target'], request['target'])

    def test_resumed_repair_prompt_treats_review_advice_as_non_authoritative(self):
        request = {'batch': 'b' * 24, 'round': 2, 'cause': 'review', 'head': 'c' * 40,
                   'target': 'd' * 40, 'candidates': [], 'manifest_digest': 'e' * 64,
                   'manifest': {'obligations': {}, 'overlaps': {}},
                   'feedback': 'Clear the retained card when no new card is selected.'}
        prompt = worker.prompt(request, resumed=True)
        self.assertIn('the suggestion is not the specification', prompt)
        self.assertIn('validate any suggested repair against Oracle text', prompt)
        self.assertIn('optional choices', prompt)

    def test_automatic_main_successors_preserve_the_last_matching_provider_session(self):
        original, automatic, current = [self.root / (letter * 24) for letter in ('a', 'b', 'c')]
        current.mkdir()
        sessions.save(original, 'codex', {'thread_id': CODEX})
        sessions.save(automatic, 'claude', {'thread_id': CLAUDE})
        request = {'manifest': {'target_reconciliation': {
            'prior_batch': automatic.name, 'prior_commit': 'd' * 40}},
            'continuation_batches': [automatic.name, original.name]}
        handoff = sessions.inherit(current, request, 'codex')
        self.assertEqual(worker.thread(current, 'codex'), CODEX)
        self.assertEqual(handoff['prior_batch'], automatic.name)
        self.assertEqual(handoff['session_batch'], original.name)
        self.assertEqual(handoff['prior_directory'], str(original))
        self.assertIsNone(worker.thread(current, 'claude'))

    def test_unrelated_or_reordered_continuation_cannot_supply_a_session(self):
        current = self.root / ('c' * 24)
        current.mkdir()
        sessions.save(self.root / ('a' * 24), 'codex', {'thread_id': CODEX})
        for lineage in (['a' * 24, 'b' * 24], ['b' * 24, 'b' * 24], ['b' * 24, '../other']):
            request = {'manifest': {'target_reconciliation': {
                'prior_batch': 'b' * 24, 'prior_commit': 'd' * 40}}, 'continuation_batches': lineage}
            with self.assertRaisesRegex(ValueError, 'checked ordered predecessor'):
                sessions.inherit(current, request, 'codex')
        self.assertIsNone(worker.thread(current, 'codex'))

    def test_jsonl_retains_session_after_a_large_preamble_and_tracks_usage(self):
        log = self.root / 'agent.log'
        log.write_text('provider startup text\n' * 1000 + '\n'.join(json.dumps(event) for event in [
            {'type': 'thread.started', 'thread_id': CODEX},
            {'type': 'turn.completed', 'usage': {'input_tokens': 100, 'cached_input_tokens': 60, 'output_tokens': 20}},
            {'type': 'turn.completed', 'usage': {'input_tokens': 30, 'cached_input_tokens': 20, 'output_tokens': 10}},
        ]) + '\n{"incomplete":')
        result = sessions.codex_events(log)
        self.assertEqual(result['thread_id'], CODEX)
        self.assertEqual(result['usage'], {'input_tokens': 130, 'cached_input_tokens': 80, 'output_tokens': 30})
        with self.assertRaisesRegex(ValueError, 'different or invalid'):
            sessions.codex_events(log, CLAUDE)

    def configuration(self, **changes):
        return worker.configuration({
            'ssh': 'local', 'remote_executor': '/executor', 'remote_config': '/config.json',
            'remote_repo': '/repo', 'remote_database': '/staging.sqlite', 'state_dir': '/worker',
            'backend': 'codex', 'model': 'gpt-6-astra', 'roles': ['integrate'], **changes,
        })

    def test_host_permissions_are_restricted_to_integration_with_either_coordinator(self):
        config = self.configuration(execution_mode='trusted-integrator', ssh='ralph')
        environment = {'PATH': '/usr/bin', 'CARGO_BUILD_JOBS': '8', 'CHROME_BIN': '/browser with spaces/chrome'}
        command = worker.command(config, '/result', '/thread', CODEX, [], environment=environment, root='/worktree')
        self.assertEqual(command[command.index('--sandbox') + 1], 'danger-full-access')
        self.assertIn('approval_policy="never"', command)
        self.assertIn('--json', command)
        self.assertEqual(command[-3:], ['resume', CODEX, '-'])
        self.assertEqual(command[command.index('--cd') + 1], '/worktree')
        settings = next(v for v in command if v.startswith('shell_environment_policy.set='))
        self.assertEqual(tomllib.loads(settings)['shell_environment_policy']['set'], environment)
        for change in ({'roles': ['review']}, {'roles': ['integrate', 'review']}):
            with self.subTest(change=change), self.assertRaisesRegex(ValueError, 'integration role'):
                self.configuration(execution_mode='trusted-integrator', **change)
        claude = self.configuration(execution_mode='trusted-integrator', backend='claude',
                                    model='claude-opus-5', effort='high')
        claude_command = worker.command(claude, '/result', '/thread', None, [])
        self.assertEqual(claude_command[claude_command.index('--model') + 1], 'claude-opus-5')
        # A trusted integrator has the same authority under either harness.
        self.assertEqual(claude_command[claude_command.index('--mode') + 1], 'trusted')
        self.assertNotIn('--writable', claude_command)
        contained = worker.command(self.configuration(backend='claude', model='claude-opus-5'),
                                   '/result', '/thread', None, ['/repo.git'])
        self.assertEqual(contained[contained.index('--mode') + 1], 'workspace-write')
        self.assertEqual(contained[contained.index('--writable') + 1], '/repo.git')
        sandboxed = worker.command(self.configuration(), '/result', '/thread', None, [])
        self.assertEqual(sandboxed[sandboxed.index('--sandbox') + 1], 'workspace-write')

    def test_interruption_retains_partial_session_and_preserves_the_original_failure(self):
        config = self.configuration(execution_mode='trusted-integrator')
        for number, failure in enumerate((OperationalFailure('interrupted', ['codex'], 'stopped by operator'),
                                         KeyboardInterrupt(), OSError('launch failed'))):
            directory = self.root / str(number)
            attempt = directory / 'attempt-1'
            def interrupted(*args, **kwargs):
                kwargs['stdout'].write(json.dumps({'type': 'thread.started', 'thread_id': CODEX}) + '\n')
                kwargs['stdout'].flush()
                raise failure
            with self.subTest(failure=type(failure).__name__), patch.object(worker, 'git', return_value='/git'), \
                    patch.object(worker, 'bounded_run', side_effect=interrupted), self.assertRaises(type(failure)):
                worker.run_agent(config, directory, self.root, 'Continue the repair', attempt)
            self.assertEqual(worker.thread(directory, 'codex'), CODEX)
            record = json.loads((attempt / 'execution.json').read_text())
            self.assertIsNone(record['returncode'])
            self.assertIsNotNone(record['error'])
            self.assertFalse(record['resumed'])

    def test_unknown_model_cleanup_cannot_become_another_attempt(self):
        from contextlib import contextmanager
        from types import SimpleNamespace
        @contextmanager
        def uncertain():
            yield [{'pgid': 123, 'stopped': False, 'evidence': 'census unavailable'}]
        config = self.configuration(execution_mode='trusted-integrator')
        directory = self.root / 'uncertain'
        for number, outcome in enumerate((SimpleNamespace(returncode=0),
                                         OperationalFailure('timeout', ['codex'], 'cleanup denied'))):
            attempt = directory / f'attempt-{number + 1}'
            def run(*args, **kwargs):
                if isinstance(outcome, BaseException):
                    raise outcome
                return outcome
            with patch.object(worker, 'git', return_value='/git'), \
                    patch.object(worker, 'observe_groups', uncertain), \
                    patch.object(worker, 'bounded_run', side_effect=run), self.assertRaises(OperationalFailure):
                worker.run_agent(config, directory, self.root, 'Continue', attempt)
            self.assertIsNotNone(json.loads((attempt / 'execution.json').read_text())['error'])


if __name__ == '__main__':
    unittest.main()
