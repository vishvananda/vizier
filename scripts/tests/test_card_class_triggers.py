"""Triggered shape templates: bound before their families are proven, generating nothing until they are.

The engine-side half (each template passes, its mutant fails, generated cases pass) belongs to the family
foundation's check, once a foundation exists. These tests pin what is decided without it: which cards each
shape matches and refuses, what the class compiler will have to report, how an unproven family is skipped by
the class, the mutation list and admission, and what the generated case says once a template is registered.
"""
from __future__ import annotations

import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import card_agent_foundation_template as foundation_template
import card_agent_proven_features as proven_features
import card_class_cases as classes
import card_class_mutation as mutation
import card_class_shapes as shapes
import card_class_triggers as triggers
from mtg_compliance.check_format import deserialize_check
import registry_fixture

ROOT = Path(__file__).resolve().parents[2]
FAMILIES = ('enters-gain-life', 'enters-draw', 'dies-draw', 'enters-pump-target', 'enters-damage')

HEADER = '''compliance = 3;
id = "foundation.effects.%s";
case = "A generic trigger template";
rules = "mcr-2026-08-07";
oracle = "oracle-2026-08-22";
defaults = isolated_action_v3;
tags = ["foundation:5", "trigger", "class-template"];
covers = ["603.2", "603.6a"];

'''

GAIN_LIFE = HEADER % 'enters_gain_life_generic' + '''definitions {
  card @gainer {
    name = "Generic Two Two Life Gainer";
    mana_cost = [generic 1, colored white 1];
    colors = [white];
    types = [creature];
    power = 2;
    toughness = 2;
    abilities {
      trigger source_enters effect gain_life source_controller 3;
    }
  }
}

state {
  player A { life = 20; }
  mana A = { white: 1, colorless: 1 };
  card @gainer as $gainer { owner = A; controller = A; zone = hand; }
}

actions {
  A cast $gainer;
}
'''
GAIN_LIFE_CHECK = 'legal;\n$gainer.zone = battlefield;\nA.life = 23;\nstack.objects = [];\n'

ENTERS_DRAW = HEADER % 'enters_draw_generic' + '''definitions {
  card @drawer {
    name = "Generic Two Two Drawer";
    mana_cost = [colored blue 1];
    colors = [blue];
    types = [creature];
    power = 2;
    toughness = 2;
    abilities {
      trigger source_enters draw_cards 1;
    }
  }
}

state {
  mana A = { blue: 1 };
  card @drawer as $drawer { owner = A; controller = A; zone = hand; }
  card "Island" as $drawn { owner = A; zone = library; }
}

actions {
  A cast $drawer;
}
'''
ENTERS_DRAW_CHECK = 'legal;\n$drawer.zone = battlefield;\n$drawn.zone = A.hand;\nA.cards_drawn = 1;\nstack.objects = [];\n'

DIES_DRAW = HEADER % 'dies_draw_generic' + '''definitions {
  card @dier {
    name = "Generic Two Two Dier";
    types = [creature];
    power = 2;
    toughness = 2;
    abilities {
      trigger source_dies effect draw_cards source_controller 1;
    }
  }
  card @destroy {
    name = "Generic Dier Destruction";
    mana_cost = [colored black 1];
    colors = [black];
    types = [instant];
    abilities { spell destroy_target card_type creature; }
  }
}

state {
  mana A = { black: 1 };
  card @dier as $dier { owner = A; controller = A; zone = battlefield; }
  card "Swamp" as $drawn { owner = A; zone = library; }
}

actions {
  A cast @destroy as $destroy targeting $dier;
}
'''
DIES_DRAW_CHECK = 'legal;\n$dier.zone = A.graveyard;\n$drawn.zone = A.hand;\nA.cards_drawn = 1;\nstack.objects = [];\n'

PUMP_TARGET = HEADER % 'enters_pump_target_generic' + '''definitions {
  card @pumper {
    name = "Generic Two Two Target Pumper";
    mana_cost = [colored green 1];
    colors = [green];
    types = [creature];
    power = 2;
    toughness = 2;
    abilities {
      trigger source_enters effect pump_until_end_of_turn 1 1 target creature;
    }
  }
  card @target {
    name = "Generic Three Four Target";
    types = [creature];
    power = 3;
    toughness = 4;
  }
}

state {
  mana A = { green: 1 };
  card @pumper as $pumper { owner = A; controller = A; zone = hand; }
  card @target as $target { owner = A; controller = A; zone = battlefield; }
}

actions {
  A cast $pumper;
  A choose for $pumper choice 0 = $target;
}
'''
PUMP_TARGET_CHECK = 'legal;\n$pumper.zone = battlefield;\n$target.power = 4;\n$target.toughness = 5;\nstack.objects = [];\n'

DAMAGE_ANY_TARGET = HEADER % 'enters_damage_any_target_generic' + '''definitions {
  card @damager {
    name = "Generic Two Two Damager";
    mana_cost = [colored red 1];
    colors = [red];
    types = [creature];
    power = 2;
    toughness = 2;
    abilities {
      trigger source_enters effect deal_damage target 2;
    }
  }
}

state {
  player B { life = 20; }
  mana A = { red: 1 };
  card @damager as $damager { owner = A; controller = A; zone = hand; }
}

actions {
  A cast $damager;
  A choose for $damager choice 0 = B;
}
'''
DAMAGE_ANY_TARGET_CHECK = 'legal;\n$damager.zone = battlefield;\nB.life = 18;\nstack.objects = [];\n'

DAMAGE_TARGET_CREATURE = DAMAGE_ANY_TARGET.replace('deal_damage target 2', 'deal_damage target_creature 2').replace(
    '  player B { life = 20; }\n', '').replace(
    '  card @damager as $damager { owner = A; controller = A; zone = hand; }\n',
    '  card @damager as $damager { owner = A; controller = A; zone = hand; }\n'
    '  card @victim as $victim { owner = B; controller = B; zone = battlefield; }\n').replace(
    'choice 0 = B;', 'choice 0 = $victim;').replace('  }\n}\n\nstate', '''  }
  card @victim {
    name = "Generic Zero Twenty Victim";
    types = [creature];
    power = 0;
    toughness = 20;
  }
}

state''').replace('enters_damage_any_target_generic', 'enters_damage_target_creature_generic')
DAMAGE_TARGET_CREATURE_CHECK = 'legal;\n$damager.zone = battlefield;\n$victim.damage = 2;\nstack.objects = [];\n'


def creature(text: str, power: str = '2', toughness: str = '3', **changes) -> dict:
    card = {'name': 'Test Shade', 'oracle_id': 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa', 'layout': 'normal',
            'type_line': 'Creature — Shade', 'power': power, 'toughness': toughness, 'colors': ['B'],
            'oracle_text': text, 'keywords': [], 'mana_cost': '{1}{B}'}
    return {**card, **changes}


def source(compatible=(), composes=False):
    return proven_features.SubjectContract(proven_features.SubjectRole.SOURCE, compatible_keywords=frozenset(compatible),
                                           composition=proven_features.COMPOSITION if composes else None)


def proved(*rows, composes=False):
    """Patch the registry's proven shape templates with `(shape, case id, subject[, variant])` rows; `composes`
    opts them into composition, as a foundation registers them since stage B."""
    added = {}
    for shape, case_id, subject, *variant in rows:
        added.setdefault(shape, []).append(proven_features.CaseTemplate(
            case_id, subject, source(composes=composes), shape=shape, variant=variant[0] if variant else None))
    real = proven_features.shape_templates

    def templates(path=None):
        return {**real(path), **{shape: tuple(found) for shape, found in added.items()}}
    return patch.object(proven_features, 'shape_templates', side_effect=templates)


class MatchingTests(unittest.TestCase):
    def test_explore_matches_printed_subjects_and_refuses_near_misses(self) -> None:
        for subject in ('this creature', 'Test Shade'):
            card = creature(f'When {subject} enters, it explores. (Reveal the top card.)',
                            power='0', toughness='3', keywords=['Explore'])
            found = shapes.match(card)
            self.assertEqual(found.shape, triggers.ENTERS_EXPLORE)
            self.assertEqual(found.parameters.compiled(), {})
            self.assertEqual(found.parameters.pool(), {'black': 1, 'colorless': 1})
        for text in ('When this creature dies, it explores.', 'When another creature enters, it explores.',
                     'When this creature enters, it explores twice.', 'When this creature enters, you may explore.',
                     'When this creature enters, it explores. Draw a card.'):
            self.assertIsNone(shapes.match(creature(text)), text)

    def test_explore_derives_all_outcomes_and_keyword_compositions(self) -> None:
        for keyword in ('', 'Double strike', 'First strike', 'Haste', 'Lifelink', 'Menace', 'Vigilance'):
            text = (keyword + '\n' if keyword else '') + 'When this creature enters, it explores.'
            card = creature(text, power='1' if keyword == 'Double strike' else '2', toughness='1', mana_cost='{3}{G}',
                            keywords=[keyword, 'Explore'] if keyword else ['Explore'])
            found = classes.coverage(card)
            self.assertIsNotNone(found, keyword)
            instances = classes.instances(ROOT, 'XXX', card)
            for outcome in ('land', 'keep', 'bin', 'empty'):
                case_id = f'foundation.effects.enters_explore_{outcome}_template'
                instance = next(row for row in instances.values() if row['template'] == case_id)
                self.assertEqual(instance['bindings']['pool'], '{ green: 1, colorless: 3 }')
                path = ROOT / f'compliance/cases/foundation/05-effects/enters-explore-{outcome}-template.mtg'
                template, check = classes.template_text(path)
                parameters = triggers.EntersExploreParameters(4, 3, ('{3}', '{G}'))
                derived, expected = triggers.enters_explore_case(template, check, 'subject', parameters)
                self.assertIn('mana A = { green: 1, colorless: 3 };', derived)
                if outcome == 'land':
                    self.assertIn('$subject.power = 4;', expected)
                    self.assertIn('$subject.toughness = 3;', expected)
                else:
                    self.assertEqual(expected, check)
                    self.assertNotIn('$subject.power', expected)
                self.assertNotIn('$subject.zone', expected)

    def test_entry_scry_counts_reminders_and_action_keywords(self) -> None:
        for amount in (1, 2, 3, 1024):
            card = creature(f'When this creature enters, scry {amount}. (Look at the top cards.)', keywords=['Scry'])
            found = shapes.match(card)
            self.assertEqual(found.shape, triggers.ENTERS_SCRY)
            self.assertEqual(found.parameters.compiled(), {'amount': amount})
            self.assertIsNotNone(classes.coverage(card))
        for text in ('When this creature enters, scry 0.', 'When this creature enters, scry 1025.',
                     'When this creature enters, you may scry 2.', 'When another creature enters, scry 2.',
                     'When this creature dies, scry 2.', 'When this creature enters, scry 2. Draw a card.'):
            with self.subTest(text=text):
                self.assertIsNone(shapes.match(creature(text)))

    def test_entry_scry_derivation_and_template_bindings_agree(self) -> None:
        case_id = 'foundation.effects.enters_scry_template'
        path = ROOT / 'compliance/cases/foundation/05-effects/enters-scry-template.mtg'
        template, check = classes.template_text(path)
        for amount, order in ((1, ('first', 'third', 'second')), (2, ('second', 'third', 'first')),
                              (3, ('third', 'first', 'second')), (1024, ('third', 'first', 'second'))):
            card = creature(f'When this creature enters, scry {amount}.', mana_cost='{3}')
            parameters = shapes.match(card).parameters
            mtg, expected = triggers.enters_scry_case(template, check, 'subject', parameters)
            self.assertIn('mana A = { colorless: 3 };', mtg)
            self.assertIn(f'ordered [${order[0]}]', mtg)
            self.assertIn('A.library.objects = [' + ', '.join('$' + alias for alias in order) + '];', expected)
            self.assertNotIn('$subject.zone', expected)
            instances = classes.instances(ROOT, 'XXX', card)
            self.assertTrue(any(row['template'] == case_id for row in instances.values()))
        with self.assertRaisesRegex(ValueError, 'scry three'):
            triggers.enters_scry_case(template.replace('source_enters scry 3', 'source_enters scry 1'),
                                     check, 'subject', parameters)

    def test_each_shape_binds_its_amount_with_the_name_or_this_creature_as_the_subject(self) -> None:
        for text, name, parameters in (
                ('When this creature enters, you gain 4 life.', 'enters-gain-life',
                 triggers.EntersGainLifeParameters(2, 3, ('{1}', '{B}'), 4)),
                ('When Test Shade enters, you gain 1 life. (Reminder.)', 'enters-gain-life',
                 triggers.EntersGainLifeParameters(2, 3, ('{1}', '{B}'), 1)),
                ('When this creature enters, draw a card.', 'enters-draw',
                 triggers.EntersDrawParameters(2, 3, ('{1}', '{B}'))),
                ('When this creature dies, draw a card.', 'dies-draw', triggers.DiesDrawParameters(2, 3)),
                ('When this creature enters, target creature gets +2/+0 until end of turn.', 'enters-pump-target',
                 triggers.EntersPumpTargetParameters(2, 3, ('{1}', '{B}'), 2, 0)),
                ('When this creature enters, it deals 2 damage to any target.', 'enters-damage',
                 triggers.EntersDamageParameters(2, 3, ('{1}', '{B}'), 2, 'any_target')),
                ('When this creature enters, it deals 4 damage to target creature.', 'enters-damage',
                 triggers.EntersDamageParameters(2, 3, ('{1}', '{B}'), 4, 'target_creature')),
                ('When this creature enters, it deals 1 damage to each opponent.', 'enters-damage',
                 triggers.EntersDamageParameters(2, 3, ('{1}', '{B}'), 1, 'each_opponent')),
                ('When this creature enters, it deals 3 damage to you.', 'enters-damage',
                 triggers.EntersDamageParameters(2, 3, ('{1}', '{B}'), 3, 'you'))):
            with self.subTest(text=text):
                found = shapes.match(creature(text))
                self.assertEqual((found.shape.name, found.parameters), (name, parameters))

    def test_the_parameters_are_typed_and_say_what_the_compiler_must_report(self) -> None:
        gain = shapes.match(creature('When this creature enters, you gain 4 life.', mana_cost='{2}{W}{W}')).parameters
        self.assertEqual(gain.pool(), {'white': 2, 'colorless': 2})
        self.assertEqual(gain.compiled(), {'amount': 4})
        self.assertEqual(shapes.match(creature('When this creature enters, draw a card.')).parameters.compiled(), {'count': 1})
        self.assertEqual(shapes.match(creature('When this creature dies, draw a card.')).parameters.compiled(), {'count': 1})
        pump = shapes.match(creature('When this creature enters, target creature gets +1/+1 until end of turn.')).parameters
        self.assertEqual(pump.compiled(), {'power': 1, 'toughness': 1})
        damage = shapes.match(creature('When this creature enters, it deals 2 damage to each opponent.')).parameters
        self.assertEqual(damage.compiled(), {'amount': 2, 'recipient': 'each_opponent'})
        self.assertEqual(triggers.ENTERS_DAMAGE.variant(damage), 'each_opponent')
        self.assertIsNone(triggers.ENTERS_GAIN_LIFE.variant(gain))
        self.assertEqual({shape.field for shape in triggers.SHAPES.values()},
                         {'bushido', 'attacks_self_pump', 'enters_gain_life', 'enters_draw', 'enters_explore', 'enters_scry', 'dies_draw',
                          'enters_pump_target', 'enters_damage'})
        for invalid in (dict(power=2, toughness=3, mana_cost=('{1}', '{B}'), amount=0),
                        dict(power=2, toughness=0, mana_cost=('{1}', '{B}'), amount=1),
                        dict(power=2, toughness=3, mana_cost=(), amount=1),
                        dict(power=2, toughness=3, mana_cost=('{B/R}',), amount=1),
                        dict(power=2, toughness=3, mana_cost=('{17}',), amount=1),
                        dict(power=2, toughness=3, mana_cost=('{1}',), amount=2**63)):
            with self.subTest(invalid=invalid), self.assertRaises(ValueError):
                triggers.EntersGainLifeParameters(**invalid)
        with self.assertRaises(ValueError):
            triggers.EntersPumpTargetParameters(2, 3, ('{G}',), 0, 0)
        with self.assertRaises(ValueError):
            triggers.EntersDamageParameters(2, 3, ('{R}',), 2, 'target_opponent')

    def test_anything_beyond_the_shape_does_not_match(self) -> None:
        for text in ('Flying\nWhen this creature enters, you gain 4 life.',
                     'When this creature enters, you gain 4 life and draw a card.',
                     'When this creature enters, you gain 4 life for each other creature you control.',
                     'When this creature enters, you gain life equal to your devotion to green.',
                     'When this creature enters, you gain 4 life.\n{T}: Add {C}.',
                     'When this creature enters, you may gain 4 life.',
                     'When this creature enters, you gain 0 life.',
                     'When this creature enters, draw a card, then discard a card.',
                     'When this creature enters, draw two cards.',
                     "When this creature enters, draw a card at the beginning of the next turn's upkeep.",
                     'Enchant creature\nWhen this Aura enters, draw a card.',
                     'When this creature dies, draw a card for each +1/+1 counter on it.',
                     'When this creature enters or dies, draw a card.',
                     'When this creature enters, target creature gets +2/+2 and gains flying until end of turn.',
                     'When this creature enters, target creature gets +X/+X until end of turn, where X is your life total.',
                     'When this creature enters, target creature gets -1/-1 until end of turn.',
                     'When this creature enters, target creature you control gets +1/+1 until end of turn.',
                     'When this creature enters, it deals 2 damage to target player or planeswalker.',
                     'When this creature enters, it deals 2 damage to target creature an opponent controls.',
                     'When this creature enters, it deals 2 damage to each creature and each player.',
                     'When this creature enters, it deals damage equal to its power to any target.',
                     'When this creature enters, it deals 2 damage divided as you choose among any number of targets.',
                     'Haste\nWhen this creature enters, it deals 2 damage to you.',
                     'When this creature enters, it deals 2 damage to any target.\nPersist',
                     'Whenever this creature enters, you gain 4 life.',
                     'When this land enters, you gain 1 life.',
                     ''):
            with self.subTest(text=text):
                self.assertIsNone(shapes.match(creature(text)))

    def test_a_cast_subject_needs_an_ordinary_printed_cost_and_a_dies_subject_needs_none(self) -> None:
        for mana_cost in ('', '{X}{R}', '{R/G}', '{2}{R}{R}{R}{R}{R}{R}{R}{R}{R}{R}{R}{R}{R}{R}{R}'):
            with self.subTest(mana_cost=mana_cost):
                self.assertIsNone(shapes.match(creature('When this creature enters, you gain 4 life.', mana_cost=mana_cost)))
                self.assertIsNotNone(shapes.match(creature('When this creature dies, draw a card.', mana_cost=mana_cost)))
        self.assertIsNone(shapes.match(creature('When this creature enters, you gain 4 life.', toughness='0')))
        # A land whose name is the subject reads as `~` too and uses the played-land template.
        land = creature('When Blossoming Sands enters, you gain 1 life.', name='Blossoming Sands', type_line='Land',
                        power=None, toughness=None, mana_cost='')
        self.assertEqual(shapes.match(land).shape.name, 'land-enters-gain-life')
        self.assertIsNone(shapes.match(creature('When this creature dies, draw a card.', power='*', toughness='3')))


class LandGainLifeTests(unittest.TestCase):
    def land(self, text, **changes):
        return creature(text, type_line='Land', power=None, toughness=None, mana_cost='', **changes)

    def template(self):
        return classes.template_text(ROOT / 'compliance/cases/foundation/05-effects/land-enters-gain-life-template.mtg')

    def test_exemplar_compositions_bind_the_amount_and_keep_printed_positions(self):
        for name, colors in (("A.I.M. Labs", ('U', 'B')), ('Akoum Refuge', ('B', 'R')),
                             ('Asgardian Citadel', ('R', 'W')), ('Avengers Hangar', ('W', 'U')),
                             ('Birnin Zana Plaza', ('G', 'W')), ('Bloodfell Caves', ('B', 'R')),
                             ('Blossoming Sands', ('G', 'W')), ('Dimension X', ('R', 'W')),
                             ('Dismal Backwater', ('U', 'B')), ('Fisk Tower', ('W', 'B')),
                             ('Foot Headquarters', ('W', 'B'))):
            with self.subTest(name=name):
                card = self.land('This land enters tapped.\nWhen this land enters, you gain 1 life.\n'
                                 f'{{T}}: Add {{{colors[0]}}} or {{{colors[1]}}}.', name=name)
                found = classes.coverage(card)
                self.assertEqual([(unit.match.shape.name, unit.position) for unit in found.units],
                                 [('land-enters-tapped', 1), ('land-enters-gain-life', 2),
                                  ('activated-tap-mana-choice', 3)])
                self.assertEqual(found.units[1].match.parameters.compiled(), {'amount': 1})
        inn = self.land('When this land enters, you gain 2 life.\n{T}: Add {C}.', name="Adventurer's Inn")
        found = classes.coverage(inn)
        self.assertEqual([unit.match.shape.name for unit in found.units],
                         ['land-enters-gain-life', 'activated-tap-mana'])
        self.assertEqual(found.units[0].match.parameters.amount, 2)

    def test_derivation_changes_only_the_gain_and_preserves_the_play(self):
        text, check = self.template()
        for amount in (1, 2, 5):
            mtg, derived = triggers.land_gain_life_case(
                text, check, 'source', triggers.LandEntersGainLifeParameters(amount))
            self.assertEqual(mtg, text)
            self.assertIn('A play $source;', mtg)
            self.assertIn(f'A.life = {20 + amount};', derived)
            self.assertIn('B.life = 20;', derived)
            self.assertNotIn('$source.zone', derived)

    def test_refuses_other_rules_and_unprovable_amounts(self):
        for text in ('When this land enters, you may gain 1 life.',
                     'When this land enters, you gain 1 life and draw a card.',
                     'When this land enters, you gain 0 life.',
                     'When this land enters, you gain X life.',
                     f'When this land enters, you gain {2**63} life.'):
            with self.subTest(text=text):
                self.assertIsNone(shapes.match(self.land(text)))
        for amount in (0, -1, True, 2**63):
            with self.assertRaises(ValueError):
                triggers.LandEntersGainLifeParameters(amount)
        text, check = self.template()
        parameters = triggers.LandEntersGainLifeParameters(2)
        for mtg, expected, reason in (
                (text.replace('A play $source;', 'A cast $source;'), check, 'must play'),
                (text.replace('types = [land]', 'types = [creature]'), check, 'must be a land'),
                (text.replace('zone = hand', 'zone = battlefield'), check, 'start in the hand'),
                (text.replace('source_controller 1', 'source_controller 0'), check, 'positive amount'),
                (text, check.replace('A.life = 21;', 'A.life = 22;'), 'differs'),
                (text, 'legal;\nB.life = 20;\n', 'assert')):
            with self.subTest(reason=reason), self.assertRaisesRegex(ValueError, reason):
                triggers.land_gain_life_case(mtg, expected, 'source', parameters)
        with self.assertRaisesRegex(ValueError, 'in range'):
            triggers.land_gain_life_case(text, check, 'source', triggers.LandEntersGainLifeParameters(2**63 - 1))


class UnprovenFamilyTests(unittest.TestCase):
    """Until a family's foundation registers proof, its shape matches text and nothing else happens.

    The registry these tests read states the five families unbuilt, as they stood before their foundations: a
    foundation registers them one at a time (enters-gain-life in batch 48f280fc, 2026-09-24), and a test that
    read their proof from the live registry failed on that batch's merged tree.
    """

    def setUp(self) -> None:
        registry_fixture.install(self, unbuilt=FAMILIES)

    def test_the_registry_names_the_shape_on_the_unproven_family_entry(self) -> None:
        entries = {entry['name']: entry for entry in proven_features.features()}
        for name in FAMILIES:
            with self.subTest(family=name):
                entry = entries[name]
                self.assertEqual(entry['shape'], name)
                self.assertTrue(entry['text_patterns'])
                self.assertEqual((entry['proof'], entry.get('substitutable', False)), ([], False))
                self.assertNotIn(name, proven_features.shape_templates())
                self.assertNotIn(name, proven_features.substitutable())
                self.assertEqual(mutation.templates(keywords={name}), [])
                self.assertTrue(foundation_template.expressible(name))
                self.assertEqual(entry['template'], 'shape')
        # The text patterns still mark the cards that wait on the family; the shape adds no card to that.
        self.assertEqual(proven_features.named(creature('When this creature enters, you gain 4 life.')), {'enters-gain-life'})
        self.assertEqual(proven_features.named(creature('When this creature dies, draw a card.')), {'dies-draw'})
        self.assertEqual(proven_features.unproven(creature('When this creature dies, draw a card.')), {'dies-draw'})

    def test_the_class_covers_nothing_and_admission_needs_no_report_field_before_proof(self) -> None:
        for text in ('When this creature enters, you gain 4 life.', 'When this creature enters, draw a card.',
                     'When this creature dies, draw a card.',
                     'When this creature enters, target creature gets +1/+1 until end of turn.',
                     'When this creature enters, it deals 2 damage to any target.'):
            with self.subTest(text=text):
                self.assertIsNotNone(shapes.match(creature(text)))
                self.assertIsNone(classes.coverage(creature(text)))
        # Admission reads the registry at root/policy, so give it an explicit unbuilt registry.
        # This keeps the before-proof assertion stable when another batch registers this family.
        directory = tempfile.TemporaryDirectory(prefix='unbuilt-trigger-policy-')
        self.addCleanup(directory.cleanup)
        policy_root = Path(directory.name)
        (policy_root / 'policy').mkdir()
        (policy_root / 'policy/proven-features.json').write_text(
            json.dumps(registry_fixture.value(unbuilt=FAMILIES)), encoding='utf-8')
        # The class compiler's schema-6 report lists each printed ability's unit; before proof a triggered
        # shape's card is outside the class whatever the compiler says, and a pump card needs only its own unit.
        pump = creature('{B}: This creature gets +1/+1 until end of turn.')
        shape = {'keywords': [], 'legendary': False, 'power': 2, 'toughness': 3, 'rampage_amount': None,
                 'abilities': [{'index': 1, 'shape': 'activated-pump', 'parameters': {
                     'cost': ['{B}'], 'power': 1, 'toughness': 1, 'once_each_turn': False}}]}
        def decided(card: dict, root: Path = policy_root) -> bool:
            """The admission decision when the class compiler reports `shape` for `card`."""
            report = {'schema': 6, 'cards': [{'oracle_id': card['oracle_id'], 'shape': shape, 'render_complete': True,
                                              'reason': None}]}
            with patch.object(classes.subprocess, 'run',
                              return_value=subprocess.CompletedProcess([], 0, json.dumps(report))):
                return classes.compiled_coverage(root, [card])[card['oracle_id']]
        self.assertTrue(decided(pump))
        gain = creature('When this creature enters, you gain 4 life.')
        shape['abilities'] = [{'index': 1, 'shape': 'enters-gain-life', 'parameters': {'amount': 4}}]
        self.assertFalse(decided(gain))
        # Once a triggered family is proven, its card needs the compiled unit to equal the text's.
        with proved(('enters-gain-life', 'foundation.effects.enters_gain_life_generic', 'gainer')):
            for compiled, expected in (({'amount': 4}, True), ({'amount': 3}, False)):
                shape['abilities'] = [{'index': 1, 'shape': 'enters-gain-life', 'parameters': compiled}]
                with self.subTest(compiled=compiled):
                    self.assertEqual(decided(gain, ROOT), expected)
            shape['abilities'] = []
            self.assertFalse(decided(gain, ROOT))

    def test_a_registered_shape_needs_a_derivation_and_a_family_classification(self) -> None:
        self.assertEqual(set(classes.SHAPE_CASES), set(shapes.SHAPES))
        self.assertEqual({entry['shape'] for entry in proven_features.features() if entry.get('shape')},
                         {entry['name'] for entry in proven_features.features() if entry['template'] == 'shape'})
        for name, shape in triggers.SHAPES.items():
            self.assertIs(classes.SHAPE_CASES[name], shape.derive)
            self.assertIs(shapes.SHAPES[name], shape)
        with self.assertRaisesRegex(ValueError, 'defined twice'):
            shapes.extend(type('Module', (), {'SHAPES': {'enters-draw': triggers.ENTERS_GAIN_LIFE}}))

    def test_a_variant_row_names_a_binding_of_the_shapes_word(self) -> None:
        base = {'name': 'enters-damage', 'description': 'damage', 'shape': 'enters-damage',
                'text_patterns': ['when this creature enters, it deals'],
                'proof': ['foundation.effects.a', 'foundation.effects.b'], 'substitutable': True, 'subject': 'damager',
                'subject_contract': {'role': 'source', 'compatible_keywords': []}, 'variant': 'any_target',
                'alternatives': [{'case': 'foundation.effects.b', 'subject': 'damager', 'variant': 'target_creature',
                                  'subject_contract': {'role': 'source', 'compatible_keywords': []}}]}
        templates = proven_features.decode({'schema': 2, 'features': [base]})
        self.assertEqual([t.variant for t in proven_features.entry_templates(templates[0])], ['any_target', 'target_creature'])
        for changes in ({'variant': 'Any Target'}, {'variant': 3}):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                proven_features.entry_templates({**base, **changes})
        keyword = {'name': 'flying', 'description': 'flying', 'keywords': ['Flying'], 'proof': ['foundation.combat.f'],
                   'substitutable': True, 'subject': 'flyer', 'variant': 'x',
                   'subject_contract': {'role': 'attacker', 'compatible_keywords': []}}
        with self.assertRaisesRegex(ValueError, 'variant'):
            proven_features.entry_templates(keyword)


class GenerationTests(unittest.TestCase):
    """What a card's case says once the family is proven: the fixture template stands in for the foundation's."""

    def rendered(self, template: str, check: str, case_id: str, subject: str, card: dict, *rows):
        index = classes.foundation_cases(ROOT)
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / 'template.mtg'
            path.write_text(template)
            path.with_suffix('.check').write_text(check)
            shape = shapes.match(card).shape.name
            with proved(*(rows or ((shape, case_id, subject),))), \
                    patch.object(classes, 'foundation_cases', return_value={**index, case_id: path}):
                found = classes.coverage(card)
                return found, classes.cases(ROOT, 'XXX', card) if found else None

    def test_a_gain_life_card_is_cast_for_its_cost_and_raises_its_controllers_life(self) -> None:
        card = creature('When this creature enters, you gain 4 life.', power='3', toughness='4', mana_cost='{2}{W}')
        found, generated = self.rendered(GAIN_LIFE, GAIN_LIFE_CHECK, 'foundation.effects.enters_gain_life_generic',
                                         'gainer', card)
        self.assertEqual(found.kind, 'enters-gain-life')
        self.assertEqual([suffix for suffix, _, _ in found.templates], ['enters-gain-life'])
        _, mtg, check = generated['set.XXX.test-shade.enters-gain-life']
        self.assertIn('mana A = { white: 1, colorless: 2 };', mtg)
        self.assertIn('card "Test Shade" as $gainer { owner = A; controller = A; zone = hand; }', mtg)
        self.assertIn('A cast $gainer;', mtg)
        self.assertNotIn('@gainer', mtg)
        self.assertNotIn('Generic Two Two Life Gainer', mtg)
        self.assertIn('id = "set.XXX.test-shade.enters-gain-life";', mtg)
        self.assertIn('A.life = 24;', check)
        self.assertIn('$gainer.zone = battlefield;', check)
        self.assertIn('$card.power = 3;', generated['set.XXX.test-shade'][2])

    def test_draw_cards_keep_the_templates_check(self) -> None:
        card = creature('When this creature enters, draw a card.', mana_cost='{G}')
        _, generated = self.rendered(ENTERS_DRAW, ENTERS_DRAW_CHECK, 'foundation.effects.enters_draw_generic', 'drawer', card)
        _, mtg, check = generated['set.XXX.test-shade.enters-draw']
        self.assertIn('mana A = { green: 1 };', mtg)
        self.assertIn('card "Test Shade" as $drawer', mtg)
        self.assertEqual(check, ENTERS_DRAW_CHECK)
        dies = creature('When this creature dies, draw a card.', mana_cost='{X}')
        found, generated = self.rendered(DIES_DRAW, DIES_DRAW_CHECK, 'foundation.effects.dies_draw_generic', 'dier', dies)
        self.assertEqual(found.kind, 'dies-draw')
        _, mtg, check = generated['set.XXX.test-shade.dies-draw']
        self.assertIn('mana A = { black: 1 };', mtg)  # the destruction's cost, not the subject's
        self.assertIn('card "Test Shade" as $dier { owner = A; controller = A; zone = battlefield; }', mtg)
        self.assertIn('targeting $dier;', mtg)
        self.assertEqual(check, DIES_DRAW_CHECK)

    def test_registered_draw_foundation_generates_a_real_card_case(self) -> None:
        card = creature('When this creature enters, draw a card.', mana_cost='{2}{G}')
        generated = classes.cases(ROOT, 'XXX', card)
        self.assertIsNotNone(generated)
        _, mtg, check = generated['set.XXX.test-shade.enters-draw']
        self.assertIn('mana A = { green: 1, colorless: 2 };', mtg)
        self.assertIn('card "Test Shade" as $subject', mtg)
        self.assertNotIn('card @subject', mtg)
        self.assertEqual(check, classes.template_text(ROOT / 'compliance/cases/foundation/05-effects/enters-draw-creature.mtg')[1])

    def test_a_pump_target_card_raises_the_generic_targets_stats_by_its_own_change(self) -> None:
        card = creature('When this creature enters, target creature gets +2/+0 until end of turn.', mana_cost='{1}{G}')
        _, generated = self.rendered(PUMP_TARGET, PUMP_TARGET_CHECK, 'foundation.effects.enters_pump_target_generic',
                                     'pumper', card)
        _, mtg, check = generated['set.XXX.test-shade.enters-pump-target']
        self.assertIn('mana A = { green: 1, colorless: 1 };', mtg)
        self.assertIn('A choose for $pumper choice 0 = $target;', mtg)
        self.assertIn('$target.power = 5;', check)
        self.assertIn('$target.toughness = 4;', check)

    def test_a_damage_card_takes_the_template_of_its_recipient_or_none(self) -> None:
        rows = (('enters-damage', 'foundation.effects.enters_damage_any_target_generic', 'damager', 'any_target'),
                ('enters-damage', 'foundation.effects.enters_damage_target_creature_generic', 'damager', 'target_creature'))
        index = classes.foundation_cases(ROOT)
        with tempfile.TemporaryDirectory() as directory:
            paths = {}
            for case_id, template, check in ((rows[0][1], DAMAGE_ANY_TARGET, DAMAGE_ANY_TARGET_CHECK),
                                             (rows[1][1], DAMAGE_TARGET_CREATURE, DAMAGE_TARGET_CREATURE_CHECK)):
                path = Path(directory) / (case_id + '.mtg')
                path.write_text(template)
                path.with_suffix('.check').write_text(check)
                paths[case_id] = path
            with proved(*rows), patch.object(classes, 'foundation_cases', return_value={**index, **paths}):
                player = creature('When this creature enters, it deals 5 damage to any target.', mana_cost='{R}')
                found = classes.coverage(player)
                self.assertEqual([case for _, case, _ in found.templates], [rows[0][1]])
                _, mtg, check = classes.cases(ROOT, 'XXX', player)['set.XXX.test-shade.enters-damage']
                self.assertIn('mana A = { red: 1 };', mtg)
                self.assertIn('A choose for $damager choice 0 = B;', mtg)
                self.assertIn('B.life = 15;', check)
                victim = creature('When this creature enters, it deals 4 damage to target creature.', mana_cost='{2}{R}')
                found = classes.coverage(victim)
                self.assertEqual([case for _, case, _ in found.templates], [rows[1][1]])
                _, mtg, check = classes.cases(ROOT, 'XXX', victim)['set.XXX.test-shade.enters-damage']
                self.assertIn('mana A = { red: 1, colorless: 2 };', mtg)
                self.assertIn('A choose for $damager choice 0 = $victim;', mtg)
                self.assertIn('$victim.damage = 4;', check)
                # No template serves the other recipients yet, so their cards stay outside the class.
                self.assertIsNone(classes.coverage(creature('When this creature enters, it deals 1 damage to each opponent.')))
                self.assertIsNone(classes.coverage(creature('When this creature enters, it deals 1 damage to you.')))
                # An amount the recipient cannot survive has no observation to compare.
                with self.assertRaisesRegex(ValueError, 'alive'):
                    classes.cases(ROOT, 'XXX', creature('When this creature enters, it deals 20 damage to any target.'))
                with self.assertRaisesRegex(ValueError, 'alive'):
                    classes.cases(ROOT, 'XXX', creature('When this creature enters, it deals 20 damage to target creature.'))


class DerivationTests(unittest.TestCase):
    def test_only_the_pool_and_the_life_assertion_change(self) -> None:
        parameters = triggers.EntersGainLifeParameters(3, 5, ('{2}', '{R}'), 7)
        mtg, derived = triggers.gain_life_case(GAIN_LIFE, GAIN_LIFE_CHECK, 'gainer', parameters)
        self.assertEqual(mtg.replace('mana A = { red: 1, colorless: 2 };', 'mana A = { white: 1, colorless: 1 };'), GAIN_LIFE)
        before = deserialize_check(GAIN_LIFE_CHECK.encode(), 'before').final_assertions
        after = deserialize_check(derived.encode(), 'after').final_assertions
        self.assertEqual([p for p in before if p.fact.subject != 'A'], [p for p in after if p.fact.subject != 'A'])
        self.assertIn('A.life = 27;', derived)

    def test_the_template_must_have_the_gain_life_shape(self) -> None:
        parameters = triggers.EntersGainLifeParameters(3, 5, ('{2}', '{R}'), 7)
        text, check = GAIN_LIFE, GAIN_LIFE_CHECK
        for changed_text, changed_check, message in (
                (text.replace('gain_life source_controller 3', 'gain_life source_controller 0'), check, 'positive amount'),
                (text.replace('gain_life source_controller 3', 'draw_cards source_controller 1'), check, 'only the'),
                (text.replace('trigger source_enters effect gain_life source_controller 3;',
                              'trigger source_enters effect gain_life source_controller 3 { optional = true; }'), check, 'only the'),
                (text.replace('abilities {', 'abilities {\n      keyword flying;'), check, 'only the'),
                (text.replace('zone = hand', 'zone = battlefield'), check, 'start in the hand'),
                (text.replace('A cast $gainer;', 'A pass priority;'), check, 'cast its subject once'),
                (text.replace('mana A = { white: 1, colorless: 1 };', 'mana A = { white: 2, colorless: 1 };'), check, 'pool'),
                (text.replace('mana A = { white: 1, colorless: 1 };', ''), check, 'pool'),
                (text.replace('mana_cost = [generic 1, colored white 1];', 'mana_cost = [];'), check, 'pay mana'),
                (text.replace('  player A { life = 20; }\n', ''), check, 'starting life'),
                (text, check.replace('A.life = 23;', 'A.life = 24;'), 'differs from its generic'),
                (text, check.replace('A.life = 23;\n', ''), 'assert player A\'s life once'),
                (text, check + '$gainer.power = 2;\n', 'power or toughness'),
                (text, 'illegal;\n', 'legal outcome')):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                triggers.gain_life_case(changed_text, changed_check, 'gainer', parameters)
        with self.assertRaisesRegex(ValueError, 'in range'):
            triggers.gain_life_case(text, check, 'gainer', triggers.EntersGainLifeParameters(3, 5, ('{R}',), 2**63 - 1))

    def test_the_draw_templates_read_one_card_for_the_controller(self) -> None:
        enters = triggers.EntersDrawParameters(1, 1, ('{U}',))
        self.assertEqual(triggers.enters_draw_case(ENTERS_DRAW, ENTERS_DRAW_CHECK, 'drawer', enters),
                         (ENTERS_DRAW.replace('mana A = { blue: 1 };', 'mana A = { blue: 1 };'), ENTERS_DRAW_CHECK))
        for changed, message in ((ENTERS_DRAW.replace('draw_cards 1', 'draw_cards 2'), 'one card'),
                                 (ENTERS_DRAW.replace('draw_cards 1', 'draw_cards opponent 1'), 'one card'),
                                 (ENTERS_DRAW.replace('A cast $drawer;', ''), 'cast')):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                triggers.enters_draw_case(changed, ENTERS_DRAW_CHECK, 'drawer', enters)
        dies = triggers.DiesDrawParameters(1, 1)
        self.assertEqual(triggers.dies_draw_case(DIES_DRAW, DIES_DRAW_CHECK, 'dier', dies), (DIES_DRAW, DIES_DRAW_CHECK))
        for changed, message in ((DIES_DRAW.replace('zone = battlefield; }\n  card "Swamp"', 'zone = hand; }\n  card "Swamp"'), 'battlefield'),
                                 (DIES_DRAW.replace('source_dies', 'source_enters'), 'only the')):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                triggers.dies_draw_case(changed, DIES_DRAW_CHECK, 'dier', dies)
        with self.assertRaisesRegex(ValueError, 'power or toughness'):
            triggers.dies_draw_case(DIES_DRAW, DIES_DRAW_CHECK + '$dier.power = 2;\n', 'dier', dies)

    def test_the_pump_target_template_maps_the_targets_printed_and_pumped_numbers(self) -> None:
        parameters = triggers.EntersPumpTargetParameters(2, 2, ('{W}',), 3, 0)
        mtg, derived = triggers.pump_target_case(PUMP_TARGET, PUMP_TARGET_CHECK, 'pumper', parameters)
        self.assertIn('mana A = { white: 1 };', mtg)
        self.assertIn('$target.power = 6;', derived)
        self.assertIn('$target.toughness = 4;', derived)
        # An assertion of the target's printed number (after the turn) stays its printed number.
        _, derived = triggers.pump_target_case(PUMP_TARGET, PUMP_TARGET_CHECK.replace('power = 4;', 'power = 3;'), 'pumper', parameters)
        self.assertIn('$target.power = 3;', derived)
        for changed_text, changed_check, message in (
                (PUMP_TARGET.replace('pump_until_end_of_turn 1 1 target creature', 'pump_until_end_of_turn 1 0 target creature'),
                 PUMP_TARGET_CHECK, 'nonzero'),
                (PUMP_TARGET.replace('pump_until_end_of_turn 1 1 target creature', 'pump_until_end_of_turn 1 1'),
                 PUMP_TARGET_CHECK, 'target creature'),
                (PUMP_TARGET.replace('  A choose for $pumper choice 0 = $target;\n', ''), PUMP_TARGET_CHECK, 'choose'),
                (PUMP_TARGET.replace('choice 0 = $target;', 'choice 0 = B;'), PUMP_TARGET_CHECK, 'placed creature'),
                (PUMP_TARGET.replace('    power = 3;\n    toughness = 4;\n  }\n}', '    power = x;\n    toughness = 4;\n  }\n}'),
                 PUMP_TARGET_CHECK, 'constant power'),
                (PUMP_TARGET, PUMP_TARGET_CHECK.replace('$target.power = 4;', '$target.power = 9;'), 'printed or pumped'),
                (PUMP_TARGET, PUMP_TARGET_CHECK.replace('$target.toughness = 5;\n', ''), 'both target stat'),
                (PUMP_TARGET, PUMP_TARGET_CHECK + '$pumper.power = 2;\n', 'power or toughness')):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                triggers.pump_target_case(changed_text, changed_check, 'pumper', parameters)

    def test_the_damage_template_must_deal_to_the_cards_recipient(self) -> None:
        any_target = triggers.EntersDamageParameters(2, 2, ('{1}', '{R}'), 3, 'any_target')
        mtg, derived = triggers.damage_case(DAMAGE_ANY_TARGET, DAMAGE_ANY_TARGET_CHECK, 'damager', any_target)
        self.assertIn('mana A = { red: 1, colorless: 1 };', mtg)
        self.assertIn('B.life = 17;', derived)
        victim = triggers.EntersDamageParameters(2, 2, ('{R}',), 19, 'target_creature')
        _, derived = triggers.damage_case(DAMAGE_TARGET_CREATURE, DAMAGE_TARGET_CREATURE_CHECK, 'damager', victim)
        self.assertIn('$victim.damage = 19;', derived)
        each = DAMAGE_ANY_TARGET.replace('deal_damage target 2', 'deal_damage each_opponent 2').replace(
            '  A choose for $damager choice 0 = B;\n', '')
        _, derived = triggers.damage_case(each, DAMAGE_ANY_TARGET_CHECK, 'damager',
                                          triggers.EntersDamageParameters(2, 2, ('{R}',), 1, 'each_opponent'))
        self.assertIn('B.life = 19;', derived)
        you = each.replace('deal_damage each_opponent 2', 'deal_damage source_controller 2').replace('player B', 'player A')
        _, derived = triggers.damage_case(you, DAMAGE_ANY_TARGET_CHECK.replace('B.life = 18;', 'A.life = 18;'), 'damager',
                                          triggers.EntersDamageParameters(2, 2, ('{R}',), 5, 'you'))
        self.assertIn('A.life = 15;', derived)
        for template, check, parameters, message in (
                (DAMAGE_ANY_TARGET, DAMAGE_ANY_TARGET_CHECK, victim, 'target_creature'),
                (DAMAGE_TARGET_CREATURE, DAMAGE_TARGET_CREATURE_CHECK, any_target, 'to target'),
                (DAMAGE_ANY_TARGET.replace('choice 0 = B;', 'choice 0 = A;'), DAMAGE_ANY_TARGET_CHECK, any_target, 'player B'),
                (DAMAGE_ANY_TARGET, DAMAGE_ANY_TARGET_CHECK,
                 triggers.EntersDamageParameters(2, 2, ('{R}',), 20, 'any_target'), 'alive'),
                (DAMAGE_TARGET_CREATURE, DAMAGE_TARGET_CREATURE_CHECK,
                 triggers.EntersDamageParameters(2, 2, ('{R}',), 20, 'target_creature'), 'alive'),
                (DAMAGE_TARGET_CREATURE, DAMAGE_TARGET_CREATURE_CHECK.replace('$victim.damage = 2;', '$victim.damage = 3;'),
                 victim, 'differs'),
                (DAMAGE_ANY_TARGET, DAMAGE_ANY_TARGET_CHECK.replace('B.life = 18;\n', ''), any_target, "player B's life once")):
            with self.subTest(message=message), self.assertRaisesRegex(ValueError, message):
                triggers.damage_case(template, check, 'damager', parameters)


class MutationTests(unittest.TestCase):
    def test_the_mutant_loses_the_trigger_statement_and_nothing_else(self) -> None:
        for template, subject, shape in ((GAIN_LIFE, 'gainer', triggers.ENTERS_GAIN_LIFE),
                                         (ENTERS_DRAW, 'drawer', triggers.ENTERS_DRAW),
                                         (DIES_DRAW, 'dier', triggers.DIES_DRAW),
                                         (PUMP_TARGET, 'pumper', triggers.ENTERS_PUMP_TARGET),
                                         (DAMAGE_ANY_TARGET, 'damager', triggers.ENTERS_DAMAGE)):
            with self.subTest(shape=shape.name):
                without = mutation.mutant(template, subject, shape.name, 'foundation.class_mutation.x', shape.ability)
                self.assertNotIn('trigger ', without)
                self.assertIn('id = "foundation.class_mutation.x";', without)
                self.assertEqual(without[without.index('\nstate {'):], template[template.index('\nstate {'):])
                start = without.index(f'card @{subject} {{')
                self.assertNotIn('abilities', without[start:without.index('\n  }', start)])
                self.assertEqual(without.count('card @'), template.count('card @'))
                self.assertEqual(mutation.mutant_id('foundation.effects.case', shape.ability),
                                 'foundation.class_mutation.case_without_' + shape.ability.replace(' ', '_'))
        with self.assertRaisesRegex(ValueError, 'does not exercise'):
            mutation.mutant(GAIN_LIFE, 'gainer', 'enters-draw', 'foundation.class_mutation.y', triggers.ENTERS_DRAW.ability)

    def test_a_proven_family_lists_its_template_for_the_mutation_run(self) -> None:
        with proved(('dies-draw', 'foundation.effects.dies_draw_generic', 'dier')):
            selected = mutation.templates(keywords={'dies-draw'})
        self.assertEqual([(t.keyword, t.case_id, t.subject, t.ability, t.option) for t in selected],
                         [('dies-draw', 'foundation.effects.dies_draw_generic', 'dier', 'source_dies effect draw_cards', None)])


class CompositionTests(unittest.TestCase):
    """Stage B (design/card-template-composition.md): a trigger family is composed from its registration.

    The fixture templates stand in for the foundations dies-draw and enters-pump-target have not landed yet;
    with their rows opted in, a creature printing the trigger beside a keyword is composed at once.
    """

    def indexed(self, *templates):
        """Patch the foundation index with `(case id, template, check)` fixture cases."""
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        index = dict(classes.foundation_cases(ROOT))
        for case_id, template, check in templates:
            path = Path(directory.name) / (case_id.split('.')[-1] + '.mtg')
            path.write_text(template)
            path.with_suffix('.check').write_text(check)
            index[case_id] = path
        return patch.object(classes, 'foundation_cases', return_value=index)

    def test_an_unproven_trigger_composes_once_its_rows_opt_in(self) -> None:
        registry_fixture.install(self, unbuilt=('dies-draw',))
        card = creature('Flying\nWhen this creature dies, draw a card.', keywords=['Flying'])
        row = ('dies-draw', 'foundation.effects.dies_draw_generic', 'dier')
        self.assertIsNone(classes.coverage(card))
        with proved(row):
            self.assertIsNone(classes.coverage(card))   # a row that does not compose keeps its card whole-text
        with proved(row, composes=True):
            found = classes.coverage(card)
        self.assertEqual(found.kind, 'composed')
        self.assertEqual([(unit.match.shape.name, unit.position) for unit in found.units], [('dies-draw', 2)])
        self.assertEqual(sorted(pair.case_id() for pair in found.pairs),
                         ['foundation.class_compatibility.dies_draw_generic_with_flying',
                          'foundation.class_compatibility.flying_rejects_ground_blocker_with_dies_draw'])

    def test_a_dies_trigger_guest_and_host_build_both_runs(self) -> None:
        card = creature('Flying\nWhen this creature dies, draw a card.', keywords=['Flying'])
        with proved(('dies-draw', 'foundation.effects.dies_draw_generic', 'dier'), composes=True), \
                self.indexed(('foundation.effects.dies_draw_generic', DIES_DRAW, DIES_DRAW_CHECK)):
            runs = mutation.pair_cases(ROOT, classes.coverage(card).pairs, classes.foundation_cases(ROOT))
        flyer = runs['foundation.class_compatibility.flying_rejects_ground_blocker_with_dies_draw'].mtg
        self.assertRegex(flyer, r'keyword flying;\s+trigger source_dies effect draw_cards source_controller 1;')
        mutant = runs['foundation.class_mutation.dies_draw_generic_without_source_dies_effect_draw_cards_with_flying']
        self.assertFalse(mutant.must_pass)
        dier = mutant.mtg[mutant.mtg.index('card @dier {'):mutant.mtg.index('\n  }', mutant.mtg.index('card @dier {'))]
        self.assertIn('keyword flying;', dier)
        self.assertNotIn('trigger', dier)
        self.assertEqual(mutant.check, DIES_DRAW_CHECK)

    def test_a_pump_target_units_case_keeps_its_choice_at_its_face_position(self) -> None:
        card = creature('Flying\nWhen this creature enters, target creature gets +2/+2 until end of turn.',
                        keywords=['Flying'], mana_cost='{2}{W}')
        case_id = 'foundation.effects.enters_pump_target_generic'
        with proved(('enters-pump-target', case_id, 'pumper'), composes=True), \
                self.indexed((case_id, PUMP_TARGET, PUMP_TARGET_CHECK)):
            generated = classes.cases(ROOT, 'XXX', card)
        _, mtg, check = generated['set.XXX.test-shade.enters-pump-target']
        self.assertIn('A choose for $pumper choice 0 = $target;', mtg)
        self.assertIn('mana A = { white: 1, colorless: 2 };', mtg)
        self.assertNotIn('ability printed', mtg)
        self.assertIn('$target.power = 5;', check)
        self.assertIn('$target.toughness = 6;', check)
        self.assertIn('set.XXX.test-shade.flying', generated)

    def test_an_enters_trigger_beside_a_dies_trigger_composes_but_not_two_on_entry(self) -> None:
        both = creature('When this creature enters, you gain 2 life.\nWhen this creature dies, draw a card.')
        with proved(('dies-draw', 'foundation.effects.dies_draw_generic', 'dier'), composes=True):
            found = classes.coverage(both)
            self.assertEqual([unit.match.shape.name for unit in found.units], ['enters-gain-life', 'dies-draw'])
            self.assertEqual({(pair.host.keyword, pair.guest) for pair in found.pairs},
                             {('enters-gain-life', 'dies-draw'), ('dies-draw', 'enters-gain-life')})
        entry = creature('When this creature enters, you gain 2 life.\n'
                         'When this creature enters, target creature gets +1/+1 until end of turn.')
        with proved(('enters-pump-target', 'foundation.effects.enters_pump_target_generic', 'pumper'), composes=True):
            self.assertIsNone(classes.coverage(entry))


class ExitCheckTests(unittest.TestCase):
    def test_a_shape_foundation_must_make_the_compiler_report_its_exemplars(self) -> None:
        import card_agent_contract as contract
        import card_agent_optimistic_capability as capability
        gain = creature('When this creature enters, you gain 4 life.', name='Venerable Monk',
                        oracle_id='bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb')
        packet = capability.coordinator.card_packet('XXX', {'blockers': []}, gain)
        job = contract.parse_job(capability.foundation_packet('a' * 40, [packet], ['enters-gain-life']))
        entries = proven_features.features()
        self.assertEqual(foundation_template.template_families(job, entries, entries), ['enters-gain-life'])
        with patch.object(foundation_template, 'exemplar_rows', return_value={'XXX': [gain]}), \
                proved(('enters-gain-life', 'foundation.effects.enters_gain_life_generic', 'gainer')):
            with patch.object(classes, 'compiled_coverage', return_value={gain['oracle_id']: False}) as compiled, \
                    self.assertRaisesRegex(ValueError, 'does not report the units of Venerable Monk'):
                foundation_template.compiled_shapes(ROOT, job, {'enters-gain-life'})
            self.assertEqual(compiled.call_args.args[1], [gain])
            with patch.object(classes, 'compiled_coverage', return_value={gain['oracle_id']: True}):
                self.assertEqual(foundation_template.compiled_shapes(ROOT, job, {'enters-gain-life'}),
                                 {gain['oracle_id']: True})
            # A keyword family's exemplars, or an exemplar of another shape, ask nothing of the compiler here.
            with patch.object(classes, 'compiled_coverage') as compiled:
                self.assertEqual(foundation_template.compiled_shapes(ROOT, job, {'first-strike'}), {})
            compiled.assert_not_called()

    def test_the_exit_check_asks_the_compiler_before_running_the_corpus(self) -> None:
        import card_agent_contract as contract
        import card_agent_foundation_family as foundation_family
        import card_agent_optimistic_capability as capability
        gain = creature('When this creature enters, you gain 4 life.', name='Venerable Monk',
                        oracle_id='bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb')
        packet = capability.coordinator.card_packet('XXX', {'blockers': []}, gain)
        job = contract.parse_job(capability.foundation_packet('a' * 40, [packet], ['enters-gain-life']))
        entry = {'name': 'enters-gain-life', 'shape': 'enters-gain-life', 'proof': ['foundation.effects.enters_gain_life_generic']}
        order = []
        with patch.object(foundation_template, 'worktree_templates',
                          return_value={'enters-gain-life': ['foundation.effects.enters_gain_life_generic']}), \
                patch.object(foundation_family, 'worktree_entries', return_value=[entry]), \
                patch('card_class_mutation.templates', return_value=[]), \
                patch.object(foundation_template, 'exemplar_cases', return_value={}), \
                patch.object(foundation_template, 'composed_cards', return_value=[]), \
                patch.object(foundation_template, 'compiled_shapes',
                             side_effect=lambda root, job, families: order.append(('compiled', families))), \
                patch('card_class_mutation.execute',
                      side_effect=lambda *a, **k: order.append('corpus') or
                      {'templates': {}, 'mutants': {}, 'generated': {}, 'evidence': {}}):
            foundation_template.exit_check(ROOT, job, '/adapter')
        self.assertEqual(order, [('compiled', {'enters-gain-life'}), 'corpus'])


class AttacksSelfPumpTests(unittest.TestCase):
    def template(self):
        return classes.template_text(ROOT / 'compliance/cases/foundation/05-effects/attacks-self-pump-template.mtg')

    def test_printed_toughness_trigger_reconstructs_all_three_subjects(self):
        mtg, check = self.template()
        self.assertEqual(mtg.count('card @source as $'), 3)
        self.assertIn('trigger source_attacks self_pump_until_end_of_turn 0 3;', mtg)
        self.assertIn('$source.toughness = 5;', check)
        self.assertIn('$expired.toughness = 2;', check)
        self.assertIn('$idle.toughness = 2;', check)
        altered = mutation.mutant(mtg, 'source', 'attacks-self-pump', 'foundation.test.attack_pump_mutant',
                                  'source_attacks self_pump_until_end_of_turn')
        self.assertNotIn('trigger source_attacks self_pump_until_end_of_turn', altered)

    def test_exemplars_bind_signed_changes_and_compose_with_their_keywords(self):
        for code, name, power, toughness in [
                ('USG', 'Hollow Dogs', 2, 0), ('AKH', 'Graceful Cat', 1, 1),
                ('APC', 'Flowstone Charger', 3, -3), ('M15', 'Borderland Marauder', 2, 0),
                ('EMN', 'Brazen Wolves', 2, 0), ('POR', 'Charging Paladin', 0, 3),
                ('M10', 'Bramble Creeper', 5, 0), ('M12', 'Benalish Veteran', 1, 1),
                ('M14', 'Charging Griffin', 1, 1), ('NPH', 'Kiln Walker', 3, 0),
                ('POR', 'Charging Bandits', 2, 0), ('SHM', 'Hungry Spriggan', 3, 3)]:
            with self.subTest(name=name):
                card = classes.candidate(ROOT, code, name)
                found = classes.coverage(card)
                unit = next(unit for unit in found.units if unit.match.shape == triggers.ATTACKS_SELF_PUMP)
                self.assertEqual(unit.match.parameters.compiled(), {'power': power, 'toughness': toughness})
                generated = classes.cases(ROOT, code, card)
                _, mtg, check = generated[f'set.{code}.{classes.slugify(name)}.attacks-self-pump']
                self.assertIn(f'$source.power = {int(card["power"]) + power};', check)
                self.assertIn(f'$source.toughness = {int(card["toughness"]) + toughness};', check)
                for alias in ('expired', 'idle'):
                    self.assertIn(f'${alias}.power = {card["power"]};', check)
                    self.assertIn(f'${alias}.toughness = {card["toughness"]};', check)
                self.assertNotIn('.zone', check)
                self.assertIn(f'card "{name}" as $expired', mtg)
                self.assertTrue(classes.instances(ROOT, code, card))

    def test_trample_damage_and_its_instance_include_the_resolved_attack_bonus(self):
        card = classes.candidate(ROOT, 'SHM', 'Hungry Spriggan')
        generated = classes.cases(ROOT, 'SHM', card)
        self.assertEqual(generated['set.SHM.hungry-spriggan.trample'][2], 'legal;\nB.life = 16;\n')
        instances = classes.instances(ROOT, 'SHM', card)
        self.assertEqual(instances['set.SHM.hungry-spriggan.trample']['bindings'], {'power': 4})

    def test_near_misses_and_unobservable_or_overflowing_stats_are_refused(self):
        text = 'Whenever this creature attacks, it gets +1/+1 until end of turn.'
        for invalid in [text.replace('attacks,', 'blocks,'), text.replace('it gets', 'target creature gets'),
                        text.replace('end of turn', 'end of combat'), text + ' Draw a card.',
                        text.replace('+1/+1', '+0/+0'), text.replace('+1/+1', '+1/-2')]:
            with self.subTest(text=invalid):
                self.assertIsNone(shapes.match(creature(invalid, power='2', toughness='2')))
        for values in [(2, 2, True, 1), (2, 2, 0, 0), (2, 2, 1, -2),
                       (triggers.I64_MAX, 2, 1, 1), (triggers.I64_MIN, 2, -1, 1),
                       (2, triggers.I64_MAX, 1, 1), (999999, 2, 1, 0)]:
            with self.subTest(values=values), self.assertRaises(ValueError):
                triggers.AttacksSelfPumpParameters(*values)

    def test_derivation_rejects_missing_wrong_or_unrelated_assertions_and_wrong_actions(self):
        mtg, check = self.template()
        params = triggers.AttacksSelfPumpParameters(2, 5, 3, -3)
        for broken in [check.replace('$source.power = 2;', ''), check + '$idle.power = 2;\n',
                       check.replace('$expired.power = 2;', '$expired.power = 3;'),
                       check + 'B.life = 20;\n', check.replace('legal;', 'illegal;')]:
            with self.assertRaises(ValueError):
                triggers.attacks_self_pump_case(mtg, broken, 'source', params)
        with self.assertRaises(ValueError):
            triggers.attacks_self_pump_case(mtg.replace('B attack [] at A;', ''), check, 'source', params)


class BushidoTemplateTests(unittest.TestCase):
    def test_every_packet_exemplar_matches_and_derives_its_own_stats(self):
        for code, names in {
                'CHK': ['Battle-Mad Ronin', 'Cursed Ronin', 'Devoted Retainer', 'Kitsune Blademaster',
                        'Mothrider Samurai', 'Nezumi Ronin', 'Ronin Houndmaster'],
                'MH2': ['Jade Avenger'],
                'SOK': ['Araba Mothrider', 'Inner-Chamber Guard', "Kuro's Taken", 'Ronin Cavekeeper']}.items():
            for name in names:
                with self.subTest(name=name):
                    card = classes.candidate(ROOT, code, name)
                    found = classes.coverage(card)
                    self.assertIsNotNone(found)
                    unit = next(unit for unit in found.units if unit.match.shape == triggers.BUSHIDO)
                    amount = int(shapes.normalized(card).split('Bushido ')[1].split('\n')[0])
                    self.assertEqual(unit.match.parameters.compiled(), {'amount': amount})
                    generated = classes.cases(ROOT, code, card)
                    for suffix in ('bushido', 'bushido-cleanup-template'):
                        _, mtg, check = generated[f'set.{code}.{classes.slugify(name)}.{suffix}']
                        self.assertIn('$blocked.power = ' + str(int(card['power']) + amount) + ';', check)
                        self.assertIn('$blocked.toughness = ' + str(int(card['toughness']) + amount) + ';', check)
                        self.assertIn(f'card {json.dumps(name)} as $blocked', mtg)
                        self.assertNotIn('.zone', check)

    def test_near_misses_source_disagreement_and_unobservable_numbers_are_refused(self):
        for text in ('Bushido 0', 'Bushido -1', 'Bushido X', 'Bushido 1 extra',
                     'Bushido 1\nDraw a card.', 'Bushido 9223372036854775808'):
            self.assertIsNone(shapes.match(creature(text, keywords=['Bushido'])))
        self.assertIsNone(classes.coverage(creature('Bushido 1', keywords=['Flying'])))
        for values in ((2, 3, True), (2, 0, 1), (2, 3, 0), (triggers.I64_MAX, 3, 1),
                       (2, triggers.I64_MAX, 1), (999999, 3, 1)):
            with self.subTest(values=values), self.assertRaises(ValueError):
                triggers.BushidoParameters(*values)

    def test_derivation_rejects_wrong_missing_duplicate_or_unrelated_assertions_and_actions(self):
        for filename in ('bushido-template', 'bushido-cleanup-template'):
            mtg, check = classes.template_text(ROOT / f'compliance/cases/foundation/03-combat/{filename}.mtg')
            params = triggers.BushidoParameters(0, 2, 2)
            for broken in (check.replace('$blocked.power = 4;', ''), check + '$blocked.power = 4;\n',
                           check.replace('$blocked.power = 4;', '$blocked.power = 5;'),
                           check + 'B.life = 20;\n', check.replace('legal;', 'illegal;')):
                with self.subTest(filename=filename), self.assertRaises(ValueError):
                    triggers.bushido_case(mtg, broken, 'subject', params)
            with self.assertRaises(ValueError):
                triggers.bushido_case(mtg.replace('-> $blocked', '-> $first'), check, 'subject', params)


if __name__ == '__main__':
    unittest.main()
