"""Completed output cannot replace stop evidence or current authority."""

import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import card_agent_completed_checkpoint_recovery as checkpoint
import card_agent_repair_incident_retirement as retirement
import card_agent_repair_watch_store as store


class CompletionTests(unittest.TestCase):
    def setUp(self):
        self.reply = {'continue_on_main': 'a' * 40, 'reason': 'main advanced'}
        self.output = json.dumps(self.reply).encode()
        self.events = [
            {'type': 'thread.started', 'thread_id': 'thread'},
            {'type': 'item.started', 'item': {'id': '1', 'type': 'command_execution'}},
            {'type': 'item.completed', 'item': {'id': '1', 'type': 'command_execution'}},
            {'type': 'item.completed', 'item': {'type': 'agent_message', 'text': self.output.decode()}},
            {'type': 'turn.completed', 'usage': {}},
        ]

    def parse(self, events=None, output=None, thread='thread'):
        log = '\n'.join(json.dumps(row) for row in (self.events if events is None else events)).encode()
        return checkpoint.completed_turn(log, self.output if output is None else output, thread)

    def test_exact_finished_reply_is_preserved(self):
        self.assertEqual(self.parse(), self.reply)

    def test_unfinished_commands_failed_turn_and_wrong_thread_refuse(self):
        for events in (self.events[:2] + self.events[3:], self.events[:-1],
                       self.events + [{'type': 'error', 'message': 'interrupted'}]):
            with self.subTest(events=events), self.assertRaises(ValueError):
                self.parse(events)
        with self.assertRaises(ValueError):
            self.parse(thread='different')
        with self.assertRaises(ValueError):
            self.parse(output=b'{"blocked":"changed"}')

    def test_only_exact_model_may_lack_journal_finish(self):
        attempt = Path('/state/batches/b/round-3/attempt-2')
        rows = [
            {'kind': 'started', 'pgid': 100, 'token': 'token', 'command': ['check']},
            {'kind': 'finished', 'pgid': 100, 'token': 'token', 'stopped': True},
            {'kind': 'started', 'pgid': 200, 'token': 'token',
             'command': ['codex', 'exec', '--output-last-message', str(attempt / 'output.json')]},
        ]
        def check(values):
            return checkpoint.journal_model('\n'.join(map(json.dumps, values)).encode(), 'token', attempt)
        self.assertEqual(check(rows), [100, 200])
        with self.assertRaises(ValueError):
            check(rows[:1] + rows[2:])
        rows[-1]['command'][-1] = '/another/output.json'
        with self.assertRaises(ValueError):
            check(rows)

    def test_detached_file_owner_and_incomplete_census_refuse(self):
        for stdout, stderr in [('p100\nccargo\nn/batch/target/file\n', ''),
                               ('p100\nccargo\n', 'permission denied'), ('', '')]:
            result = subprocess.CompletedProcess([], 0, stdout, stderr)
            with patch.object(checkpoint.subprocess, 'run', return_value=result), self.assertRaises(ValueError):
                checkpoint.open_files(Path('/batch'))
        result = subprocess.CompletedProcess([], 0, 'p100\ncunrelated\nn/another-batch/file\n', '')
        with patch.object(checkpoint.subprocess, 'run', return_value=result):
            self.assertEqual(checkpoint.open_files(Path('/batch'))['open_files'], 0)


class RetirementTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.db = store.connect(Path(self.temp.name) / 'repair.sqlite')
        self.addCleanup(self.db.close)
        self.failure = {'scope': 'global', 'reason': 'retired operator pause'}
        self.key = store.identity(self.failure)
        store.observe(self.db, {'failures': [self.failure], 'progress': {'global': []}}, now=10)
        self.snapshot = {'observed_at': 20, 'failures': [], 'progress': {'global': []},
                         'active_leases': 0, 'control': {'leasing_paused': 0},
                         'service': 'ActiveState=inactive\nResult=success\n',
                         'optimistic': {'packets': [], 'batches': []}}
        store.observe(self.db, self.snapshot, now=20)
        store.set_setting(self.db, 'enabled', False)
        self.db.execute("UPDATE incidents SET tries=9,status='parked'")

    def retire(self):
        return retirement.retire(self.db, self.key, 'Legacy lanes retired after staging cutover', now=25)

    def test_retirement_keeps_attempts_and_distinguishes_acceptance(self):
        result = self.retire()
        self.assertEqual(result['resolution']['kind'], 'operator-retired')
        self.assertFalse(result['resolution']['acceptance_credit'])
        self.assertEqual(result['resolution']['tries'], 9)
        self.assertEqual(self.db.execute('SELECT tries FROM incidents').fetchone()[0], 9)
        self.assertEqual(self.retire(), result)
        self.assertEqual(store.pending(self.db, now=100), [])

    def test_live_supervisor_or_current_global_failure_refuses(self):
        store.set_setting(self.db, 'enabled', True)
        with self.assertRaises(ValueError):
            self.retire()
        store.set_setting(self.db, 'enabled', False)
        self.snapshot['failures'] = [self.failure]
        store.set_setting(self.db, 'last_snapshot', self.snapshot)
        with self.assertRaises(ValueError):
            self.retire()

    def test_running_legacy_lease_or_stale_probe_refuses(self):
        for change in ({'active_leases': 1}, {'observed_at': -100},
                       {'control': {'leasing_paused': 1}}, {'service': 'ActiveState=active'}):
            store.set_setting(self.db, 'last_snapshot', {**self.snapshot, **change})
            with self.subTest(change=change), self.assertRaises(ValueError):
                self.retire()

    def test_retired_failure_can_recur_with_original_attempt_count(self):
        self.retire()
        store.observe(self.db, {'failures': [self.failure], 'progress': {'global': []}}, now=30)
        row = self.db.execute('SELECT status,tries FROM incidents').fetchone()
        self.assertEqual(tuple(row), ('parked', 9))


if __name__ == '__main__':
    unittest.main()
