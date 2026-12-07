"""The baseline tool shares authority and capacity without mutating the card batch."""

import json
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

import card_agent_integrator_baseline_prepare as preparation
import card_agent_integrator_preflight as preflight
import test_card_agent_integrator_preflight as fixtures


class BaselinePreparationTests(unittest.TestCase):
    def setUp(self):
        self.f = fixtures.PreflightTests()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)

    def test_checked_preparation_retains_the_original_request_and_card_worktree(self):
        before = self.f.snapshot()
        def prepare(root, target, directory):
            self.assertEqual(root, self.f.root)
            self.assertEqual(target, self.f.request['target'])
            directory.mkdir()
            (directory / 'prepared.json').write_text('{}')
            return {'commit': '1' * 40, 'changes': [{'case': 'retained case', 'hashes': {}}]}
        with patch.object(preparation.baseline, 'prepare', side_effect=prepare):
            value = preparation.run(self.f.f.config, self.f.request, self.f.root, self.f.report,
                                    self.f.f.root / 'checks')
        self.assertEqual(value['status'], 'prepared', value)
        self.assertFalse(value['submitted'])
        self.assertFalse(value['validated'])
        self.assertEqual(value['proposal_commit'], '1' * 40)
        self.assertEqual(self.f.snapshot(), before)

    def test_cli_returns_checked_continuation_before_building_on_a_moved_target(self):
        target = self.f.f.advance_main()
        before = self.f.snapshot()
        config, request, report = [self.f.f.root / name for name in ('config.json', 'request.json', 'report.json')]
        for path, value in ((config, self.f.f.config), (request, self.f.request), (report, self.f.report)):
            path.write_text(json.dumps(value))
        result = subprocess.run([sys.executable, str(preflight.ROOT / 'scripts/card-agent-integrator-preflight.py'),
            '--config', str(config), '--request', str(request), '--root', str(self.f.root),
            '--report', str(report), '--checks', 'target-baseline'], text=True, capture_output=True)
        self.assertEqual(result.returncode, 1, result.stderr)
        value = json.loads(result.stdout)
        self.assertEqual(value['status'], 'held', value)
        self.assertEqual(value['checkpoint_reply']['continue_on_main'], target)
        self.assertEqual(self.f.snapshot(), before)

    def test_capacity_hold_and_unavailable_authority_never_start_a_target_probe(self):
        with patch.object(preparation.baseline, 'prepare') as prepare, \
                patch.object(preflight, 'authority', side_effect=OSError('coordinator unavailable')):
            value = preparation.run(self.f.f.config, self.f.request, self.f.root, self.f.report,
                                    self.f.f.root / 'checks')
        self.assertEqual(value['status'], 'failed')
        self.assertIn('coordinator unavailable', value['failures'][0]['message'])
        prepare.assert_not_called()
        from contextlib import contextmanager
        @contextmanager
        def capacity(*args, **kwargs):
            yield {'status': 'held', 'reason': 'occupied'}
        with patch.object(preparation.baseline, 'prepare') as prepare, patch.object(preparation, 'owned', capacity):
            value = preparation.run(self.f.f.config, self.f.request, self.f.root, self.f.report,
                                    self.f.f.root / 'checks')
        self.assertEqual(value['status'], 'held')
        prepare.assert_not_called()


if __name__ == '__main__':
    unittest.main()
