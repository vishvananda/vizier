from dataclasses import replace
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import card_class_cases as classes
import card_agent_proven_features as features
from card_class_numeric import (I64_MAX, I64_MIN, RampageParameters, _pool, convoke_case, convoke_pool, life_gain_check, player_damage_check,
                                rampage_check)
from mtg_compliance.check_format import deserialize_check

ROOT = Path(__file__).resolve().parents[2]
FOUNDATION = ROOT / 'compliance/cases/foundation/03-combat/rampage-counts-blockers-beyond-first.mtg'
TEMPLATE, CHECK = classes.template_text(FOUNDATION)
CARDS = [json.loads(line) for line in (ROOT / 'fixtures/cards/sets/LEG/candidates.jsonl').read_text().splitlines() if line]


def card(name='Hunding Gjornersen'):
    return next(row.copy() for row in CARDS if row['name'] == name)


class NumericClassTests(unittest.TestCase):
    def test_subject_pool_is_independent_of_other_players(self):
        match, pool = _pool("  mana B = { black: 2 };\n  mana A = { green: 2 };\n")
        self.assertEqual(pool, {'green': 2})
        self.assertEqual(match['player'], 'A')
        with self.assertRaises(ValueError):
            _pool("  mana B = { black: 2 };\n")
        with self.assertRaises(ValueError):
            _pool("  mana A = { green: 1 };\n  mana A = { blue: 1 };\n")

    def test_convoke_derives_exactly_one_missing_symbol(self):
        template, check = classes.template_text(ROOT / 'compliance/cases/foundation/04-mana/convoke-casts-with-creature.mtg')
        for cost, pool in [('{6}', {'green': 5}), ('{3}{W}', {'white': 1, 'green': 2}),
                           ('{U}', {}), ('{W}{U}', {'blue': 1})]:
            with self.subTest(cost=cost):
                self.assertEqual(convoke_pool(cost), pool)
                derived, assertions = convoke_case(template, check, 'convoker', cost)
                self.assertEqual(assertions, check)
                self.assertIn('mana A = {' + ((' ' + ', '.join(f'{color}: {count}' for color, count in pool.items()) + ' ')
                                              if pool else '') + '};', derived)
        for cost in ('', '{0}', '{C}', '{W/U}', '{X}{G}'):
            with self.assertRaises(ValueError, msg=cost):
                convoke_pool(cost)

    def test_two_real_subjects_share_the_existing_template_owner(self):
        for name, power, toughness in [('Hunding Gjornersen', 7, 6), ('Marhault Elsdragon', 6, 8)]:
            row = card(name)
            coverage = classes.coverage(row)
            self.assertEqual(coverage.kind, 'rampage')
            self.assertIn(classes.SUPERTYPE_PROOFS['Legendary'], coverage.proofs)
            self.assertEqual(len(coverage.proofs), 4)
            generated = classes.cases(ROOT, 'LEG', row)
            _, mtg, check = generated[f'set.LEG.{classes.slugify(name)}.rampage']
            self.assertIn(f'card "{name}" as $subject', mtg)
            self.assertNotIn('card @subject', mtg)
            self.assertIn(f'$subject.power = {power};', check)
            self.assertIn(f'$subject.toughness = {toughness};', check)
            before = deserialize_check(CHECK.encode(), 'before').final_assertions
            after = deserialize_check(check.encode(), 'after').final_assertions
            self.assertEqual([p for p in before if p.fact.subject != 'subject'],
                             [p for p in after if p.fact.subject != 'subject'])

    def test_combined_unknown_and_out_of_range_subjects_stay_out(self):
        self.assertIsNone(classes.coverage(card('Craw Giant')))
        for changes in [
            {'oracle_text': 'Rampage 0'}, {'oracle_text': 'Rampage 1\n{T}: Draw a card.'},
            {'keywords': ['Rampage', 'Flying']}, {'toughness': '0'},
            {'type_line': 'Snow Creature'}, {'power': str(I64_MAX)},
            {'oracle_text': f'Rampage {I64_MAX}'},
        ]:
            self.assertIsNone(classes.coverage({**card(), **changes}), changes)
        self.assertIsNone(classes.keyword_class(card()))

    def test_numeric_domain_and_checked_arithmetic(self):
        for parameters in [(I64_MIN, 1, 1, 3), (0, 1, (I64_MAX - 1) // 2, 3), (3, 3, I64_MAX, 1)]:
            self.assertIsInstance(RampageParameters(*parameters), RampageParameters)
        for parameters in [(True, 1, 1, 3), (0, 0, 1, 3), (0, 1, 0, 3),
                           (0, 1, 1, 4), (0, 1, 1, True), (I64_MIN - 1, 1, 1, 3),
                           (I64_MAX - 1, 1, 1, 3), (0, 1, I64_MAX // 2 + 1, 3)]:
            with self.assertRaises(ValueError, msg=str(parameters)):
                RampageParameters(*parameters)

    def test_only_typed_subject_stats_change(self):
        params = RampageParameters(4, 6, 3, 3)
        result = rampage_check(TEMPLATE, CHECK, 'subject', params)
        self.assertIn('$subject.power = 10;', result)
        self.assertIn('$subject.toughness = 12;', result)
        self.assertIn('$witness.power = 6;', result)
        for mutation in [CHECK.replace('$subject.power = 4;', ''),
                         CHECK + '$subject.power = 4;\n',
                         CHECK.replace('$subject.power = 4;', '$subject.power = 3;'),
                         CHECK.replace('legal;', 'illegal;')]:
            self.assertNotEqual(mutation, CHECK)
            with self.assertRaises(ValueError):
                rampage_check(TEMPLATE, mutation, 'subject', params)

    def test_fixture_shape_must_match_numeric_contract(self):
        params = RampageParameters(4, 6, 1, 3)
        for mutation in [TEMPLATE.replace('$third -> $subject', '$third -> $witness'),
                         TEMPLATE.replace('static rampage 1;', 'static rampage 2;', 1),
                         TEMPLATE.replace('static rampage 1;', 'keyword flying;', 1),
                         TEMPLATE.replace('power = 2;', 'power = 3;', 1)]:
            self.assertNotEqual(mutation, TEMPLATE)
            with self.assertRaises(ValueError):
                rampage_check(mutation, CHECK, 'subject', params)
        with self.assertRaises(ValueError):
            rampage_check(TEMPLATE, CHECK, 'subject', replace(params, blockers=2))

    def test_compiled_amount_is_required_and_matches_discovery(self):
        row = card()
        shape = {'keywords': ['Rampage'], 'legendary': True, 'power': 5, 'toughness': 4, 'rampage_amount': 1,
                 'abilities': []}
        report = {'schema': 6, 'cards': [{'oracle_id': row['oracle_id'], 'shape': shape,
                                        'render_complete': True, 'reason': None}]}
        for amount, expected in [(1, True), (2, False), (None, False), (True, False), ('1', False)]:
            shape['rampage_amount'] = amount
            with patch.object(classes.subprocess, 'run', return_value=subprocess.CompletedProcess([], 0, json.dumps(report))):
                self.assertEqual(classes.compiled_coverage(ROOT, [row])[row['oracle_id']], expected)
        shape.pop('rampage_amount')
        with patch.object(classes.subprocess, 'run', return_value=subprocess.CompletedProcess([], 0, json.dumps(report))):
            self.assertFalse(classes.compiled_coverage(ROOT, [row])[row['oracle_id']])

    def test_numeric_policy_is_closed_and_typed(self):
        original = json.loads((ROOT / 'policy/proven-features.json').read_text())
        for invalid in [None, True, 0, 4, '3', {'expression': 'arbitrary'}]:
            policy = json.loads(json.dumps(original))
            next(entry for entry in policy['features'] if entry['name'] == 'rampage')['rampage_blockers'] = invalid
            with tempfile.TemporaryDirectory() as directory:
                path = Path(directory) / 'policy.json'
                path.write_text(json.dumps(policy))
                with self.assertRaises(ValueError):
                    features.features(path, fresh=True)

    def test_current_proof_is_required_for_all_linked_cases(self):
        row = card()
        with patch.object(classes.release_binding, 'source', return_value={'source': 'bound'}), \
             patch.object(classes, 'compiled_coverage', return_value={row['oracle_id']: True}), \
             patch.object(classes.foundation_proof, 'admit', return_value={row['oracle_id']: False}) as proof:
            self.assertFalse(classes.admission(ROOT, [row])[row['oracle_id']])
            requirements = proof.call_args.args[1][row['oracle_id']]
            self.assertEqual(set(requirements), set(classes.coverage(row).proofs))

    def test_invalid_template_is_rejected_before_proof_or_writes(self):
        row = card()
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'rampage.mtg'
            path.write_text(TEMPLATE.replace('$third -> $subject', '$third -> $witness'))
            path.with_suffix('.check').write_text(CHECK)
            case_id = classes.coverage(row).templates[0][1]
            with patch.object(classes.release_binding, 'source', return_value={'source': 'bound'}), \
                 patch.object(classes, 'compiled_coverage', return_value={row['oracle_id']: True}), \
                 patch.object(classes, 'foundation_cases', return_value={case_id: path}), \
                 patch.object(classes.foundation_proof, 'admit') as proof, \
                 patch.object(classes, '_write_admitted') as write:
                with self.assertRaisesRegex(ValueError, 'blocker count'):
                    classes.write(ROOT, 'LEG', [row])
                proof.assert_not_called()
                write.assert_not_called()


TRAMPLE = ROOT / 'compliance/cases/foundation/03-combat/trample-reaches-player-after-blocker-leaves.mtg'


class PlayerDamageTests(unittest.TestCase):
    template, check = classes.template_text(TRAMPLE)

    def test_only_the_defending_players_life_follows_the_real_cards_power(self):
        for power in (1, 3, 7, 19):
            derived = player_damage_check(self.template, self.check, 'tramper', power)
            before = deserialize_check(self.check.encode(), 'before').final_assertions
            after = deserialize_check(derived.encode(), 'after').final_assertions
            self.assertIn(f'B.life = {20 - power};', derived)
            self.assertEqual([p for p in before if p.fact.subject != 'B'], [p for p in after if p.fact.subject != 'B'])

    def test_a_power_that_deals_nothing_or_ends_the_game_is_refused(self):
        for power in (0, -1, 20, 21, True):
            with self.subTest(power=power), self.assertRaisesRegex(ValueError, 'positive'):
                player_damage_check(self.template, self.check, 'tramper', power)

    def test_the_template_must_state_the_life_its_generic_subject_leaves(self):
        for template, check, message in (
                (self.template, self.check.replace('B.life = 17;', 'B.life = 18;'), 'differs'),
                (self.template, self.check.replace('B.life = 17;', 'A.life = 20;'), 'once'),
                (self.template.replace('  player B { life = 20; }\n', ''), self.check, 'starting life'),
                (self.template, 'illegal;\n', 'legal outcome'),
                (self.template.replace('power = 3;', 'power = x;'), self.check, 'constant subject power')):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                player_damage_check(template, check, 'tramper', 4)


LIFELINK = ROOT / 'compliance/cases/foundation/03-combat/lifelink-gains-its-power-from-a-blocker.mtg'


class LifeGainTests(unittest.TestCase):
    template, check = classes.template_text(LIFELINK)

    def test_only_the_controllers_life_follows_the_real_cards_power(self):
        for power in (1, 3, 7, 19):
            derived = life_gain_check(self.template, self.check, 'lifelinker', power)
            before = deserialize_check(self.check.encode(), 'before').final_assertions
            after = deserialize_check(derived.encode(), 'after').final_assertions
            self.assertIn(f'A.life = {20 + power};', derived)
            self.assertNotIn('B.life', derived)
            self.assertEqual([p for p in before if p.fact.subject != 'A'], [p for p in after if p.fact.subject != 'A'])

    def test_a_power_that_deals_nothing_or_overflows_the_life_total_is_refused(self):
        for power in (0, -1, I64_MAX - 19, True):
            with self.subTest(power=power), self.assertRaisesRegex(ValueError, 'positive'):
                life_gain_check(self.template, self.check, 'lifelinker', power)

    def test_the_template_must_state_the_life_its_generic_subject_gains(self):
        for template, check, message in (
                (self.template, self.check.replace('A.life = 23;', 'A.life = 22;'), 'differs'),
                (self.template, self.check.replace('A.life = 23;', 'B.life = 20;'), 'once'),
                (self.template.replace('  player A { life = 20; }\n', ''), self.check, 'starting life'),
                (self.template, 'illegal;\n', 'legal outcome'),
                (self.template.replace('power = 3;', 'power = x;'), self.check, 'constant subject power')):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                life_gain_check(template, check, 'lifelinker', 4)


if __name__ == '__main__':
    unittest.main()
