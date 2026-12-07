"""The Equipment kind and its plain-bonus shape: `Equipped creature gets +N/+N.` over `Equip {N}`.

The engine-side half (the template passes, its mutant fails, generated cases pass) runs on the adapter through
`card_class_cases.py mutations equip-pump --card 10E:"Leonin Scimitar"`. These tests pin what is decided without
it: which cards the shape matches, what the class compiler must report, and what the generated case says.
"""
from __future__ import annotations

import json
from pathlib import Path
import subprocess
import unittest
from unittest.mock import patch

import card_agent_foundation_opt_out as opt_out
import card_agent_foundation_template as foundation_template
import card_agent_proven_features as proven_features
import card_class_cases as classes
import card_class_equipment as equipment
import card_class_mutation as mutation
import card_class_shapes as shapes
import registry_fixture

ROOT = Path(__file__).resolve().parents[2]
TEMPLATE = 'foundation.effects.equip_pump_attaches_generic_bonus'


def blade(text: str = 'Equipped creature gets +1/+1.\nEquip {1}', **changes) -> dict:
    card = {'name': 'Test Blade', 'oracle_id': 'eeeeeeee-eeee-eeee-eeee-eeeeeeeeeeee', 'layout': 'normal',
            'type_line': 'Artifact — Equipment', 'colors': [], 'oracle_text': text, 'keywords': ['Equip'],
            'mana_cost': '{2}'}
    return {**card, **changes}


def template() -> tuple[str, str]:
    path = classes.foundation_cases(ROOT)[TEMPLATE]
    return classes.template_text(path)


class KindTests(unittest.TestCase):
    def test_an_artifact_with_the_equipment_subtype_and_no_stats_is_the_equipment_kind(self) -> None:
        for card, kind in ((blade(), 'equipment'),
                           (blade(type_line='Legendary Artifact — Equipment'), 'equipment'),
                           (blade(type_line='Artifact — Equipment', power='1', toughness='1'), None),
                           (blade(type_line='Artifact'), 'artifact'),
                           (blade(type_line='Artifact — Vehicle'), 'artifact'),
                           (blade(type_line='Artifact Creature — Equipment Golem', power='2', toughness='2'), 'creature'),
                           (blade(type_line='Enchantment — Aura'), None)):
            with self.subTest(card=card['type_line']):
                self.assertEqual(shapes.kind_of(card), kind)


class MatchingTests(unittest.TestCase):
    def test_the_whole_text_is_the_bonus_over_the_generic_equip_cost(self) -> None:
        for text, expected in (
                ('Equipped creature gets +1/+1.\nEquip {1}', equipment.EquipPumpParameters(1, 1, ('{1}',))),
                ('Equipped creature gets +1/+1. (Reminder.)\nEquip {1} (Equip only as a sorcery.)',
                 equipment.EquipPumpParameters(1, 1, ('{1}',))),
                ('Equipped creature gets +4/+0.\nEquip {5}', equipment.EquipPumpParameters(4, 0, ('{5}',))),
                ('Equipped creature gets -1/-1.\nEquip {2}', equipment.EquipPumpParameters(-1, -1, ('{2}',)))):
            with self.subTest(text=text):
                found = shapes.match(blade(text))
                self.assertEqual(found.shape.name, 'equip-pump')
                self.assertEqual(found.parameters, expected)
                self.assertEqual(found.parameters.compiled(),
                                 {'cost': list(expected.cost), 'power': expected.power_change,
                                  'toughness': expected.toughness_change})

    def test_anything_beyond_the_shape_or_a_cost_the_compiler_does_not_build_does_not_match(self) -> None:
        for text in ('Equipped creature gets +1/+1 and has flying.\nEquip {1}',
                     'Equipped creature has flying.\nEquip {2}',
                     'Equipped creature gets +1/+1.\nEquip {1}\nEquip {2}',
                     'Equipped creature gets +1/+1.\nEquip {1}{W}',
                     'Equipped creature gets +1/+1.\nEquip—Sacrifice an artifact.',
                     'Equipped creature gets +1/+1.',
                     'Equip {1}\nEquipped creature gets +1/+1.',
                     'Whenever equipped creature attacks, it gets +1/+1 until end of turn.\nEquip {1}'):
            with self.subTest(text=text):
                self.assertIsNone(shapes.match(blade(text)))
        # The bonus must keep the template's 2/2 equipped creature alive.
        self.assertIsNone(shapes.match(blade('Equipped creature gets +0/-2.\nEquip {1}')))
        self.assertIsNotNone(shapes.match(blade('Equipped creature gets +0/-1.\nEquip {1}')))
        # The shape is an Equipment's: the same text on another kind is nothing.
        self.assertIsNone(shapes.match(blade(type_line='Artifact')))
        self.assertIsNone(shapes.match(blade(type_line='Artifact Creature — Equipment', power='1', toughness='1')))

    def test_the_source_may_list_equip_and_nothing_else(self) -> None:
        self.assertEqual(classes.coverage(blade()).kind, 'equip-pump')
        self.assertIsNone(classes.coverage(blade(keywords=['Equip', 'Flash'])))
        self.assertIsNone(classes.coverage(blade(keywords=['Equip'], layout='transform', card_faces=[{}])))
        self.assertEqual(opt_out.coverable(blade()), 'equip-pump')


class GeneratedCaseTests(unittest.TestCase):
    def test_the_class_covers_an_equipment_with_a_battlefield_characteristics_case_and_the_derived_template(self) -> None:
        card = blade('Equipped creature gets +4/+2.\nEquip {3}')
        found = classes.coverage(card)
        self.assertEqual(found.kind, 'equip-pump')
        self.assertEqual(found.templates, (('equip-pump', TEMPLATE, 'equipment'),))
        self.assertIn('foundation.effects.equip_attaches_and_buffs', found.proofs)
        self.assertEqual(len(found.units), 1)
        self.assertEqual(found.units[0].position, 1)
        self.assertEqual(classes.compiled_units(found),
                         [{'index': 1, 'shape': 'equip-pump', 'parameters': {'cost': ['{3}'], 'power': 4, 'toughness': 2}}])
        generated = classes.cases(ROOT, 'XXX', card)
        _, mtg, check = generated['set.XXX.test-blade']
        self.assertIn('zone = battlefield;', mtg)
        self.assertIn('$card.zone = battlefield;', check)
        self.assertIn('$card.card_types = ["Artifact"];', check)
        self.assertIn('$card.subtypes = ["Equipment"];', check)
        self.assertNotIn('power', check)
        _, mtg, check = generated['set.XXX.test-blade.equip-pump']
        self.assertIn('mana A = { colorless: 3 };', mtg)
        self.assertIn('card "Test Blade" as $equipment { owner = A; controller = A; zone = battlefield; }', mtg)
        self.assertIn('A activate $equipment ability printed 2 targeting $creature;', mtg)
        self.assertNotIn('@equipment', mtg)
        self.assertIn('$creature.power = 6;', check)
        self.assertIn('$creature.toughness = 4;', check)
        self.assertIn('$equipment.zone = battlefield;', check)
        self.assertNotIn('$creature.power = 4;', check)

    def test_real_cards_take_the_template(self) -> None:
        for set_code, name, pool, power, toughness in (('10E', 'Leonin Scimitar', 'colorless: 1', 3, 3),
                                                       ('AFR', 'Greataxe', 'colorless: 5', 6, 2),
                                                       ('AKH', 'Honed Khopesh', 'colorless: 1', 3, 3)):
            with self.subTest(card=name):
                card = classes.candidate(ROOT, set_code, name)
                found = classes.coverage(card)
                self.assertEqual(found.kind, 'equip-pump')
                _, mtg, check = classes.cases(ROOT, set_code, card)[f'set.{set_code}.{classes.slugify(name)}.equip-pump']
                self.assertIn(f'mana A = {{ {pool} }};', mtg)
                self.assertIn(f'$creature.power = {power};', check)
                self.assertIn(f'$creature.toughness = {toughness};', check)

    def test_the_mutant_loses_the_static_bonus_and_keeps_equip(self) -> None:
        mtg, _ = template()
        mutant = mutation.mutant(mtg, 'equipment', 'equip-pump', 'foundation.class_mutation.x',
                                 ability=equipment.BONUS_ABILITY, inert=equipment.EQUIP_PUMP.inert)
        # The inert bonus keeps the Equip at the second printed position, so the mutant fails on the
        # creature's unchanged stats, not on a missing ability.
        self.assertNotIn('modify_power_toughness 1 1', mutant)
        self.assertIn('static modify_power_toughness 0 0 where attached_creature;', mutant)
        self.assertIn('activated equip_target_creature { mana_cost = [generic 1]; }', mutant)
        self.assertLess(mutant.index('modify_power_toughness 0 0'), mutant.index('equip_target_creature'))
        self.assertIn('A activate $equipment ability printed 2 targeting $creature;', mutant)

    def test_the_derivation_requires_the_templates_shape(self) -> None:
        mtg, check = template()
        parameters = equipment.EquipPumpParameters(1, 1, ('{1}',))
        derived_mtg, derived_check = equipment.equip_pump_case(mtg, check, 'equipment', parameters)
        self.assertIn('mana A = { colorless: 1 };', derived_mtg)
        self.assertIn('$creature.power = 3;', derived_check)
        self.assertIn('$creature.toughness = 3;', derived_check)
        with self.assertRaisesRegex(ValueError, 'nonzero generic bonus'):
            equipment.equip_pump_case(mtg.replace('modify_power_toughness 1 1', 'modify_power_toughness 1 0'), check,
                                      'equipment', parameters)
        with self.assertRaisesRegex(ValueError, 'second printed ability'):
            equipment.equip_pump_case(mtg.replace('ability printed 2', 'ability printed 1'), check, 'equipment',
                                      parameters)
        with self.assertRaisesRegex(ValueError, 'pool must be'):
            equipment.equip_pump_case(mtg.replace('mana A = { colorless: 1 };', 'mana A = { colorless: 2 };'), check,
                                      'equipment', parameters)
        # A bonus the template's 2/2 would not survive is refused when the parameters are bound.
        with self.assertRaisesRegex(ValueError, 'keep the template'):
            equipment.EquipPumpParameters(0, -2, ('{1}',))
        self.assertEqual(equipment.EquipPumpParameters(0, -1, ('{1}',)).pool(), {'colorless': 1})


class AdmissionTests(unittest.TestCase):
    def test_admission_requires_the_compiled_unit_and_sets_the_absorbed_equip_keyword_aside(self) -> None:
        card = blade()
        pump = {'cost': ['{1}'], 'power': 1, 'toughness': 1}
        unit = {'index': 1, 'shape': 'equip-pump', 'parameters': pump}
        shape = {'keywords': [], 'legendary': False, 'power': None, 'toughness': None, 'rampage_amount': None,
                 'abilities': [unit]}
        report = {'schema': 6, 'cards': [{'oracle_id': card['oracle_id'], 'shape': shape, 'render_complete': True,
                                          'reason': None}]}

        def decided(**changes) -> bool:
            shape.update({'keywords': [], 'abilities': [unit]}, **changes)
            with patch.object(classes.subprocess, 'run',
                              return_value=subprocess.CompletedProcess([], 0, json.dumps(report))):
                return classes.compiled_coverage(ROOT, [card])[card['oracle_id']]
        self.assertEqual(classes.compiled_keywords(card, classes.coverage(card)), [])
        self.assertTrue(decided())
        # The compiler compiles Equip as an activated ability and lists the keyword only for some spellings of
        # the clause, so the comparison sets it aside on both sides; any other keyword still decides.
        self.assertTrue(decided(keywords=['Equip']))
        self.assertFalse(decided(keywords=['Flash']))
        self.assertFalse(decided(keywords=['Equip', 'Flash']))
        self.assertFalse(decided(abilities=[{**unit, 'parameters': {**pump, 'cost': ['{2}']}}]))
        self.assertFalse(decided(abilities=[{**unit, 'parameters': {**pump, 'toughness': 0}}]))
        self.assertFalse(decided(abilities=[{**unit, 'index': 2}]))
        self.assertFalse(decided(abilities=[unit, {**unit, 'index': 2}]))
        self.assertFalse(decided(abilities=[]))
        self.assertFalse(decided(power=2, toughness=2))


class RegistryTests(unittest.TestCase):
    def test_the_shape_entry_is_a_template_that_needs_no_composition_and_the_family_stays_none(self) -> None:
        # The shape entry and the family are stated built in a fixture registry, so a later registry edit
        # does not decide this test (registry_fixture).
        policy = registry_fixture.install(self, built=('equip-pump', 'equip'))
        entries = proven_features.features(policy)
        entry = next(entry for entry in entries if entry['name'] == 'equip-pump')
        self.assertEqual((entry['template'], entry['shape'], entry['proof'][0]), ('shape', 'equip-pump', TEMPLATE))
        self.assertIn('foundation.effects.equip_attaches_and_buffs', entry['proof'])
        family = next(entry for entry in entries if entry['name'] == 'equip')
        self.assertEqual((family['template'], family['keywords']), ('none', ['equip']))
        self.assertIn('equip-pump', family['template_reason'])
        rows = proven_features.shape_templates(policy)['equip-pump']
        self.assertEqual([(row.case_id, row.subject, row.contract.role.value) for row in rows],
                         [(TEMPLATE, 'equipment', 'source')])
        self.assertFalse(foundation_template.composed_shape('equip-pump'))
        self.assertEqual(foundation_template.required(entries, ['equip-pump', 'equip']), {'equip-pump': [TEMPLATE]})
        self.assertIn('scripts/card_class_equipment.py', foundation_template.PATHS)
        self.assertEqual(equipment.EQUIP_PUMP.absorbed_keywords, frozenset({'equip'}))
        self.assertEqual(mutation.templates(policy, {'equip-pump'}),
                         [mutation.Template('equip-pump', TEMPLATE, 'equipment', equipment.BONUS_ABILITY, None,
                                            equipment.EQUIP_PUMP.inert)])


if __name__ == '__main__':
    unittest.main()
