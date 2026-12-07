"""Shape templates: a whole-card sentence with typed parameters, matched, derived and proved like a keyword.

The engine-side half (each template passes, its mutant fails, generated cases pass) runs on the adapter through
`card_class_cases.py mutations activated-pump --card SET:NAME`. These tests pin what is decided without it:
which cards the shape matches, what the class compiler must report, and what the generated case says.
"""
from __future__ import annotations

import json
from pathlib import Path
import re
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import card_class_cases as classes
import card_class_mutation as mutation
import card_class_shapes as shapes
from card_class_numeric import (attacks_each_combat_case, block_only_flying_case, cant_be_blocked_case, cant_block_case, enters_tapped_case, pump_case,
                               spell_damage_case, spell_pump_case, tap_mana_case, tap_mana_any_color_case, tap_mana_choice_case)
import card_agent_proven_features as proven_features
from mtg_compliance.check_format import deserialize_check
import registry_fixture

ROOT = Path(__file__).resolve().parents[2]
PUMP = 'foundation.effects.self_pump_activation_changes_printed_stats'
ONCE = 'foundation.effects.self_pump_once_each_turn_rejects_second_activation'
REGENERATE = 'foundation.effects.self_regenerate_activation_survives_destruction'
TAP_TARGET = 'foundation.effects.tap_target_activation_taps_creature'
TAP_MANA = 'foundation.mana.tap_mana_activation_pays_its_color'
TAP_MANA_CHOICE = 'foundation.mana.tap_mana_choice_pays_either_color'
SPELL_PUMP = 'foundation.effects.spell_pump_target_changes_stats'
SPELL_DAMAGE = 'foundation.effects.spell_damage_any_target_damages_player'
ENTERS_TAPPED = 'foundation.effects.land_enters_tapped_when_played'
ATTACKS = 'foundation.combat.attacks_each_combat_rejects_omission'
UNBLOCKABLE = 'foundation.combat.intrinsic_cant_be_blocked_rejects_block'


def creature(text: str, power: str = '2', toughness: str = '3', **changes) -> dict:
    card = {'name': 'Test Shade', 'oracle_id': 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa', 'layout': 'normal',
            'type_line': 'Creature — Shade', 'power': power, 'toughness': toughness, 'colors': ['B'],
            'oracle_text': text, 'keywords': [], 'mana_cost': '{1}{B}'}
    return {**card, **changes}


def spell(text: str, type_line: str = 'Instant', mana_cost: str = '{1}{B}', **changes) -> dict:
    card = {'name': 'Test Trick', 'oracle_id': 'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb', 'layout': 'normal',
            'type_line': type_line, 'colors': ['B'], 'oracle_text': text, 'keywords': [], 'mana_cost': mana_cost}
    return {**card, **changes}


def land(text: str, type_line: str = 'Land — Island Swamp', **changes) -> dict:
    card = {'name': 'Test Marsh', 'oracle_id': 'cccccccc-cccc-cccc-cccc-cccccccccccc', 'layout': 'normal',
            'type_line': type_line, 'colors': [], 'oracle_text': text, 'keywords': []}
    return {**card, **changes}


def template(case_id: str) -> tuple[str, str]:
    path = classes.foundation_cases(ROOT)[case_id]
    return classes.template_text(path)


class MatchingTests(unittest.TestCase):
    def test_trample_pump_exemplars_keep_stats_damage_and_cleanup_rules(self) -> None:
        exemplars = [('ARB', 'Colossal Might'), ('DFT', 'Bestow Greatness'), ('FIN', 'Blitzball Shot'),
                     ('GS1', 'Confidence from Strength'), ('ICE', 'Fanatical Fever'), ('KLD', 'Larger Than Life'),
                     ('KTK', 'Awaken the Bear'), ('MKM', 'Fanatical Strength'), ('MRD', "Predator's Strike"),
                     ('OGW', 'Brute Strength'), ('VOW', 'Massive Might'), ('XLN', 'Crash the Ramparts')]
        for code, name in exemplars:
            with self.subTest(card=name):
                card = classes.candidate(ROOT, code, name)
                found = classes.coverage(card)
                self.assertEqual(found.kind, 'spell-pump-trample')
                params = found.shape.parameters
                generated = classes.cases(ROOT, code, card)
                self.assertEqual(len(generated), 3)
                effect_cases = list(generated.values())[1:]
                checks = '\n'.join(check for _, _, check in effect_cases)
                scenarios = '\n'.join(mtg for _, mtg, _ in effect_cases)
                self.assertIn(f'$target.power = {2 + params.power_change};', checks)
                self.assertIn(f'$target.toughness = {2 + params.toughness_change};', checks)
                self.assertIn(f'B.life = {20 - params.power_change};', checks)
                self.assertIn(f'[$blocker: 2, B: {params.power_change}]', scenarios)
                self.assertIn('$target.damage = 0;', checks)
                self.assertIn('$target.power = 2;', checks)
                self.assertNotIn('$blocker.zone', checks)
                self.assertNotIn('$pump_spell.zone', checks)

    def test_trample_pump_refuses_other_units_and_unobservable_combat(self) -> None:
        text = 'Target creature gets +3/+0 and gains trample until end of turn.'
        for changes in ({'oracle_text': text.replace('+3', '+0')},
                        {'oracle_text': text.replace('+3', '+19')},
                        {'oracle_text': text.replace('+0', '-1')},
                        {'oracle_text': text.replace('trample', 'flying')},
                        {'oracle_text': text + ' Draw a card.'}, {'mana_cost': '{G/P}'},
                        {'type_line': 'Creature', 'power': '2', 'toughness': '2'}):
            self.assertIsNone(classes.coverage({**spell(text), **changes}))
        found = shapes.match(spell(text))
        self.assertEqual(found.parameters.compiled(), {'power': 3, 'toughness': 0})
        self.assertEqual(found.parameters.pool(), {'black': 1, 'colorless': 1})

    def test_trample_pump_derivation_refuses_unrelated_assertions_and_changed_scenario(self) -> None:
        from card_class_numeric import spell_pump_trample_case
        mtg, check = template('foundation.effects.spell_pump_trample_expires')
        parameters = shapes.SpellPumpTrampleParameters(4, 2, ('{R}', '{G}'))
        for scenario, assertions in ((mtg, check + '$blocker.zone = battlefield;\n'),
                                     (mtg.replace('B attack [] at A;', ''), check),
                                     (mtg.replace('with trample', 'each controlled_creature'), check),
                                     (mtg, check.replace('power = 2;', 'power = 3;'))):
            with self.assertRaises(ValueError):
                spell_pump_trample_case(scenario, assertions, 'pump_spell', parameters)

    def test_the_whole_text_is_the_shape_with_the_name_or_this_creature_as_the_subject(self) -> None:
        for text in ('{B}: Test Shade gets +1/+1 until end of turn.',
                     '{B}: This creature gets +1/+1 until end of turn.',
                     '{B}: This creature gets +1/+1 until end of turn. (Reminder text.)'):
            with self.subTest(text=text):
                found = shapes.match(creature(text))
                self.assertEqual(found.shape.name, 'activated-pump')
                self.assertEqual(found.parameters, shapes.PumpParameters(2, 3, 1, 1, ('{B}',), False))

    def test_parameters_are_typed_and_bounded(self) -> None:
        once = shapes.match(creature('{1}{G}: This creature gets +2/+2 until end of turn. Activate only once each turn.')).parameters
        self.assertEqual(once, shapes.PumpParameters(2, 3, 2, 2, ('{1}', '{G}'), True))
        self.assertEqual(once.pool(), {'green': 1, 'colorless': 1})
        self.assertEqual(once.pool(2), {'green': 2, 'colorless': 2})
        self.assertEqual(once.compiled(), {'cost': ['{1}', '{G}'], 'power': 2, 'toughness': 2, 'once_each_turn': True})
        drain = shapes.match(creature('{B}: This creature gets +1/-1 until end of turn.')).parameters
        self.assertEqual(drain.pumped(), (3, 2))
        generic = shapes.match(creature('{2}: This creature gets +1/+0 until end of turn.')).parameters
        self.assertEqual(generic.pool(), {'colorless': 2})
        self.assertEqual(shapes.match(creature('{W}{U}{B}{R}{G}: This creature gets +1/+1 until end of turn.')).parameters.pool(),
                         {'white': 1, 'blue': 1, 'black': 1, 'red': 1, 'green': 1})

    def test_the_regenerate_shape_binds_its_cost(self) -> None:
        for text in ('{B}: Regenerate Test Shade.', '{B}: Regenerate this creature.'):
            with self.subTest(text=text):
                found = shapes.match(creature(text))
                self.assertEqual(found.shape.name, 'activated-regenerate')
                self.assertEqual(found.parameters, shapes.RegenerateParameters(2, 3, ('{B}',), False))
                self.assertEqual(found.parameters.compiled(), {'cost': ['{B}'], 'once_each_turn': False})
        self.assertEqual(shapes.match(creature('{1}{G}: Regenerate this creature.')).parameters.pool(),
                         {'green': 1, 'colorless': 1})
        for text in ('{B}: Regenerate target creature.', '{B}, {T}: Regenerate this creature.',
                     'Pay 2 life: Regenerate this creature.',
                     '{B}: Regenerate this creature. Activate only once each turn.',
                     'Swampwalk\n{B}: Regenerate this creature.'):
            with self.subTest(text=text):
                self.assertIsNone(shapes.match(creature(text)))

    def test_anything_beyond_the_shape_does_not_match(self) -> None:
        for text in ('Flying\n{B}: This creature gets +1/+1 until end of turn.',
                     '{B}: This creature gets +1/+1 until end of turn.\n{B}: This creature gets +0/+1 until end of turn.',
                     '{B}, {T}: This creature gets +1/+1 until end of turn.',
                     '{T}: This creature gets +1/+1 until end of turn.',
                     '{B}: Target creature gets +1/+1 until end of turn.',
                     '{B}: This creature gets +1/+1 until end of turn. Activate only during combat.',
                     '{B}: This creature gets +1/+1 until end of turn. Activate only once each turn. Draw a card.',
                     '{X}: This creature gets +1/+1 until end of turn.',
                     '{B/R}: This creature gets +1/+1 until end of turn.',
                     'Sacrifice a creature: This creature gets +2/+2 until end of turn.',
                     '{B}: This creature gets +1/+1 as long as it is untapped.',
                     '{B}: This creature gets 1/1 until end of turn.',
                     ''):
            with self.subTest(text=text):
                self.assertIsNone(shapes.match(creature(text)))

    def test_out_of_bound_parameters_do_not_match(self) -> None:
        # A -N toughness change that kills the subject has no stats to assert; a huge cost has no pool to state.
        self.assertIsNone(shapes.match(creature('{B}: This creature gets +1/-3 until end of turn.')))
        self.assertIsNone(shapes.match(creature('{17}: This creature gets +1/+1 until end of turn.')))
        self.assertIsNotNone(shapes.match(creature('{B}: This creature gets +1/-2 until end of turn.')))
        self.assertIsNone(shapes.match(creature('{B}: This creature gets +1/+1 until end of turn.', toughness='0')))
        for changes in ({'power': True}, {'power': 2**63}):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                shapes.PumpParameters(**{'power': 2, 'toughness': 3, 'power_change': 1, 'toughness_change': 1,
                                         'cost': ('{B}',), **changes})


class ClassTests(unittest.TestCase):
    def test_the_class_covers_a_pump_creature_and_nothing_with_a_keyword(self) -> None:
        found = classes.coverage(creature('{B}: This creature gets +1/+1 until end of turn.'))
        self.assertEqual(found.kind, 'activated-pump')
        self.assertEqual([suffix for suffix, _, _ in found.templates], ['activated-pump'])
        self.assertEqual(found.templates[0][1:], (PUMP, 'pumper'))
        self.assertIn('foundation.effects.activated_self_pump', found.proofs)
        self.assertEqual(found.shape.parameters.cost, ('{B}',))
        once = classes.coverage(creature('{B}: This creature gets +1/+1 until end of turn. Activate only once each turn.'))
        self.assertEqual([case for _, case, _ in once.templates], [PUMP, ONCE])
        self.assertEqual(once.templates[1][0], 'activated-pump-once-each-turn')
        # A keyword beside the shape is a composition, not the shape's whole text.
        self.assertIsNone(classes.shape_class(creature('Flying\n{B}: This creature gets +1/+1 until end of turn.',
                                                       keywords=['Flying'])))
        for refused in (creature('{B}: This creature gets +1/+1 until end of turn.', keywords=['Flying']),
                        creature('{B}: This creature gets +1/+1 until end of turn.', type_line='Snow Creature — Shade'),
                        creature('{B}: This creature gets +1/+1 until end of turn.', type_line='Artifact'),
                        creature('{B}: This creature gets +1/+1 until end of turn.', layout='transform'),
                        creature('{B}: This creature gets +1/+1 until end of turn.', power='*')):
            self.assertIsNone(classes.coverage(refused), refused)
        legendary = classes.coverage(creature('{B}: This creature gets +1/+1 until end of turn.',
                                              type_line='Legendary Creature — Shade'))
        self.assertIn(classes.SUPERTYPE_PROOFS['Legendary'], legendary.proofs)

    def test_the_generated_case_pays_the_real_cost_and_asserts_the_real_pumped_stats(self) -> None:
        card = creature('{1}{B}: This creature gets +2/-1 until end of turn.', power='1', toughness='4')
        generated = classes.cases(ROOT, 'XXX', card)
        _, mtg, check = generated['set.XXX.test-shade.activated-pump']
        self.assertIn('mana A = { black: 1, colorless: 1 };', mtg)
        self.assertIn('card "Test Shade" as $pumper', mtg)
        self.assertNotIn('@pumper', mtg)
        self.assertNotIn('Generic Two Two Pumper', mtg)
        self.assertIn('$pumper.power = 3;', check)
        self.assertIn('$pumper.toughness = 3;', check)
        self.assertNotIn('zone', check)   # the pumped stats are the shape's outcome; its zone is read through them
        # The characteristics case still pins the printed numbers.
        self.assertIn('$card.power = 1;', generated['set.XXX.test-shade'][2])

    def test_a_once_each_turn_card_gets_the_rejected_second_activation_with_two_payments(self) -> None:
        card = creature('{G}: This creature gets +1/+1 until end of turn. Activate only once each turn.',
                        colors=['G'])
        generated = classes.cases(ROOT, 'XXX', card)
        _, mtg, check = generated['set.XXX.test-shade.activated-pump-once-each-turn']
        self.assertIn('mana A = { green: 2 };', mtg)
        self.assertEqual(mtg.count('A activate $pumper ability printed 1;'), 2)
        self.assertEqual(check, 'illegal;\n')
        _, mtg, _ = generated['set.XXX.test-shade.activated-pump']
        self.assertIn('mana A = { green: 1 };', mtg)

    def test_real_cards_take_the_template(self) -> None:
        for set_code, name, pool, power, toughness in (('10E', 'Honor Guard', 'white: 1', 1, 2),
                                                        ('10E', 'Rootwalla', 'green: 1, colorless: 1', 4, 4)):
            with self.subTest(card=name):
                card = classes.candidate(ROOT, set_code, name)
                found = classes.coverage(card)
                self.assertEqual(found.kind, 'activated-pump')
                _, mtg, check = classes.cases(ROOT, set_code, card)[f'set.{set_code}.{classes.slugify(name)}.activated-pump']
                self.assertIn(f'mana A = {{ {pool} }};', mtg)
                self.assertIn(f'$pumper.power = {power};', check)
                self.assertIn(f'$pumper.toughness = {toughness};', check)

    def test_a_regenerate_card_pays_its_cost_and_keeps_the_templates_check(self) -> None:
        card = creature('{1}{B}: Regenerate this creature.', power='1', toughness='1')
        found = classes.coverage(card)
        self.assertEqual(found.kind, 'activated-regenerate')
        self.assertEqual([case for _, case, _ in found.templates], [REGENERATE])
        self.assertIn('foundation.effects.regeneration_replaces_destruction', found.proofs)
        generated = classes.cases(ROOT, 'XXX', card)
        _, mtg, check = generated['set.XXX.test-shade.activated-regenerate']
        self.assertIn('mana A = { black: 1, colorless: 1 };', mtg)
        self.assertIn('card "Test Shade" as $regenerator', mtg)
        self.assertNotIn('@regenerator', mtg)
        self.assertEqual(check, template(REGENERATE)[1])
        self.assertIn('$regenerator.tapped = true;', check)
        for set_code, name in (('10E', 'Drudge Skeletons'), ('6ED', 'Gorilla Chieftain')):
            with self.subTest(card=name):
                real = classes.candidate(ROOT, set_code, name)
                self.assertEqual(classes.coverage(real).kind, 'activated-regenerate')
        # The source lists the text's keyword actions; a keyword ability it lists is text the pattern did not see.
        self.assertIsNotNone(classes.coverage(creature('{B}: Regenerate this creature.', keywords=['Heal', 'Regenerate'])))
        self.assertIsNone(classes.coverage(creature('{B}: Regenerate this creature.', keywords=['Regenerate', 'Flying'])))
        self.assertIsNone(classes.coverage(creature('{B}: This creature gets +1/+1 until end of turn.',
                                                    keywords=['Regenerate'])))

    def test_admission_requires_the_compiled_parameters_to_equal_the_texts(self) -> None:
        card = creature('{1}{B}: This creature gets +2/-1 until end of turn.')
        pump = {'cost': ['{1}', '{B}'], 'power': 2, 'toughness': -1, 'once_each_turn': False}
        shape = {'keywords': [], 'legendary': False, 'power': 2, 'toughness': 3, 'rampage_amount': None,
                 'abilities': [{'index': 1, 'shape': 'activated-pump', 'parameters': pump}]}
        report = {'schema': 6, 'cards': [{'oracle_id': card['oracle_id'], 'shape': shape, 'render_complete': True,
                                          'reason': None}]}

        def decided(card: dict, abilities) -> bool:
            shape['abilities'] = abilities
            report['cards'][0]['oracle_id'] = card['oracle_id']
            with patch.object(classes.subprocess, 'run',
                              return_value=subprocess.CompletedProcess([], 0, json.dumps(report))):
                return classes.compiled_coverage(ROOT, [card])[card['oracle_id']]
        unit = shape['abilities'][0]
        for abilities, expected in (([unit], True),
                                    ([{**unit, 'parameters': {**pump, 'cost': ['{B}', '{1}']}}], False),
                                    ([{**unit, 'parameters': {**pump, 'toughness': 1}}], False),
                                    ([{**unit, 'parameters': {**pump, 'once_each_turn': True}}], False),
                                    ([{**unit, 'index': 2}], False),
                                    ([{**unit, 'shape': 'activated-regenerate'}], False),
                                    ([unit, unit], False),
                                    ([], False)):
            with self.subTest(abilities=abilities):
                self.assertEqual(decided(card, abilities), expected)
        keyword = creature('Flying', keywords=['Flying'])
        shape['keywords'] = ['Flying']
        self.assertTrue(decided(keyword, []))
        self.assertFalse(decided(keyword, [unit]))
        shape.pop('abilities')  # a report without the unit list is not this generator's
        report['cards'][0]['oracle_id'] = keyword['oracle_id']
        with patch.object(classes.subprocess, 'run', return_value=subprocess.CompletedProcess([], 0, json.dumps(report))):
            self.assertFalse(classes.compiled_coverage(ROOT, [keyword])[keyword['oracle_id']])
        regenerate = creature('{B}: Regenerate this creature.')
        shape.update(keywords=[])
        regenerating = {'index': 1, 'shape': 'activated-regenerate', 'parameters': {'cost': ['{B}'], 'once_each_turn': False}}
        self.assertTrue(decided(regenerate, [regenerating]))
        self.assertFalse(decided(regenerate, [regenerating, {**unit, 'index': 2}]))

    def test_a_composed_card_needs_every_unit_at_its_face_position(self) -> None:
        card = creature('Flying\n{1}{B}: This creature gets +2/-1 until end of turn.', keywords=['Flying'])
        pump = {'index': 2, 'shape': 'activated-pump',
                'parameters': {'cost': ['{1}', '{B}'], 'power': 2, 'toughness': -1, 'once_each_turn': False}}
        shape = {'keywords': ['Flying'], 'legendary': False, 'power': 2, 'toughness': 3, 'rampage_amount': None,
                 'abilities': [pump]}
        report = {'schema': 6, 'cards': [{'oracle_id': card['oracle_id'], 'shape': shape, 'render_complete': True,
                                          'reason': None}]}
        for abilities, keywords, expected in (([pump], ['Flying'], True), ([{**pump, 'index': 1}], ['Flying'], False),
                                              ([pump], [], False), ([], ['Flying'], False)):
            with self.subTest(abilities=abilities, keywords=keywords):
                shape.update(abilities=abilities, keywords=keywords)
                with patch.object(classes.subprocess, 'run',
                                  return_value=subprocess.CompletedProcess([], 0, json.dumps(report))):
                    self.assertEqual(classes.compiled_coverage(ROOT, [card])[card['oracle_id']], expected)

    def test_admission_validates_the_template_before_proof(self) -> None:
        card = creature('{B}: This creature gets +1/+1 until end of turn.')
        text, check = template(PUMP)
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'pump.mtg'
            changed = text.replace('mana A = { green: 1 };', 'mana A = { green: 2 };')
            self.assertNotEqual(changed, text)
            path.write_text(changed)
            path.with_suffix('.check').write_text(check)
            with patch.object(classes.release_binding, 'source', return_value={'commit': 'base'}), \
                    patch.object(classes, 'compiled_coverage', return_value={card['oracle_id']: True}), \
                    patch.object(classes, 'foundation_cases', return_value={PUMP: path}), \
                    patch.object(classes.foundation_proof, 'admit') as proof:
                with self.assertRaisesRegex(ValueError, 'pool'):
                    classes.admission(ROOT, [card])
                proof.assert_not_called()


class DerivationTests(unittest.TestCase):
    parameters = shapes.PumpParameters(3, 5, 2, 1, ('{1}', '{R}'), False)

    def test_only_the_pool_and_the_subject_stats_change(self) -> None:
        text, check = template(PUMP)
        mtg, derived = pump_case(text, check, 'pumper', self.parameters)
        self.assertEqual(mtg.replace('mana A = { red: 1, colorless: 1 };', 'mana A = { green: 1 };'), text)
        before = deserialize_check(check.encode(), 'before').final_assertions
        after = deserialize_check(derived.encode(), 'after').final_assertions
        self.assertEqual([p for p in before if p.fact.subject != 'pumper'],
                         [p for p in after if p.fact.subject != 'pumper'])
        self.assertIn('$pumper.power = 5;', derived)
        self.assertIn('$pumper.toughness = 6;', derived)

    def test_a_printed_assertion_maps_to_the_printed_number(self) -> None:
        # A template asserting the subject after the pump ends says its printed numbers; the real card's follow.
        text, check = template(PUMP)
        _, derived = pump_case(text, check.replace('$pumper.power = 1;', '$pumper.power = 0;'), 'pumper', self.parameters)
        self.assertIn('$pumper.power = 3;', derived)
        self.assertIn('$pumper.toughness = 6;', derived)

    def test_the_illegal_template_keeps_its_check_and_pays_twice(self) -> None:
        text, check = template(ONCE)
        once = shapes.PumpParameters(3, 5, 2, 1, ('{1}', '{R}'), True)
        mtg, derived = pump_case(text, check, 'pumper', once)
        self.assertEqual(derived, 'illegal;\n')
        self.assertIn('mana A = { red: 2, colorless: 2 };', mtg)
        with self.assertRaisesRegex(ValueError, 'once-each-turn card'):
            pump_case(text, check, 'pumper', self.parameters)

    def test_the_template_must_have_the_pump_shape(self) -> None:
        text, check = template(PUMP)
        for changed_text, changed_check, message in (
                (text.replace('self_pump_until_end_of_turn 1 1', 'self_pump_until_end_of_turn 1 0'), check, 'nonzero'),
                (text.replace('mana A = { green: 1 };', 'mana A = { green: 2 };'), check, 'pool'),
                (text.replace('mana A = { green: 1 };', ''), check, 'pool'),
                (text.replace('[colored green 1]', '[]'), check, 'pay mana'),
                (text.replace('power = 0;', 'power = x;'), check, 'constant power'),
                (text.replace('A activate $pumper ability printed 1;', ''), check, 'activate'),
                (text, check.replace('$pumper.power = 1;', '$pumper.power = 4;'), 'printed or pumped'),
                (text, check.replace('$pumper.power = 1;\n', ''), 'both subject stat'),
                (text.replace('abilities {', 'abilities {\n      keyword flying;'), check, 'only the self_pump')):
            self.assertTrue(changed_text != text or changed_check != check, message)
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                pump_case(changed_text, changed_check, 'pumper', self.parameters)


class TapTargetTests(unittest.TestCase):
    def test_the_shape_binds_the_mana_and_requires_the_tap(self) -> None:
        found = shapes.match(creature('{1}{W}, {T}: Tap target creature.'))
        self.assertEqual(found.shape.name, 'activated-tap-target')
        self.assertEqual(found.parameters, shapes.TapTargetParameters(2, 3, ('{1}', '{W}'), False))
        self.assertEqual(found.parameters.compiled(), {'cost': ['{1}', '{W}'], 'taps_source': True, 'once_each_turn': False})
        for text in ('{T}: Tap target creature.', '{W}: Tap target creature.', '{W}, {T}: Untap target creature.',
                     '{W}, {T}: Tap target creature with power 2 or less.', '{W}, {T}: Tap target artifact.',
                     '{W}, {T}: Tap target creature. Activate only once each turn.'):
            with self.subTest(text=text):
                self.assertIsNone(shapes.match(creature(text)))

    def test_the_generated_case_pays_the_mana_and_keeps_the_tap_assertions(self) -> None:
        card = creature('{1}{W}, {T}: Tap target creature.', colors=['W'])
        found = classes.coverage(card)
        self.assertEqual(found.kind, 'activated-tap-target')
        self.assertEqual([case for _, case, _ in found.templates], [TAP_TARGET])
        _, mtg, check = classes.cases(ROOT, 'XXX', card)['set.XXX.test-shade.activated-tap-target']
        self.assertIn('mana A = { white: 1, colorless: 1 };', mtg)
        self.assertIn('card "Test Shade" as $tapper', mtg)
        self.assertIn('controlled_since = before_current_turn;', mtg)
        self.assertIn('A activate $tapper ability printed 1 targeting $target;', mtg)
        self.assertEqual(check, template(TAP_TARGET)[1])
        for set_code, name in (('10E', 'Loxodon Mystic'), ('M10', 'Blinding Mage')):
            with self.subTest(card=name):
                self.assertEqual(classes.coverage(classes.candidate(ROOT, set_code, name)).kind, 'activated-tap-target')

    def test_the_template_must_tap_its_source_and_a_target_creature(self) -> None:
        text, check = template(TAP_TARGET)
        parameters = shapes.TapTargetParameters(2, 2, ('{W}',))
        mtg, derived = classes.tap_target_case(text, check, 'tapper', parameters)
        self.assertEqual((mtg, derived), (text, check))
        for changed_text, changed_check, message in (
                (text.replace('taps_source = true;', ''), check, 'tap itself'),
                (text.replace('card_types [creature]', 'card_types [artifact, creature]'), check, 'expected operands'),
                (text.replace('set_tapped target true', 'set_tapped target false'), check, 'expected operands'),
                (text.replace('mana A = { white: 1 };', 'mana A = { white: 2 };'), check, 'pool'),
                (text, check + '$tapper.power = 1;\n', 'power or toughness')):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                classes.tap_target_case(changed_text, changed_check, 'tapper', parameters)


class RegenerateDerivationTests(unittest.TestCase):
    def test_only_the_pool_changes(self) -> None:
        text, check = template(REGENERATE)
        mtg, derived = classes.regenerate_case(text, check, 'regenerator', shapes.RegenerateParameters(4, 4, ('{2}', '{G}')))
        self.assertEqual(mtg.replace('mana A = { green: 1, colorless: 2 };', 'mana A = { black: 1 };'), text)
        self.assertEqual(derived, check)
        for changed_text, changed_check, message in (
                (text.replace('activated self_regenerate {', 'activated self_pump_until_end_of_turn 1 1 {'), check, 'self_regenerate'),
                (text.replace('mana A = { black: 1 };', 'mana A = { black: 2 };'), check, 'pool'),
                (text, check + '$regenerator.power = 2;\n', 'power or toughness'),
                (text, 'illegal;\n', 'legal outcome')):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                classes.regenerate_case(changed_text, changed_check, 'regenerator', shapes.RegenerateParameters(4, 4, ('{G}',)))


class KindTests(unittest.TestCase):
    def test_the_type_line_and_stats_decide_the_kind_a_shape_may_cover(self) -> None:
        for card, kind in ((creature(''), 'creature'), (creature('', type_line='Artifact Creature — Golem'), 'creature'),
                           (creature('', type_line='Legendary Creature — Shade'), 'creature'),
                           (creature('', power='*'), None), (creature('', type_line='Enchantment Creature — Shade'), 'creature'),
                           (creature('', type_line='Artifact Enchantment Creature — Shade'), None),
                           (land(''), 'land'), (land('', type_line='Artifact Land'), 'land'), (land('', type_line='Snow Land — Forest'), 'land'),
                           (land('', power='1', toughness='1'), None), (land('', type_line='Land Creature — Forest Dryad'), None),
                           (spell(''), 'spell'), (spell('', type_line='Sorcery'), 'spell'),
                           (spell('', type_line='Kindred Instant — Goblin'), None), (spell('', type_line='Instant — Arcane'), 'spell'),
                           (spell('', type_line='Enchantment'), None), (spell('', type_line='Artifact'), 'artifact'),
                           (spell('', power='2', toughness='2'), None)):
            with self.subTest(card=card['type_line']):
                self.assertEqual(shapes.kind_of(card), kind)
        self.assertIsNone(shapes.match(spell('Target creature gets +1/+1 until end of turn.', type_line='Enchantment')))


class SpellShapeTests(unittest.TestCase):
    def test_draw_shapes_bind_only_supported_complete_resolutions(self) -> None:
        for text, variant, power, toughness, damage in (
                ('Draw a card.', 'untargeted', None, None, None),
                ('Target creature gets -4/-0 until end of turn.\nDraw a card.', 'pump', -4, 0, None),
                ('Target creature gets +3/+3 until end of turn. Draw a card.', 'pump', 3, 3, None),
                ('Test Trick deals 3 damage to any target.\nDraw a card.', 'damage', None, None, 3)):
            with self.subTest(text=text):
                card = spell(text)
                found = shapes.match(card)
                self.assertEqual(found.shape.name, {'untargeted': 'draw-a-card', 'pump': 'spell-pump-draw', 'damage': 'spell-damage-draw'}[variant])
                self.assertEqual(found.parameters.variant(), variant)
                self.assertEqual(found.parameters.compiled(),
                                 {'count': 1, 'power': power, 'toughness': toughness, 'damage': damage})
                generated = classes.cases(ROOT, 'XXX', card)
                _, mtg, check = generated[f'set.XXX.test-trick.{found.shape.name}']
                self.assertIn('A.cards_drawn = 1;', check)
                self.assertIn('B.cards_drawn = 0;', check)
                self.assertIn('$bottom.zone = A.library;', check)
                self.assertIn('$opponent.zone = B.library;', check)
                self.assertNotIn('$target.zone', check)
                self.assertNotIn('$target.power', check)
                self.assertNotIn('$target.toughness', check)
                self.assertNotIn('.life', check)
                multiplier = 1 if variant == 'untargeted' else 2
                self.assertIn(f'mana A = {{ black: {multiplier}, colorless: {multiplier} }};', mtg)
                self.assertEqual('A cast $fizzled targeting $departing hold;' in mtg, variant != 'untargeted')
        for text in ('Draw two cards.', 'Target player draws a card.', 'You may draw a card.',
                     'Draw a card.\nDraw a card.', 'Draw a card. You gain 1 life.',
                     'Test Trick deals 20 damage to any target.\nDraw a card.',
                     'Target creature gets +0/-20 until end of turn.\nDraw a card.'):
            with self.subTest(text=text):
                self.assertIsNone(classes.coverage(spell(text)))
        for cost in ('{U/P}', '{X}{U}', '{U/R}', ''):
            self.assertIsNone(classes.coverage(spell('Draw a card.', mana_cost=cost)))

    def test_every_migration_exemplar_selects_its_draw_variant(self) -> None:
        for code, name, variant in (
                ('AFR', 'Shocking Grasp', 'pump'), ('BLB', 'Playful Shove', 'damage'),
                ('CHK', 'Reach Through Mists', 'untargeted'), ('DOM', 'Befuddle', 'pump'),
                ('INV', 'Aggressive Urge', 'pump'), ('JUD', 'Ember Shot', 'damage'),
                ('JUD', 'Sudden Strength', 'pump'), ('KTK', 'Defiant Strike', 'pump'),
                ('ODY', 'Afflict', 'pump'), ('ROE', 'Fleeting Distraction', 'pump'),
                ('TDM', 'Rebellious Strike', 'pump'), ('TSP', 'Bewilder', 'pump')):
            with self.subTest(card=name):
                card = classes.candidate(ROOT, code, name)
                found = classes.coverage(card)
                self.assertEqual(found.kind, {'untargeted': 'draw-a-card', 'pump': 'spell-pump-draw', 'damage': 'spell-damage-draw'}[variant])
                self.assertEqual(found.templates[0][1], f'foundation.effects.spell_draw_{variant}')
                self.assertEqual(len(classes.cases(ROOT, code, card)), 2)

    def test_the_target_pump_shape_binds_a_signed_change_and_the_cards_cost(self) -> None:
        for text, power, toughness in (('Target creature gets +4/+4 until end of turn.', 4, 4),
                                       ('Target creature gets -4/-4 until end of turn.', -4, -4),
                                       ('Target creature gets +2/-1 until end of turn.', 2, -1),
                                       ('Target creature gets -0/-19 until end of turn.', 0, -19)):
            with self.subTest(text=text):
                found = shapes.match(spell(text))
                self.assertEqual(found.shape.name, 'spell-pump-target')
                self.assertEqual(found.parameters, shapes.SpellPumpParameters(power, toughness, ('{1}', '{B}')))
                self.assertEqual(found.parameters.compiled(), {'power': power, 'toughness': toughness})
        self.assertEqual(shapes.match(spell('Target creature gets +4/+4 until end of turn.', type_line='Sorcery',
                                            mana_cost='{1}{G}')).parameters.pool(), {'green': 1, 'colorless': 1})
        # {C} is paid from the pool's colorless mana, as generic is; a symbol the pool cannot state refuses the
        # whole cost rather than being read without it (Dismember's {1}{B/P}{B/P} is not a {1} spell).
        self.assertEqual(shapes.match(spell('Target creature gets +3/-3 until end of turn.', mana_cost='{1}{C}')).parameters.pool(),
                         {'colorless': 2})
        self.assertEqual(shapes.printed_cost(spell('', mana_cost='{1}{B/P}{B/P}')), ('{1}', '{B/P}', '{B/P}'))
        self.assertIsNone(shapes.match(spell('Target creature gets -5/-5 until end of turn.', mana_cost='{1}{B/P}{B/P}')))
        for card in (spell('Target creature gets -0/-20 until end of turn.'),          # kills the 20/20 target
                     spell('Target creature gets +2/+2 until end of turn.', mana_cost='{G/P}'),
                     spell('Target creature gets +2/+2 until end of turn.', mana_cost='{B/R}'),
                     spell('Target creature gets +2/+2 until end of turn.', mana_cost=''),
                     spell('Target creature gets +2/+2 until end of turn.\nDraw two cards.'),
                     spell('Target creature gets +2/+2 until end of turn.', type_line='Kindred Instant — Goblin'),
                     spell('Target creature gets +2/+2 until end of turn.', type_line='Creature — Shade', power='2', toughness='2'),
                     spell('Target creature you control gets +2/+2 until end of turn.'),
                     spell('Target creature gets +2/+2 until end of turn.', layout='adventure')):
            with self.subTest(card=(card['oracle_text'], card['type_line'], card['mana_cost'])):
                self.assertIsNone(classes.coverage(card))

    def test_controller_mass_pump_is_distinct_from_target_pump(self) -> None:
        found = shapes.match(spell('Creatures you control get +2/+2 until end of turn.'))
        self.assertEqual(found.shape.name, 'spell-pump-controlled')
        self.assertIsNone(shapes.SPELL_PUMP_TARGET.pattern.fullmatch(
            'Creatures you control get +2/+2 until end of turn.'))

    def test_the_damage_shape_binds_the_amount_and_the_cards_cost(self) -> None:
        found = shapes.match(spell('Test Trick deals 3 damage to any target.', mana_cost='{1}{R}'))
        self.assertEqual(found.shape.name, 'spell-damage-any-target')
        self.assertEqual(found.parameters, shapes.SpellDamageParameters(3, ('{1}', '{R}')))
        self.assertEqual(found.parameters.compiled(), {'amount': 3})
        self.assertEqual(shapes.match(spell('Test Trick deals 19 damage to any target.')).parameters.amount, 19)
        for text, cost in (('Test Trick deals 20 damage to any target.', '{R}'),      # kills the 20-life player
                           ('Test Trick deals 3 damage to any target.', '{X}{R}'),
                           ('Test Trick deals 3 damage to any target.', '{S}'),
                           ('Test Trick deals 0 damage to any target.', '{R}'),
                           ('Test Trick deals 3 damage to target creature.', '{R}'),
                           ('Test Trick deals 3 damage to target player.', '{R}'),
                           ('Test Trick deals 3 damage to any target. Draw two cards.', '{R}'),
                           ('Test Trick deals 3 damage to any target.', '{R/P}'),
                           ('Test Trick deals 3 damage to any target.', '{2/R}{2/R}{2/R}'),
                           ('Test Trick deals X damage to any target.', '{X}{R}')):
            with self.subTest(text=text, cost=cost):
                self.assertIsNone(shapes.match(spell(text, mana_cost=cost)))

    def test_the_class_covers_spells_with_a_hand_characteristics_case_and_the_derived_template(self) -> None:
        shrink = spell('Target creature gets -4/-2 until end of turn.', mana_cost='{3}{B}')
        found = classes.coverage(shrink)
        self.assertEqual(found.kind, 'spell-pump-target')
        self.assertEqual(found.templates, (('spell-pump-target', SPELL_PUMP, 'pump_spell'),))
        self.assertEqual(classes.proof_ids(found), ('foundation.effects.pump_until_end_of_turn', SPELL_PUMP))
        generated = classes.cases(ROOT, 'XXX', shrink)
        _, mtg, check = generated['set.XXX.test-trick']
        self.assertIn('zone = hand;', mtg)
        self.assertIn('$card.zone = A.hand;', check)
        self.assertIn('$card.card_types = ["Instant"];', check)
        self.assertNotIn('power', check)
        _, mtg, check = generated['set.XXX.test-trick.spell-pump-target']
        self.assertIn('mana A = { black: 1, colorless: 3 };', mtg)
        self.assertIn('card "Test Trick" as $pump_spell { owner = A; controller = A; zone = hand; }', mtg)
        self.assertIn('A cast $pump_spell targeting $target;', mtg)
        self.assertNotIn('@pump_spell', mtg)
        self.assertIn('$target.power = 16;', check)
        self.assertIn('$target.toughness = 18;', check)
        self.assertIn('$pump_spell.zone = A.graveyard;', check)
        bolt = spell('Test Trick deals 3 damage to any target.', type_line='Sorcery', mana_cost='{1}{R}', colors=['R'])
        found = classes.coverage(bolt)
        self.assertEqual(found.kind, 'spell-damage-any-target')
        self.assertIn('foundation.effects.activated_targeted_damage', found.proofs)
        _, mtg, check = classes.cases(ROOT, 'XXX', bolt)['set.XXX.test-trick.spell-damage-any-target']
        self.assertIn('mana A = { red: 1, colorless: 1 };', mtg)
        self.assertIn('A cast $bolt targeting B;', mtg)
        self.assertIn('B.life = 17;', check)
        self.assertNotIn('B.life = 19;', check)
        legendary = spell('Target creature gets +1/+1 until end of turn.', type_line='Legendary Sorcery')
        self.assertIn(classes.SUPERTYPE_PROOFS['Legendary'], classes.coverage(legendary).proofs)

    def test_real_spells_take_the_templates(self) -> None:
        for set_code, name, kind, pool, expected in (
                ('RAV', 'Last Gasp', 'spell-pump-target', 'black: 1, colorless: 1', '$target.power = 17;'),
                ('M13', 'Show of Valor', 'spell-pump-target', 'white: 1, colorless: 1', '$target.toughness = 24;'),
                ('M13', 'Searing Spear', 'spell-damage-any-target', 'red: 1, colorless: 1', 'B.life = 17;')):
            with self.subTest(card=name):
                card = classes.candidate(ROOT, set_code, name)
                found = classes.coverage(card)
                self.assertEqual(found.kind, kind)
                _, mtg, check = classes.cases(ROOT, set_code, card)[f'set.{set_code}.{classes.slugify(name)}.{kind}']
                self.assertIn(f'mana A = {{ {pool} }};', mtg)
                self.assertIn(expected, check)

    def test_admission_requires_the_compiled_spell_parameters_to_equal_the_texts(self) -> None:
        card = spell('Target creature gets -4/-2 until end of turn.')
        pump = {'index': 1, 'shape': 'spell-pump-target', 'parameters': {'power': -4, 'toughness': -2}}
        shape = {'keywords': [], 'legendary': False, 'power': None, 'toughness': None, 'rampage_amount': None,
                 'abilities': [pump]}
        report = {'schema': 6, 'cards': [{'oracle_id': card['oracle_id'], 'shape': shape, 'render_complete': True,
                                          'reason': None}]}
        for changes, expected in (({}, True),
                                  ({'abilities': [{**pump, 'parameters': {'power': -4, 'toughness': 2}}]}, False),
                                  ({'abilities': []}, False), ({'power': 2, 'toughness': 2}, False),
                                  ({'abilities': [{'index': 1, 'shape': 'spell-damage-any-target',
                                                   'parameters': {'amount': 4}}]}, False)):
            with self.subTest(changes=changes):
                report['cards'][0]['shape'] = {**shape, **changes}
                with patch.object(classes.subprocess, 'run',
                                  return_value=subprocess.CompletedProcess([], 0, json.dumps(report))):
                    self.assertEqual(classes.compiled_coverage(ROOT, [card])[card['oracle_id']], expected)
        bolt = spell('Test Trick deals 4 damage to any target.', mana_cost='{3}{R}')
        report['cards'][0]['oracle_id'] = bolt['oracle_id']
        for amount, expected in ((4, True), (3, False)):
            report['cards'][0]['shape'] = {**shape, 'abilities': [
                {'index': 1, 'shape': 'spell-damage-any-target', 'parameters': {'amount': amount}}]}
            with patch.object(classes.subprocess, 'run', return_value=subprocess.CompletedProcess([], 0, json.dumps(report))):
                self.assertEqual(classes.compiled_coverage(ROOT, [bolt])[bolt['oracle_id']], expected)

class SpellDerivationTests(unittest.TestCase):
    def test_the_pump_derivation_rewrites_the_pool_and_the_targets_two_stats(self) -> None:
        text, check = template(SPELL_PUMP)
        mtg, derived = spell_pump_case(text, check, 'pump_spell', shapes.SpellPumpParameters(3, -2, ('{2}', '{G}')))
        self.assertEqual(mtg.replace('mana A = { green: 1, colorless: 2 };', 'mana A = { green: 1 };'), text)
        before = deserialize_check(check.encode(), 'before').final_assertions
        after = deserialize_check(derived.encode(), 'after').final_assertions
        self.assertEqual([p for p in before if p.fact.subject != 'target'], [p for p in after if p.fact.subject != 'target'])
        self.assertIn('$target.power = 23;', derived)
        self.assertIn('$target.toughness = 18;', derived)
        for changed_text, changed_check, message in (
                (text.replace('spell pump_until_end_of_turn 3 3;', 'spell pump_until_end_of_turn 3 0;'), check, 'nonzero'),
                (text.replace('spell pump_until_end_of_turn 3 3;', 'spell deal_damage target 4;'), check, 'pump_until_end_of_turn'),
                (text.replace('mana A = { green: 1 };', 'mana A = { green: 2 };'), check, 'pool'),
                (text.replace('zone = hand;', 'zone = battlefield;'), check, 'in the hand'),
                (text.replace('A cast $pump_spell targeting $target;', 'A cast $pump_spell;'), check, 'targeting'),
                (text.replace('A cast $pump_spell targeting $target;', 'A cast $pump_spell targeting $target;\n  A pass priority;'), check, 'nothing else'),
                (text.replace('counters = {"+1/+1": 18};', 'counters = {"+1/+1": 0};'), check.replace('toughness = 23;', 'toughness = 5;'), 'kill'),
                (text, check.replace('$target.power = 23;', '$target.power = 21;'), 'printed or pumped'),
                (text, check.replace('$target.toughness = 23;\n', ''), 'both subject stat')):
            self.assertTrue(changed_text != text or changed_check != check, message)
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                spell_pump_case(changed_text, changed_check, 'pump_spell', shapes.SpellPumpParameters(3, -2, ('{2}', '{G}')))

    def test_the_damage_derivation_rewrites_the_pool_and_player_bs_life(self) -> None:
        text, check = template(SPELL_DAMAGE)
        parameters = shapes.SpellDamageParameters(5, ('{1}', '{R}'))
        mtg, derived = spell_damage_case(text, check, 'bolt', parameters)
        self.assertEqual(mtg.replace('mana A = { red: 1, colorless: 1 };', 'mana A = { colorless: 3, red: 1 };'), text)
        self.assertEqual(derived, check.replace('B.life = 16;', 'B.life = 15;'))
        for changed_text, changed_check, message in (
                (text.replace('spell deal_damage target 4;', 'spell deal_damage target 0;'), check, 'positive'),
                (text.replace('A cast $bolt targeting B;', 'A cast $bolt targeting A;'), check, 'player B'),
                (text.replace('player B { life = 20; }', 'player B { life = 5; }'), check.replace('B.life = 16;', 'B.life = 1;'), 'kill'),
                (text.replace('mana A = { colorless: 3, red: 1 };', 'mana A = { colorless: 3, red: 2 };'), check, 'pool'),
                (text, check.replace('B.life = 16;', 'B.life = 18;'), 'differs'),
                (text, 'illegal;\n', 'legal outcome')):
            self.assertTrue(changed_text != text or changed_check != check, message)
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                spell_damage_case(changed_text, changed_check, 'bolt', parameters)


class TapManaTests(unittest.TestCase):
    def test_the_shape_takes_a_creature_or_a_land_and_one_colored_symbol(self) -> None:
        dork = shapes.match(creature('{T}: Add {G}.', power='1', toughness='1'))
        self.assertEqual(dork.shape.name, 'activated-tap-mana')
        self.assertEqual(dork.parameters, shapes.TapManaParameters('G', 1, 1))
        self.assertEqual(dork.parameters.compiled(), {'adds': ['{G}']})
        self.assertEqual(dork.parameters.color(), 'green')
        artifact_land = shapes.match(land('{T}: Add {W}.', type_line='Artifact Land'))
        self.assertEqual(artifact_land.parameters, shapes.TapManaParameters('W'))
        for card in (creature('{T}: Add {G}{G}.'),
                     creature('{1}, {T}: Add {G}.'), creature('{T}: Add {G}.', keywords=['Flying']),
                     creature('{T}: Add {G}.', power='*'), spell('{T}: Add {G}.')):
            with self.subTest(card=(card['oracle_text'], card['type_line'])):
                self.assertIsNone(classes.coverage(card))
        with self.assertRaises(ValueError):
            shapes.TapManaParameters('G', 1, None)

    def test_the_generated_case_asks_the_consumer_for_the_cards_color(self) -> None:
        pilgrim = creature('{T}: Add {W}.', power='1', toughness='1', colors=['G'])
        found = classes.coverage(pilgrim)
        self.assertEqual(found.kind, 'activated-tap-mana')
        self.assertEqual(found.templates, (('activated-tap-mana', TAP_MANA, 'dork'),))
        self.assertIn('foundation.mana.creature_mana_ability_pays_for_spell', found.proofs)
        _, mtg, check = classes.cases(ROOT, 'XXX', pilgrim)['set.XXX.test-shade.activated-tap-mana']
        self.assertIn('A cast \"Suntail Hawk\" as $consumer;', mtg)
        self.assertNotIn('colored green', mtg)
        self.assertIn('card "Test Shade" as $dork', mtg)
        self.assertIn('controlled_since = before_current_turn;', mtg)
        self.assertEqual(check, template(TAP_MANA)[1])
        seat = land('{T}: Add {U}.', type_line='Artifact Land')
        generated = classes.cases(ROOT, 'XXX', seat)
        _, mtg, check = generated['set.XXX.test-marsh']
        self.assertIn('zone = battlefield;', mtg)
        self.assertIn('$card.card_types = ["Artifact", "Land"];', check)
        self.assertIn('$card.subtypes = [];', check)
        self.assertNotIn('power', check)
        self.assertIn('A cast \"Flying Men\" as $consumer;', generated['set.XXX.test-marsh.activated-tap-mana'][1])
        for set_code, name in (('M14', 'Elvish Mystic'), ('ISD', "Avacyn's Pilgrim"), ('MRD', 'Seat of the Synod')):
            with self.subTest(card=name):
                self.assertEqual(classes.coverage(classes.candidate(ROOT, set_code, name)).kind, 'activated-tap-mana')

    def test_the_template_must_add_one_color_its_one_consumer_cost_asks_for(self) -> None:
        text, check = template(TAP_MANA)
        parameters = shapes.TapManaParameters('U', 1, 1)
        mtg, derived = tap_mana_case(text, check, 'dork', parameters)
        self.assertEqual(mtg.replace('A cast \"Flying Men\" as $consumer;', 'A cast \"Elvish Mystic\" as $consumer;'), text)
        self.assertEqual(derived, check)
        for changed_text, changed_check, message in (
                (text.replace('mana add green;', 'mana add green { mana_cost = [generic 1]; }'), check, 'tap as its cost'),
                (text.replace('mana add green;', 'mana add any_color;'), check, 'tap as its cost'),
                (text.replace('mana add green;', 'mana add green;\n      mana add white;'), check, 'only the'),
                (text.replace('A cast \"Elvish Mystic\" as $consumer;', 'A cast \"Raging Goblin\" as $consumer;'), check, 'matching catalog consumer'),
                (text.replace('mana A = { colorless: 0 };', 'mana A = { colorless: 1 };'), check, 'supplemental pool'),
                (text.replace('zone = battlefield;', 'zone = hand;'), check, 'battlefield'),
                (text, check + '$dork.power = 1;\n', 'power or toughness')):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                tap_mana_case(changed_text, changed_check, 'dork', parameters)


class TapManaDamageTests(unittest.TestCase):
    def test_each_color_pair_and_any_color_match_in_land_compositions(self) -> None:
        for first in shapes.COLORS:
            for second in shapes.COLORS:
                if first == second:
                    continue
                for entry in ('', 'This land enters tapped.\n'):
                    card = land(entry + '{T}: Add {C}.\n'
                                + f'{{T}}: Add {{{first}}} or {{{second}}}. This land deals 1 damage to you.',
                                type_line='Land')
                    found = classes.coverage(card)
                    self.assertIsNotNone(found)
                    self.assertEqual(found.units[-1].match.parameters.compiled(),
                                     {'choices': [f'{{{first}}}', f'{{{second}}}'], 'amount': 1})
        card = land('This land enters tapped.\n{T}: Add {C}.\n'
                    '{T}: Add one mana of any color. This land deals 1 damage to you.', type_line='Land')
        self.assertEqual(classes.coverage(card).units[-1].match.parameters.choices, tuple(shapes.COLORS))

    def test_numeric_derivation_uses_every_color_and_changes_only_controller_life(self) -> None:
        from card_class_numeric import tap_mana_damage_case
        text, check = template('foundation.mana.tap_mana_controller_damage')
        for choices in (('U', 'G'), ('G', 'U'), ('R', 'W'), tuple(shapes.COLORS)):
            for amount in (1, 2, 3):
                parameters = shapes.TapManaDamageParameters(choices, amount)
                mtg, derived = tap_mana_damage_case(text, check, 'source', parameters)
                for index, color in enumerate(shapes.COLORS.values()):
                    expected = shapes.COLORS[choices[index % len(choices)]]
                    self.assertIn(f'${color}_source ability printed 1 producing {expected};', mtg)
                    self.assertIn(f'mana_cost = [colored {expected} 1];', mtg)
                self.assertIn(f'A.life = {20 - 5 * amount};', derived)
                self.assertIn('B.life = 20;', derived)
                self.assertNotIn('.zone', derived)
                self.assertNotIn('.power', derived)
        mutant = mutation.mutant(text, 'source', 'activated-tap-mana-damage', 'foundation.class_mutation.painful_mana', ability='add')
        self.assertNotIn('controller_damage', mutant)

    def test_refuses_unsupported_costs_recipients_and_unsafe_amounts(self) -> None:
        for text in ('{1}, {T}: Add {U} or {G}. This land deals 1 damage to you.',
                     '{T}: Add {U} or {U}. This land deals 1 damage to you.',
                     '{T}: Add {U} or {G}. This land deals 0 damage to you.',
                     '{T}: Add {U} or {G}. This land deals 4 damage to you.',
                     '{T}: Add {U} or {G}. This land deals 1 damage to target player.'):
            self.assertIsNone(shapes.match(land(text, type_line='Land')))
        from card_class_numeric import tap_mana_damage_case
        text, check = template('foundation.mana.tap_mana_controller_damage')
        parameters = shapes.TapManaDamageParameters(('U', 'G'), 2)
        for old, new in (('owner = B', 'owner = A'), ('mana A = {}', 'mana A = { blue: 1 }'),
                         ('producing white', 'producing green'), ('controller_damage = 1', 'controller_damage = 2')):
            with self.assertRaises(ValueError):
                tap_mana_damage_case(text.replace(old, new), check, 'source', parameters)
        with self.assertRaises(ValueError):
            tap_mana_damage_case(text, check.replace('A.life = 15', 'A.life = 14'), 'source', parameters)


class TapManaChoiceTests(unittest.TestCase):
    def test_creatures_derive_every_ordered_pair_without_stat_assertions(self) -> None:
        text, check = template(TAP_MANA_CHOICE)
        for first in shapes.COLORS:
            for second in shapes.COLORS:
                if first == second:
                    continue
                with self.subTest(first=first, second=second):
                    card = creature(f'{{T}}: Add {{{first}}} or {{{second}}}.', power='0', toughness='7')
                    found = classes.coverage(card)
                    self.assertEqual(found.kind, 'activated-tap-mana-choice')
                    self.assertEqual(found.shape.parameters, shapes.TapManaChoiceParameters(first, second, 0, 7))
                    self.assertEqual(found.shape.parameters.compiled(), {'choices': [f'{{{first}}}', f'{{{second}}}']})
                    mtg, derived = tap_mana_choice_case(text, check, 'source', found.shape.parameters)
                    for color in found.shape.parameters.colors():
                        self.assertIn(f'mana_cost = [colored {color} 1];', mtg)
                        self.assertIn(f'producing {color};', mtg)
                    self.assertEqual(derived, check)
                    self.assertNotIn('.power', derived)
                    self.assertNotIn('.toughness', derived)

    def test_maraleaf_pixie_generates_both_units_and_names_the_flying_rule_drop(self) -> None:
        card = classes.candidate(ROOT, 'ELD', 'Maraleaf Pixie')
        found = classes.coverage(card)
        self.assertEqual(found.kind, 'composed')
        self.assertEqual(len(found.pairs), 2)
        generated = classes.cases(ROOT, 'ELD', card)
        own = 'set.ELD.maraleaf-pixie'
        self.assertEqual(set(generated), {own, own + '.flying', own + '.activated-tap-mana-choice'})
        mtg = generated[own + '.activated-tap-mana-choice'][1]
        self.assertIn('ability printed 2 producing green;', mtg)
        self.assertIn('ability printed 2 producing blue;', mtg)
        self.assertEqual(mtg.count('controlled_since = before_current_turn;'), 2)
        rules = set()
        for _, text, _ in generated.values():
            rules.update(re.findall(r'"([0-9.]+[a-z]?)"', re.search(r'covers = \[([^]]*)\]', text)[1]))
        hand = (ROOT / 'compliance/cases/sets/ELD/maraleaf-pixie.mtg').read_text()
        hand_rules = set(re.findall(r'"([0-9.]+[a-z]?)"', re.search(r'covers = \[([^]]*)\]', hand)[1]))
        drops = json.loads((ROOT / 'policy/migration-rule-drops.json').read_text())['drops']['682e7f1cfcd3']
        self.assertEqual(hand_rules - rules, set(drops))
        self.assertEqual(set(drops), {'702.9'})

    def test_creature_parameters_require_paired_bounded_stats(self) -> None:
        for power, toughness in ((None, 2), (2, None), (1, 0), (1, -1), (1 << 63, 2)):
            with self.subTest(power=power, toughness=toughness), self.assertRaises(ValueError):
                shapes.TapManaChoiceParameters('G', 'U', power, toughness)

    def test_all_ordered_color_pairs_match_and_derive_both_choices(self) -> None:
        text, check = template(TAP_MANA_CHOICE)
        for first in shapes.COLORS:
            for second in shapes.COLORS:
                if first == second:
                    continue
                with self.subTest(first=first, second=second):
                    card = land(f'{{T}}: Add {{{first}}} or {{{second}}}.', type_line='Artifact', mana_cost='{3}')
                    found = classes.coverage(card)
                    self.assertEqual(found.kind, 'activated-tap-mana-choice')
                    self.assertEqual(found.shape.parameters.compiled(), {'choices': [f'{{{first}}}', f'{{{second}}}']})
                    mtg, derived = tap_mana_choice_case(text, check, 'source', found.shape.parameters)
                    for color in found.shape.parameters.colors():
                        self.assertIn(f'mana_cost = [colored {color} 1];', mtg)
                        self.assertIn(f'producing {color};', mtg)
                    self.assertEqual(derived, check)

    def test_every_exemplar_is_covered_with_land_pairs_and_correct_positions(self) -> None:
        exemplars = [('INV', name) for name in ('Coastal Tower', 'Elfhame Palace', 'Bloodstone Cameo', 'Drake-Skull Cameo')]
        exemplars += [('OGW', 'Cinder Barrens'), ('SOI', 'Forsaken Sanctuary'), ('SOI', 'Foul Orchard'),
                      ('RTR', 'Azorius Guildgate'), ('GTC', 'Boros Guildgate'), ('GTC', 'Dimir Guildgate'),
                      ('FIN', 'Baron, Airship Kingdom'), ('FIN', 'Gohn, Town of Ruin')]
        for code, name in exemplars:
            with self.subTest(card=name):
                card = classes.candidate(ROOT, code, name)
                found = classes.coverage(card)
                self.assertIsNotNone(found)
                generated = classes.cases(ROOT, code, card)
                own = f'set.{code}.{classes.slugify(name)}'
                mtg = generated[own + '.activated-tap-mana-choice'][1]
                position = 2 if 'Land' in card['type_line'] else 1
                self.assertEqual(mtg.count(f'ability printed {position} producing'), 2)
                self.assertEqual(len(found.pairs), 2 if position == 2 else 0)
                self.assertIn(f'card "{name}" as $first_source', mtg)

    def test_matcher_refuses_other_costs_domains_kinds_and_uncovered_text(self) -> None:
        for text in ('{T}: Add {G} or {G}.', '{T}: Add {G} or {C}.', '{T}: Add {G}, {U}, or {B}.',
                     '{1}, {T}: Add {G} or {U}.', '{T}: Add {G}{G} or {U}{U}.',
                     '{T}: Add {G} or {U}. Activate only once each turn.'):
            with self.subTest(text=text):
                self.assertIsNone(classes.coverage(land(text)))
        for card in (creature('{T}: Add {G} or {U}.', toughness='0'),
                     creature('{T}: Add {G} or {U}.', power='*'), spell('{T}: Add {G} or {U}.'),
                     land('{T}: Add {G} or {U}.', keywords=['Flying']),
                     land('{T}: Add {G} or {U}.\nDraw a card.')):
            self.assertIsNone(classes.coverage(card))

    def test_derivation_refuses_templates_that_do_not_prove_both_choices(self) -> None:
        text, check = template(TAP_MANA_CHOICE)
        parameters = shapes.TapManaChoiceParameters('U', 'G')
        for before, after, message in (
                ('mana add blue or green;', 'mana add blue;', 'tap as its cost'),
                ('mana_cost = [colored green 1];', 'mana_cost = [colored red 1];', 'consumer cost'),
                ('producing green;', 'producing blue;', 'explicitly produce'),
                ('zone = battlefield;', 'zone = hand;', 'battlefield'),
                ('controlled_since = before_current_turn;', 'controlled_since = current_turn;', 'controlled since'),
                ('mana A = {};', 'mana A = { green: 1 };', 'empty pool')):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                tap_mana_choice_case(text.replace(before, after), check, 'source', parameters)
        with self.assertRaisesRegex(ValueError, 'power or toughness'):
            tap_mana_choice_case(text, check + '$first_source.power = 1;\n', 'source', parameters)


class TapManaAnyColorTests(unittest.TestCase):
    CASE = 'foundation.mana.tap_mana_any_color_pays_each_color'
    EXEMPLARS = (('2ED', 'Birds of Paradise'), ('BFZ', 'Lifespring Druid'), ('WAR', 'Leyline Prowler'),
                 ('DMU', 'Deathbloom Gardener'), ('ECL', 'Great Forest Druid'), ('M12', 'Manalith'),
                 ('INV', 'Lotus Guardian'), ('NPH', 'Alloy Myr'), ('MH3', 'Nightshade Dryad'),
                 ('MID', 'Dawnhart Rejuvenator'), ('OTJ', 'Oasis Gardener'), ('WAR', 'Centaur Nurturer'))

    def test_all_exemplars_generate_five_choices_at_their_printed_position(self) -> None:
        text, check = template(self.CASE)
        self.assertEqual(tap_mana_any_color_case(text, check, 'source', shapes.TapManaAnyColorParameters()),
                         (text, check))
        for code, name in self.EXEMPLARS:
            with self.subTest(card=name):
                card = classes.candidate(ROOT, code, name)
                found = classes.coverage(card)
                self.assertIsNotNone(found)
                unit = next(match for match in found.units
                            if match.match.shape.name == 'activated-tap-mana-any-color') if found.units else None
                generated = classes.cases(ROOT, code, card)
                own = f'set.{code}.{classes.slugify(name)}'
                mtg, derived = generated[own + '.activated-tap-mana-any-color'][1:]
                index = 3 if name == 'Nightshade Dryad' else (2 if found.kind == 'composed' else 1)
                self.assertEqual(mtg.count(f'ability printed {index} producing'), 5)
                for color in shapes.COLORS.values():
                    self.assertIn(f'producing {color};', mtg)
                self.assertIn('A cast "Sliver Queen" as $consumer;', mtg)
                queen = next(row for row in map(json.loads,
                    (ROOT / 'fixtures/cards/supported-playtest.jsonl').read_text().splitlines())
                    if row['name'] == 'Sliver Queen')
                self.assertEqual(queen['mana_cost'], '{W}{U}{B}{R}{G}')
                self.assertEqual(derived, check)
                self.assertEqual(mtg.count('controlled_since = before_current_turn;'), 5)
                if found.kind == 'composed':
                    self.assertTrue(found.pairs)
                if name == 'Nightshade Dryad':
                    fixed = generated[own + '.activated-tap-mana'][1]
                    self.assertIn('mana A = { colorless: 5 };', fixed)
                    self.assertIn('A cast "Eldrazi Ravager" as $consumer;', fixed)
                    ravager = next(row for row in map(json.loads,
                        (ROOT / 'fixtures/cards/supported-playtest.jsonl').read_text().splitlines())
                        if row['name'] == 'Eldrazi Ravager')
                    self.assertEqual(ravager['mana_cost'], '{5}{C}')
                if unit is not None:
                    self.assertEqual(unit.match.parameters.compiled(), {})

    def test_matcher_refuses_other_amounts_costs_restrictions_and_incomplete_text(self) -> None:
        for text in ('{1}, {T}: Add one mana of any color.', '{T}: Add two mana of any one color.',
                     '{T}: Add one mana of any type.', '{T}: Add one mana of any color. Activate only once each turn.',
                     '{T}: Add one mana of any color.\nDraw a card.'):
            with self.subTest(text=text):
                self.assertIsNone(classes.coverage(creature(text)))
        for power, toughness in ((1, None), (None, 1), (1, 0), (2**63, 1)):
            with self.subTest(stats=(power, toughness)), self.assertRaises(ValueError):
                shapes.TapManaAnyColorParameters(power, toughness)

    def test_derivation_refuses_missing_choices_wrong_costs_pools_and_stats(self) -> None:
        text, check = template(self.CASE)
        for before, after, message in (
                ('mana add any_color;', 'mana add blue;', 'tap as its cost'),
                ('producing green;', 'producing blue;', 'produce and spend'),
                ('colored green 1', 'colored blue 1', 'matching consumer'),
                ('zone = battlefield;', 'zone = hand;', 'battlefield'),
                ('controlled_since = before_current_turn;', 'controlled_since = current_turn;', 'controlled since'),
                ('mana A = {};', 'mana A = { green: 1 };', 'empty pool')):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                tap_mana_any_color_case(text.replace(before, after), check, 'source', shapes.TapManaAnyColorParameters())
        with self.assertRaisesRegex(ValueError, 'power or toughness'):
            tap_mana_any_color_case(text, check + '$white_source.power = 1;\n',
                                    'source', shapes.TapManaAnyColorParameters())

    def test_rule_drops_name_exactly_the_rules_generated_cases_do_not_claim(self) -> None:
        def rules(text):
            return set(re.findall(r'"([0-9.]+[a-z]?)"', re.search(r'covers = \[([^]]*)\]', text)[1]))
        dropped = set()
        for code, name in self.EXEMPLARS:
            card = classes.candidate(ROOT, code, name)
            generated = set().union(*(rules(text) for _, text, _ in classes.cases(ROOT, code, card).values()))
            slug = 'birds-of-paradise-any-color' if name == 'Birds of Paradise' else classes.slugify(name)
            hand = (ROOT / f'compliance/cases/sets/{code}/{slug}.mtg').read_text()
            dropped.update(rules(hand) - generated)
        declared = json.loads((ROOT / 'policy/migration-rule-drops.json').read_text())['drops']['1bab68659769']
        self.assertEqual(dropped, set(declared))


class EntersTappedTests(unittest.TestCase):
    def test_the_shape_is_the_whole_text_of_a_typed_land_that_enters_tapped(self) -> None:
        dual = land('({T}: Add {U} or {B}.)\nThis land enters tapped.')
        found = shapes.match(dual)
        self.assertEqual(found.shape.name, 'land-enters-tapped')
        self.assertEqual(found.parameters, shapes.EntersTappedParameters())
        self.assertEqual(found.parameters.compiled(), {})
        coverage = classes.coverage(dual)
        self.assertEqual(coverage.kind, 'land-enters-tapped')
        self.assertEqual(coverage.templates, (('land-enters-tapped', ENTERS_TAPPED, 'tapland'),))
        self.assertEqual(classes.proof_ids(coverage), (ENTERS_TAPPED, 'foundation.effects.permanent_enters_tapped',
                                                       'foundation.mana.dual_land_pays_either_color'))
        for card in (land('This land enters tapped.', type_line='Snow Land — Island Swamp'),
                     land('This land enters tapped unless you control two or more other lands.'),
                     land('This land enters tapped.', type_line='Basic Land — Island'),
                     creature('This creature enters tapped.'),
                     land('This land enters tapped.', keywords=['Cycling'])):
            with self.subTest(card=(card['oracle_text'], card['type_line'])):
                self.assertIsNone(classes.coverage(card))

    def test_the_generated_cases_play_the_real_card_and_pin_its_land_types(self) -> None:
        dual = land('({T}: Add {U} or {B}.)\nThis land enters tapped.')
        generated = classes.cases(ROOT, 'XXX', dual)
        _, mtg, check = generated['set.XXX.test-marsh']
        self.assertIn('$card.card_types = ["Land"];', check)
        self.assertIn('$card.subtypes = ["Island", "Swamp"];', check)
        self.assertIn('$card.colors = [];', check)
        self.assertNotIn('power', check)
        _, mtg, check = generated['set.XXX.test-marsh.land-enters-tapped']
        self.assertIn('card "Test Marsh" as $land { owner = A; controller = A; zone = hand; }', mtg)
        self.assertIn('A play $land;', mtg)
        self.assertNotIn('Generic Tapped Dual', mtg)
        self.assertEqual(check, template(ENTERS_TAPPED)[1])
        self.assertEqual(classes.coverage(classes.candidate(ROOT, 'DMU', 'Idyllic Beachfront')).kind, 'land-enters-tapped')

    def test_the_template_must_play_a_land_whose_only_ability_is_the_replacement(self) -> None:
        text, check = template(ENTERS_TAPPED)
        self.assertEqual(enters_tapped_case(text, check, 'tapland', shapes.EntersTappedParameters()), (text, check))
        for changed_text, changed_check, message in (
                (text.replace('static enters_tapped;', 'static enters_tapped;\n      mana add green;'), check, 'only the'),
                (text.replace('types = [land];', 'types = [artifact];'), check, 'must be a land'),
                (text.replace('zone = hand;', 'zone = battlefield;'), check, 'in the hand'),
                (text.replace('A play $land;', 'A play $land;\n  A pass priority;'), check, 'nothing else'),
                (text, check.replace('$land.tapped = true;\n', ''), 'assert its subject tapped'),
                (text, check + '$land.power = 1;\n', 'power or toughness')):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                enters_tapped_case(changed_text, changed_check, 'tapland', shapes.EntersTappedParameters())


# The shapes whose foundations registered proof; every other shape family is stated unbuilt below.
PROVEN_SHAPES = ('activated-pump', 'activated-regenerate', 'activated-tap-target', 'activated-tap-mana',
                 'activated-tap-mana-any-color', 'activated-tap-mana-choice', 'spell-pump-target', 'spell-damage-any-target', 'land-enters-tapped')


class RegistryTests(unittest.TestCase):
    def setUp(self) -> None:
        """A registry that states which shapes are proven. The triggered families (card_class_triggers) are
        registered by their foundations one at a time, so reading the set from the live registry failed on
        the merged tree of each batch that registered one (enters-gain-life, batch 48f280fc, 2026-09-24)."""
        shaped = {entry['name'] for entry in registry_fixture.value()['features'] if entry.get('shape')}
        registry_fixture.install(self, built=PROVEN_SHAPES, unbuilt=tuple(sorted(shaped - set(PROVEN_SHAPES))))

    def test_the_shape_entry_declares_its_templates_and_their_mutants(self) -> None:
        templates = proven_features.shape_templates()['activated-pump']
        self.assertEqual([(t.case_id, t.mutation, t.shape) for t in templates],
                         [(PUMP, None, 'activated-pump'), (ONCE, 'once_each_turn', 'activated-pump')])
        for found in templates:
            self.assertEqual(found.contract.role, proven_features.SubjectRole.SOURCE)
            self.assertEqual(found.contract.compatible_keywords, frozenset())
            self.assertEqual(found.keywords, frozenset())
        self.assertNotIn('activated-pump', proven_features.substitutable())
        # A shape entry names no scheduling family: nothing matches it by keyword or text.
        self.assertNotIn('activated-pump', proven_features.named(
            creature('{B}: This creature gets +1/+1 until end of turn.')))
        selected = mutation.templates(keywords={'activated-pump'})
        self.assertEqual([(t.case_id, t.ability, t.option) for t in selected],
                         [(PUMP, 'self_pump_until_end_of_turn', None), (ONCE, 'self_pump_until_end_of_turn', 'once_each_turn')])
        self.assertEqual([(t.case_id, t.ability, t.option) for t in mutation.templates(keywords={'activated-regenerate'})],
                         [(REGENERATE, 'self_regenerate', None)])
        self.assertEqual([(t.case_id, t.ability, t.option) for t in mutation.templates(keywords={'activated-tap-target'})],
                         [(TAP_TARGET, 'set_tapped', None)])
        for name, case_id, ability in (('activated-tap-mana', TAP_MANA, 'add'), ('spell-pump-target', SPELL_PUMP, 'pump_until_end_of_turn'),
                                       ('spell-damage-any-target', SPELL_DAMAGE, 'deal_damage'),
                                       ('land-enters-tapped', ENTERS_TAPPED, 'enters_tapped')):
            with self.subTest(shape=name):
                self.assertEqual([(t.case_id, t.ability, t.option) for t in mutation.templates(keywords={name})],
                                 [(case_id, ability, None)])
        # Every shape has a derivation and a family classification; the proven ones generate cases, and the
        # triggered families (card_class_triggers) are shapes before their foundations register proof.
        import card_agent_foundation_template as foundation_template
        self.assertEqual(set(classes.SHAPE_CASES), set(shapes.SHAPES))
        self.assertLessEqual(set(proven_features.shape_templates()), set(classes.SHAPE_CASES))
        self.assertLessEqual(set(proven_features.shape_templates()),
                             {name for name, kind in foundation_template.classification(proven_features.features())
                              .items() if kind == 'shape'})
        self.assertEqual(set(PROVEN_SHAPES), set(proven_features.shape_templates()))

    def test_shape_rows_are_closed(self) -> None:
        base = {'name': 'activated-pump', 'description': 'pump', 'shape': 'activated-pump', 'proof': [PUMP],
                'substitutable': True, 'subject': 'pumper',
                'subject_contract': {'role': 'source', 'compatible_keywords': []}}
        self.assertEqual(len(proven_features.entry_templates(base)), 1)
        for changes in ({'mutation': 'Once'}, {'player_damage': 'B'}, {'for_keywords': ['flying']},
                        {'rampage_blockers': 3}, {'subject_contract': {'role': 'attacker', 'compatible_keywords': []}}):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                proven_features.entry_templates({**base, **changes})
        keyword = {**base, 'keywords': ['Pump'], 'shape': None}
        keyword.pop('shape')
        with self.assertRaisesRegex(ValueError, 'source role'):
            proven_features.entry_templates(keyword)
        for invalid in ({**base, 'shape': 'other-name'}, {**base, 'keywords': ['Pump']},
                        {**base, 'shape': 'Activated Pump', 'name': 'Activated Pump'}):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                proven_features.decode({'schema': 2, 'features': [invalid]})
        # A scheduling family a shape expresses keeps its text patterns on the shape's entry (enters-gain-life).
        self.assertEqual(len(proven_features.decode({'schema': 2, 'features': [{**base, 'text_patterns': ['gets +']}]})), 1)

    def test_the_mutants_lose_the_ability_or_only_the_option(self) -> None:
        text, _ = template(PUMP)
        without = mutation.mutant(text, 'pumper', 'activated-pump', 'foundation.class_mutation.x',
                                  'self_pump_until_end_of_turn')
        self.assertNotIn('activated self_pump_until_end_of_turn', without)
        self.assertNotIn('abilities', without)
        self.assertEqual(without[without.index('\nstate {'):], text[text.index('\nstate {'):])
        once, _ = template(ONCE)
        without_option = mutation.mutant(once, 'pumper', 'activated-pump', 'foundation.class_mutation.y',
                                         'self_pump_until_end_of_turn', 'once_each_turn')
        self.assertRegex(without_option,
                         r'activated self_pump_until_end_of_turn 3 3 \{\s*'
                         r'mana_cost = \[generic 3, colored green 1\];\s*\}')
        self.assertNotIn('once_each_turn = true', without_option)
        with self.assertRaisesRegex(ValueError, 'does not exercise'):
            mutation.mutant(text, 'pumper', 'activated-pump', 'foundation.class_mutation.z',
                            'self_pump_until_end_of_turn', 'once_each_turn')
        # A static or mana entry is removed like an activated one, whole; an emptied block goes too.
        for case_id, subject, ability, statement in ((ENTERS_TAPPED, 'tapland', 'enters_tapped', 'static enters_tapped;'),
                                                     (TAP_MANA, 'dork', 'add', 'mana add green;')):
            with self.subTest(case=case_id):
                text, _ = template(case_id)
                self.assertIn(statement, text)
                without = mutation.mutant(text, subject, 'shape', 'foundation.class_mutation.w', ability)
                self.assertNotIn(statement, without)
                self.assertNotIn('abilities', without)
                self.assertEqual(without[without.index('\nstate {'):], text[text.index('\nstate {'):])
        # A spell keeps an inert effect in its ability's place: a spell with no program is an engine fault.
        for case_id, subject, ability, statement in ((SPELL_PUMP, 'pump_spell', 'pump_until_end_of_turn', 'spell pump_until_end_of_turn 3 3;'),
                                                     (SPELL_DAMAGE, 'bolt', 'deal_damage', 'spell deal_damage target 4;')):
            with self.subTest(case=case_id):
                text, _ = template(case_id)
                inert = mutation.mutant(text, subject, 'shape', 'foundation.class_mutation.v', ability, None, shapes.INERT_SPELL)
                self.assertNotIn(statement, inert)
                restored = inert.replace(shapes.INERT_SPELL, statement)
                self.assertNotEqual(restored, inert)
                self.assertEqual(' '.join(restored[restored.index('definitions'):].split()),
                                 ' '.join(text[text.index('definitions'):].split()))
        for name in ('spell-pump-target', 'spell-damage-any-target'):
            self.assertEqual([t.inert for t in mutation.templates(keywords={name})], [shapes.INERT_SPELL])
        self.assertEqual([t.inert for t in mutation.templates(keywords={'activated-tap-mana', 'land-enters-tapped'})], [None, None])
        self.assertEqual(mutation.mutant_id(ONCE, 'once_each_turn'),
                         'foundation.class_mutation.self_pump_once_each_turn_rejects_second_activation_without_once_each_turn')


if __name__ == '__main__':
    unittest.main()


class AttacksEachCombatTests(unittest.TestCase):
    def test_the_shape_is_the_whole_text_of_a_creature_that_must_attack(self) -> None:
        card = creature('This creature attacks each combat if able.')
        found = shapes.match(card)
        self.assertEqual(found.shape.name, 'attacks-each-combat')
        self.assertEqual(found.parameters, shapes.AttacksEachCombatParameters())
        self.assertEqual(found.parameters.compiled(), {})
        coverage = classes.coverage(card)
        self.assertEqual(coverage.kind, 'attacks-each-combat')
        self.assertEqual(coverage.templates, (('attacks-each-combat', ATTACKS, 'attacker'),))
        self.assertEqual(classes.proof_ids(coverage),
                         ('foundation.combat.attacks_each_combat_allows_a_partial_attack',
                          'foundation.combat.attacks_each_combat_allows_unable', ATTACKS))
        self.assertEqual(classes.coverage(creature('Test Shade attacks each combat if able.')).kind,
                         'attacks-each-combat')
        for card in (creature('This creature attacks each combat if able unless you control an artifact.'),
                     creature('This creature attacks each combat if able.\nThis creature can\'t block alone.'),
                     creature('Defender\nThis creature attacks each combat if able.', keywords=['Defender']),
                     spell('This creature attacks each combat if able.'),
                     land('This land attacks each combat if able.')):
            with self.subTest(card=(card['oracle_text'], card['type_line'])):
                self.assertIsNone(classes.coverage(card))

    def test_the_generated_cases_place_the_real_card_and_keep_the_rejected_omission(self) -> None:
        card = creature('This creature attacks each combat if able.')
        generated = classes.cases(ROOT, 'XXX', card)
        _, mtg, check = generated['set.XXX.test-shade']
        self.assertIn('$card.card_types = ["Creature"];', check)
        _, mtg, check = generated['set.XXX.test-shade.attacks-each-combat']
        self.assertIn('card "Test Shade" as $attacker {', mtg)
        self.assertIn('zone = battlefield;', mtg)
        self.assertIn('A attack [] at B hold;', mtg)
        self.assertNotIn('Generic Required Attacker', mtg)
        self.assertEqual(check, template(ATTACKS)[1])

    def test_the_template_must_place_a_creature_whose_only_ability_is_the_requirement(self) -> None:
        text, check = template(ATTACKS)
        parameters = shapes.AttacksEachCombatParameters()
        self.assertEqual(attacks_each_combat_case(text, check, 'attacker', parameters), (text, check))
        for changed_text, changed_check, message in (
                (text.replace('static attacks_each_combat_if_able;',
                              'static attacks_each_combat_if_able; mana add green;'), check, 'only the'),
                (text.replace('types = [creature]', 'types = [artifact, creature]'), check, 'must be a creature'),
                (text.replace('zone = battlefield;', 'zone = hand;'), check, 'battlefield'),
                (text.replace('A attack [] at B hold;', 'A attack [$attacker] at B hold;'), check, 'nothing else'),
                (text, 'legal;\n$attacker.zone = battlefield;\n', 'reject the omission')):
            with self.subTest(message=message):
                with self.assertRaisesRegex(ValueError, message):
                    attacks_each_combat_case(changed_text, changed_check, 'attacker', parameters)


class CantBeBlockedTests(unittest.TestCase):
    def test_the_shape_is_the_whole_text_of_a_creature_that_cannot_be_blocked(self) -> None:
        card = creature("This creature can't be blocked.")
        found = shapes.match(card)
        self.assertEqual(found.shape.name, 'cant-be-blocked')
        self.assertEqual(found.parameters.compiled(), {})
        coverage = classes.coverage(card)
        self.assertEqual(coverage.kind, 'cant-be-blocked')
        self.assertEqual(coverage.templates, (('cant-be-blocked', UNBLOCKABLE, 'attacker'),))
        self.assertIn(UNBLOCKABLE, classes.proof_ids(coverage))
        self.assertEqual(classes.coverage(creature("Test Shade can't be blocked.")).kind, 'cant-be-blocked')
        for card in (creature("This creature can't be blocked by Walls."),
                     creature("This creature can't be blocked as long as you control an Island."),
                     creature("Flying\nThis creature can't be blocked.", keywords=['Flying']),
                     spell("This creature can't be blocked."),
                     land("This land can't be blocked.")):
            with self.subTest(card=(card['oracle_text'], card['type_line'])):
                self.assertIsNone(classes.coverage(card))

    def test_the_generated_cases_place_the_real_card_and_keep_the_rejected_block(self) -> None:
        card = creature("This creature can't be blocked.")
        generated = classes.cases(ROOT, 'XXX', card)
        _, mtg, check = generated['set.XXX.test-shade.cant-be-blocked']
        self.assertIn('card "Test Shade" as $attacker {', mtg)
        self.assertIn('A attack [$attacker] at B hold;', mtg)
        self.assertIn('B block [$blocker -> $attacker];', mtg)
        self.assertNotIn('Generic Intrinsic Evasion Attacker', mtg)
        self.assertEqual(check, template(UNBLOCKABLE)[1])

    def test_the_template_must_block_a_creature_whose_only_ability_is_the_prohibition(self) -> None:
        text, check = template(UNBLOCKABLE)
        parameters = shapes.CantBeBlockedParameters()
        self.assertEqual(cant_be_blocked_case(text, check, 'attacker', parameters), (text, check))
        for changed_text, changed_check, message in (
                (text.replace('static cant_be_blocked;', 'static cant_be_blocked; mana add green;'), check, 'only the'),
                (text.replace('types = [creature]; abilities { static cant_be_blocked;',
                              'types = [artifact, creature]; abilities { static cant_be_blocked;'), check,
                 'must be a creature'),
                (text.replace('  B block [$blocker -> $attacker];\n', ''), check, 'nothing else'),
                (text, 'legal;\n$attacker.zone = battlefield;\n', 'reject the block')):
            self.assertTrue(changed_text != text or changed_check != check)
            with self.subTest(message=message):
                with self.assertRaisesRegex(ValueError, message):
                    cant_be_blocked_case(changed_text, changed_check, 'attacker', parameters)



class CantBlockTests(unittest.TestCase):
    CASE = 'foundation.combat.intrinsic_cant_block_rejects_block'

    def test_matches_only_the_unconditional_creature_unit(self) -> None:
        for text in ("This creature can't block.", "Test Shade can't block."):
            found = shapes.match(creature(text))
            self.assertEqual(found.shape.name, 'cant-block')
            self.assertEqual(found.parameters.compiled(), {})
            self.assertEqual(classes.coverage(creature(text)).templates,
                             (('cant-block', self.CASE, 'blocker'),))
        for card in (creature("This creature can't block creatures with flying."),
                     creature("This creature can't block alone."),
                     creature("This creature can't block this turn."),
                     creature("This creature can't block.\nDraw a card."),
                     spell("This creature can't block."), land("This land can't block.")):
            self.assertIsNone(classes.coverage(card), card)

    def test_every_exemplar_keeps_the_rejected_block_and_printed_characteristics(self) -> None:
        examples = [('5DN', 'Iron-Barb Hellion'), ('VIS', 'Hulking Cyclops'),
                    ('P02', 'Goblin Glider'), ('P02', 'Goblin Raider'), ('ALL', 'Aesthir Glider'),
                    ('GPT', 'Daggerclaw Imp'), ('POR', 'Craven Giant'), ('POR', 'Craven Knight'),
                    ('POR', 'Hulking Goblin'), ('POR', 'Jungle Lion'), ('UDS', 'Hulking Ogre'),
                    ('SHM', 'Ashenmoor Gouger')]
        for code, name in examples:
            with self.subTest(name=name):
                card = classes.candidate(ROOT, code, name)
                coverage = classes.coverage(card)
                self.assertIsNotNone(coverage)
                generated = classes.cases(ROOT, code, card)
                prefix = f'set.{code}.{classes.slugify(name)}'
                self.assertIn(prefix, generated)
                _, mtg, check = generated[prefix + '.cant-block']
                self.assertIn(f'card "{name}" as $blocker', mtg)
                self.assertIn('B block [$blocker -> $attacker];', mtg)
                self.assertEqual(check, 'illegal;\n')
                if coverage.kind == 'composed':
                    self.assertTrue(coverage.pairs)

    def test_derivation_refuses_unrelated_outcomes_or_actions(self) -> None:
        text, check = template(self.CASE)
        parameters = shapes.CantBlockParameters()
        self.assertEqual(cant_block_case(text, check, 'blocker', parameters), (text, check))
        for changed_text, changed_check in (
                (text.replace('static cant_block;', 'static cant_block; keyword flying;'), check),
                (text.replace('types = [creature]; abilities { static cant_block;',
                              'types = [artifact, creature]; abilities { static cant_block;'), check),
                (text.replace('[$blocker -> $attacker]', '[]'), check),
                (text.replace('[$attacker]', '[]'), check),
                (text.replace('  B block', '  A pass;\n  B block'), check),
                (text, 'legal;\n'), (text, check + '$blocker.zone = battlefield;\n')):
            self.assertTrue(changed_text != text or changed_check != check)
            with self.subTest(text=changed_text, check=changed_check), self.assertRaises(ValueError):
                cant_block_case(changed_text, changed_check, 'blocker', parameters)


class BlockOnlyFlyingTests(unittest.TestCase):
    CASE = 'foundation.combat.block_only_flying_rejects_ground'

    def test_matches_only_the_unconditional_creature_unit(self) -> None:
        for text in ("This creature can block only creatures with flying.", "Test Shade can block only creatures with flying."):
            found = shapes.match(creature(text))
            self.assertEqual(found.shape.name, 'this-creature-can-block-only-creatures-with-4bec72')
            self.assertEqual(found.parameters.compiled(), {})
            self.assertEqual(classes.coverage(creature(text)).templates,
                             (('this-creature-can-block-only-creatures-with-4bec72', self.CASE, 'blocker'),))
        for card in (creature("This creature can't block creatures with flying."),
                     creature("This creature can't block alone."),
                     creature("This creature can't block this turn."),
                     creature("This creature can block only creatures with flying.\nDraw a card."),
                     creature("This creature can block only creatures with reach."),
                     spell("This creature can block only creatures with flying."), land("This land can't block.")):
            self.assertIsNone(classes.coverage(card), card)

    def test_every_exemplar_keeps_the_rejected_block_and_printed_characteristics(self) -> None:
        examples = [('DST', 'Hoverguard Observer'), ('KLD', 'Long-Finned Skywhale'),
                    ('MMQ', 'Cloud Sprite'), ('MMQ', 'Rishadan Airship'),
                    ('NEM', 'Battlefield Percher'), ('NEM', "Belbe's Percher"),
                    ('POR', 'Cloud Dragon'), ('POR', 'Cloud Pirates'), ('POR', 'Cloud Spirit'),
                    ('SHM', 'Gloomwidow'), ('VIS', 'Cloud Elemental'), ('WTH', 'Cloud Djinn')]
        for code, name in examples:
            with self.subTest(name=name):
                card = classes.candidate(ROOT, code, name)
                coverage = classes.coverage(card)
                self.assertIsNotNone(coverage)
                generated = classes.cases(ROOT, code, card)
                prefix = f'set.{code}.{classes.slugify(name)}'
                self.assertIn(prefix, generated)
                _, mtg, check = generated[prefix + '.this-creature-can-block-only-creatures-with-4bec72']
                self.assertIn(f'card "{name}" as $blocker', mtg)
                self.assertIn('B block [$blocker -> $attacker];', mtg)
                self.assertEqual(check, 'illegal;\n')
                if coverage.kind == 'composed':
                    self.assertTrue(coverage.pairs)

    def test_derivation_refuses_unrelated_outcomes_or_actions(self) -> None:
        text, check = template(self.CASE)
        parameters = shapes.BlockOnlyFlyingParameters()
        self.assertEqual(block_only_flying_case(text, check, 'blocker', parameters), (text, check))
        for changed_text, changed_check in (
                (text.replace('static can_block_only_flying;', 'static can_block_only_flying; keyword flying;'), check),
                (text.replace('types = [creature]; abilities { static can_block_only_flying;',
                              'types = [artifact, creature]; abilities { static can_block_only_flying;'), check),
                (text.replace('[$blocker -> $attacker]', '[]'), check),
                (text.replace('[$attacker]', '[]'), check),
                (text.replace('  B block', '  A pass;\n  B block'), check),
                (text.replace('card "Grizzly Bears" as $attacker',
                              'card "Flying Men" as $attacker'), check),
                (text, 'legal;\n'), (text, check + '$blocker.zone = battlefield;\n')):
            self.assertTrue(changed_text != text or changed_check != check)
            with self.subTest(text=changed_text, check=changed_check), self.assertRaises(ValueError):
                block_only_flying_case(changed_text, changed_check, 'blocker', parameters)


class MorphTests(unittest.TestCase):
    CASE = 'foundation.casting.morph_template'
    DOWN = 'foundation.casting.morph_template_face_down'

    def test_ordinary_costs_and_refused_near_misses(self):
        for cost in ('{0}', '{3}', '{1}{B}', '{W}{U}', '{C}'):
            found = shapes.match(creature('Morph ' + cost, keywords=['Morph']))
            self.assertEqual(found.shape.name, 'morph')
            self.assertEqual(found.parameters.compiled(), {'cost': shapes.SYMBOL.findall(cost)})
            self.assertEqual(found.parameters.pool(1), {'colorless': 3})
            self.assertEqual(found.parameters.pool(2), shapes.pool(('{3}', *shapes.SYMBOL.findall(cost))))
        for text in ('Morph {17}', 'Morph {X}', 'Morph {W/U}', 'Morph—Pay 2 life.',
                     'Megamorph {2}{B}', 'Morph {2}{B}: Draw a card.', 'Morph'):
            self.assertIsNone(shapes.match(creature(text, keywords=['Morph'])), text)

    def test_every_exemplar_derives_its_payment_stats_and_printed_position(self):
        names = [('KTK', name) for name in ('Ainok Tracker', 'Canyon Lurkers', 'Glacial Stalker',
                 'Krumar Bond-Kin', 'Mystic of the Hidden Way', 'Sage-Eye Harrier', 'Sagu Archer', "Sidisi's Pet")]
        names += [('LGN', 'Sootfeather Flock'), ('ONS', 'Charging Slateback'),
                  ('ONS', 'Crude Rampart'), ('ONS', 'Spined Basher')]
        for code, name in names:
            with self.subTest(name=name):
                card = classes.candidate(ROOT, code, name)
                found = classes.coverage(card)
                self.assertIsNotNone(found)
                unit = next(unit for unit in found.units if unit.match.shape.name == 'morph')
                generated = classes.cases(ROOT, code, card)
                checks = {}
                for case_id in (self.CASE, self.DOWN):
                    mtg, check = classes.derived(found, card, case_id, 'morpher', *template(case_id))
                    alias = 'still_down' if case_id == self.DOWN else 'turned_up'
                    self.assertIn(f'A activate ${alias} ability printed {unit.position}', mtg)
                    checks[case_id] = check
                    count = 1 if case_id == self.DOWN else 2
                    self.assertIn('mana A = ' + shapes.pool_text(unit.match.parameters.pool(count)) + ';', mtg)
                    self.assertTrue(any(actual_check == check for _, _, actual_check in generated.values()))
                self.assertIn('$turned_up.power = ' + card['power'] + ';', checks[self.CASE])
                self.assertIn('$turned_up.toughness = ' + card['toughness'] + ';', checks[self.CASE])
                self.assertIn('stack.objects = [$probe];', checks[self.CASE])
                self.assertEqual(checks[self.DOWN], template(self.DOWN)[1])

    def test_derivation_refuses_wrong_payment_timing_and_printed_ability(self):
        mtg, check = template(self.CASE)
        found = classes.coverage(creature('Morph {1}{B}', keywords=['Morph']))
        for changed in (mtg.replace('zone = hand;', 'zone = battlefield;'),
                        mtg.replace('colorless: 5', 'colorless: 4'),
                        mtg.replace('activated morph', 'activated cycling'),
                        mtg.replace('ability printed 1', 'ability printed 2'),
                        mtg.replace('printed 1 hold;', 'printed 1;')):
            with self.assertRaises(ValueError):
                classes.derived(found, {}, self.CASE, 'morpher', changed, check)


class CyclingTests(unittest.TestCase):
    CASE = 'foundation.effects.cycling_generic_two'

    def test_ordinary_costs_bind_without_reading_other_cycling_forms(self) -> None:
        for cost, pool in (('{2}', {'colorless': 2}), ('{R}', {'red': 1}),
                           ('{1}{B}', {'black': 1, 'colorless': 1}), ('{0}', {})):
            card = creature(f'Cycling {cost} ({cost}, Discard this card: Draw a card.)', keywords=['Cycling'])
            found = classes.coverage(card)
            self.assertEqual(found.kind, 'cycling')
            self.assertEqual(found.shape.parameters.pool(), pool)
            self.assertEqual(found.shape.parameters.compiled(), {'cost': shapes.SYMBOL.findall(cost)})
        for text in ('Cycling {17}', 'Cycling {X}', 'Cycling {W/U}', 'Cycling—Pay 2 life.',
                     'Basic landcycling {2}', 'Cycling {2}: Draw a card.'):
            self.assertIsNone(shapes.match(creature(text, keywords=['Cycling'])), text)

    def test_all_packet_exemplars_derive_only_the_payment_and_ability_position(self) -> None:
        examples = [('ONS', 'Barren Moor', 3, 'black: 1'), ('ONS', 'Forgotten Cave', 3, 'red: 1'),
                    ('AKH', 'Canyon Slough', 2, 'colorless: 2'), ('AKH', 'Desert Cerodon', 1, 'red: 1'),
                    ('AKH', 'Fetid Pools', 2, 'colorless: 2'), ('USG', 'Drifting Meadow', 3, 'colorless: 2'),
                    ('USG', 'Blasted Landscape', 2, 'colorless: 2'),
                    ('CON', 'Constricting Tendrils', 2, 'colorless: 2'),
                    ('EOC', 'Festering Thicket', 2, 'colorless: 2'),
                    ('HOU', 'Angel of the God-Pharaoh', 2, 'colorless: 2'),
                    ('SOC', 'Coastal Peak', 2, 'colorless: 2'), ('ONS', 'Barkhide Mauler', 1, 'colorless: 2')]
        for code, name, position, pool in examples:
            with self.subTest(name=name):
                card = classes.candidate(ROOT, code, name)
                found = classes.coverage(card)
                self.assertIsNotNone(found)
                generated = classes.cases(ROOT, code, card)
                _, mtg, check = generated[f'set.{code}.{classes.slugify(name)}.cycling']
                self.assertIn(f'mana A = {{ {pool} }};', mtg)
                self.assertIn(f'A activate $cycler ability printed {position};', mtg)
                self.assertEqual(check, template(self.CASE)[1])
                self.assertIn('$cycler.zone = A.graveyard;', check)
                self.assertIn('$drawn.zone = A.hand;', check)
                self.assertIn('A.cards_drawn = 1;', check)
                self.assertNotIn('power', check)
                if found.kind == 'composed':
                    self.assertTrue(found.pairs)

    def test_derivation_refuses_a_different_zone_or_an_unpaid_template(self) -> None:
        mtg, check = template(self.CASE)
        found = classes.coverage(creature('Cycling {R}', keywords=['Cycling']))
        for changed in (mtg.replace('zone = hand;', 'zone = battlefield;'),
                        mtg.replace('colorless: 2', 'colorless: 1'),
                        mtg.replace('activated cycling', 'activated self_regenerate'),
                        mtg.replace('ability printed 1', 'ability printed 2')):
            with self.assertRaises(ValueError):
                classes.derived(found, {}, self.CASE, 'cycler', changed, check)


class ControlledPumpTests(unittest.TestCase):
    def test_every_packet_exemplar_is_covered_with_derived_payment_and_both_stats(self):
        examples = [('AVR', 'Banners Raised', 1, 0), ('DKA', 'Bar the Door', 0, 4),
                    ('DOM', 'Charge', 1, 1), ('M11', 'Inspired Charge', 2, 1),
                    ('P02', 'Righteous Charge', 2, 2), ('IKO', 'Coordinated Charge', 2, 1),
                    ('RNA', 'Burn Bright', 2, 0), ('M10', 'Glorious Charge', 1, 1),
                    ('P02', 'Chorus of Woe', 1, 0), ('PTK', 'Desperate Charge', 2, 0),
                    ('SOI', 'Ethereal Guidance', 2, 1), ('SOK', "Path of Anger's Flame", 2, 0)]
        for code, name, power, toughness in examples:
            with self.subTest(name=name):
                card = classes.candidate(ROOT, code, name)
                found = classes.coverage(card)
                self.assertIsNotNone(found)
                generated = classes.cases(ROOT, code, card)
                prefix = f'set.{code}.{classes.slugify(name)}.spell-pump-controlled'
                _, mtg, check = generated[prefix]
                self.assertIn(f'card "{name}" as $pump_spell', mtg)
                self.assertIn('$ally.power = ' + str(20 + power) + ';', check)
                self.assertIn('$ally.toughness = ' + str(20 + toughness) + ';', check)
                self.assertIn('$borrowed.power = ' + str(30 + power) + ';', check)
                self.assertIn('$borrowed.toughness = ' + str(30 + toughness) + ';', check)
                self.assertIn('$opponent.power = 20;', check)
                self.assertIn('$late.power = 3;', check)
                self.assertIn('$late.toughness = 2;', check)
                self.assertNotIn('.zone', check)
                self.assertIn(shapes.pool_text(shapes.pool(shapes.printed_cost(card))), mtg)
                _, _, cleanup = generated[prefix + '-expires']
                self.assertIn('$ally.power = 20;', cleanup)
                self.assertIn(f'B.life = {80 - power};', cleanup)
                self.assertIn('turn.number = 3;', cleanup)
                if name == 'Coordinated Charge':
                    self.assertTrue(found.pairs)
                    self.assertIn(f'set.{code}.{classes.slugify(name)}.cycling', generated)

    def test_matcher_refuses_other_recipient_sets_durations_and_unobservable_numbers(self):
        for text in ('All creatures get +1/+1 until end of turn.',
                     'Other creatures you control get +1/+1 until end of turn.',
                     'Creatures you control get -1/-1 until end of turn.',
                     'Creatures you control get +1/+1.',
                     'Creatures you control get +1/+1 and gain vigilance until end of turn.',
                     'Creatures you control get +0/+0 until end of turn.',
                     'Creatures you control get +80/+0 until end of turn.'):
            self.assertIsNone(shapes.match(spell(text)), text)
        self.assertIsNone(shapes.match(creature('Creatures you control get +1/+1 until end of turn.')))
        self.assertIsNone(shapes.match(spell('Creatures you control get +1/+1 until end of turn.', mana_cost='{W/P}')))

    def test_derivation_refuses_missing_witnesses_unrelated_assertions_and_changed_actions(self):
        from card_class_numeric import spell_pump_controlled_case
        text, check = template('foundation.effects.spell_pump_controlled_snapshot')
        parameters = shapes.SpellPumpControlledParameters(0, 4, ('{2}', '{W}'))
        for mtg, assertions in (
                (text, check.replace('$borrowed.toughness = 31;\n', '')),
                (text, check + '$late.zone = battlefield;\n'),
                (text, check.replace('$ally.power = 21;', '$ally.power = 99;')),
                (text.replace('each controlled_creature', 'each attacking_creature'), check),
                (text.replace('A cast $late;', ''), check),
                (text.replace('mana A = { white: 1 };', 'mana A = {};'), check)):
            self.assertTrue(mtg != text or assertions != check)
            with self.subTest(mtg=mtg, check=assertions), self.assertRaises(ValueError):
                spell_pump_controlled_case(mtg, assertions, 'pump_spell', parameters)
