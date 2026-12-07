"""Failed attempts and retargets remain inside the publication clock."""

import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import validation_timing as timing
from card_agent_validation_latency import summarize


class TimingTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.journal = Path(directory.name) / 'timeline.jsonl'

    def test_start_is_durable_while_work_is_running_and_failures_are_retained(self):
        with self.assertRaisesRegex(ValueError, 'repair me'):
            with timing.span(self.journal, 'full-preflight', binding={'batch': 'one'}):
                self.assertEqual(timing.read(self.journal)[0]['status'], 'unfinished')
                raise ValueError('repair me')
        with timing.span(self.journal, 'full-preflight', binding={'batch': 'one'}):
            pass
        values = timing.read(self.journal)
        self.assertEqual([value['status'] for value in values], ['failed', 'passed'])
        self.assertNotEqual(values[0]['id'], values[1]['id'])
        self.assertTrue(all(value['wall_seconds'] >= 0 for value in values))

    def test_interrupt_and_capacity_hold_cannot_look_like_passes(self):
        with self.assertRaises(KeyboardInterrupt):
            with timing.span(self.journal, 'canceled'):
                raise KeyboardInterrupt()
        with timing.span(self.journal, 'held') as result:
            result['status'] = 'held'
        self.assertEqual([value['status'] for value in timing.read(self.journal)], ['interrupted', 'held'])

    def test_corruption_and_symlink_are_rejected(self):
        with timing.span(self.journal, 'one'):
            pass
        lines = self.journal.read_text().splitlines()
        self.journal.write_text('\n'.join([*lines, lines[0]]) + '\n')
        with self.assertRaisesRegex(ValueError, 'duplicate'):
            timing.read(self.journal)
        link = self.journal.with_name('link')
        link.symlink_to(self.journal)
        with self.assertRaisesRegex(ValueError, 'symlink'):
            with timing.span(link, 'no'):
                self.fail('ran work with a substituted journal')
        end = json.loads(lines[1])
        end['binding'] = {'commit': 'changed'}
        self.journal.write_text(lines[0] + '\n' + json.dumps(end) + '\n')
        with self.assertRaisesRegex(ValueError, 'binding changed'):
            timing.read(self.journal)

    def test_failed_repaired_retargeted_attempts_do_not_reset_clock(self):
        history = [
            {'id': 1, 'at': 10, 'kind': 'batch-frozen', 'payload': {'batch': 'old'}},
            {'id': 2, 'at': 120, 'kind': 'combined-validation-started', 'payload': {'batch': 'old'}},
            {'id': 3, 'at': 300, 'kind': 'batch-frozen', 'payload': {'batch': 'new'}},
            {'id': 4, 'at': 550, 'kind': 'batch-settled', 'payload': {'batch': 'new'}},
            {'id': 5, 'at': 900, 'kind': 'batch-settled', 'payload': {'batch': 'other'}},
        ]
        attempts = [
            {'name': 'full-preflight', 'binding': {'batch': 'old'}, 'started_at': 100, 'status': 'failed'},
            {'name': 'full-preflight', 'binding': {'batch': 'new'}, 'started_at': 400, 'status': 'passed'},
        ]
        result = summarize(history, attempts, ['old', 'new'], now=1000)
        self.assertEqual(result['validation_to_settlement_seconds'], 450)
        self.assertEqual(result['batch_delivery_seconds'], 540)
        self.assertEqual(len(result['attempts']), 2)
        self.assertFalse(result['known_missing_preflight_evidence'])
        self.assertEqual(result['clock_coverage'], 'observed-journals-only')
        partial = summarize(history, attempts[1:], ['old', 'new'], now=1000)
        self.assertTrue(partial['known_missing_preflight_evidence'])
        absent = summarize(history, [], ['old', 'new'], now=1000)
        self.assertIsNone(absent['validation_to_settlement_seconds'])
        self.assertTrue(absent['known_missing_preflight_evidence'])

    def test_unfinished_clock_keeps_growing(self):
        attempts = [{'name': 'full-preflight', 'binding': {'batch': 'one'}, 'started_at': 100,
                     'status': 'unfinished'}]
        value = summarize([], attempts, ['one'], now=700)
        self.assertEqual(value['status'], 'in-progress')
        self.assertEqual(value['validation_to_settlement_seconds'], 600)

    def test_verifier_retains_failure_and_unexecuted_analysis_separately(self):
        import sys
        import verify
        report = self.journal.with_name('report.json')
        stages = (verify.Stage('failure', 'repository', (sys.executable, '-c', 'raise SystemExit(1)'), 'fixture'),
                  verify.Stage('required-analysis-tests', 'required-analysis',
                               (sys.executable, '-c', 'raise AssertionError("should not run")'), 'fixture'))
        with patch.object(verify, 'stages', return_value=stages), \
                patch.object(verify, 'environment_metadata', return_value={}), \
                patch.object(verify, 'git_metadata', return_value={'commit': 'fixture'}), \
                patch.object(verify, 'worktree_status', return_value=''), \
                patch.object(verify, 'test_selection_failures', return_value=({}, [])), \
                patch.object(verify, 'ANALYSIS_REPORT', self.journal.with_name('analysis.json')):
            code = verify.main(['--report-only', '--report', str(report),
                                '--measurements', str(self.journal.with_name('measurements.jsonl'))])
        self.assertEqual(code, 1)
        value = json.loads(report.read_text())
        self.assertEqual(value['stage_outcomes'], {'failure': 'failed', 'required-analysis-tests': 'unexecuted'})
        events = timing.read(value['timing_journal'])
        self.assertEqual([(event['name'], event['status']) for event in events], [('failure', 'failed')])


if __name__ == '__main__':
    unittest.main()
