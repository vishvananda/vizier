from pathlib import Path
import sys
import unittest
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_debug_graph as graph


class DebugGraphTests(unittest.TestCase):
    def test_preserves_complete_nested_field_values_and_erased_id_context(self):
        node = graph.parse('AbilityDefinition { id: DenseId(7), owner: Face(DenseId(2)), programs: AbilityPrograms { resolution: Some(DenseId(9)), continuous: [] } }')
        self.assertEqual(list(graph.dense_contexts(node)), [
            (('AbilityDefinition', 'id'), (), 7),
            (('AbilityDefinition', 'owner'), ('Face',), 2),
            (('AbilityPrograms', 'resolution'), ('Some',), 9)])
        self.assertNotEqual(node, graph.parse('AbilityDefinition { id: DenseId(7), owner: Face(DenseId(2)), programs: AbilityPrograms { resolution: Some(DenseId(8)), continuous: [] } }'))

    def test_strings_cannot_inject_graph_fields(self):
        node = graph.parse(r'Record { text: "} fake: DenseId(9) { \" \\ \u{1f600}", flag: true }')
        self.assertEqual(list(graph.dense_contexts(node)), [])
        self.assertEqual(node.items[0][1].name, '} fake: DenseId(9) { " \\ 😀')

    def test_maps_sets_and_exact_marker_are_distinct(self):
        self.assertNotEqual(graph.parse('{}'), graph.parse('[]'))
        self.assertEqual(graph.parse('{"a": DenseId(0)}').kind, 'map')
        self.assertEqual(graph.parse('{StaticAbility, ManaAbility}').kind, 'set')
        marker = graph.parse('PhantomData<fn() -> vizier_content_magic::model::CardNameKey>')
        self.assertEqual(marker.kind, 'marker')

    def test_unknown_erased_id_context_fails_closed(self):
        node = graph.parse('FaceDefinition { name: DenseId(3), unknown: Some(DenseId(4)) }')
        with self.assertRaisesRegex(ValueError, 'unknown'):
            graph.require_known_dense_contexts(node, {(('FaceDefinition', 'name'), ()): 'card_names'})

    def test_malformed_and_ambiguous_debug_is_rejected(self):
        for value in ('Record { a: 1, a: 2 }', '{"x": 1, "x": 2}', '{A, A}', 'DenseId(01)',
                      'Value(1) trailing', r'"\u{d800}"', r'"\q"', 'PhantomData<unsafe()>'):
            with self.subTest(value=value), self.assertRaises(ValueError):
                graph.parse(value)

    def test_reviewed_domains_are_owner_specific_and_registry_remains_unresolved(self):
        node = graph.parse('FaceDefinition { id: DenseId(1), card: DenseId(2), name: DenseId(3), mana_cost: DenseId(4) }')
        graph.require_known_dense_contexts(node, graph.DOMAIN_CONTEXTS)
        self.assertEqual([graph.DOMAIN_CONTEXTS[(owner, variants)] for owner, variants, _ in graph.dense_contexts(node)],
                         ['faces', 'cards', 'card_names', 'costs'])
        with self.assertRaisesRegex(ValueError, 'unclassified'):
            graph.require_known_dense_contexts(graph.parse('SemanticRegistry { by_external_id: {"A": DenseId(0)} }'), graph.DOMAIN_CONTEXTS)

    def test_dense_ids_are_bounded_to_the_actual_u32_type(self):
        for value in (-1, 2 ** 32):
            with self.assertRaisesRegex(ValueError, 'DenseId'):
                list(graph.dense_contexts(graph.parse(f'DenseId({value})')))

    def test_depth_and_node_budgets_are_enforced(self):
        with self.assertRaisesRegex(ValueError, 'budget'):
            graph.parse('Some(Some(Some(1)))', max_depth=1)
        with self.assertRaisesRegex(ValueError, 'budget'):
            graph.parse('[1, 2, 3]', max_nodes=2)


if __name__ == '__main__':
    unittest.main()
