"""The public validation entrypoints retain cache ownership through their work."""

from contextlib import redirect_stderr, redirect_stdout
import io
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import card_agent_cache_guard as guard
import card_agent_prune_cache as pruning
from test_verify import verify
from test_run_rust_tests import runner


class EntrypointTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        (self.root / 'Cargo.toml').touch()
        (self.root / 'target/debug').mkdir(parents=True)
        (self.root / 'target/debug/sentinel').write_text('keep while validating')
        self.output = io.StringIO()
        self.enterContext(redirect_stdout(self.output))
        self.enterContext(redirect_stderr(self.output))

    def assert_owned(self, *_):
        report = pruning.prune(self.root)
        self.assertEqual(report['status'], 'busy', report)
        self.assertEqual(report['busy_lock'], str(self.root / 'target' / guard.USE_LOCK))
        self.assertTrue((self.root / 'target/debug/sentinel').is_file())
        return 0

    def test_verifier_holds_reader_lease_until_execution_returns(self):
        with patch.object(verify, 'ROOT', self.root), \
                patch.object(verify, 'execute_verification', side_effect=self.assert_owned):
            self.assertEqual(verify.main([]), 0)
        self.assertEqual(pruning.prune(self.root)['status'], 'pruned')

    def test_verifier_plan_and_list_do_not_create_reader_locks(self):
        with patch.object(verify, 'ROOT', self.root), \
                patch.object(verify.validation_plan, 'describe', return_value={}), \
                patch.object(verify.cache_guard, 'use', side_effect=AssertionError('read-only invocation took a lease')):
            self.assertEqual(verify.main(['--plan']), 0)
            self.assertEqual(verify.main(['--list']), 0)
        self.assertFalse((self.root / 'target' / guard.USE_LOCK).exists())

    def test_rust_runner_holds_lease_for_compile_and_run_only(self):
        with patch.object(runner, 'ROOT', self.root), \
                patch.object(runner, 'install_termination_handler'), \
                patch.object(runner, 'execute_tests', side_effect=self.assert_owned):
            for flag in ('--compile-only', '--run-only'):
                self.assertEqual(runner.main([flag, str(self.root / 'manifest.json')]), 0)
        self.assertEqual(pruning.prune(self.root)['status'], 'pruned')

    def test_bad_lease_reports_in_turn_error_before_any_verification(self):
        outside = self.root / 'source-keep'
        outside.write_text('source')
        (self.root / 'target' / guard.USE_LOCK).symlink_to(outside)
        with patch.object(verify, 'ROOT', self.root), \
                patch.object(verify, 'execute_verification', side_effect=AssertionError('unowned execution')):
            self.assertEqual(verify.main([]), 2)
        self.assertIn('cannot complete validation safely', self.output.getvalue())
        self.assertEqual(outside.read_text(), 'source')


if __name__ == '__main__':
    unittest.main()
