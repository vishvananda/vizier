"""Narrow and full predict the characterization refresh's refusal of a carried baseline from Git alone."""

import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_integrator_characterization_staleness as staleness
import card_agent_integrator_preflight as preflight

BASELINE = 'policy/card-scale-behavior.json'
CASE = 'compliance/cases/sets/2ED/balance.mtg'


def baseline(event):
    return json.dumps({'schema': 1, 'hash_domains': {}, 'cases': [
        {'cluster': 'c', 'card': 'Balance', 'case': CASE, 'command_trace_hash': 'trace', 'event_chain_hash': event}]},
        indent=2) + '\n'


class Repository(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.git('init', '-q')
        self.git('config', 'user.name', 'Vizier Card Integrator')
        self.git('config', 'user.email', 'card-agent@vizier.invalid')
        self.write(BASELINE, baseline('target'))
        self.write(CASE, 'case\n')
        self.write('fixtures/cards/sets/2ED/candidates.jsonl', '{"name": "Balance"}\n')
        self.write('crates/vizier-magic/src/lib.rs', '// engine\n')
        self.write('scripts/tool.py', 'print(1)\n')
        self.target = self.commit('Target')

    def git(self, *arguments, name='Vizier Card Integrator'):
        return subprocess.run(('git', '-c', f'user.name={name}', '-c', 'user.email=card-agent@vizier.invalid',
                               *arguments), cwd=self.root, check=True, capture_output=True, text=True).stdout.strip()

    def write(self, path, text):
        (self.root / path).parent.mkdir(parents=True, exist_ok=True)
        (self.root / path).write_text(text)

    def commit(self, message, name='Vizier Card Integrator'):
        self.git('add', '-A')
        self.git('commit', '-qm', message, name=name)
        return self.git('rev-parse', 'HEAD')

    def normalize(self, event):
        self.write(BASELINE, baseline(event))
        return self.commit(staleness.NORMALIZATION[1], name=staleness.NORMALIZATION[0])

    def finding(self):
        return staleness.finding(self.root, self.target)


class StalenessTests(Repository):
    def test_a_baseline_left_as_the_targets_passes_whatever_else_changed(self):
        """The refresh accepts the target's own hashes and re-records them, so changed inputs alone are fine."""
        self.write('fixtures/cards/sets/2ED/candidates.jsonl', '{"name": "Balance"}\n{"name": "Channel"}\n')
        self.write('crates/vizier-magic/src/lib.rs', '// engine, changed\n')
        self.commit('Add a card')
        self.assertIsNone(self.finding())

    def test_a_hand_recorded_baseline_is_refused_with_the_restore(self):
        """Batch a9a5978c: a round re-recorded event hashes by hand; normalization then regenerated the catalogs."""
        self.write(BASELINE, baseline('by hand'))
        commit = self.commit('Refresh characterization event hashes for catalogs')
        found = self.finding()
        self.assertEqual(found['check'], 'characterization-baseline')
        self.assertIn(f'{commit[:12]} ("Refresh characterization event hashes for catalogs") recorded it outside '
                      'normalization', found['message'])
        self.assertIn('unproven characterization hash', found['message'])
        self.assertEqual(found['command'], f'git restore --source={self.target} -- {BASELINE} && git add {BASELINE} '
                                           "&& git commit -m 'Restore the target characterization baseline'")
        subprocess.run(found['command'], shell=True, cwd=self.root, check=True, capture_output=True)
        self.assertIsNone(self.finding())

    def test_normalizations_own_baseline_passes_until_an_input_changes(self):
        self.write('fixtures/cards/sets/2ED/candidates.jsonl', '{"name": "Balance", "publication_state": "x"}\n')
        self.commit('Merge a packet')
        written = self.normalize('proved')
        self.assertIsNone(self.finding())
        self.write('scripts/tool.py', 'print(2)\n')
        self.commit('Repair a script')                        # not a characterization input
        self.assertIsNone(self.finding())
        self.write('fixtures/cards/sets/2ED/candidates.jsonl', '{"name": "Balance"}\n{"name": "Channel"}\n')
        self.commit('Add a card after the full gate')
        found = self.finding()
        self.assertIn(f'1 characterization input(s) changed since normalization recorded it at {written[:12]} '
                      f'("{staleness.NORMALIZATION[1]}"): fixtures/cards/sets/2ED/candidates.jsonl', found['message'])

    def test_a_baseline_normalization_wrote_on_an_earlier_target_is_refused(self):
        """A retained round carried onto a newer main: the retarget's merge brings the old proof along."""
        self.normalize('proved on the old target')
        retained = self.git('rev-parse', 'HEAD')
        self.git('checkout', '-q', self.target)
        self.write('crates/vizier-magic/src/lib.rs', '// main advanced\n')
        self.target = self.commit('Main advances')
        self.git('merge', '-q', '--no-edit', retained)
        self.assertIn('on an earlier target', self.finding()['message'])

    def test_a_merge_that_resolves_the_baseline_is_refused(self):
        self.git('checkout', '-q', '-b', 'side')
        self.write(BASELINE, baseline('side'))
        self.commit('Side')
        self.git('checkout', '-q', '-')
        self.write(BASELINE, baseline('other'))
        self.commit('Other')
        subprocess.run(('git', 'merge', '-q', 'side'), cwd=self.root, capture_output=True)
        self.write(BASELINE, baseline('resolved'))
        self.git('add', '-A')
        self.git('commit', '-qm', 'Merge side', '--no-edit')
        self.assertIn('a merge resolved it', self.finding()['message'])

    def test_a_tree_without_the_baseline_has_nothing_to_predict(self):
        self.git('rm', '-q', BASELINE)
        self.commit('No baseline')
        self.assertIsNone(self.finding())


class PreflightTests(Repository):
    def test_narrow_reports_it_first_and_full_refuses_before_case_parse(self):
        self.write('scripts/run-rust-tests.py', 'import sys\nsys.exit(0)\n')
        for name in ('Cargo.toml', 'Cargo.lock'):
            self.write(name, '')
        self.write(BASELINE, baseline('by hand'))
        self.commit('Refresh characterization event hashes for catalogs')
        evidence = self.root.parent / (self.root.name + '-evidence')
        ran = ([], {'lane': 'release', 'cases': 0, 'log': 'cases.log'})
        with mock.patch.object(preflight, 'NARROW_STAGES', ()), \
                mock.patch.object(preflight, 'parse_cases', return_value=([], {'cases': 0, 'log': 'parse.log'})), \
                mock.patch.object(preflight.conformance, 'check_changed', return_value=ran), \
                mock.patch.object(preflight.conformance, 'check_all', return_value=ran):
            result = preflight.narrow(self.root, evidence, base=self.target)
        self.assertEqual(result['failures'][0]['check'], 'characterization-baseline')
        request = {'batch': 'b', 'round': 1, 'head': self.target, 'target': self.target, 'manifest_digest': 'd'}
        with mock.patch.object(preflight, 'check_report', return_value={}) as checked, \
                mock.patch.object(preflight, 'parse_cases', side_effect=AssertionError('case-parse ran')):
            full = preflight.full({}, request, self.root, {}, evidence)
        checked.assert_called_once()
        self.assertEqual((full['status'], [item['check'] for item in full['failures']]),
                         ('failed', ['characterization-baseline']))
        self.assertIn('restores TASK.target', full['next_action'])

    def test_the_plan_names_the_restore_first(self):
        found = {'check': 'characterization-baseline', 'message': 'restore it: git restore ...'}
        with mock.patch.object(preflight, 'authority', return_value={'observed_main': 't', 'handoff': []}), \
                mock.patch.object(preflight, 'current_target'), \
                mock.patch.object(preflight, 'characterization_baseline', return_value=found), \
                mock.patch.object(preflight, 'semantic_risks', return_value={}), \
                mock.patch('card_agent_validation_scope.supported', return_value=False):
            value = preflight.plan({}, {'target': self.target, 'manifest': {'obligations': {}}}, self.root)
        self.assertEqual(value['characterization_baseline'], found)
        self.assertTrue(value['next_action'].startswith('First restore the characterization baseline: restore it'))
        self.assertIn('--checks narrow --report PATH', value['next_action'])


if __name__ == '__main__':
    unittest.main()
