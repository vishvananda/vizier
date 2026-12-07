"""Setup refusals are retained as model-visible diagnostics before costly repairs."""

import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_integrator_environment as preparation
import card_agent_optimistic_integrator_worker as worker


class PreparationTests(unittest.TestCase):
    def test_explicit_limits_survive_and_each_batch_gets_writable_temporary_space(self):
        with tempfile.TemporaryDirectory() as temporary:
            directory = Path(temporary)
            inherited = {'CARGO_BUILD_JOBS': '8', 'CHROME_BIN': '/browser', 'SSH_AUTH_SOCK': '/private'}
            with patch.dict(os.environ, inherited, clear=True):
                result = worker.model_environment({'execution_mode': 'trusted-integrator'}, directory)
            self.assertEqual(result['VIZIER_CARD_BUILD_JOBS'], '8')
            self.assertEqual(result['CARGO_BUILD_JOBS'], '8')
            self.assertNotIn('SSH_AUTH_SOCK', result)
            self.assertEqual(Path(result['TMPDIR']), directory / 'runtime/tmp')
            self.assertTrue(Path(result['TMPDIR']).is_dir())

    def test_model_can_see_setup_failure_and_preparation_passes_after_repair(self):
        with tempfile.TemporaryDirectory() as temporary:
            base = Path(temporary)
            source, root, state = base / 'executor', base / 'worktree', base / 'state'
            subprocess.run(['git', 'init', '-q', str(root)], check=True)
            effective = preparation.environment(state, {'PATH': os.environ['PATH'], 'CHROME_BIN': '/browser'})
            def rendered(command, **kwargs):
                kwargs['stdout'].write('INTEGRATOR_READY\n')
                return subprocess.CompletedProcess(command, 0)
            with patch.object(preparation, 'ROOT', source), patch.object(preparation, 'bounded_run', side_effect=rendered):
                failed = preparation.prepare(root, state, effective)
                self.assertEqual(failed['status'], 'needs-repair')
                self.assertEqual(failed['failures'][0]['check'], 'snapshots')
                self.assertIn('pinned', failed['failures'][0]['next_action'])
                (source / 'research/snapshots').mkdir(parents=True)
                for name in preparation.snapshots.SNAPSHOTS:
                    (source / 'research/snapshots' / name).write_bytes(b'pinned test source')
                passed = preparation.prepare(root, state, effective)
            self.assertEqual(passed['status'], 'prepared', passed)
            self.assertEqual(passed['failures'], [])
            self.assertEqual(json.loads((state / 'preparation.json').read_text()), passed)
            self.assertEqual(list((root / '.git').glob('integrator-write-probe-*')), [])
            self.assertEqual(list((state / 'runtime').glob('browser-*')), [])


if __name__ == '__main__':
    unittest.main()
