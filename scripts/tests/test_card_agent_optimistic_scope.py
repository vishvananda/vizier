"""Additive consolidation scope retains original immutable packet evidence."""
from contextlib import closing
import copy
import json
from pathlib import Path
import unittest

from card_agent_fixtures import OPTIMISTIC as fixtures
import card_agent_optimistic as staging
import card_agent_optimistic_scope as scope


class ScopeTests(unittest.TestCase):
    def setUp(self):
        f=self.f=fixtures.OptimisticTests();f.setUp();self.addCleanup(f.doCleanups)
        job=f.job();staging.admit(f.db,job);f.candidate(job,'candidate\n')
        self.batch=staging.freeze(f.db,[job['job_id']],f.base,f.root/'merge')
        result=staging.prepare(f.db,self.batch)
        self.manifest=json.loads(Path(result['packet']).read_text())
        self.report={'target':staging.git(f.root/'merge','rev-parse','HEAD'),
                     'manifest_digest':staging.digest(self.manifest),'obligations':self.manifest['obligations'],
                     'resolutions':{},'remaining_duplication':[]}
        self.receipt=staging.seal(f.db,self.batch,self.report)
        card=job['cards'][0]
        from pathlib import PurePosixPath
        path=str(PurePosixPath(card['case_path']).with_suffix(''))+'-rejects-sorcery.mtg'
        self.request={'approved_by':'operator','reason':'Complete original negative-target obligation',
            'expected_receipt_digest':staging.digest(self.receipt),
            'cases':[{'oracle_id':card['oracle_id'],'case_id':'set.'+job['set_code']+'.'+PurePosixPath(path).stem,
                      'path':path,'obligation':'Reject noninstant targets while preserving the positive case'}]}

    def amend(self, request=None):
        return scope.amend(self.f.db,self.batch,request or self.request,self.f.root/'successor')

    def test_successor_preserves_originals_and_seals_all_added_obligations(self):
        f=self.f
        with closing(staging.connect(f.db)) as db:
            packets=[tuple(r) for r in db.execute('SELECT * FROM packets')]
            reservations=[tuple(r) for r in db.execute('SELECT * FROM reservations')]
        result=self.amend();prepared=staging.prepare(f.db,result['batch'])
        root=f.root/'successor';manifest=json.loads(Path(prepared['packet']).read_text())
        self.assertEqual({k:v for k,v in manifest.items() if k!=scope.KEY},self.manifest)
        for path in result['paths']:
            file=root/path;file.parent.mkdir(parents=True,exist_ok=True);file.write_text('added witness\n')
        staging.git(root,'add','.');staging.git(root,'commit','-qm','Add negative witness')
        report={**self.report,'target':staging.git(root,'rev-parse','HEAD'),'manifest_digest':staging.digest(manifest)}
        with self.assertRaisesRegex(ValueError,'additive scope obligations'):
            staging.seal(f.db,result['batch'],report)
        report['scope_obligations']=self.request['cases']
        receipt=staging.seal(f.db,result['batch'],report)
        self.assertFalse(receipt['publishable'])
        import card_agent_optimistic_execution as execution
        review_job=execution.review_job({**receipt,'validation':{},'normalization':{}})
        self.assertTrue(set(result['paths']) <= set(review_job['scope']))
        with closing(staging.connect(f.db)) as db:
            scope.require_history(db,manifest)
            self.assertEqual([tuple(r) for r in db.execute('SELECT * FROM packets')],packets)
            self.assertEqual([tuple(r) for r in db.execute('SELECT * FROM reservations')],reservations)
            self.assertEqual(json.loads(db.execute('SELECT receipt FROM batches WHERE id=?',(self.batch,)).fetchone()[0]),self.receipt)
        staging.git(root,'merge-base','--is-ancestor',self.receipt['commit'],receipt['commit'])

    def test_outside_card_or_production_scope_is_rejected(self):
        request=copy.deepcopy(self.request);request['cases'][0]['path']='crates/vizier-magic/src/game.rs'
        with self.assertRaises(ValueError):self.amend(request)
        request=copy.deepcopy(self.request);request['cases'][0]['oracle_id']='not-owned'
        with self.assertRaises(ValueError):self.amend(request)

    def test_active_validation_and_owner_pause_block_amendment(self):
        with closing(staging.connect(self.f.db)) as db,db:
            db.execute("UPDATE batches SET status='validating'")
        with self.assertRaisesRegex(ValueError,'idle sealed'):self.amend()
        with closing(staging.connect(self.f.db)) as db,db:
            db.execute("UPDATE batches SET status='review-required'")
            db.execute('UPDATE staging_config SET paused=1')
        with self.assertRaisesRegex(ValueError,'owner pause'):self.amend()

    def test_stale_receipt_and_duplicate_amendment_fail(self):
        request={**self.request,'expected_receipt_digest':'0'*64}
        with self.assertRaisesRegex(ValueError,'proposal changed'):self.amend(request)
        self.amend()
        with self.assertRaisesRegex(ValueError,'idle sealed'):self.amend()

    def test_modified_original_obligation_is_rejected_by_history_check(self):
        result=self.amend()
        with closing(staging.connect(self.f.db)) as db:
            manifest=json.loads(db.execute('SELECT manifest FROM batches WHERE id=?',(result['batch'],)).fetchone()[0])
            manifest['obligations']={}
            with self.assertRaisesRegex(ValueError,'original lineage'):scope.require_history(db,manifest)
