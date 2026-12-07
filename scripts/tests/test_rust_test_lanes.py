"""The primary and analysis lanes jointly own every required native test."""

from dataclasses import replace
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import rust_test_lanes as lanes
from test_run_rust_tests import runner
from test_verify import verify


def stage(name, group, names=(), seconds=0):
    return verify.StageResult(name, group, (), 'test', {}, {}, tuple(names),
                              verify.utc_now(), seconds, 0, 0, 0, test_execution=True)


class AnalysisLaneTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        policy = self.root / lanes.POLICY
        policy.parent.mkdir()
        self.policy = {'schema': 1, 'tests': [{'name': 'crate::slow', 'reason': 'Bounded exhaustive analysis'}]}
        policy.write_text(json.dumps(self.policy))
        (self.root / 'scripts').mkdir()
        (self.root / 'scripts/verify.py').write_text("Stage('required-analysis-tests', 'required-analysis')\n")
        (self.root / '.gitignore').write_text('target/\n')
        for args in (('init', '-q'), ('config', 'user.name', 'Test'), ('config', 'user.email', 'test@example.test'),
                     ('add', '.'), ('commit', '-qm', 'Required analysis policy')):
            subprocess.run(['git', *args], cwd=self.root, check=True, capture_output=True)
        self.target = self.root / 'target'
        self.target.mkdir()
        self.binary = self.target / 'crate-0123456789abcdef'
        self.write_binary()
        self.case = runner.TestCase(runner.TestBinary(self.binary, 'crate', ('lib',), self.root/'lib.rs'), 'slow')
        self.report = self.target / 'analysis.json'

    def write_binary(self, status='ok'):
        self.binary.write_text(f'''#!{sys.executable}
import sys
from pathlib import Path
if '--list' in sys.argv:
    print('fast: test\\nslow: test')
else:
    names = sorted(name for name in sys.argv[1:] if name in ('fast', 'slow'))
    print('\\nrunning ' + str(len(names)) + (' test' if len(names) == 1 else ' tests'), flush=True)
    for name in names:
        with Path(__file__).with_name('executed.txt').open('a') as out: out.write(name+'\\n')
        print('test ' + name + ' ... ' + {status!r}, flush=True)
    ignored = len(names) if {status!r} == 'ignored' else 0
    print('\\ntest result: ok. ' + str(len(names)-ignored) + ' passed; 0 failed; ' + str(ignored) +
          ' ignored; 0 measured; 0 filtered out; finished in 0.00s\\n', flush=True)
''')
        self.binary.chmod(0o755)

    def value(self, seconds=1):
        return lanes.report(self.root, [runner.TestResult(self.case, 0, seconds, '')], seconds)

    def execute(self, lane, process_mode='batched'):
        with patch.object(runner, 'ROOT', self.root), patch.dict(os.environ, {'VIZIER_RUST_TEST_JOBS': '1'}):
            return runner.run_tests([self.case.binary], runner.ProcessRegistry(), process_mode,
                                    lane=lane, report_path=self.report)

    def test_each_lane_executes_its_partition_once_using_the_same_binary(self):
        self.assertEqual(self.execute('primary'), 0)
        self.assertEqual((self.target / 'executed.txt').read_text().splitlines(), ['fast'])
        self.assertEqual(self.execute('analysis', 'isolated'), 0)
        self.assertEqual((self.target / 'executed.txt').read_text().splitlines(), ['fast', 'slow'])
        value, errors = lanes.read_report(self.report, self.root)
        self.assertEqual(errors, [])
        self.assertEqual([row['name'] for row in value['tests']], ['crate::slow'])

    def test_keep_going_runs_every_test_after_a_failure(self):
        """An integrator that saw one failure per ten-minute gate needs the whole list at once."""
        script = self.binary.read_text().replace(
            "    names = sorted", "    if 'fast' in sys.argv[1:]:\n        print('boom'); sys.exit(101)\n    names = sorted")
        self.binary.write_text(script)
        executed = self.target / 'executed.txt'
        with patch.object(runner, 'ROOT', self.root), patch.dict(os.environ, {'VIZIER_RUST_TEST_JOBS': '1'}):
            registry = runner.ProcessRegistry()
            self.assertEqual(runner.run_tests([self.case.binary], registry, 'isolated', lane='all',
                                              report_path=self.report, report_only=True), 1)
            self.assertFalse(executed.exists())  # the failure canceled the test behind it
            self.assertEqual(runner.run_tests([self.case.binary], runner.ProcessRegistry(), 'isolated', lane='all',
                                              report_path=self.report, report_only=True, keep_going=True), 1)
        self.assertEqual(executed.read_text().splitlines(), ['slow'])

    def test_ignored_analysis_case_fails_even_with_a_successful_process(self):
        self.write_binary('ignored')
        self.assertEqual(self.execute('analysis'), 1)
        value, errors = lanes.read_report(self.report, self.root)
        self.assertTrue(errors)
        self.assertFalse(value['complete'])
        self.assertEqual(self.execute('all'), 1)

    def test_standalone_analysis_deadline_stops_and_reports_incomplete_work(self):
        script = self.binary.read_text().replace("    names = sorted", "    import time\n    time.sleep(60)\n    names = sorted")
        self.binary.write_text(script)
        with patch.object(lanes, 'LIMIT_SECONDS', 0.1):
            self.assertEqual(self.execute('analysis'), 1)
            value = json.loads(self.report.read_text())
        self.assertFalse(value['passed'])
        self.assertFalse(value['complete'])
        self.assertEqual(value['tests'][0]['result_code'], 130)

    def test_missing_or_duplicate_compiled_cases_cannot_shrink_coverage(self):
        with self.assertRaisesRegex(ValueError, 'missing from the compiled inventory'):
            lanes.partition([SimpleNamespace(selection_name='crate::fast')], {'crate::slow'})
        with self.assertRaisesRegex(ValueError, 'duplicate identities'):
            lanes.partition([self.case, self.case], {'crate::slow'})

    def test_policy_rejects_duplicate_unexplained_or_pattern_selections(self):
        for tests in ([self.policy['tests'][0]] * 2, [{'name': 'crate::*', 'reason': 'scope'}],
                      [{'name': 'crate::slow', 'reason': ''}]):
            (self.root / lanes.POLICY).write_text(json.dumps({'schema': 1, 'tests': tests}))
            with self.assertRaises(ValueError): lanes.policy(self.root)
        path = self.root / lanes.POLICY
        external = self.target / 'policy.json'
        external.write_text(json.dumps(self.policy))
        path.unlink()
        path.symlink_to(external)
        with self.assertRaisesRegex(ValueError, 'bounded regular file'): lanes.policy(self.root)

    def test_report_refuses_stale_source_missing_results_and_cancellation(self):
        original = self.value()
        for change in ('source', 'missing', 'duplicate', 'canceled', 'infinite'):
            value = json.loads(json.dumps(original))
            if change == 'source': value['source']['commit'] = '0' * 40
            elif change == 'missing': value['tests'] = []
            elif change == 'duplicate': value['tests'] *= 2
            elif change == 'canceled': value['tests'][0]['result_code'] = 130
            else: value['tests'][0]['elapsed_seconds'] = float('inf')
            self.report.write_text(json.dumps(value))
            self.assertTrue(lanes.read_report(self.report, self.root)[1], change)
        self.report.write_text('[]')
        self.assertTrue(lanes.read_report(self.report, self.root)[1])

    def test_analysis_has_enforced_individual_and_aggregate_budgets(self):
        value = self.value(lanes.TEST_LIMIT_SECONDS)
        self.assertTrue(value['passed'])
        self.assertFalse(self.value(lanes.TEST_LIMIT_SECONDS + 0.01)['passed'])
        value['elapsed_seconds'] = lanes.LIMIT_SECONDS + 0.01
        self.assertTrue(lanes.failures(value, {'crate::slow'}, lanes.source(self.root)))
        over = lanes.TEST_LIMIT_SECONDS + 1
        diagnostic = lanes.report(self.root, [runner.TestResult(self.case, 0, over, '')], over, enforce_budgets=False)
        self.report.write_text(json.dumps(diagnostic))
        self.assertTrue(lanes.read_report(self.report, self.root)[1])
        self.assertEqual(lanes.read_report(self.report, self.root, enforce_budgets=False)[1], [])

    def test_primary_and_analysis_timers_do_not_spend_each_others_allowance(self):
        results = [stage('workspace-tests', 'rust-tests', seconds=590),
                   stage(lanes.STAGE, lanes.GROUP, seconds=lanes.LIMIT_SECONDS - 1)]
        primary = next(row for row in verify.stages() if row.name == 'workspace-tests')
        adjacent = next(row for row in verify.stages() if row.name == lanes.STAGE)
        self.assertEqual(verify.stage_timeout_seconds(primary, results, 600), 10)
        self.assertEqual(verify.stage_timeout_seconds(adjacent, results, 600), 1)
        self.assertEqual(verify.test_execution_seconds(results), 590)
        self.assertEqual(verify.test_execution_seconds(results, analysis=True), lanes.LIMIT_SECONDS - 1)
        self.assertTrue(primary.test_execution and adjacent.test_execution)
        self.assertIn('--run-only', adjacent.command)

    def test_canonical_inventory_requires_the_exact_union_and_partition(self):
        names = ['crate::fast', 'crate::slow']
        inventory = self.target / 'inventory.json'
        inventory.write_text(json.dumps({'canonical_stage': 'workspace-tests', 'selected_test_count': 2,
            'selected_tests_sha256': hashlib.sha256(('\n'.join(names)+'\n').encode()).hexdigest(),
            'selected_tests': names, 'required': names}))
        primary = stage('workspace-tests', 'rust-tests', ['crate::fast'])
        adjacent = stage(lanes.STAGE, lanes.GROUP, ['crate::slow'])
        with patch.object(verify, 'TEST_SELECTION', inventory), patch.object(verify, 'ROOT', self.root):
            self.assertEqual(verify.test_selection_failures([primary, adjacent])[1], [])
            self.assertTrue(verify.test_selection_failures([primary])[1])
            self.assertTrue(verify.test_selection_failures([primary, replace(adjacent, selected_tests=('crate::fast',))])[1])
            self.assertTrue(verify.test_selection_failures([
                replace(primary, selected_tests=('crate::slow',)), replace(adjacent, selected_tests=('crate::fast',))])[1])

if __name__ == '__main__':
    unittest.main()
