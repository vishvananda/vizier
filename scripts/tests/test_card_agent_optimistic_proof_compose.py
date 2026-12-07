from contextlib import closing
import json
import unittest
from unittest.mock import patch
import card_agent_optimistic as staging
import card_agent_optimistic_proof_compose as proof
import test_card_agent_optimistic_proof_prepare as fixtures


class CompositionTests(unittest.TestCase):
    def setUp(self):
        self.f=fixtures.ProofPreparationTests();self.f.setUp();self.addCleanup(self.f.doCleanups)
        self.source=self.f.prepare();self.db=self.f.f.f.db;self.batch=self.f.f.batch
        self.output=self.f.f.f.root/'composition';self.ids=[];self.paths=[]
        for kind in proof.exports.KINDS:
            folder=self.f.f.f.root/kind;folder.mkdir()
            result={}
            sides=['base','source'] if kind in {'graph','indexes','trace'} else ['']
            for side in sides:
                leg=folder/side if side else folder
                if side:leg.mkdir()
                name='export-receipt.json' if kind=='trace' else 'vocabulary-diagnostic.json' if kind=='vocabulary' else 'receipt.json'
                path=leg/name;path.write_text(json.dumps({'test':kind+side}));self.paths.append(path)
                if side:result[side]={'test':kind+side}
                elif kind=='vocabulary':result={'report':proof.reports.describe(path)}
                else:result={'test':kind}
            saved={k:self.source[k] for k in ('preparation_event','preparation_artifact','source_commit','source_tree','base_commit')}
            saved.update(batch=self.batch,kind=kind,directory=str(folder),result=result)
            path=folder/'checked-export.json';path.write_text(json.dumps(saved));saved['artifact']=proof.reports.describe(path)
            with closing(staging.connect(self.db)) as db,db:
                staging.record(db,proof.exports.PREFIX+'-completed',saved);self.ids.append(db.execute('SELECT last_insert_rowid()').fetchone()[0])

    def run_compose(self,action=None):
        with patch.object(proof.composition,'compose',side_effect=action or (lambda *a:{'acceptance':False})):
            return proof.compose(self.db,self.batch,self.output,event_id=self.source['preparation_event'],export_events=self.ids,reason='Compose exact retained exports')

    def test_exact_history_and_scope_retained_without_acceptance(self):
        before=self.f.snapshot();result=self.run_compose()
        self.assertEqual(result['packets'],self.source['packets']);self.assertFalse(result['acceptance_authority'])
        self.assertEqual(before,self.f.snapshot());self.assertEqual(len(result['context']['receipt_anchors']),8)

    def test_duplicate_kind_or_event_rejected(self):
        self.ids[-1]=self.ids[0]
        with self.assertRaisesRegex(ValueError,'five distinct'):self.run_compose()

    def test_changed_raw_receipt_rejected(self):
        self.paths[-1].write_text('{}')
        with self.assertRaisesRegex(ValueError,'differs from history'):self.run_compose()

    def test_changed_completed_envelope_rejected(self):
        (self.f.f.f.root/'graph'/'checked-export.json').write_text('{}')
        with self.assertRaisesRegex(ValueError,'digest changed'):self.run_compose()

    def test_comparison_failure_retained_without_completion(self):
        def fail(*a):raise ValueError('old graph changed')
        with self.assertRaisesRegex(ValueError,'old graph changed'):self.run_compose(fail)
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute('SELECT count(*) FROM history WHERE kind=?',(proof.PREFIX+'-failed',)).fetchone()[0],1)
        self.assertFalse((self.output/'composed.json').exists())

if __name__=='__main__':unittest.main()
