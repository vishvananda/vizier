"""Bot failures stay in their explicit lane; backend coverage stays exact."""

import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import rust_bot_test_lane as bot
import card_agent_integrator_proof_sources as proof_sources
from test_run_rust_tests import runner
from test_verify import verify


class BotLaneTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        (self.root / 'policy').mkdir()
        names = ['crate::bot', 'crate::fast', 'crate::slow']
        self.inventory = {'schema_version': 1, 'canonical_stage': 'workspace-tests',
                          'selected_tests': names, 'selected_test_count': len(names),
                          'selected_tests_sha256': hashlib.sha256(('\n'.join(names)+'\n').encode()).hexdigest(),
                          'required': ['crate::fast'], 'separate_lanes': {'bot': ['crate::bot']}}
        (self.root / bot.POLICY).write_text(json.dumps(self.inventory))
        (self.root / runner.lanes.POLICY).write_text(json.dumps(
            {'schema': 1, 'tests': [{'name': 'crate::slow', 'reason': 'Engine reconstruction'}]}))
        subprocess.run(['git', 'init', '-q', str(self.root)], check=True)
        for args in [('config', 'user.name', 'Test'), ('config', 'user.email', 'test@example.test'),
                     ('add', '.'), ('commit', '-qm', 'Explicit bot ownership')]:
            subprocess.run(['git', *args], cwd=self.root, check=True, capture_output=True)
        target = self.root / 'target'
        target.mkdir()
        self.binary = target / 'crate-0123456789abcdef'
        self.report = target / 'bot-report.json'
        self.write_binary()
        self.test_binary = runner.TestBinary(self.binary, 'crate', ('lib',), self.root / 'lib.rs')

    def write_binary(self, mode='ok'):
        self.binary.write_text(f'''#!{sys.executable}
import sys,time
from pathlib import Path
if '--list' in sys.argv:
    print('bot: test\\nfast: test\\nslow: test')
    sys.exit(0)
names=sorted(name for name in sys.argv[1:] if name in ('bot','fast','slow'))
if 'bot' in names and {mode!r}=='fail': sys.exit(101)
if 'bot' in names and {mode!r}=='deadline': time.sleep(5)
print('\\nrunning '+str(len(names))+(' test' if len(names)==1 else ' tests'),flush=True)
ignored=0
for name in names:
    with Path(__file__).with_name('executed.txt').open('a') as out: out.write(name+'\\n')
    status='ignored' if name=='bot' and {mode!r}=='ignored' else 'ok'
    ignored+=status=='ignored'
    print('test '+name+' ... '+status,flush=True)
print('\\ntest result: ok. '+str(len(names)-ignored)+' passed; 0 failed; '+str(ignored)+
      ' ignored; 0 measured; 0 filtered out; finished in 0.00s\\n',flush=True)
''')
        self.binary.chmod(0o755)

    def execute(self, lane=None):
        arguments = {} if lane is None else {'lane': lane}
        with patch.object(runner, 'ROOT', self.root), patch.dict(os.environ, {'VIZIER_RUST_TEST_JOBS': '1'}):
            return runner.run_tests([self.test_binary], runner.ProcessRegistry(),
                                    report_path=self.report, **arguments)

    def executed(self):
        path = self.binary.with_name('executed.txt')
        return path.read_text().splitlines() if path.exists() else []

    def test_default_backend_excludes_a_failing_bot(self):
        self.write_binary('fail')
        self.assertEqual(runner.parse_args([]).lane, 'backend')
        self.assertEqual(self.execute(), 0)
        self.assertEqual(self.executed(), ['fast', 'slow'])
        self.assertFalse(self.report.exists())
        self.assertEqual(self.execute('bot'), 1)
        self.assertFalse(json.loads(self.report.read_text())['passed'])

    def test_explicit_all_executes_each_partition_once(self):
        self.assertEqual(self.execute('all'), 0)
        self.assertEqual(sorted(self.executed()), ['bot', 'fast', 'slow'])

    def test_bot_report_rejects_ignored_and_records_exact_execution(self):
        self.assertEqual(self.execute('bot'), 0)
        report = json.loads(self.report.read_text())
        self.assertTrue(report['complete'] and report['passed'] and report['budgets_enforced'])
        self.assertEqual(report['source'], bot.source(self.root))
        self.assertEqual([row['name'] for row in report['tests']], ['crate::bot'])
        self.assertEqual(bot.read_report(self.report, self.root), report)
        for changed in [{**report, 'tests': []}, {**report, 'source': {}},
                        {**report, 'budgets_enforced': False}]:
            self.report.write_text(json.dumps(changed))
            with self.assertRaises(ValueError):
                bot.read_report(self.report, self.root)
        self.write_binary('ignored')
        self.assertEqual(self.execute('bot'), 1)
        self.assertFalse(json.loads(self.report.read_text())['passed'])

    def test_bot_deadline_stops_owned_process_and_reports_failure(self):
        self.write_binary('deadline')
        with patch.object(bot, 'LIMIT_SECONDS', 0.1):
            self.assertEqual(self.execute('bot'), 1)
        self.assertEqual(self.executed(), [])
        self.assertFalse(json.loads(self.report.read_text())['passed'])

    def test_bot_ownership_rejects_overlap_missing_duplicates_and_backend_sentinels(self):
        cases = runner.list_cases([self.test_binary])
        with self.assertRaisesRegex(ValueError, 'overlap'):
            bot.partition(cases, frozenset({'crate::bot'}), bot.policy(self.root))
        with self.assertRaisesRegex(ValueError, 'missing'):
            bot.partition(cases[:1], frozenset(), frozenset({'crate::missing'}))
        with self.assertRaisesRegex(ValueError, 'duplicate'):
            bot.partition([*cases, cases[0]], frozenset(), bot.policy(self.root))
        for names in [['crate::bot', 'crate::bot'], ['crate::missing'], ['crate::fast']]:
            inventory = {**self.inventory, 'separate_lanes': {'bot': names}}
            with self.assertRaises(ValueError):
                bot.names(inventory)
        for key, value in [('selected_test_count', 0), ('selected_tests_sha256', 'bad')]:
            with self.assertRaises(ValueError):
                bot.names({**self.inventory, key: value})

    def test_backend_fingerprint_and_compiled_bot_inventory_are_both_checked(self):
        with patch.object(verify, 'TEST_SELECTION', self.root / bot.POLICY), patch.object(verify, 'ROOT', self.root):
            self.assertEqual(verify.selection_failures(['crate::fast'], ['crate::slow'], 'backend',
                                                      bot=['crate::bot']), [])
            self.assertTrue(verify.selection_failures(['crate::fast'], ['crate::slow'], 'backend', bot=[]))
            self.assertTrue(verify.selection_failures(['crate::fast', 'crate::bot'], ['crate::slow'], 'backend'))
            self.assertTrue(verify.selection_failures([], ['crate::slow'], 'backend'))
        self.assertNotIn('bot-tests', {stage.name for stage in verify.stages()})

    def test_card_batches_can_extend_inventory_but_cannot_reassign_bot_ownership(self):
        base = subprocess.check_output(['git', 'rev-parse', 'HEAD'], cwd=self.root, text=True).strip()
        path = self.root / bot.POLICY
        extended = {**self.inventory, 'selected_tests': [*self.inventory['selected_tests'], 'crate::z_new']}
        extended['selected_test_count'] += 1
        extended['selected_tests_sha256'] = hashlib.sha256(
            ('\n'.join(extended['selected_tests']) + '\n').encode()).hexdigest()
        path.write_text(json.dumps(extended))
        for args in [('add', bot.POLICY), ('commit', '-qm', 'Add a card regression')]:
            subprocess.run(['git', *args], cwd=self.root, check=True, capture_output=True)
        self.assertEqual(proof_sources.changed_keys(self.root, base, 'HEAD'), [])
        path.write_text(json.dumps({**extended, 'separate_lanes': {'bot': []}}))
        for args in [('add', bot.POLICY), ('commit', '-qm', 'Reassign bot ownership')]:
            subprocess.run(['git', *args], cwd=self.root, check=True, capture_output=True)
        self.assertEqual(proof_sources.changed_keys(self.root, base, 'HEAD'),
                         [bot.POLICY + ' separate_lanes'])


if __name__ == '__main__':
    unittest.main()
