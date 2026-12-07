import copy
from pathlib import Path
import sys
import unittest
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_card_embedding as embedding


def fixture():
    return {'case': 'compliance/cases/a.mtg', 'card': 'Old', 'cluster': 'Test',
            'ruleset_hash': '01' * 32, 'cardpack_hash': '02' * 32,
            'catalog_hash': '03' * 32, 'registry_hash': '04' * 32,
            'cards': [{'index': 0, 'oracle_id': 'old-oracle', 'original_set_codes': '[OldSet]', 'name': 0,
                       'layout': 'Normal', 'faces': [0], 'default_face': 0, 'color_identity': 'ColorSet(0)',
                       'color_identity_is_explicit': True, 'produced_mana': 'None', 'components': [],
                       'printing': 0, 'keywords': [], 'deck_restrictions': '{}', 'casting_restrictions': '{}',
                       'complete_debug': 'CardDefinition { id: 0, all_fields_retained: true }'}],
            'faces': [{'index': 0, 'card': 0, 'name': 0, 'mana_cost': 0, 'abilities': [0],
                       'complete_debug': 'FaceDefinition { id: 0, card: 0, all_fields_retained: true }'}],
            'abilities': [{'index': 0, 'owner': 'Face(0)', 'ordinal': 0, 'complete_debug': 'Complete ability'}],
            'tokens': [], 'costs': ['Complete cost'], 'programs': ['Complete program'], 'components': [],
            'printings': ['Complete printing'], 'registries': 'Complete registries', 'ruleset': 'Complete ruleset'}


def shifted():
    value = fixture()
    new = copy.deepcopy(value['cards'][0])
    new.update(oracle_id='new-oracle', name=1)
    value['cards'][0].update(index=1, faces=[1], default_face=1, complete_debug='Changed linked card indices')
    value['cards'].insert(0, new)
    new_face = copy.deepcopy(value['faces'][0])
    value['faces'][0].update(index=1, card=1, complete_debug='Changed linked face indices')
    value['faces'].insert(0, new_face)
    return value


class CardGraphEvidenceTests(unittest.TestCase):
    def test_identity_correspondence_cannot_authorize_payload_remapping(self):
        result = embedding.propose_identity_map(fixture(), shifted())
        self.assertEqual(result['kind'], 'unverified-card-identity-proposal')
        self.assertIs(result['payload_remapping_authorized'], False)
        self.assertEqual(result['proposals'][0]['old_card_definition_id'], 0)
        self.assertEqual(result['proposals'][0]['new_card_definition_id'], 1)
        self.assertFalse(result['proposals'][0]['complete_linked_face_bodies_equal'])
        self.assertIn('Complete typed normalization', result['missing'])

    def test_changed_indirect_program_body_is_visible_and_never_approved(self):
        source = shifted()
        source['programs'] = ['Different execution semantics']
        result = embedding.propose_identity_map(fixture(), source)
        self.assertFalse(result['linked_table_bytes_equal']['programs'])
        self.assertFalse(result['payload_remapping_authorized'])

    def test_changed_scalar_card_field_is_visible(self):
        source = shifted()
        source['cards'][1]['casting_restrictions'] = '{Changed}'
        result = embedding.propose_identity_map(fixture(), source)
        self.assertFalse(result['proposals'][0]['unlinked_card_fields_equal'])

    def test_missing_body_unknown_field_and_invalid_links_rejected(self):
        for mutate in (lambda v: v['cards'][0].update(new_field='unknown'),
                       lambda v: v['faces'][0].update(complete_debug=''),
                       lambda v: v['cards'][0].update(default_face=99),
                       lambda v: v['faces'][0].update(card=99),
                       lambda v: v['faces'][0].update(abilities=[99])):
            with self.subTest(mutate=mutate):
                value = fixture()
                mutate(value)
                with self.assertRaises(ValueError):
                    embedding.propose_identity_map(fixture(), value)

    def test_duplicate_or_removed_oracle_identity_rejected(self):
        source = shifted()
        source['cards'][0]['oracle_id'] = 'old-oracle'
        with self.assertRaisesRegex(ValueError, 'duplicate'):
            embedding.propose_identity_map(fixture(), source)
        source = fixture()
        source['cards'][0]['oracle_id'] = 'replacement'
        with self.assertRaisesRegex(ValueError, 'removed'):
            embedding.propose_identity_map(fixture(), source)


if __name__ == '__main__':
    unittest.main()
