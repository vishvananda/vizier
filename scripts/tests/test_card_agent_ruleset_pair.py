import copy
import unittest
from card_agent_graph_pair import REGISTRIES
from card_agent_ruleset_pair import pair_rulesets


def case(names):
    h = 'Hash256([' + ', '.join(['1'] * 32) + '])'
    entries = ', '.join('RegistryEntry { external_id: "'+n+'", schema_version: 1 }' for n in names)
    registries = []
    for domain in REGISTRIES:
        registries.append(domain+': SemanticRegistry { entries: ['+(entries if domain=='card_names' else '')+'], by_external_id: {}, marker: M }')
    semantics = ', '.join('SemanticDescriptor { namespace: CardName, external_id: "'+n+'", schema_version: 1, content_hash: '+h+', required_capabilities: {} }' for n in names)
    return {'case': 'x', 'card': 'x', 'cluster': 'x', 'ruleset_hash': '01'*32,
            'registries': 'SemanticRegistries { '+', '.join(registries)+' }',
            'ruleset': 'Ruleset { version: 0, semantics: ['+semantics+'], native_registry: NativeRegistry { entries: {} }, capabilities: {}, hash: '+h+' }'}


class RulesetPairTests(unittest.TestCase):
    def test_exact_additive_registry_descriptors(self):
        r = pair_rulesets(case(['A']), case(['A', 'B']))
        self.assertEqual(r['added_descriptors'], [('CardName', 'B')])
        self.assertFalse(r['payload_remapping_authorized'])

    def test_native_capability_and_unknown_root_changes_fail(self):
        old = case(['A'])
        for before, after in [('entries: {}', 'entries: {1: Changed}'), ('capabilities: {}, hash:', 'capabilities: {New}, hash:'),
                              ('version: 0', 'version: 1'), ('version: 0', 'unknown: 0, version: 0')]:
            new = copy.deepcopy(old);new['ruleset'] = new['ruleset'].replace(before, after)
            with self.assertRaises(ValueError):pair_rulesets(old, new)

    def test_old_descriptor_body_removal_or_order_change_fails(self):
        old = case(['A', 'B'])
        changed = copy.deepcopy(old);changed['ruleset'] = changed['ruleset'].replace('schema_version: 1', 'schema_version: 2')
        for new in (changed, case(['A']), case(['B', 'A'])):
            with self.assertRaises(ValueError):pair_rulesets(old, new)

    def test_duplicate_and_unexplained_addition_fail(self):
        with self.assertRaises(ValueError):pair_rulesets(case(['A']), case(['A', 'A']))
        new = case(['A', 'B']);new['registries'] = case(['A'])['registries']
        with self.assertRaisesRegex(ValueError, 'additions'):pair_rulesets(case(['A']), new)

    def test_export_hash_binding_is_required(self):
        new = case(['A']);new['ruleset_hash'] = '02'*32
        with self.assertRaisesRegex(ValueError, 'hash'):pair_rulesets(case(['A']), new)
