import unittest
import card_agent_debug_graph as d
from card_agent_catalog_indexes import INDEXES, compare_indexes


def indexes(card=0, ability=0):
    return dict(zip(INDEXES, map(d.parse, [
        '{"oracle": DenseId('+str(card)+')}',
        '{DenseId(0): DenseId('+str(card)+')}',
        '{(Face(DenseId(0)), 2): DenseId('+str(ability)+')}',
        '{(Face(DenseId(0)), 7): DenseId('+str(ability)+')}']), strict=True))


class PrivateIndexTests(unittest.TestCase):
    def test_original_lookups_map_exactly(self):
        maps={'cards':{0:1},'abilities':{0:2},'card_names':{0:0},'faces':{0:0}}
        r=compare_indexes(indexes(),indexes(1,2),maps)
        self.assertEqual(r['compared'],dict.fromkeys(INDEXES,1))
        self.assertFalse(r['payload_remapping_authorized'])

    def test_changed_selected_ability_cannot_hide_behind_equal_graph(self):
        maps={'cards':{0:0},'abilities':{0:0},'card_names':{0:0},'faces':{0:0}}
        with self.assertRaisesRegex(ValueError,'old private lookup'):
            compare_indexes(indexes(),indexes(0,1),maps)

    def test_unknown_missing_and_unmapped_indexes_reject(self):
        for before,after,maps in [(indexes(),{},{}),(indexes(),indexes(),{}),
                                  ({**indexes(),'extra':d.parse('{}')},indexes(),{})]:
            with self.assertRaises(ValueError):compare_indexes(before,after,maps)

    def test_owner_type_and_ordinal_remain_exact(self):
        old,new=indexes(),indexes()
        new['abilities_by_owner_ordinal']=d.parse('{(Token(DenseId(0)), 2): DenseId(0)}')
        maps={'cards':{0:0},'abilities':{0:0},'card_names':{0:0},'faces':{0:0}}
        with self.assertRaises(ValueError):compare_indexes(old,new,maps)

    def test_full_export_is_bound_to_every_retained_public_table(self):
        from card_agent_catalog_indexes import bind_catalog
        from card_agent_graph_pair import TABLES
        prior={'case':'x','card':'x','cluster':'x','catalog_hash':'01'*32,'ruleset_hash':'02'*32,
               'registries':'SemanticRegistries {}',**{name:[] for name in TABLES}}
        fields=[name+': []' for name in TABLES]+['registries: SemanticRegistries {}']+[name+': {}' for name in INDEXES]
        full={key:prior[key] for key in ('case','card','cluster','catalog_hash','ruleset_hash')}
        full['full_catalog']='DefinitionCatalog { '+', '.join(fields)+' }'
        self.assertEqual(set(bind_catalog(full,prior)),set(INDEXES))
        full['full_catalog']=full['full_catalog'].replace('programs: []','programs: [Program { changed: true }]')
        with self.assertRaisesRegex(ValueError,'public table'):bind_catalog(full,prior)
        full['case']='wrong'
        with self.assertRaisesRegex(ValueError,'identity'):bind_catalog(full,prior)
