from __future__ import annotations
import copy
import json
from pathlib import Path
import sys
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_evidence
import card_evidence_v1 as v1

FIRST = '00000000-0000-4000-8000-000000000001'
SECOND = '00000000-0000-4000-8000-000000000002'
THIRD = '00000000-0000-4000-8000-000000000003'


def document(identities=(FIRST, SECOND)):
    return {
        'version': 1, 'game': 'magic', 'base_ruleset_hash': '0' * 64,
        'cards': [{'oracle_id': identity, 'structured_import_hash': '1' * 64,
                   'catalog_hash': '2' * 64, 'semantic_catalog_hash': '4' * 64, 'ruleset_hash': '3' * 64} for identity in identities],
        'syntax': {
            'registrations': [{'id': 'fixture', 'mechanic': 'mechanic', 'fixtures': ['fixture.json']}],
            'uses': [{'subject': {'oracle_id': identity, 'binding': {
                'kind': 'ability', 'definition': index, 'face_index': 0, 'ordinal': 0,
                'clause_index': None, 'syntax_form': 'leaf', 'mechanic_id': 'mechanic', 'occurrence': 0}},
                'syntax': 'fixture', 'carrier_hash': '2' * 64, 'location': 'body',
                'span': {'start': 0, 'end': 2, 'text': 'λ'}}
                for identity in identities for index in (0, 1)]}}


def parse(doc):
    return card_evidence.parse_text(json.dumps(doc), 'fixture')


class EvidenceV1Tests(unittest.TestCase):
    def test_canonical_round_trip_and_detached_row_cache_preserve_profile(self):
        original = document()
        canonical = card_evidence.assemble_bytes(parse(original))
        original['cards'].reverse()
        original['syntax']['uses'].reverse()
        self.assertEqual(card_evidence.assemble_bytes(parse(original)), canonical)
        rows = parse(original)[FIRST]
        restored = card_evidence.parse_lines(rows, 'cached selected card')
        self.assertEqual(set(restored), {FIRST})
        self.assertEqual(len(card_evidence.evidence_keys(rows, 'selected', FIRST)), 4)
        self.assertEqual(card_evidence.parse_text(card_evidence.assemble_bytes(restored).decode(), 'round trip'), restored)
        empty = card_evidence.parse_text(card_evidence.empty_like(canonical.decode()).decode(), 'empty')
        self.assertEqual(empty, {})
        self.assertEqual(empty.profile, restored.profile)

    def test_a_new_syntax_registration_moves_the_profile_when_only_assigned_cards_change(self):
        """corpus-fnd-889e9f0d (2026-10-12) registered new syntax; every selected update refused the new profile."""
        import tempfile
        current = document()
        fresh = copy.deepcopy(current)
        fresh['syntax']['registrations'].append({'id': 'commander', 'mechanic': 'commander', 'fixtures': ['c.json']})
        fresh['cards'][0]['structured_import_hash'] = 'a' * 64
        with tempfile.TemporaryDirectory() as directory:
            aggregate, generated = Path(directory) / 'set.evidence', Path(directory) / 'fresh.evidence'
            aggregate.write_bytes(card_evidence.assemble_bytes(parse(current)))
            generated.write_bytes(card_evidence.assemble_bytes(parse(fresh)))
            card_evidence.update_selected(generated, [FIRST], aggregate)
            self.assertEqual(aggregate.read_bytes(), generated.read_bytes())
            # An unassigned card whose evidence also moved is still refused, profile change or not.
            drifted = copy.deepcopy(fresh)
            drifted['syntax']['registrations'].append({'id': 'other', 'mechanic': 'other', 'fixtures': ['o.json']})
            drifted['cards'][1]['structured_import_hash'] = 'b' * 64
            generated.write_bytes(card_evidence.assemble_bytes(parse(drifted)))
            with self.assertRaisesRegex(ValueError, 'unassigned'):
                card_evidence.update_selected(generated, [FIRST], aggregate)

    def test_a_packet_on_an_older_profile_merges_under_mains_profile(self):
        """Batch f83cccd7 (2026-10-23): main registered prowl after the packet's base; every carry refused."""
        base = document((SECOND,))
        main = document((SECOND, THIRD))
        main['syntax']['registrations'].append({'id': 'prowl', 'mechanic': 'prowl', 'fixtures': ['p.json']})
        packet = document((FIRST, SECOND))
        current, parent, incoming = map(parse, (main, base, packet))
        self.assertNotEqual(current.profile, parent.profile)
        merged = card_evidence.merge_selected(current, parent, incoming, [FIRST])
        restored = card_evidence.parse_text(card_evidence.assemble_bytes(merged).decode(), 'merged')
        self.assertEqual(restored.profile, current.profile)
        self.assertEqual(sorted(restored), [FIRST, SECOND, THIRD])
        self.assertEqual((restored[SECOND], restored[THIRD]), (current[SECOND], current[THIRD]))
        self.assertEqual(card_evidence.profile_body(restored[FIRST]), card_evidence.profile_body(incoming[FIRST]))
        # The packet still may not change an unassigned card's evidence.
        drifted = copy.deepcopy(packet)
        drifted['cards'][1]['structured_import_hash'] = 'b' * 64
        with self.assertRaisesRegex(ValueError, 'unassigned'):
            card_evidence.merge_selected(current, parent, parse(drifted), [FIRST])
        # A packet that moved the profile itself is not rebased.
        registered = copy.deepcopy(packet)
        registered['syntax']['registrations'].append({'id': 'other', 'mechanic': 'other', 'fixtures': ['o.json']})
        with self.assertRaisesRegex(ValueError, 'profile changed'):
            card_evidence.merge_selected(current, parent, parse(registered), [FIRST])
        # A main that dropped or renamed one of the packet's registrations is not rebased onto.
        renamed = copy.deepcopy(main)
        renamed['syntax']['registrations'][0]['id'] = 'renamed'
        for use in renamed['syntax']['uses']:
            use['syntax'] = 'renamed'
        with self.assertRaisesRegex(ValueError, 'profile changed'):
            card_evidence.merge_selected(parse(renamed), parent, incoming, [FIRST])
        # Nor is a main whose base ruleset moved.
        moved = copy.deepcopy(main)
        moved['base_ruleset_hash'] = 'c' * 64
        with self.assertRaisesRegex(ValueError, 'profile changed'):
            card_evidence.merge_selected(parse(moved), parent, incoming, [FIRST])

    def test_disjoint_selected_promotions_commute_without_changing_unassigned_cards(self):
        base = document()
        left, right = copy.deepcopy(base), copy.deepcopy(base)
        left['cards'][0]['structured_import_hash'] = 'a' * 64
        right['cards'][1]['structured_import_hash'] = 'b' * 64
        base, left, right = map(parse, (base, left, right))
        forward = card_evidence.merge_selected(base, base, left, [FIRST])
        forward = card_evidence.merge_selected(forward, base, right, [SECOND])
        reverse = card_evidence.merge_selected(base, base, right, [SECOND])
        reverse = card_evidence.merge_selected(reverse, base, left, [FIRST])
        self.assertEqual(card_evidence.assemble_bytes(forward), card_evidence.assemble_bytes(reverse))
        self.assertEqual(forward[FIRST], left[FIRST])
        self.assertEqual(forward[SECOND], right[SECOND])
        with self.assertRaises(ValueError):
            card_evidence.merge_selected(base, base, left, [SECOND])

    def test_three_way_merges_whole_card_proofs_and_refuses_profile_drift(self):
        base = document()
        left, right = copy.deepcopy(base), copy.deepcopy(base)
        left['cards'][0]['structured_import_hash'] = 'a' * 64
        right['cards'][1]['structured_import_hash'] = 'b' * 64
        encoded = [card_evidence.assemble_bytes(parse(d)).decode() for d in (left, base, right)]
        merged, count = card_evidence.merge_rows(*encoded, 'fixture')
        self.assertEqual(count, 1)
        self.assertEqual(merged[FIRST], parse(left)[FIRST])
        self.assertEqual(merged[SECOND], parse(right)[SECOND])
        conflict = copy.deepcopy(base)
        conflict['cards'][0]['structured_import_hash'] = 'c' * 64
        with self.assertRaises(ValueError):
            card_evidence.merge_rows(encoded[0], encoded[1], json.dumps(conflict), 'fixture')
        changed = copy.deepcopy(base)
        changed['syntax']['registrations'][0]['fixtures'] = ['new.fixture']
        with self.assertRaisesRegex(ValueError, 'profile changed'):
            card_evidence.merge_selected(parse(base), parse(base), parse(changed), [FIRST])
        with self.assertRaisesRegex(ValueError, 'mixed evidence versions'):
            card_evidence.merge_selected(parse(base), {FIRST: ['legacy']}, parse(base), [FIRST])

    def test_publication_compares_rules_while_preserving_printing_specific_proofs(self):
        left = document((FIRST,))
        right = copy.deepcopy(left)
        right['cards'][0]['structured_import_hash'] = 'a' * 64
        right['cards'][0]['catalog_hash'] = 'b' * 64
        for use in right['syntax']['uses']:
            use['carrier_hash'] = 'b' * 64
        self.assertNotEqual(parse(left)[FIRST], parse(right)[FIRST])
        self.assertEqual(v1.semantic_evidence(parse(left)[FIRST]), v1.semantic_evidence(parse(right)[FIRST]))
        right['cards'][0]['semantic_catalog_hash'] = 'c' * 64
        self.assertNotEqual(v1.semantic_evidence(parse(left)[FIRST]), v1.semantic_evidence(parse(right)[FIRST]))

    def test_rejects_malformed_unknown_duplicate_and_foreign_proofs(self):
        for mutation in range(14):
            doc = document()
            if mutation == 0: doc['extra'] = True
            elif mutation == 1: doc['version'] = True
            elif mutation == 2: doc['game'] = 'other'
            elif mutation == 3: doc['cards'].append(doc['cards'][0])
            elif mutation == 4: doc['syntax']['uses'].append(doc['syntax']['uses'][0])
            elif mutation == 5: doc['cards'][0]['catalog_hash'] = 'not a hash'
            elif mutation == 6: doc['syntax']['uses'][0]['carrier_hash'] = '0' * 64
            elif mutation == 7: doc['syntax']['uses'][0]['syntax'] = 'foreign'
            elif mutation == 8: doc['syntax']['uses'][0]['subject']['binding']['kind'] = 'unknown'
            elif mutation == 9: doc['syntax']['uses'][0]['subject']['binding']['definition'] = True
            elif mutation == 10: doc['syntax']['uses'][0]['span']['end'] = 1
            elif mutation == 11: doc['syntax']['registrations'][0]['fixtures'] = []
            elif mutation == 12: doc['syntax']['uses'][0]['subject']['binding']['syntax_form'] = ''
            elif mutation == 13: doc['syntax']['uses'][0]['location'] = '\ud800'
            with self.subTest(mutation=mutation), self.assertRaises(ValueError):
                parse(doc)
        with self.assertRaises(ValueError):
            card_evidence.parse_text('{"version":1,"version":1}', 'duplicate fields')
        with self.assertRaises(ValueError):
            v1.parse_rows(parse(document())[FIRST][1:])


if __name__ == '__main__':
    unittest.main()
