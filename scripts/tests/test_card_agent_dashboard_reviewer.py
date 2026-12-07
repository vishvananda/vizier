import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import card_agent_dashboard_integrator as integrator
import card_agent_dashboard_reviewer as reviewer


class ReviewerProjectionTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name).resolve()
        self.batch = 'a' * 24
        self.transport = self.root / 'batches' / self.batch / ('review-' + 'b' * 12) / 'transport'
        self.transport.mkdir(parents=True)
        self.prepared = self.transport.parent / 'prepared.json'
        self.prepared.write_text(json.dumps({'job': {'job_id': 'optimistic-review-' + self.batch + '-remote-' + 'c' * 12},
                                             'private': 'secret evidence'}))
        (self.transport / 'claude-events.jsonl').write_text('private transcript')
        self.line = (f'{os.getuid()} 123 S /usr/bin/python3 /runtime/scripts/card-agent-claude.py exec '
                     f'--model claude-opus-5 --effort high --output {self.transport}/result.json -')
        self.census = self.enterContext(patch.object(reviewer, 'census', return_value=[self.line]))

    def test_live_reviewer_is_visible_when_integrator_is_idle(self):
        result = integrator.with_reviewers(integrator.read(None), reviewer.read(self.root))
        self.assertEqual(result['status'], 'running')
        row, = result['executions']
        self.assertEqual((row['role'], row['model'], row['effort']), ('reviewer', 'claude-opus-5', 'high'))
        self.assertEqual(row['batch'], self.batch)
        self.assertIsNotNone(row['activity_at'])
        self.assertNotIn('private', json.dumps(result))
        self.assertNotIn(str(self.root), json.dumps(result))

    def test_finished_foreign_zombie_and_unrelated_processes_are_not_live(self):
        for lines in ([], [self.line.replace(str(os.getuid()) + ' 123', '999999 123', 1)],
                      [self.line.replace('123 S ', '123 Z ', 1)],
                      ['123 456 S /bin/bash -c ' + self.line]):
            with self.subTest(lines=lines):
                self.census.return_value = lines
                self.assertEqual(reviewer.read(self.root)['executions'], [])

    def test_corrupt_or_escaped_evidence_never_hides_another_live_review(self):
        self.census.return_value = [self.line.replace(str(self.root), '/unrelated'), self.line]
        self.assertEqual(len(reviewer.read(self.root)['executions']), 1)
        self.prepared.write_text('{')
        self.assertEqual(reviewer.read(self.root)['status'], 'unavailable')
        self.assertEqual(reviewer.read(self.root)['executions'], [])

    def test_probe_failure_is_unknown_and_missing_configuration_is_explicit(self):
        self.census.side_effect = subprocess.TimeoutExpired('ps', 2)
        self.assertEqual(reviewer.read(self.root)['status'], 'unavailable')
        self.assertEqual(reviewer.read(None)['status'], 'not configured')


if __name__ == '__main__':
    unittest.main()
