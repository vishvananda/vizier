import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

import card_agent_dashboard_usage as usage
from card_agent_dashboard_staging import overlay, with_local_usage


THREAD = '00000000-0000-4000-8000-000000000001'


class LocalIntegrationUsageTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.state, self.sessions = self.root / 'state', self.root / 'sessions'
        self.batch = self.state / 'batches' / ('a' * 24)
        self.batch.mkdir(parents=True)
        self.rollout = self.sessions / '2026/09/14' / f'rollout-{THREAD}.jsonl'
        self.rollout.parent.mkdir(parents=True)
        self.collector = usage.LocalIntegrationUsage(self.state, interval=0, sessions=self.sessions)
        self.events = [{'type': 'session_meta', 'payload': {'id': THREAD}},
                       {'type': 'turn_context', 'payload': {'model': 'gpt-5.6-sol', 'effort': 'xhigh'}},
                       {'type': 'response_item', 'payload': {'text': 'PRIVATE PROMPT'}}]

    def assign(self, batch=None):
        path = (batch or self.batch) / 'threads/codex.json'
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(json.dumps({'backend': 'codex', 'thread_id': THREAD}))

    def tokens(self, total, last=None):
        self.events.append({'type': 'event_msg', 'payload': {'type': 'token_count', 'info': {
            'total_token_usage': total, 'last_token_usage': last or total}}})
        self.rollout.write_text('\n'.join(map(json.dumps, self.events)) + '\n')

    def test_live_sol_is_read_before_completion_and_refreshed(self):
        attempt = self.batch / 'round-1/attempt-1'
        attempt.mkdir(parents=True)
        (attempt / 'agent.log').write_text(json.dumps({'type': 'thread.started', 'thread_id': THREAD}) + '\n')
        tokens = dict(input_tokens=1000, cached_input_tokens=800, output_tokens=100)
        self.tokens(tokens)
        self.tokens(tokens)  # Cumulative duplicate notification.
        first = self.collector.get()
        self.assertAlmostEqual(first['estimated_usd'], .00312)
        self.assertEqual(first['models'][0]['model'], 'gpt-5.6-sol')
        self.assertFalse(first['partial'])
        self.tokens(dict(input_tokens=2000, cached_input_tokens=1600, output_tokens=200), tokens)
        second = self.collector.get()
        self.assertAlmostEqual(second['estimated_usd'], .00624)
        self.assertEqual(second['sessions'], 1)
        for private in ('PRIVATE', THREAD, str(self.root)):
            self.assertNotIn(private, json.dumps(second))

    def test_resumed_successor_batches_and_completed_attempts_count_once(self):
        self.assign()
        self.assign(self.state / 'batches' / ('b' * 24))
        attempt = self.batch / 'round-1/attempt-1'
        attempt.mkdir(parents=True)
        (attempt / 'execution.json').write_text(json.dumps({
            'backend': 'codex', 'thread_id': THREAD, 'usage': {'input_tokens': 999999999}}))
        self.tokens(dict(input_tokens=1000, output_tokens=100))
        self.events.append({'type': 'turn_context', 'payload': {'model': 'gpt-6-astra', 'effort': 'xhigh'}})
        self.tokens(dict(input_tokens=2000, output_tokens=200), dict(input_tokens=1000, output_tokens=100))
        result = self.collector.get()
        self.assertEqual(result['sessions'], 1)
        self.assertAlmostEqual(result['estimated_usd'], .021)
        self.assertEqual([m['model'] for m in result['models']], ['gpt-5.6-sol', 'gpt-6-astra'])

    def test_a_missing_rollout_stays_unknown_and_a_merged_split_is_priced_as_partial(self):
        self.assign()
        result = self.collector.get()
        self.assertIsNone(result['estimated_usd'])
        self.assertEqual((result['unknown_sessions'], result['sessions']), (1, 1))
        self.assertTrue(result['partial'])
        self.tokens(dict(input_tokens=5000, output_tokens=500), dict(input_tokens=1000, output_tokens=100))
        result = self.collector.get()
        self.assertTrue(result['partial'])       # one notification covered several requests
        self.assertEqual(result['input_tokens'], 5000)
        # Those tokens used to be reported with no cost at all; they are now priced at the band the
        # notification's last request used, and `partial` is what says the total is an estimate.
        self.assertAlmostEqual(result['estimated_usd'], .03)

    def test_unchanged_history_is_cached_but_replaced_files_are_reparsed(self):
        self.assign()
        self.tokens(dict(input_tokens=1000, output_tokens=100))
        with mock.patch.object(usage, 'parse_rollout', wraps=usage.parse_rollout) as parse:
            self.collector.get()
            self.collector.get()
            self.assertEqual(parse.call_count, 1)
            self.tokens(dict(input_tokens=2000, output_tokens=200), dict(input_tokens=1000, output_tokens=100))
            self.collector.get()
            self.assertEqual(parse.call_count, 2)

    def test_unassigned_and_symlinked_threads_are_not_read(self):
        self.tokens(dict(input_tokens=1000, output_tokens=100))
        self.assertIsNone(self.collector.get()['estimated_usd'])
        self.assign()
        destination = self.root / 'outside.jsonl'
        self.rollout.rename(destination)
        self.rollout.symlink_to(destination)
        self.assertEqual(self.collector.get()['unknown_sessions'], 1)

    def test_local_models_join_existing_spend_without_mutating_cached_snapshot(self):
        self.assign()
        self.tokens(dict(input_tokens=1000, output_tokens=100))
        local = self.collector.get()
        staging = {'packets': [], 'batches': [], 'integration_cost': {
            'estimated_usd': 3, 'sessions': 2, 'partial': False}}
        data = {'cards': [], 'jobs': [], 'daily': [], 'cost': {
            'estimated_usd': 10, 'models': [{'model': 'gpt-5.6-sol', 'estimated_usd': 2,
                                           'input_tokens': 100, 'output_tokens': 10}]}}
        result = overlay(data, with_local_usage(staging, local))
        self.assertAlmostEqual(result['cost']['estimated_usd'], 13.006)
        sol = next(m for m in result['cost']['models'] if m['model'] == 'gpt-5.6-sol')
        self.assertAlmostEqual(sol['estimated_usd'], 2.006)
        self.assertEqual(sol['input_tokens'], 1100)
        self.assertEqual(staging['integration_cost']['estimated_usd'], 3)
        self.assertEqual(data['cost']['estimated_usd'], 10)


class RemoteIntegrationUsageTests(unittest.TestCase):
    """The ralph integrator runs Codex; its rollouts are parsed on that host by the bundled program."""

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.state, self.home = self.root / 'integrator-worker-ralph', self.root / 'codex'
        self.calls = []
        self.collector = usage.RemoteIntegrationUsage('ralph', self.state, interval=0, run=self.ssh)

    def ssh(self, argv, *, input, **options):
        """Run the program as the SSH host would, with nothing of the checkout importable."""
        self.assertEqual(argv[:5], ['ssh', '-o', 'BatchMode=yes', '-o', 'ConnectTimeout=5'])
        self.calls.append(input)
        return subprocess.run([sys.executable, '-I', '-', str(self.state)], input=input, cwd=self.root,
                              env={'CODEX_HOME': str(self.home), 'PATH': os.environ['PATH']}, **options)

    def thread(self, number, batch, model='gpt-6-sol', tokens=None):
        thread = f'00000000-0000-4000-8000-{number:012d}'
        directory = self.state / 'batches' / batch
        (directory / 'threads').mkdir(parents=True, exist_ok=True)
        (directory / 'threads/codex.json').write_text(json.dumps({'backend': 'codex', 'thread_id': thread}))
        attempt = directory / 'round-1/attempt-1'
        attempt.mkdir(parents=True, exist_ok=True)
        (attempt / 'execution.json').write_text(json.dumps({'backend': 'codex', 'model': model, 'thread_id': thread}))
        rollout = self.home / 'sessions/2026/09/22' / f'rollout-{thread}.jsonl'
        rollout.parent.mkdir(parents=True, exist_ok=True)
        tokens = tokens or dict(input_tokens=1000, cached_input_tokens=800, output_tokens=100)
        rollout.write_text('\n'.join(json.dumps(event) for event in [
            {'type': 'session_meta', 'payload': {'id': thread}},
            {'type': 'turn_context', 'payload': {'model': model, 'effort': 'high'}},
            {'type': 'response_item', 'payload': {'text': 'PRIVATE PROMPT'}},
            {'type': 'event_msg', 'payload': {'type': 'token_count', 'info': {
                'total_token_usage': tokens, 'last_token_usage': tokens}}}]) + '\n')
        return thread, rollout

    def test_gpt6_sol_turns_are_priced_and_attributed_to_the_model_that_ran(self):
        thread, _ = self.thread(1, 'a' * 24)
        result = self.collector.get()
        self.assertAlmostEqual(result['estimated_usd'], (200 * 2 + 800 * .2 + 100 * 10) / 1e6)
        self.assertEqual([model['model'] for model in result['models']], ['gpt-6-sol'])
        self.assertEqual((result['sessions'], result['partial']), (1, False))
        for private in ('PRIVATE', thread, str(self.root)):
            self.assertNotIn(private, json.dumps(result))
        # An unchanged rollout is not parsed again: the host sends its fingerprint and the receipt stays.
        again = self.collector.get()
        self.assertEqual(again, result)
        self.assertIn(thread, self.calls[-1])

    def test_a_grown_rollout_is_reread_and_retained_budget_spreads_the_first_read(self):
        self.thread(1, 'a' * 24)
        self.thread(2, 'b' * 24, model='gpt-5.6-sol')
        self.collector.budget = 1   # one rollout per call
        first = self.collector.get()
        self.assertTrue(first['partial'])
        self.assertEqual((first['sessions'], first['unknown_sessions']), (2, 1))
        second = self.collector.get()   # a pending rollout does not wait for the interval
        self.assertFalse(second['partial'])
        self.assertEqual([model['model'] for model in second['models']], ['gpt-5.6-sol', 'gpt-6-sol'])
        _, rollout = self.thread(1, 'a' * 24, tokens=dict(input_tokens=2000, output_tokens=200))
        self.collector.interval = 0
        self.assertEqual(self.collector.get()['input_tokens'], 3000)

    def test_an_unreachable_host_keeps_the_last_totals_marked_partial(self):
        self.thread(1, 'a' * 24)
        result = self.collector.get()
        self.collector.run = mock.Mock(side_effect=subprocess.TimeoutExpired('ssh', 60))
        failed = self.collector.get()
        self.assertEqual(failed['estimated_usd'], result['estimated_usd'])
        self.assertTrue(failed['partial'])

    def test_remote_codex_spend_joins_the_integration_total_and_model_list(self):
        self.thread(1, 'a' * 24)
        staging = {'packets': [], 'batches': [], 'integration_cost': {
            'estimated_usd': 3, 'sessions': 2, 'partial': False,
            'models': [{'model': 'claude-opus-5', 'estimated_usd': 3, 'input_tokens': 9, 'output_tokens': 1}]}}
        merged = with_local_usage(staging, None, self.collector.get())
        cost = merged['integration_cost']
        self.assertEqual(cost['sessions'], 3)
        self.assertEqual([m['model'] for m in cost['models']], ['claude-opus-5', 'gpt-6-sol'])
        data = {'cards': [], 'jobs': [], 'daily': [], 'cost': {'estimated_usd': 10, 'models': []}}
        models = {m['model']: m for m in overlay(data, merged)['cost']['models']}
        self.assertEqual(models['gpt-6-sol']['input_tokens'], 1000)



class CombinedUsageTests(unittest.TestCase):
    """Alpha joined ralph as an integrator worker host on 2026-09-30; each keeps its own rollouts."""

    def value(self, usd, sessions, model, partial=False):
        return {'estimated_usd': usd, 'sessions': sessions, 'recorded_sessions': sessions, 'unknown_sessions': 0,
                'partial': partial, **{key: 10 for key in usage.TOKENS},
                'models': [{'model': model, 'estimated_usd': usd, 'input_tokens': 5, 'output_tokens': 1}]}

    def test_hosts_sum_into_one_integrator_total(self):
        ralph, alpha = self.value(2.0, 3, 'gpt-6.1-sol'), self.value(1.5, 1, 'gpt-6.1-sol', partial=True)
        total = usage.combined_usage([ralph, None, alpha])
        self.assertEqual((total['estimated_usd'], total['sessions'], total['partial']), (3.5, 4, True))
        self.assertEqual(total['models'], [{'model': 'gpt-6.1-sol', 'estimated_usd': 3.5,
                                            'input_tokens': 10, 'output_tokens': 2}])
        self.assertEqual(total['input_tokens'], 20)
        self.assertIs(usage.combined_usage([ralph]), ralph)
        self.assertIsNone(usage.combined_usage([None, None]))


if __name__ == '__main__':
    unittest.main()
