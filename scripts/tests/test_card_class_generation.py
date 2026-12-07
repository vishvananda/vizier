"""Generation inventories are bounded preparation, not write authority."""

import copy
import io
from pathlib import Path
import re
import tempfile
import unittest
from unittest.mock import patch

import card_class_admission as boundary
import card_class_cases as classes
import card_class_generation as generation

ROOT = Path(__file__).resolve().parents[2]
OID = 'aaaaaaaa-aaaa-aaaa-aaaa-aaaaaaaaaaaa'
OTHER = 'bbbbbbbb-bbbb-bbbb-bbbb-bbbbbbbbbbbb'
BASE = 'a' * 40
CARD = {'oracle_id': OID, 'set': 'TST', 'name': 'Test Drake', 'layout': 'normal',
        'type_line': 'Creature — Drake', 'power': '2', 'toughness': '4',
        'colors': ['U'], 'oracle_text': 'Flying', 'keywords': ['Flying']}
# A two-color tap land: its printed-face case is an instance, while the tap-mana-choice template has no
# placeholders yet, so that case is still a written file.
GATE = {'oracle_id': OTHER, 'set': 'TST', 'name': 'Test Gate', 'layout': 'normal', 'type_line': 'Land',
        'power': None, 'toughness': None, 'colors': [], 'oracle_text': '{T}: Add {W} or {U}.', 'keywords': []}


def inventory():
    return generation.render(ROOT, [CARD], {OID: True})


def file_inventory():
    return generation.render(ROOT, [GATE], {OTHER: True})


class GenerationTests(unittest.TestCase):
    def test_serve_rejects_oversized_response_before_emitting_it(self):
        class Input:
            buffer = io.BytesIO(b'{}')

        output = io.StringIO()
        with patch.object(boundary.sys, 'stdin', Input()), \
                patch.object(boundary.sys, 'stdout', output), \
                patch.object(boundary, 'reply', return_value={'large': 'x' * 100}), \
                patch.object(boundary, 'MAX_BYTES', 32), self.assertRaisesRegex(ValueError, 'response'):
            boundary.serve(ROOT)
        self.assertEqual(output.getvalue(), '')

    def test_render_reuses_all_template_cases_and_the_complete_proof_set(self):
        rendered = inventory()['TST'][OID]
        expected = classes.cases(ROOT, 'TST', CARD)
        self.assertEqual(rendered['case_ids'], sorted(expected))
        self.assertGreater(len(expected), 1)
        self.assertEqual(rendered['foundation_cases'], list(classes.proof_ids(classes.coverage(CARD))))
        # The flying template and the printed-face template run as instances; no file is written.
        self.assertEqual(rendered['instances'], classes.instances(ROOT, 'TST', CARD))
        self.assertEqual(sorted(rendered['instances']), ['set.TST.test-drake', 'set.TST.test-drake.flying'])
        self.assertEqual(rendered['files'], {})
        with_file = file_inventory()['TST'][OTHER]
        self.assertEqual(sorted(with_file['instances']), ['set.TST.test-gate'])
        self.assertEqual(sorted(with_file['files']), ['compliance/cases/sets/TST/test-gate.activated-tap-mana-choice.check',
                                                      'compliance/cases/sets/TST/test-gate.activated-tap-mana-choice.mtg'])
        for case_id, (stem, mtg, check) in expected.items():
            self.assertIn(f'id = "{case_id}";', mtg)
            if case_id in rendered['instances']:
                self.assertNotIn(f'compliance/cases/sets/TST/{stem}.mtg', rendered['files'])
                continue
            self.assertEqual(rendered['files'][f'compliance/cases/sets/TST/{stem}.mtg'], mtg)
            self.assertEqual(rendered['files'][f'compliance/cases/sets/TST/{stem}.check'], check)

    def test_a_template_case_is_an_instance_and_writes_no_file(self):
        exalted = {**CARD, 'oracle_id': OTHER, 'name': 'Test Squire', 'oracle_text': 'Exalted',
                   'keywords': ['Exalted']}
        rendered = generation.render(ROOT, [exalted], {OTHER: True})['TST'][OTHER]
        case_id = 'set.TST.test-squire.exalted'
        self.assertIn(case_id, rendered['case_ids'])
        self.assertEqual(rendered['instances'], {
            'set.TST.test-squire': {'template': 'foundation.characteristics.printed_face', 'bindings': {
                'card_types': '["Creature"]', 'colors': '[blue]', 'power': 2, 'subtypes': '["Drake"]',
                'supertypes': 'none', 'toughness': 4}},
            case_id: {'template': 'foundation.combat.exalted_strengthens_other_attacker', 'bindings': {}}})
        self.assertEqual(rendered['files'], {})
        generation.validate({'TST': {OTHER: rendered}}, [exalted], {OTHER: True})
        for change in ({'instances': {}}, {'instances': {'set.TST.other': rendered['instances'][case_id]}},
                       {'instances': {case_id: {'template': 'set.TST.x', 'bindings': {}}}},
                       {'instances': {case_id: {'template': rendered['instances'][case_id]['template'],
                                                'bindings': {'bonus': True}}}}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                generation.validate({'TST': {OTHER: {**rendered, **change}}}, [exalted], {OTHER: True})

    def test_an_instance_must_expand_to_its_derived_case(self):
        exalted = {**CARD, 'oracle_id': OTHER, 'name': 'Test Squire', 'oracle_text': 'Exalted',
                   'keywords': ['Exalted']}
        generated = classes.cases(ROOT, 'TST', exalted)
        stem, mtg, check = generated['set.TST.test-squire.exalted']
        generated['set.TST.test-squire.exalted'] = (stem, mtg, check + '$other.power = 99;\n')
        with self.assertRaisesRegex(ValueError, 'differs from its derived case'):
            classes.instances(ROOT, 'TST', exalted, generated)

    def test_render_never_writes_and_skips_unadmitted_cards(self):
        source = classes.cases(ROOT, 'TST', CARD)
        coverage = classes.coverage(CARD)
        denied = {**CARD, 'oracle_id': OTHER}
        with tempfile.TemporaryDirectory() as directory, \
                patch.object(classes, 'coverage', return_value=coverage), \
                patch.object(classes, 'cases', return_value=source) as render:
            root = Path(directory)
            result = generation.render(root, [CARD, denied], {OID: True, OTHER: False})
            self.assertEqual({code: set(rows) for code, rows in result.items()}, {'TST': {OID}})
            render.assert_called_once_with(root, 'TST', CARD, {})
            self.assertEqual(list(root.iterdir()), [])
        self.assertEqual(generation.render(ROOT, [denied], {OTHER: False}), {})

    def test_render_gives_each_printing_the_cases_of_its_own_set(self):
        reprint = {**CARD, 'set': 'ICE'}
        rendered = generation.render(ROOT, [CARD, reprint], {OID: True})
        self.assertEqual({code: set(rows) for code, rows in rendered.items()}, {'TST': {OID}, 'ICE': {OID}})
        self.assertEqual(rendered['TST'][OID], inventory()['TST'][OID])
        self.assertEqual(rendered['ICE'][OID]['set_code'], 'ICE')
        self.assertEqual(rendered['ICE'][OID]['case_ids'], sorted(classes.cases(ROOT, 'ICE', reprint)))
        self.assertTrue(all(path.startswith('compliance/cases/sets/ICE/') for path in rendered['ICE'][OID]['files']))
        self.assertEqual(rendered['ICE'][OID]['foundation_cases'], rendered['TST'][OID]['foundation_cases'])
        generation.validate(rendered, [CARD, reprint], {OID: True})
        with self.assertRaises(ValueError):
            generation.validate({'TST': rendered['TST']}, [CARD, reprint], {OID: True})

    def test_exact_admitted_membership_and_cross_card_path_ownership(self):
        valid = inventory()
        files = file_inventory()
        for generated, cards, decisions in (
                ({}, [CARD], {OID: True}), (valid, [CARD], {OID: False}),
                ({'TST': {**valid['TST'], OTHER: valid['TST'][OID]}}, [CARD], {OID: True}),
                ({'TST': {**files['TST'], OID: files['TST'][OTHER]}}, [GATE, {**GATE, 'oracle_id': OID}],
                 {OID: True, OTHER: True}),
                ({'ICE': valid['TST']}, [CARD], {OID: True}),
                ({'TST': [valid['TST'][OID]]}, [CARD], {OID: True})):
            with self.subTest(generated=generated.keys()), self.assertRaises(ValueError):
                generation.validate(generated, cards, decisions)

    def test_rejects_changed_headers_paths_shapes_and_missing_pairs(self):
        valid = file_inventory()
        mtg = next(path for path in valid['TST'][OTHER]['files'] if path.endswith('.mtg'))
        mutations = [
            lambda row: row.update(set_code='ICE'),
            lambda row: row.update(extra=True),
            lambda row: row.update(case_ids=[]),
            lambda row: row['case_ids'].append(row['case_ids'][0]),
            lambda row: row.update(case_ids=['set.TST.../escape']),
            lambda row: row.update(foundation_cases=[]),
            lambda row: row.update(foundation_cases=['set.TST.unproven']),
            lambda row: row.update(foundation_cases=[True]),
            lambda row: row['files'].pop(mtg),
            lambda row: row['files'].update({mtg: ''}),
            lambda row: row['files'].update({mtg: True}),
            lambda row: row['files'].update({mtg: 'id = "set.TST.wrong";\n'}),
            lambda row: row['files'].update({mtg: row['files'][mtg] + '\nid = "set.TST.extra";\n'}),
            lambda row: row['files'].update({'compliance/cases/sets/ICE/escape.check': 'legal;'}),
        ]
        for index, mutate in enumerate(mutations):
            changed = copy.deepcopy(valid)
            mutate(changed['TST'][OTHER])
            with self.subTest(index=index), self.assertRaises(ValueError):
                generation.validate(changed, [GATE], {OTHER: True})

    def test_bounds_apply_during_generation_and_to_received_inventory(self):
        for constant, render, valid, card, identity in (('MAX_CASES', inventory, inventory(), CARD, OID),
                                                        ('MAX_PROOFS', inventory, inventory(), CARD, OID),
                                                        ('MAX_TEXT_BYTES', file_inventory, file_inventory(), GATE, OTHER)):
            with self.subTest(constant=constant), patch.object(generation, constant, 0):
                with self.assertRaises(ValueError):
                    render()
                with self.assertRaises(ValueError):
                    generation.validate(valid, [card], {identity: True})

    def test_lost_coverage_fails_before_returning_an_inventory(self):
        for module, attribute, value in ((classes, 'coverage', None), (classes, 'cases', {})):
            with patch.object(module, attribute, return_value=value), self.assertRaises(ValueError):
                inventory()

    def test_a_card_whose_cases_fail_to_render_is_refused_only_in_the_sweep(self):
        broken = {**CARD, 'oracle_id': OTHER, 'name': 'Broken Drake'}
        reprint = {**broken, 'set': 'ICE'}
        real = classes.cases

        def cases(root, code, card, index=None):
            if card['oracle_id'] == OTHER and code == 'ICE':
                raise re.error('bad escape \\u')
            return real(root, code, card, index)
        cards = [CARD, broken, reprint]
        with patch.object(classes, 'cases', side_effect=cases):
            # A writer and a class packet's generation stop on it.
            with self.assertRaises(re.error):
                generation.render(ROOT, cards, {OID: True, OTHER: True})
            decisions = {OID: True, OTHER: True}
            with patch.object(generation.sys, 'stderr', io.StringIO()) as stderr:
                rendered = generation.render(ROOT, cards, decisions, refuse_invalid=True)
            # Every printing of the refused card leaves the inventory, the TST one rendered before ICE failed.
            self.assertEqual(rendered, inventory())
            self.assertEqual(decisions, {OID: True, OTHER: False})
            self.assertIn('class generation refused Broken Drake: bad escape', stderr.getvalue())

            request = boundary.request(BASE, cards, generate=True)
            with patch.object(boundary, 'pinned_cards'), \
                    patch.object(classes, 'admission', return_value={OID: True, OTHER: True}), \
                    patch.object(generation.sys, 'stderr', io.StringIO()):
                reply = boundary.reply(ROOT, request)
        self.assertEqual(boundary._decisions(reply, request)['decisions'], {OID: True, OTHER: False})
        self.assertEqual(reply['generated'], inventory())

    def test_generation_reply_requires_fresh_admission_and_exact_request_binding(self):
        request = boundary.request(BASE, [CARD], generate=True)
        with patch.object(boundary, 'pinned_cards') as pinned, \
                patch.object(classes, 'admission', return_value={OID: True}) as admit:
            reply = boundary.reply(ROOT, request)
        pinned.assert_called_once_with(ROOT, [CARD])
        admit.assert_called_once_with(ROOT, [CARD], expected_base=BASE, refuse_invalid=True)
        self.assertEqual(boundary._decisions(reply, request), reply)
        self.assertEqual(reply['generated'], inventory())
        changed = copy.deepcopy(request)
        changed['cards'][0]['power'] = '3'
        with self.assertRaises(ValueError):
            boundary._decisions(reply, changed)
        legacy = boundary.request(BASE, [CARD])
        with self.assertRaises(ValueError):
            boundary._decisions(reply, legacy)
        for field in ('generated', 'request_digest'):
            incomplete = {key: value for key, value in reply.items() if key != field}
            with self.assertRaises(ValueError):
                boundary._decisions(incomplete, request)


if __name__ == '__main__':
    unittest.main()
