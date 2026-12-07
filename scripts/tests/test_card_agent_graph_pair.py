import copy
import unittest
import card_agent_graph_pair as graph


def case(card_id=0, face_id=0):
    result = {'case': 'x', 'card': 'x', 'cluster': 'x', **{key: [] for key in graph.TABLES}}
    registries = []
    for domain in graph.REGISTRIES:
        registries.append(domain + ': SemanticRegistry { entries: [], by_external_id: {}, marker: Marker }')
    result['registries'] = 'SemanticRegistries { ' + ', '.join(registries) + ' }'
    result['cards'] = [{'complete_debug': 'CardDefinition { id: DenseId('+str(card_id)+'), oracle_id: "x", faces: [DenseId('+str(face_id)+')] }'}]
    result['faces'] = [{'complete_debug': 'FaceDefinition { id: DenseId('+str(face_id)+'), card: DenseId('+str(card_id)+'), value: 7 }'}]
    return result


class GraphPairTests(unittest.TestCase):
    def test_links_derive_mapping_without_numeric_offset_guess(self):
        old, new = case(), case(1, 1)
        new['cards'].insert(0, {'complete_debug': 'CardDefinition { id: DenseId(0), oracle_id: "new", faces: [] }'})
        new['faces'].insert(0, {'complete_debug': 'FaceDefinition { id: DenseId(0), card: DenseId(0), value: 9 }'})
        result = graph.pair_graphs(old, new)
        self.assertEqual(result['maps']['cards'], {0: 1})
        self.assertEqual(result['maps']['faces'], {0: 1})
        self.assertTrue(result['all_old_records_compared'])
        self.assertFalse(result['payload_remapping_authorized'])

    def test_programs_records_print_the_generic_struct_behind_the_alias(self):
        for name in ('Program', 'ProgramIr'):
            old, new = case(), case()
            for value in (old, new):
                value['programs'] = [{'complete_debug': name + ' { version: 1, operations: [Fail { code: 3 }] }'}]
            self.assertTrue(graph.pair_graphs(old, new)['all_old_records_compared'])
        old['programs'] = [{'complete_debug': 'ProgramDebug { version: 1, operations: [] }'}]
        with self.assertRaisesRegex(ValueError, 'unexpected typed record: Program/ProgramIr'):
            graph.pair_graphs(old, new)

    def test_non_id_changes_and_unknown_id_owners_fail(self):
        old = case()
        for change in ('value: 8', 'value: DenseId(0)'):
            new = copy.deepcopy(old)
            new['faces'][0]['complete_debug'] = new['faces'][0]['complete_debug'].replace('value: 7', change)
            with self.assertRaises(ValueError):
                graph.pair_graphs(old, new)
        old['faces'][0]['complete_debug'] = old['faces'][0]['complete_debug'].replace('value: 7', 'value: DenseId(0)')
        with self.assertRaisesRegex(ValueError, 'unclassified'):
            graph.pair_graphs(old, old)

    def test_inconsistent_owned_edges_fail(self):
        old, new = case(), case()
        new['faces'][0]['complete_debug'] = new['faces'][0]['complete_debug'].replace('card: DenseId(0)', 'card: DenseId(1)')
        with self.assertRaisesRegex(ValueError, 'inconsistent'):
            graph.pair_graphs(old, new)

    def test_unreferenced_record_does_not_gain_correspondence(self):
        old = case();old['programs'] = ['Program { value: 7 }', 'Program { value: 7 }']
        result = graph.pair_graphs(old, old)
        self.assertFalse(result['all_old_records_compared'])
        self.assertEqual(result['unreferenced_old_records'], {'programs': [0, 1]})

    def test_registry_lookup_and_descriptor_must_agree(self):
        old = case()
        registry = 'entries: [RegistryEntry { external_id: "A", schema_version: 1 }], by_external_id: {"A": DenseId(0)}'
        old['registries'] = old['registries'].replace('entries: [], by_external_id: {}', registry)
        graph.pair_graphs(old, old)
        for before, after in [('schema_version: 1', 'schema_version: 2'), ('"A": DenseId(0)', '"A": DenseId(1)')]:
            new = copy.deepcopy(old);new['registries'] = new['registries'].replace(before, after)
            with self.assertRaises(ValueError):
                graph.pair_graphs(old, new)

    def test_unprinted_linked_ability_uses_owner_ordinal(self):
        old, new = case(), case()
        body = 'AbilityDefinition { id: DenseId(0), owner: Face(DenseId(0)), ordinal: 2, flag: true }'
        old['abilities'] = [{'complete_debug': body}]
        new['abilities'] = [{'complete_debug': body.replace('DenseId(0), owner', 'DenseId(1), owner').replace('ordinal: 2', 'ordinal: 3')},
                            {'complete_debug': body.replace('DenseId(0), owner', 'DenseId(1), owner')}]
        # Index0 must identify itself even though it is newly added and unused.
        new['abilities'][0]['complete_debug'] = new['abilities'][0]['complete_debug'].replace('id: DenseId(1)', 'id: DenseId(0)')
        result = graph.pair_graphs(old, new)
        self.assertEqual(result['maps']['abilities'], {0: 1})
        new['abilities'][1]['complete_debug'] = new['abilities'][1]['complete_debug'].replace('flag: true', 'flag: false')
        with self.assertRaisesRegex(ValueError, 'non-ID'):
            graph.pair_graphs(old, new)

    def test_unique_exact_unused_body_is_compared(self):
        old = case();old['costs'] = ['ManaCostExpr { symbols: [] }']
        result = graph.pair_graphs(old, old)
        self.assertEqual(result['maps']['costs'], {0: 0})
        self.assertTrue(result['all_old_records_compared'])

    def test_ambiguous_unprinted_ability_fails(self):
        old, new = case(), case()
        body = 'AbilityDefinition { id: DenseId(0), owner: Face(DenseId(0)), ordinal: 2 }'
        old['abilities'] = [{'complete_debug': body}]
        new['abilities'] = [{'complete_debug': body}, {'complete_debug': body.replace('id: DenseId(0)', 'id: DenseId(1)')}]
        with self.assertRaisesRegex(ValueError, 'ambiguous'):
            graph.pair_graphs(old, new)

    def test_linked_program_body_is_not_replaced_by_id_match(self):
        old, new = case(), case()
        body = 'AbilityDefinition { id: DenseId(0), owner: Face(DenseId(0)), ordinal: 2, programs: AbilityPrograms { resolution: Some(DenseId(0)) } }'
        old['abilities'] = new['abilities'] = [{'complete_debug': body}]
        old['programs'] = ['Program { operations: [Return] }']
        new['programs'] = ['Program { operations: [Other] }']
        with self.assertRaisesRegex(ValueError, 'non-ID'):
            graph.pair_graphs(old, new)

    def test_table_positions_must_match_self_ids_even_in_equal_exports(self):
        old = case()
        old['cards'][0]['complete_debug'] = old['cards'][0]['complete_debug'].replace('id: DenseId(0)', 'id: DenseId(1)')
        with self.assertRaisesRegex(ValueError, 'self ID'):
            graph.pair_graphs(old, old)
