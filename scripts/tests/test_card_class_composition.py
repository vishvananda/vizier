"""Template composition: a creature of several units, each unit's templates run on the real card.

design/card-template-composition.md, stages A and B (the proven trigger shapes). These tests pin what needs no engine: how a card's text reads
into units, which pairs it needs, how each template derives its numbers from its own unit and addresses it at
its face position, how a pair's two runs are built, and how their outcomes admit or refuse a card. The engine
half runs through `card_class_cases.py mutations --pair HOST:GUEST` and the class admission sweep.
"""
from __future__ import annotations

import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import card_agent_foundation_opt_out as opt_out
import card_agent_foundation_proof as foundation_proof
import card_agent_foundation_template as foundation_template
import card_agent_proven_features as proven_features
import card_class_cases as classes
import card_class_mutation as mutation
import card_class_shapes as shapes
import registry_fixture

ROOT = Path(__file__).resolve().parents[2]
FLYING = 'foundation.combat.flying_rejects_ground_blocker'
REACH = 'foundation.combat.reach_blocks_flying'
PUMP = 'foundation.effects.self_pump_activation_changes_printed_stats'
ONCE = 'foundation.effects.self_pump_once_each_turn_rejects_second_activation'
REGENERATE = 'foundation.effects.self_regenerate_activation_survives_destruction'
GAIN = 'foundation.effects.source_entry_gains_life_creature'
DRAW = 'foundation.effects.enters_draw_creature'
DAMAGE = 'foundation.effects.enters_damage_any_target'
DAMAGE_CREATURE = 'foundation.effects.enters_damage_target_creature'
DAMAGE_YOU = 'foundation.effects.enters_damage_controller'
DRAW_TEXT = 'When this creature enters, draw a card.'
DAMAGE_TEXT = 'When this creature enters, it deals 3 damage to any target.'
PUMP_TEXT = '{1}{R}: This creature gets +2/+0 until end of turn.'


def creature(text: str, keywords=(), power: str = '2', toughness: str = '3', **changes) -> dict:
    card = {'name': 'Test Drake', 'oracle_id': 'dddddddd-dddd-dddd-dddd-dddddddddddd', 'layout': 'normal',
            'type_line': 'Creature — Drake', 'power': power, 'toughness': toughness, 'colors': ['R'],
            'oracle_text': text, 'keywords': list(keywords), 'mana_cost': '{2}{R}'}
    return {**card, **changes}


def changed_registry(test: unittest.TestCase, change) -> Path:
    """A copy of the shipped registry with `change(features by name)` applied, as a policy path."""
    value = json.loads((ROOT / 'policy/proven-features.json').read_text())
    change({entry['name']: entry for entry in value['features']})
    directory = tempfile.TemporaryDirectory(prefix='composition-policy-')
    test.addCleanup(directory.cleanup)
    path = Path(directory.name) / 'proven-features.json'
    path.write_text(json.dumps(value))
    return path


class ReadingTests(unittest.TestCase):
    def test_a_keyword_beside_a_shape_is_composed_with_one_pair_each_way(self) -> None:
        found = classes.coverage(creature('Flying\n' + PUMP_TEXT, ['Flying']))
        self.assertEqual(found.kind, 'composed')
        self.assertEqual(found.templates, (('flying', FLYING, 'flyer'), ('activated-pump', PUMP, 'pumper')))
        self.assertIn('foundation.effects.activated_self_pump', found.proofs)
        (unit,) = found.units
        self.assertEqual((unit.match.shape.name, unit.position, unit.case_ids), ('activated-pump', 2, (PUMP,)))
        self.assertEqual({(pair.host.case_id, pair.guest) for pair in found.pairs},
                         {(FLYING, 'activated-pump'), (PUMP, 'flying')})
        guest = next(pair for pair in found.pairs if pair.guest == 'activated-pump').guest_template
        self.assertEqual((guest.case_id, guest.subject, guest.ability), (PUMP, 'pumper', 'self_pump_until_end_of_turn'))
        # A card one existing class covers keeps it: whole-text shapes and keyword-only creatures.
        self.assertEqual(classes.coverage(creature(PUMP_TEXT)).kind, 'activated-pump')
        self.assertEqual(classes.coverage(creature('Flying', ['Flying'])).kind, 'keyword')

    def test_every_template_row_of_each_unit_hosts_every_other_unit(self) -> None:
        found = classes.coverage(creature('Flying, vigilance\n' + PUMP_TEXT + ' Activate only once each turn.',
                                          ['Flying', 'Vigilance']))
        self.assertEqual([suffix for suffix, _, _ in found.templates],
                         ['flying', 'vigilance', 'activated-pump', 'activated-pump-once-each-turn'])
        self.assertEqual(found.units[0].case_ids, (PUMP, ONCE))
        # Two keywords decide each other by their rows' compatible_keywords; every pair with the shape runs.
        self.assertEqual(sorted((pair.host.case_id, pair.guest) for pair in found.pairs),
                         sorted([(FLYING, 'activated-pump'), ('foundation.combat.vigilance_attacks_untapped',
                                                               'activated-pump'),
                                 (PUMP, 'flying'), (PUMP, 'vigilance'), (ONCE, 'flying'), (ONCE, 'vigilance')]))
        once = next(pair for pair in found.pairs if pair.host.case_id == ONCE)
        self.assertEqual((once.host.ability, once.host.option), ('self_pump_until_end_of_turn', 'once_each_turn'))
        self.assertEqual(once.mutant_id(),
                         'foundation.class_mutation.self_pump_once_each_turn_rejects_second_activation'
                         '_without_once_each_turn_with_flying')

    def test_two_shapes_compose_in_paragraph_order(self) -> None:
        found = classes.coverage(creature('{B}: Regenerate this creature.\n' + PUMP_TEXT, ['Regenerate']))
        self.assertEqual([(unit.match.shape.name, unit.position) for unit in found.units],
                         [('activated-regenerate', 1), ('activated-pump', 2)])
        self.assertEqual({(pair.host.case_id, pair.guest) for pair in found.pairs},
                         {(REGENERATE, 'activated-pump'), (PUMP, 'activated-regenerate')})

    def test_the_first_version_refuses_what_no_template_scripts(self) -> None:
        registry_fixture.install(self, unbuilt=('shroud',))
        refused = {
            'a near miss: one extra sentence': creature('Flying\n' + PUMP_TEXT + '\n{T}: Draw a card.', ['Flying']),
            'a keyword without a template': creature('Shroud\n' + PUMP_TEXT, ['Shroud']),
            'two units of one shape': creature(PUMP_TEXT + '\n{G}: This creature gets +0/+1 until end of turn.'),
            'one keyword twice': creature('Flying\nFlying\n' + PUMP_TEXT, ['Flying']),
            'a keyword the source does not list': creature('Flying\n' + PUMP_TEXT),
            'a source keyword the text does not print': creature('Flying\n' + PUMP_TEXT, ['Flying', 'Trample']),
            'Rampage beside anything': creature('Rampage 1\n' + PUMP_TEXT, ['Rampage']),
            'a snow creature': creature('Flying\n' + PUMP_TEXT, ['Flying'], type_line='Snow Creature — Drake'),
            'a land with an untemplated unit': creature('This land enters tapped.\n{T}: Draw a card.',
                               type_line='Land', power=None, toughness=None),
            'a pump killing its subject': creature('Flying\n{R}: This creature gets +0/-3 until end of turn.',
                                                   ['Flying']),
        }
        for reason, card in refused.items():
            with self.subTest(reason):
                self.assertIsNone(classes.coverage(card))

    def test_two_triggered_units_on_one_event_are_refused(self) -> None:
        card = creature('When this creature enters, you gain 2 life.\nWhen this creature enters, draw a card.')
        self.assertIsNone(classes.read_units(card, lambda word: False))
        dies = creature('When this creature enters, you gain 2 life.\nWhen this creature dies, draw a card.')
        self.assertEqual([found.shape.name for found, _ in classes.read_units(dies, lambda word: False)[1]],
                         ['enters-gain-life', 'dies-draw'])

    def test_a_row_that_does_not_compose_or_excludes_the_guest_refuses_the_card(self) -> None:
        card = creature('Flying\n' + PUMP_TEXT, ['Flying'])

        def whole_text(entries):
            entries['activated-pump']['subject_contract'].pop('composition')
        self.assertIsNone(classes.coverage(card, changed_registry(self, whole_text)))

        def keyword_whole_text(entries):
            entries['flying']['subject_contract'].pop('composition')
        self.assertIsNone(classes.coverage(card, changed_registry(self, keyword_whole_text)))

        def excluded(entries):
            entries['flying']['subject_contract']['excluded_shapes'] = ['activated-pump']
        self.assertIsNone(classes.coverage(card, changed_registry(self, excluded)))

        def keyword_excluded(entries):
            entries['activated-pump']['subject_contract']['excluded_keywords'] = ['flying']
        self.assertIsNone(classes.coverage(card, changed_registry(self, keyword_excluded)))
        self.assertIsNotNone(classes.coverage(card))

    def test_the_registry_opts_in_keyword_rows_and_creature_shape_rows(self) -> None:
        # State these composition contracts independently of later registry admissions.
        expected_shapes = {'activated-pump', 'activated-regenerate', 'activated-tap-target',
                           'activated-tap-mana', 'enters-gain-life', 'enters-draw', 'enters-damage',
                           'dies-draw', 'enters-pump-target', 'attacks-each-combat', 'cant-be-blocked',
                           'land-enters-tapped', 'activated-tap-mana-choice'}
        path = registry_fixture.install(self, unbuilt=('exalted', 'activated-tap-mana-any-color'))
        registry = json.loads(path.read_text())
        for entry in registry['features']:
            contract = entry.get('subject_contract')
            if contract is None:
                continue
            composes = (entry.get('template') == 'shape' and entry['name'] in expected_shapes
                        or entry.get('template') == 'keyword'
                        and entry['name'] not in {'rampage', 'convoke', 'prowess'})
            if composes:
                contract['composition'] = 'executed'
            else:
                contract.pop('composition', None)
        path.write_text(json.dumps(registry))
        composing = {name for name, options in (*proven_features.substitutable().items(),
                                                *proven_features.shape_templates().items())
                     if any(template.composes for template in options)}
        self.assertEqual({name for name, options in proven_features.shape_templates().items()
                          if all(template.composes for template in options)},
                         expected_shapes)
        self.assertNotIn('rampage', composing)
        self.assertEqual({name for name in proven_features.substitutable()
                          if name not in {'rampage', 'convoke', 'prowess'}} - composing, set())
        self.assertNotIn('convoke', composing)
        self.assertNotIn('prowess', composing)
        for name in ('spell-pump-target', 'spell-damage-any-target'):
            self.assertNotIn(name, composing)


class DerivationTests(unittest.TestCase):
    def test_each_template_derives_from_its_own_unit_at_its_face_position(self) -> None:
        card = creature('Flying\n' + PUMP_TEXT, ['Flying'], power='1', toughness='4')
        generated = classes.cases(ROOT, 'XXX', card)
        self.assertEqual(sorted(generated), ['set.XXX.test-drake', 'set.XXX.test-drake.activated-pump',
                                             'set.XXX.test-drake.flying'])
        _, mtg, check = generated['set.XXX.test-drake.activated-pump']
        self.assertIn('A activate $pumper ability printed 2;', mtg)
        self.assertNotIn('ability printed 1', mtg)
        self.assertIn('mana A = { red: 1, colorless: 1 };', mtg)
        self.assertIn('$pumper.power = 3;', check)
        self.assertIn('$pumper.toughness = 4;', check)
        # The keyword template reads no shape number and keeps its own case.
        _, flying, flying_check = generated['set.XXX.test-drake.flying']
        index = classes.foundation_cases(ROOT)
        self.assertEqual(flying_check, classes.template_text(index[FLYING])[1])
        self.assertNotIn('ability printed', flying)
        # A whole-text shape stays at the first position, so its case is what it was.
        alone = classes.cases(ROOT, 'XXX', creature(PUMP_TEXT, power='1', toughness='4'))
        self.assertIn('A activate $pumper ability printed 1;', alone['set.XXX.test-drake.activated-pump'][1])

    def test_an_enters_unit_casts_the_real_card_and_moves_only_its_life(self) -> None:
        card = creature('Flying\nWhen this creature enters, you gain 3 life.', ['Flying'])
        found = classes.coverage(card)
        self.assertEqual([(unit.match.shape.name, unit.position) for unit in found.units], [('enters-gain-life', 2)])
        _, mtg, check = classes.cases(ROOT, 'XXX', card)['set.XXX.test-drake.enters-gain-life']
        self.assertIn('mana A = { red: 1, colorless: 2 };', mtg)
        self.assertIn('A.life = 23;', check)

    def test_the_position_rewrite_addresses_only_the_subjects_one_ability(self) -> None:
        template = 'state {\n  card @pumper as $pumper { zone = battlefield; }\n}\nactions {\n' \
                   '  A activate $pumper ability printed 1;\n  A activate $other ability printed 1;\n}\n'
        rewritten = classes.printed_position(template, 'pumper', 3)
        self.assertIn('A activate $pumper ability printed 3;', rewritten)
        self.assertIn('A activate $other ability printed 1;', rewritten)
        self.assertEqual(classes.printed_position(template, 'pumper', 1), template)
        with self.assertRaisesRegex(ValueError, 'other than its one printed ability'):
            classes.printed_position(template.replace('pumper ability printed 1', 'pumper ability printed 2'),
                                     'pumper', 3)

    def test_the_compiled_report_must_list_the_texts_units(self) -> None:
        found = classes.coverage(creature('Flying\n' + PUMP_TEXT, ['Flying']))
        self.assertEqual(classes.compiled_units(found), [
            {'index': 2, 'shape': 'activated-pump',
             'parameters': {'cost': ['{1}', '{R}'], 'power': 2, 'toughness': 0, 'once_each_turn': False}}])
        self.assertEqual(classes.compiled_units(classes.coverage(creature('Flying', ['Flying']))), [])


class PairTests(unittest.TestCase):
    def pair_cases(self, text: str, keywords) -> dict:
        return mutation.pair_cases(ROOT, classes.coverage(creature(text, keywords)).pairs)

    def test_a_pair_is_a_passing_run_and_a_composed_mutant(self) -> None:
        runs = self.pair_cases('Flying\n' + PUMP_TEXT, ['Flying'])
        self.assertEqual({case_id: run.must_pass for case_id, run in runs.items()}, {
            'foundation.class_compatibility.flying_rejects_ground_blocker_with_activated_pump': True,
            'foundation.class_mutation.flying_rejects_ground_blocker_without_flying_with_activated_pump': False,
            'foundation.class_compatibility.self_pump_activation_changes_printed_stats_with_flying': True,
            'foundation.class_mutation.self_pump_activation_changes_printed_stats'
            '_without_self_pump_until_end_of_turn_with_flying': False})
        index = classes.foundation_cases(ROOT)
        for case_id, run in runs.items():
            with self.subTest(case_id):
                self.assertIn(f'id = "{case_id}";', run.mtg)
                self.assertEqual(run.check, classes.template_text(index[run.pair.host.case_id])[1])
                self.assertEqual(run.directory, mutation.COMPATIBILITIES if run.must_pass else mutation.MUTANTS)
                # Nothing but the subject's definition and the header changes.
                original = classes.template_text(index[run.pair.host.case_id])[0]
                self.assertEqual(run.mtg[run.mtg.index('\nstate {'):], original[original.index('\nstate {'):])
        flyer = runs['foundation.class_compatibility.flying_rejects_ground_blocker_with_activated_pump'].mtg
        self.assertRegex(flyer, r'keyword flying;\s+activated self_pump_until_end_of_turn 1 1 \{')
        mutant = runs['foundation.class_mutation.flying_rejects_ground_blocker_without_flying_with_activated_pump'].mtg
        self.assertNotIn('keyword flying', mutant)
        self.assertIn('activated self_pump_until_end_of_turn 1 1', mutant)

    def test_the_guest_follows_the_hosts_own_ability(self) -> None:
        runs = self.pair_cases('Flying\n' + PUMP_TEXT, ['Flying'])
        pumped = runs['foundation.class_compatibility.self_pump_activation_changes_printed_stats_with_flying'].mtg
        definition = pumped[pumped.index('card @pumper {'):pumped.index('\n  }', pumped.index('card @pumper {'))]
        self.assertLess(definition.index('activated self_pump_until_end_of_turn'), definition.index('keyword flying;'))
        # The keyword appended to a keyword subject keeps the host's own keyword where it was.
        text = classes.template_text(classes.foundation_cases(ROOT)[FLYING])[0]
        added = mutation.with_keyword(text, 'flyer', 'vigilance', 'foundation.class_compatibility.x')
        self.assertRegex(added, r'abilities \{\s+keyword flying;\s+keyword vigilance;\s+\}')

    def test_a_shape_guest_is_its_effect_templates_statement(self) -> None:
        index = classes.foundation_cases(ROOT)
        self.assertEqual(mutation.ability_statement(classes.template_text(index[GAIN])[0], 'source', 'source_enters effect gain_life'),
                         'trigger source_enters effect gain_life source_controller 2;')
        statement = mutation.ability_statement(classes.template_text(index[PUMP])[0], 'pumper', 'self_pump_until_end_of_turn')
        self.assertTrue(statement.startswith('activated self_pump_until_end_of_turn 1 1 {'), statement)
        self.assertTrue(statement.rstrip().endswith('}'), statement)
        with self.assertRaisesRegex(ValueError, 'already prints'):
            mutation.with_ability(classes.template_text(index[PUMP])[0], 'pumper', 'self_pump_until_end_of_turn', statement,
                                  'foundation.class_compatibility.x', 'activated-pump')

    def test_reach_with_a_flying_guest_is_a_pair_whose_mutant_keeps_the_block(self) -> None:
        """Stage A check 8: the hand-written exclusion is what execution finds; the engine run is
        `card_class_cases.py mutations reach --pair reach:flying`."""
        (pair,) = mutation.named_pairs(None, 'reach', 'flying')
        runs = mutation.pair_cases(ROOT, [pair])
        mutant = runs[pair.mutant_id()].mtg
        reacher = mutant[mutant.index('card @reacher {'):mutant.index('\n  }', mutant.index('card @reacher {'))]
        self.assertIn('keyword flying;', reacher)
        self.assertNotIn('reach', reacher.replace('@reacher', ''))
        self.assertEqual(pair.mutant_id(), 'foundation.class_mutation.reach_blocks_flying_without_reach_with_flying')
        self.assertIn('flying', proven_features.substitutable()['reach'][0].contract.excluded_keywords)

    def test_a_host_that_already_prints_the_keyword_guest_runs_as_written(self) -> None:
        wall = mutation.Template('flying', 'foundation.combat.flying_defender_blocks_flying', 'blocker')
        runs = mutation.pair_cases(ROOT, [mutation.Pair(wall, 'defender')])
        passing, composed = sorted(runs.values(), key=lambda run: not run.must_pass)
        original = classes.template_text(classes.foundation_cases(ROOT)[wall.case_id])[0]
        self.assertEqual(passing.mtg, classes.header(original, 'id', json.dumps(passing.pair.case_id())))
        self.assertIn('keyword defender', composed.mtg)
        self.assertNotIn('keyword flying', composed.mtg[composed.mtg.index('card @blocker'):])

    def test_a_pair_holds_when_it_passes_and_its_mutant_fails_in_play(self) -> None:
        runs = self.pair_cases('Flying\n' + PUMP_TEXT, ['Flying'])
        passing = next(run for run in runs.values() if run.must_pass)
        composed = next(run for run in runs.values() if not run.must_pass)
        passed = {'passed': True, 'result_code': 0, 'failures': []}
        self.assertIsNone(mutation.pair_verdict(passing, passed))
        self.assertIn('expected legal', mutation.pair_verdict(passing, {'passed': False, 'result_code': 0,
                                                                         'failures': ['expected legal']}))
        self.assertIn('still passes', mutation.pair_verdict(composed, passed))
        for code, holds in ((0, True), (1, True), (2, True), (3, False)):
            verdict = mutation.pair_verdict(composed, {'passed': False, 'result_code': code, 'failures': ['x']})
            self.assertEqual(verdict is None, holds, code)

    def test_execution_writes_both_runs_and_names_a_failure(self) -> None:
        found = classes.coverage(creature('Flying\n' + PUMP_TEXT, ['Flying']))
        runs = mutation.pair_cases(ROOT, found.pairs)
        written = {}

        def run(command, **kwargs):
            if 'prepare-compliance-corpus.py' in str(command[1]):
                (Path(command[command.index('--output-root') + 1]) / 'compliance').mkdir(parents=True)
                return subprocess.CompletedProcess(command, 0)
            corpus = Path(command[command.index('--root') + 1])
            for case in runs.values():
                written[case.stem] = (corpus / case.directory / f'{case.stem}.mtg').is_file()
            rows = [{'id': case_id, 'passed': case.must_pass, 'result_code': 1, 'failures': []}
                    for case_id, case in runs.items()]
            rows[0] = {**rows[0], 'passed': not runs[rows[0]['id']].must_pass, 'failures': ['$pumper.power']}
            Path(command[command.index('--json-report') + 1]).write_text(json.dumps({'cases': rows}))
            return subprocess.CompletedProcess(command, 1)
        with patch.object(mutation.subprocess, 'run', side_effect=run):
            verdicts = mutation.execute(ROOT, Path('/adapter'), [], pairs=found.pairs)
        self.assertTrue(all(written.values()), written)
        self.assertEqual(len(verdicts['pairs']), 4)
        problems = mutation.problems(verdicts)
        self.assertEqual(len(problems), 1)
        self.assertRegex(problems[0], r'^pair foundation\.\S+ (with|without its own unit, with) \S+ on its subject')


class AdmissionTests(unittest.TestCase):
    def test_a_failed_pair_refuses_its_card_alone(self) -> None:
        composed = creature('Flying\n' + PUMP_TEXT, ['Flying'], name='Composed Drake', oracle_id='composed')
        plain = creature('Flying', ['Flying'], name='Plain Drake', oracle_id='plain')
        pairs = {case_id: run for case_id, run in mutation.pair_cases(ROOT, classes.coverage(composed).pairs).items()}
        failing = next(case_id for case_id, run in pairs.items() if not run.must_pass)
        calls = []

        def execute(root, case_ids, pairs):
            calls.append((set(case_ids), set(pairs)))
            return foundation_proof.ProofRun(root, {}, None, None, frozenset(case_ids) | (set(pairs) - {failing}),
                                             frozenset({failing}), frozenset(), {failing: 'the composed mutant still passes'})
        with patch.object(classes.release_binding, 'source', return_value={'commit': 'base'}), \
                patch.object(classes, 'compiled_coverage', return_value={'composed': True, 'plain': True}), \
                patch.object(foundation_proof, 'execute', side_effect=execute), \
                patch.object(foundation_proof.ProofRun, 'admit', lambda run, requirements: {
                    key: set(cases) <= run.passed for key, cases in requirements.items()}):
            decisions = classes.admission(ROOT, [composed, plain])
        self.assertEqual(decisions, {'composed': False, 'plain': True})
        (committed, synthesized), = calls
        self.assertEqual(synthesized, set(pairs))
        self.assertIn(FLYING, committed)
        self.assertIn(PUMP, committed)
        self.assertFalse(committed & synthesized)

    def test_pair_runs_share_the_foundation_corpus_and_invocation(self) -> None:
        pairs = mutation.pair_cases(ROOT, classes.coverage(creature('Flying\n' + PUMP_TEXT, ['Flying'])).pairs)
        passing = next(case_id for case_id, run in pairs.items() if run.must_pass)
        with tempfile.TemporaryDirectory() as directory:
            corpus = Path(directory) / 'compliance'
            corpus.mkdir()
            rows = {case_id: {'id': case_id, 'passed': run.must_pass, 'result_code': 1, 'failures': []}
                    for case_id, run in pairs.items()}
            rows[passing] = {**rows[passing], 'passed': False, 'failures': ['$flyer expected']}
            rows[FLYING] = {'id': FLYING, 'passed': True, 'result_code': 0, 'failures': []}

            def cases(root, adapter, selected, corpus_root, results=None):
                self.assertEqual(set(selected), {FLYING, *pairs})
                for run in pairs.values():
                    self.assertTrue((corpus_root / run.directory / f'{run.stem}.check').is_file())
                results.update(rows)
                return frozenset(case for case, row in rows.items() if row['passed'])
            with patch.object(foundation_proof, '_prepare_corpus', return_value=corpus), \
                    patch.object(foundation_proof.Corpus, 'load'), \
                    patch.object(foundation_proof, '_available', return_value=frozenset({FLYING})), \
                    patch.object(foundation_proof, '_build_adapter', return_value=Path('/adapter')), \
                    patch.object(foundation_proof, '_adapter_hash', return_value='hash'), \
                    patch.object(foundation_proof.binding, 'source', return_value={'commit': 'base'}), \
                    patch.object(foundation_proof, '_execute_cases', side_effect=cases):
                run = foundation_proof.execute(ROOT, {FLYING}, pairs)
        self.assertEqual(run.passed, frozenset({FLYING, *pairs}) - {passing})
        self.assertEqual(set(run.problems), {passing})
        self.assertEqual(run.admit({'card': (FLYING, *pairs)}), {'card': False})
        with self.assertRaisesRegex(ValueError, 'pair run cannot also be'):
            foundation_proof.execute(ROOT, {passing}, pairs)


class RegistryTests(unittest.TestCase):
    def entry(self, **contract) -> dict:
        return {'name': 'activated-pump', 'description': 'pump', 'template': 'shape', 'shape': 'activated-pump',
                'proof': ['foundation.a'], 'substitutable': True, 'subject': 'pumper',
                'subject_contract': {'role': 'source', **contract}}

    def test_composition_and_excluded_shapes_are_validated(self) -> None:
        (row,) = proven_features.entry_templates(self.entry(composition='executed', excluded_shapes=['enters-draw']))
        self.assertTrue(row.composes)
        self.assertEqual(row.contract.excluded_shapes, frozenset({'enters-draw'}))
        self.assertFalse(proven_features.entry_templates(self.entry())[0].composes)
        for contract in ({'composition': 'declared'}, {'composition': True},
                         {'excluded_shapes': ['enters-draw']},
                         {'composition': 'executed', 'excluded_shapes': 'enters-draw'},
                         {'composition': 'executed', 'excluded_shapes': ['Enters Draw']},
                         {'composition': 'executed', 'excluded_shapes': ['enters-draw', 'enters-draw']},
                         {'composition': 'executed', 'excluded_shapes': ['activated-pump']}):
            with self.subTest(contract=contract), self.assertRaises(ValueError):
                proven_features.entry_templates(self.entry(**contract))

    def test_a_creature_shape_registers_composing_and_other_kinds_need_not(self) -> None:
        """Stage B: a foundation that proves a shape a creature prints opts its rows in with the registration,
        so its composed cards are covered the moment it lands."""
        draw = {'name': 'enters-draw', 'description': 'draw', 'template': 'shape', 'shape': 'enters-draw',
                'proof': [DRAW], 'substitutable': True, 'subject': 'subject',
                'subject_contract': {'role': 'source', 'compatible_keywords': []}}
        with self.assertRaisesRegex(ValueError, 'declare "composition": "executed" .* of enters-draw'):
            foundation_template.required([draw], ['enters-draw'])
        # A review recorded before the rule is repeated without it; the handoff holds the proposal to it.
        self.assertEqual(foundation_template.required([draw], ['enters-draw'], composition=False),
                         {'enters-draw': [DRAW]})
        damage = {**draw, 'name': 'enters-damage', 'shape': 'enters-damage', 'variant': 'any_target',
                  'proof': [DAMAGE, DAMAGE_CREATURE], 'subject': 'damager', 'subject_contract': {'role': 'source', 'composition': 'executed'},
                  'alternatives': [{'case': DAMAGE_CREATURE, 'subject': 'damager', 'variant': 'target_creature',
                                    'subject_contract': {'role': 'source', 'compatible_keywords': []}}]}
        with self.assertRaisesRegex(ValueError, 'of enters-damage'):
            foundation_template.required([damage], ['enters-damage'])
        damage['alternatives'][0]['subject_contract']['composition'] = 'executed'
        self.assertEqual(foundation_template.required([damage], ['enters-damage']),
                         {'enters-damage': [DAMAGE, DAMAGE_CREATURE]})
        # The composed class reads creatures only, so a spell's or a land's shape stays whole-text.
        bolt = {**draw, 'name': 'spell-damage-any-target', 'shape': 'spell-damage-any-target'}
        self.assertEqual(foundation_template.required([bolt], ['spell-damage-any-target']),
                         {'spell-damage-any-target': [DRAW]})
        self.assertTrue(foundation_template.composed_shape('dies-draw'))
        self.assertFalse(foundation_template.composed_shape('land-enters-tapped'))
        self.assertFalse(foundation_template.composed_shape(None))

    def test_a_shape_foundations_contract_asks_for_composition_and_its_pairs(self) -> None:
        import card_agent_contract as contract
        import card_agent_optimistic_capability as capability
        card = creature('When this creature dies, draw a card.', name='Test Diviner')
        packet = capability.coordinator.card_packet('XXX', {'blockers': []}, card)
        spec = contract.parse_job(capability.foundation_packet('a' * 40, [packet], ['dies-draw']))['contract_spec']
        self.assertIn('"composition": "executed"', spec)
        self.assertIn('each pair the pending composed cards need', spec)
        self.assertIn('excluded_shapes', spec)

    def test_a_composing_shape_row_is_checked_by_its_pairs_and_a_keyword_row_by_its_list(self) -> None:
        shape = {**self.entry(composition='executed'), 'name': 'activated-pump'}
        self.assertEqual(foundation_template.required([shape], ['activated-pump']),
                         {'activated-pump': ['foundation.a']})
        keyword = {'name': 'trample', 'description': 'trample', 'template': 'keyword', 'keywords': ['Trample'],
                   'proof': ['foundation.b'], 'substitutable': True, 'subject': 'tramper',
                   'subject_contract': {'role': 'attacker', 'composition': 'executed'}}
        with self.assertRaisesRegex(ValueError, 'add a class template for trample'):
            foundation_template.required([keyword], ['trample'])


class TriggerTests(unittest.TestCase):
    """Stage B: the proven trigger shapes compose like any other unit."""

    def test_a_keyword_beside_an_entry_draw_is_composed(self) -> None:
        found = classes.coverage(creature('Flying\n' + DRAW_TEXT, ['Flying']))
        self.assertEqual(found.kind, 'composed')
        self.assertEqual(found.templates, (('flying', FLYING, 'flyer'), ('enters-draw', DRAW, 'subject')))
        (unit,) = found.units
        self.assertEqual((unit.match.shape.name, unit.position, unit.case_ids), ('enters-draw', 2, (DRAW,)))
        self.assertEqual({(pair.host.case_id, pair.guest) for pair in found.pairs},
                         {(FLYING, 'enters-draw'), (DRAW, 'flying')})
        guest = next(pair for pair in found.pairs if pair.guest == 'enters-draw').guest_template
        self.assertEqual((guest.case_id, guest.subject, guest.ability), (DRAW, 'subject', 'source_enters draw_cards'))
        self.assertEqual(classes.compiled_units(found),
                         [{'index': 2, 'shape': 'enters-draw', 'parameters': {'count': 1}}])

    def test_an_entry_damage_unit_hosts_and_joins_by_its_recipients_row(self) -> None:
        found = classes.coverage(creature('Flying\n' + DAMAGE_TEXT + '\n{R}: This creature gets +1/+0 until end of turn.',
                                          ['Flying']))
        self.assertEqual([suffix for suffix, _, _ in found.templates], ['flying', 'enters-damage', 'activated-pump'])
        self.assertEqual([(unit.match.shape.name, unit.position) for unit in found.units],
                         [('enters-damage', 2), ('activated-pump', 3)])
        self.assertEqual(sorted(pair.case_id() for pair in found.pairs), sorted([
            'foundation.class_compatibility.flying_rejects_ground_blocker_with_enters_damage_any_target',
            'foundation.class_compatibility.flying_rejects_ground_blocker_with_activated_pump',
            'foundation.class_compatibility.enters_damage_any_target_with_flying',
            'foundation.class_compatibility.enters_damage_any_target_with_activated_pump',
            'foundation.class_compatibility.self_pump_activation_changes_printed_stats_with_flying',
            'foundation.class_compatibility.self_pump_activation_changes_printed_stats_with_enters_damage_any_target']))
        # Each recipient's guest statement is its own row's: a creature target is not any target.
        for text, case_id, token in (('it deals 2 damage to target creature.', DAMAGE_CREATURE,
                                      'enters_damage_target_creature'),
                                     ('it deals 1 damage to you.', DAMAGE_YOU, 'enters_damage_you')):
            with self.subTest(case_id=case_id):
                composed = classes.coverage(creature('Flying\nWhen this creature enters, ' + text, ['Flying']))
                self.assertEqual(composed.units[0].case_ids, (case_id,))
                pair = next(pair for pair in composed.pairs if pair.host.case_id == FLYING)
                self.assertEqual((pair.guest_template.case_id, pair.token()), (case_id, token))

    def test_a_trigger_units_case_casts_the_real_card_and_moves_only_its_number(self) -> None:
        drake = creature('Flying\n' + DRAW_TEXT, ['Flying'], mana_cost='{3}{U}')
        _, mtg, check = classes.cases(ROOT, 'XXX', drake)['set.XXX.test-drake.enters-draw']
        self.assertIn('mana A = { blue: 1, colorless: 3 };', mtg)
        self.assertNotIn('ability printed', mtg)
        self.assertEqual(check, classes.template_text(classes.foundation_cases(ROOT)[DRAW])[1])
        dragon = creature('Flying\n' + DAMAGE_TEXT, ['Flying'], mana_cost='{4}{R}{R}')
        _, mtg, check = classes.cases(ROOT, 'XXX', dragon)['set.XXX.test-drake.enters-damage']
        self.assertIn('mana A = { red: 2, colorless: 4 };', mtg)
        self.assertIn('A choose for $damager choice 0 = B;', mtg)
        self.assertIn('B.life = 17;', check)

    def test_a_trigger_pair_appends_its_statement_and_its_mutant_loses_the_trigger(self) -> None:
        runs = mutation.pair_cases(ROOT, classes.coverage(creature('Flying\n' + DRAW_TEXT, ['Flying'])).pairs)
        passing = runs['foundation.class_compatibility.flying_rejects_ground_blocker_with_enters_draw'].mtg
        self.assertRegex(passing, r'keyword flying;\s+trigger source_enters draw_cards 1;\s+\}')
        composed = runs['foundation.class_mutation.enters_draw_creature_without_source_enters_draw_cards'
                        '_with_flying'].mtg
        subject = composed[composed.index('card @subject {'):composed.index('\n  }', composed.index('card @subject {'))]
        self.assertIn('keyword flying;', subject)
        self.assertNotIn('draw_cards', subject)
        self.assertEqual(runs['foundation.class_compatibility.enters_draw_creature_with_flying'].check,
                         classes.template_text(classes.foundation_cases(ROOT)[DRAW])[1])

    def test_two_triggers_on_one_event_have_no_pair(self) -> None:
        self.assertIsNone(classes.coverage(creature(DRAW_TEXT + '\n' + DAMAGE_TEXT)))
        with self.assertRaisesRegex(ValueError, 'trigger on one event'):
            mutation.named_pairs(None, 'enters-draw', 'enters-damage')
        (pair,) = mutation.named_pairs(None, 'enters-draw', 'activated-pump')
        gain = mutation.Template('enters-gain-life', GAIN, 'source', 'source_enters effect gain_life')
        with self.assertRaisesRegex(ValueError, 'two triggers on one event'):
            mutation.pair_cases(ROOT, [mutation.Pair(pair.host, 'enters-gain-life', gain)])
        self.assertTrue(mutation.one_event('enters-draw', 'enters-damage'))
        self.assertFalse(mutation.one_event('enters-draw', 'dies-draw'))
        self.assertFalse(mutation.one_event('flying', 'enters-draw'))

    def test_near_misses_stay_outside_the_class(self) -> None:
        for reason, card in {
                'a keyword without a template': creature('Cumulative upkeep {2}\n' + DRAW_TEXT, ['Cumulative upkeep']),
                'a second sentence': creature('Flying\nWhen this creature enters, draw a card. Then discard a card.',
                                              ['Flying']),
                'another creature dies beside it': creature(DAMAGE_TEXT + '\nWhen another creature dies, draw a card.'),
                'a recipient no row serves': creature('Flying\nWhen this creature enters, it deals 2 damage to each '
                                                      'opponent.', ['Flying'])}.items():
            with self.subTest(reason):
                self.assertIsNone(classes.coverage(card))


class FoundationTests(unittest.TestCase):
    def test_the_exit_check_runs_the_pairs_touching_its_families(self) -> None:
        drake = classes.coverage(creature('Flying\n' + PUMP_TEXT, ['Flying']))
        healer = classes.coverage(creature('Vigilance\nWhen this creature enters, you gain 2 life.', ['Vigilance']))
        pairs = foundation_template.family_pairs([drake, healer], {'activated-pump'})
        self.assertEqual({(pair.host.case_id, pair.guest) for pair in pairs},
                         {(FLYING, 'activated-pump'), (PUMP, 'flying')})
        both = foundation_template.family_pairs([drake, healer, drake], {'flying', 'enters-gain-life'})
        self.assertEqual(len(both), 4)

    def test_the_opt_out_weighing_counts_composed_cards(self) -> None:
        self.assertEqual(opt_out.coverable(creature('Flying\n' + PUMP_TEXT, ['Flying'])), 'composed')
        self.assertEqual(opt_out.coverable(creature('Shadow\nWhen this creature dies, draw a card.', ['Shadow'])),
                         'composed')
        self.assertIsNone(opt_out.coverable(creature('Shadow\n{T}: Draw a card.', ['Shadow'])))
        self.assertIsNone(opt_out.coverable(creature('Shadow, flying\n' + PUMP_TEXT, ['Shadow'])))
        self.assertIn('composed of keywords and shapes',
                      opt_out.describe('x', {'cards': 3, 'coverable': 2, 'kinds': {'composed': 2}, 'sample': ['a']}))

    def test_paragraphs_are_the_compilers_clauses(self) -> None:
        card = creature('Flying (This creature can\'t be blocked except by creatures with flying or reach.)\n\n'
                        '(Reminder.)\n' + PUMP_TEXT, ['Flying'])
        self.assertEqual(shapes.paragraphs(card), ['Flying', '{1}{R}: ~ gets +2/+0 until end of turn.'])


if __name__ == '__main__':
    unittest.main()
