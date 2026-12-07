"""A template-unit migration is accepted only when its template covers every exemplar and drops no hand-case rule."""

import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_foundation_family as foundation_family
import card_agent_migration_acceptance as acceptance
import card_agent_migration_planner as planner


def job(kind='template-unit'):
    unit = {'unit': '{M}: Add {M} or {M}.', 'completes_hand_cased': 1,
            'exemplar_cards': [{'name': 'Azorius Guildgate', 'oracle_id': '00000000-0000-4000-8000-000000000001',
                                'set': 'RTR'}],
            'exemplar_cases': ['compliance/cases/sets/RTR/azorius-guildgate.mtg']}
    value = planner.build_job('a' * 40, 'template-unit', unit, {}, '/m.json', 'c' * 64)
    value['migration']['kind'] = kind
    return value


def case(*rules):
    return 'compliance = 3;\nid = "x";\ncovers = [' + ', '.join(f'"{rule}"' for rule in rules) + '];\n'


class AcceptanceTests(unittest.TestCase):
    def test_covers_reads_the_case_header(self):
        self.assertEqual(acceptance.covers(case('305.1', '106.1')), {'305.1', '106.1'})
        self.assertEqual(acceptance.covers('compliance = 3;\n'), set())

    def test_the_view_is_the_family_foundation_whose_template_gate_the_unit_must_pass(self):
        seen = acceptance.view(job(), ['dual-mana'])
        self.assertEqual(foundation_family.families(seen), ['dual-mana'])
        self.assertEqual(seen['cards'], [{'name': 'Azorius Guildgate',
                                          'oracle_id': '00000000-0000-4000-8000-000000000001',
                                          'source': {'set': 'RTR'}}])

    def test_a_hand_case_rule_no_generated_case_covers_is_a_drop(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            path = root / 'compliance/cases/sets/RTR/azorius-guildgate.mtg'
            path.parent.mkdir(parents=True)
            path.write_text(case('305.1', '614.1c'))
            generated = {'set.RTR.azorius_guildgate.mana': ('RTR', 'stem', case('106.1', '305.1'), 'check')}
            self.assertEqual(acceptance.dropped_rules(root, job(), generated), ['614.1c'])
            generated['set.RTR.azorius_guildgate.tapped'] = ('RTR', 'stem', case('614.1c'), 'check')
            self.assertEqual(acceptance.dropped_rules(root, job(), generated), [])

    def test_only_template_units_have_an_acceptance_and_a_unit_must_change_the_registry(self):
        with self.assertRaisesRegex(ValueError, 'acceptance is migration-check'):
            acceptance.check('/r', job('text-form'), '/adapter')
        inside = mock.patch.object(acceptance.class_tree, 'inside', return_value=True)
        inside.start()
        self.addCleanup(inside.stop)
        with mock.patch.object(acceptance, 'changed_families', return_value=[]):
            with self.assertRaisesRegex(ValueError, 'changes no family'):
                acceptance.templates('/r', job())
        with mock.patch.object(acceptance, 'changed_families', return_value=['dual-mana']), \
                mock.patch.object(acceptance.foundation_template, 'worktree_templates', return_value={}):
            with self.assertRaisesRegex(ValueError, 'declare none'):
                acceptance.templates('/r', job())

    def test_every_exemplar_must_be_covered_before_the_template_gate_runs(self):
        exit_check = mock.Mock()
        with mock.patch.object(acceptance.class_tree, 'inside', return_value=True), \
                mock.patch.object(acceptance, '_templates', return_value={'dual-mana': ['foundation.mana.dual']}), \
                mock.patch.object(acceptance, 'uncovered', return_value=['Azorius Guildgate']), \
                mock.patch.object(acceptance.foundation_template, 'exit_check', exit_check):
            with self.assertRaisesRegex(ValueError, 'does not cover every exemplar yet: Azorius Guildgate'):
                acceptance.check('/r', job(), '/adapter')
        exit_check.assert_not_called()

    def accept(self, root, dropped):
        generated = {'set.RTR.azorius_guildgate.mana': ('RTR', 'stem', case('305.1'), 'check')}
        with mock.patch.object(acceptance.class_tree, 'inside', return_value=True), \
                mock.patch.object(acceptance, '_templates', return_value={'dual-mana': ['foundation.mana.dual']}), \
                mock.patch.object(acceptance, 'uncovered', return_value=[]), \
                mock.patch.object(acceptance, 'generated_cases', return_value=generated), \
                mock.patch.object(acceptance, 'dropped_rules', return_value=dropped), \
                mock.patch.object(acceptance.foundation_template, 'exit_check', return_value={'evidence': {}}) as gate:
            return acceptance.check(root, job(), '/adapter', pending=['set.X.y']), gate

    def test_an_accepted_unit_reports_its_families_templates_and_generated_cases(self):
        with tempfile.TemporaryDirectory() as directory:
            evidence, gate = self.accept(directory, [])
        self.assertEqual((evidence['families'], evidence['generated_cases'], evidence['dropped']),
                         (['dual-mana'], ['set.RTR.azorius_guildgate.mana'], {}))
        seen = gate.call_args.args[1]
        self.assertEqual((seen['job_kind'], gate.call_args.args[3]), ('typed-foundation', ['set.X.y']))

    def test_a_dropped_rule_is_accepted_only_when_named_with_why_and_a_stale_name_is_refused(self):
        subject = job()['migration']['subject']
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            with self.assertRaisesRegex(ValueError, 'no generated case covers: 601.2h'):
                self.accept(root, ['601.2h'])
            (root / 'policy').mkdir()
            drops = root / acceptance.DROPS
            drops.write_text(json.dumps({'schema': 1, 'drops': {subject: {'601.2h': 'the cost is not the unit'}}}))
            evidence, _ = self.accept(root, ['601.2h'])
            self.assertEqual(evidence['dropped'], {'601.2h': 'the cost is not the unit'})
            with self.assertRaisesRegex(ValueError, 'does not drop: 601.2h'):
                self.accept(root, [])
            drops.write_text(json.dumps({'schema': 1, 'drops': {subject: {'601.2h': ' '}}}))
            with self.assertRaisesRegex(ValueError, 'short reason'):
                self.accept(root, ['601.2h'])


if __name__ == '__main__':
    unittest.main()
