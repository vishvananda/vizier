import unittest
from pathlib import Path
import card_agent_debug_graph as debug
import card_agent_graph_admission as admission
from test_card_agent_card_embedding import fixture


def current_schema():
    root = Path(__file__).resolve().parents[2] / 'crates'
    content = root / 'vizier-content-magic/src'
    return admission.source_schema(
        (content / 'model.rs').read_text(),
        (root / 'vizier-rules/src/model.rs').read_text(),
        (content / 'model_mana.rs').read_text(),
    )


class GraphAdmissionTests(unittest.TestCase):
    def test_source_only_bad_refs_and_unknown_domains_fail(self):
        for text in ('FaceDefinition { card: DenseId(2) }', 'NewDefinition { id: DenseId(0) }'):
            with self.assertRaises(ValueError):
                admission.validate_references(debug.parse(text), {'cards': 1})
        admission.validate_references(debug.parse('FaceDefinition { card: DenseId(0) }'), {'cards': 1})

    def test_synthetic_minimal_debug_does_not_gain_admission(self):
        schema = current_schema()
        with self.assertRaises(ValueError):admission.validate_case(fixture(),schema)
        self.assertIn('resolution_mana_spend_restrictions',schema['abilities'])

    def test_unknown_source_layout_is_not_silently_skipped(self):
        with self.assertRaises(ValueError):admission.source_schema('pub struct CardDefinition {\n    hidden: u32,\n}', '')

    def test_an_alias_of_a_generic_struct_is_followed_once(self):
        generic='pub struct ProgramIr<Q, A = ActionKind> {\n    pub version: u16,\n    pub operations: Vec<OperationIr<Q, A>>,\n}\n'
        alias='pub type Program = ProgramIr<QueryKind>;\n'
        self.assertEqual(admission.struct_body(alias+generic,'Program'), '    pub version: u16,\n    pub operations: Vec<OperationIr<Q, A>>,\n')
        self.assertEqual(admission.struct_body(generic,'ProgramIr'), admission.struct_body(alias+generic,'Program'))
        for source in (alias, generic, alias+alias+generic, 'pub type Program = Inner;\npub type Inner = ProgramIr;\n'+generic,
                       alias+generic+'pub struct Program {\n    pub version: u16,\n}\n'):
            with self.assertRaisesRegex(ValueError,'missing or ambiguous'):admission.struct_body(source,'Program')

    def test_a_programs_record_may_print_the_struct_behind_the_alias(self):
        schema = current_schema()
        body=', '.join(field+': 1' for field in schema['programs'])
        for name in admission.RECORD_NAMES['Program']:
            node=debug.parse(name+' { '+body+' }')
            self.assertEqual(set(admission.members(node, admission.RECORD_NAMES['Program'], schema['programs'])), set(schema['programs']))
        with self.assertRaisesRegex(ValueError,'unexpected typed record'):
            admission.members(debug.parse('Other { '+body+' }'), admission.RECORD_NAMES['Program'], schema['programs'])

    def test_empty_and_incomplete_cohorts_reject_success_flags(self):
        for value in ({'all_old_records_compared':True}, {'contract':'card-catalog-embedding-evidence-v1','kind':'offline-evidence-only',
                                                        'body_encoding':'complete-rust-debug-not-a-portable-proof','cases':[]}):
            with self.assertRaises(ValueError):admission.validate_cohort(value,[],{})

    def test_registry_lookup_cannot_hide_out_of_range_or_missing_entry(self):
        registries='SemanticRegistries { '+', '.join(name+': SemanticRegistry { entries: [], by_external_id: {}, marker: M }' for name in admission.REGISTRIES)+' }'
        self.assertEqual(set(admission.registry_lengths(debug.parse(registries))),set(admission.REGISTRIES))
        broken=registries.replace('by_external_id: {}','by_external_id: {"invented": DenseId(0)}',1)
        with self.assertRaisesRegex(ValueError,'lookup'):admission.registry_lengths(debug.parse(broken))

    def test_case_inventory_order_and_duplicates_are_not_accepted(self):
        import copy
        expected=[{'case':str(i),'card':'card','cluster':'cluster'} for i in range(24)]
        value={'contract':'card-catalog-embedding-evidence-v1','kind':'offline-evidence-only',
               'body_encoding':'complete-rust-debug-not-a-portable-proof','cases':copy.deepcopy(expected)}
        value['cases'][0],value['cases'][1]=value['cases'][1],value['cases'][0]
        with self.assertRaisesRegex(ValueError,'inventory'):admission.validate_cohort(value,expected,{})
        value['cases']=copy.deepcopy(expected);value['cases'][1]=value['cases'][0]
        with self.assertRaisesRegex(ValueError,'inventory'):admission.validate_cohort(value,expected,{})
