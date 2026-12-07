import copy
import unittest
from card_agent_optimistic_vocabulary_scope import additions

class ScopeTests(unittest.TestCase):
    def setUp(self):
        self.manifest={'packets':[{'job':{'cards':[{'name':'Example','oracle_id':'owned'}]}}]}
        case={'semantics':{'added':[{'external_id':'Example','namespace':'CardName','required_capabilities':[],'schema_version':1,'content_hash':'a'*64}],'removed':[],'changed':[]},'natives':{'added':[],'removed':[],'changed':[]}}
        self.report={'cases':[copy.deepcopy(case) for _ in range(24)]}
    def test_exact_card_scope(self):
        self.assertEqual(additions(self.report,self.manifest)['cards'],self.manifest['packets'][0]['job']['cards'])
    def test_unowned_name_rejected(self):
        self.report['cases'][0]['semantics']['added'][0]['external_id']='Unowned'
        with self.assertRaisesRegex(ValueError,'owned cards'):additions(self.report,self.manifest)
    def test_new_mechanic_rejected(self):
        self.report['cases'][0]['semantics']['added'][0]['namespace']='Mechanic'
        with self.assertRaisesRegex(ValueError,'mechanics'):additions(self.report,self.manifest)
    def test_inconsistent_content_hash_rejected(self):
        self.report['cases'][1]['semantics']['added'][0]['content_hash']='b'*64
        with self.assertRaisesRegex(ValueError,'between cases'):additions(self.report,self.manifest)
    def test_changed_existing_definition_rejected(self):
        self.report['cases'][0]['semantics']['changed']=[{}]
        with self.assertRaisesRegex(ValueError,'existing'):additions(self.report,self.manifest)
if __name__=='__main__':unittest.main()
