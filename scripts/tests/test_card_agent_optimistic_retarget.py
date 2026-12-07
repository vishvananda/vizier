from contextlib import closing
import copy
import json
from pathlib import Path
import unittest
from unittest.mock import patch
import card_agent_baseline as baseline
import card_agent_reports as reports
import card_agent_optimistic_cutover as cutover
import card_agent_store as store
import test_card_agent_optimistic_cutover as cutover_fixtures

import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_optimistic_handoff as handoff
import card_agent_optimistic_retarget as retarget
import card_agent_optimistic_scope as scope
import test_card_agent_optimistic_scope as fixtures


class RetargetTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.ScopeTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.f = self.fixture.f
        self.batch = self.fixture.batch
        self.remote = self.f.root/'remote.git'
        staging.git(self.f.repo,'init','--bare',str(self.remote))
        staging.git(self.f.repo,'remote','add','origin',str(self.remote))
        staging.git(self.f.repo,'push','origin',self.f.base+':refs/heads/main')
        self.main,self.number = self.f.base,0

    def advance(self):
        self.number += 1
        staging.git(self.f.repo,'checkout','--detach',self.main)
        (self.f.repo/f'main-{self.number}.txt').write_text('independent legacy delivery\n')
        staging.git(self.f.repo,'add','.')
        staging.git(self.f.repo,'commit','-qm','Advance main')
        self.main = staging.git(self.f.repo,'rev-parse','HEAD')
        staging.git(self.f.repo,'push','origin',self.main+':refs/heads/main')
        return self.main

    def row(self,batch):
        with closing(staging.connect(self.f.db)) as db:
            return dict(db.execute('SELECT * FROM batches WHERE id=?',(batch,)).fetchone())

    def move(self,batch=None,**changes):
        batch = batch or self.batch
        receipt = json.loads(self.row(batch)['receipt'])
        request = {'expected_receipt_digest':staging.digest(receipt),'expected_main':self.main,
                   'approved_by':'operator','reason':'Integrate the newly published legacy delivery',**changes}
        return retarget.retarget(self.f.db,batch,request,self.f.root/f'retarget-{self.number}')

    def seal(self,batch):
        prepared = staging.prepare(self.f.db,batch)
        root = Path(prepared['worktree'])
        manifest = json.loads(self.row(batch)['manifest'])
        report = {'target':staging.git(root,'rev-parse','HEAD'),'manifest_digest':staging.digest(manifest),
                  'obligations':manifest['obligations'],'resolutions':{},'remaining_duplication':[]}
        if scope.KEY in manifest:
            for path in manifest[scope.KEY]['paths']:
                file=root/path
                if not file.exists():
                    file.parent.mkdir(parents=True,exist_ok=True)
                    file.write_text('negative witness\n')
            staging.git(root,'add','.')
            if staging.git(root,'status','--porcelain'):
                staging.git(root,'commit','-qm','Retain additive witnesses')
            report.update(target=staging.git(root,'rev-parse','HEAD'),scope_obligations=manifest[scope.KEY]['cases'])
        return staging.seal(self.f.db,batch,report)

    def test_successor_preserves_packets_receipts_and_requires_fresh_checks(self):
        before = self.row(self.batch)
        with closing(staging.connect(self.f.db)) as db:
            packets=[tuple(r) for r in db.execute('SELECT * FROM packets')]
            reservations=[tuple(r) for r in db.execute('SELECT * FROM reservations')]
        target = self.advance()
        result = self.move()
        old,new = self.row(self.batch),self.row(result['batch'])
        self.assertEqual(old,{**before,'status':'target-superseded'})
        self.assertEqual((new['status'],new['receipt']),('frozen',None))
        manifest=json.loads(new['manifest'])
        self.assertEqual({k:v for k,v in manifest.items() if k not in {'target',retarget.KEY}},
                         {k:v for k,v in json.loads(before['manifest']).items() if k!='target'})
        sealed=self.seal(result['batch'])
        staging.git(self.f.repo,'merge-base','--is-ancestor',target,sealed['commit'])
        staging.git(self.f.repo,'merge-base','--is-ancestor',json.loads(before['receipt'])['commit'],sealed['commit'])
        self.assertNotIn('validation',sealed)
        self.assertNotIn('independent_review',sealed)
        with self.assertRaisesRegex(ValueError,'no validated handoff'):
            handoff.proof(self.f.db,result['batch'],self.f.repo,target)
        with closing(staging.connect(self.f.db)) as db:
            self.assertEqual([tuple(r) for r in db.execute('SELECT * FROM packets')],packets)
            self.assertEqual([tuple(r) for r in db.execute('SELECT * FROM reservations')],reservations)
            self.assertEqual(staging.config(db)['base'],self.f.base)

    def test_scope_then_target_retains_exact_original_scope_history(self):
        scoped=self.fixture.amend()['batch']
        self.seal(scoped)
        self.advance()
        target=self.move(scoped)['batch']
        sealed=self.seal(target)
        with closing(staging.connect(self.f.db)) as db:
            ids=retarget.require_history(db,sealed['manifest'])
            self.assertEqual(ids,[target,scoped,self.batch])
            # The original scope checker is deliberately still exact and must
            # reject a target-modified manifest presented as its original.
            with self.assertRaises(ValueError):
                scope.require_history(db,sealed['manifest'])
        self.assertEqual(sealed['review']['scope_obligations'],self.fixture.request['cases'])

    def test_target_then_scope_uses_both_original_transition_receipts(self):
        self.advance()
        target=self.move()['batch']
        sealed=self.seal(target)
        request={**self.fixture.request,'expected_receipt_digest':staging.digest(sealed)}
        scoped=scope.amend(self.f.db,target,request,self.f.root/'scope-after-target')['batch']
        final=self.seal(scoped)
        with closing(staging.connect(self.f.db)) as db:
            self.assertEqual(retarget.require_history(db,final['manifest']),[scoped,target,self.batch])

    def test_main_movement_preserves_retry_history_without_a_four_move_cap(self):
        with closing(staging.connect(self.f.db)) as db,db:
            for _ in range(execution.MAX_ATTEMPTS-1):
                staging.record(db,'stage-retry',{'stage':'validation','identity':self.batch})
        self.advance()
        current=self.move()['batch']
        self.seal(current)
        with closing(staging.connect(self.f.db)) as db,db:
            db.execute("UPDATE batches SET status='validation-failed' WHERE id=?",(current,))
        with self.assertRaisesRegex(ValueError,'retry budget'):
            execution.retry(self.f.db,'validation',current,'Another attempt')
        for _ in range(1,6):
            self.advance()
            current=self.move(current)['batch']
            self.seal(current)
        with closing(staging.connect(self.f.db)) as db,db:
            ids = retarget.require_history(db,json.loads(self.row(current)['manifest']))
            self.assertEqual(len(ids),7)
            db.execute("UPDATE batches SET status='validation-failed' WHERE id=?",(current,))
        with self.assertRaisesRegex(ValueError,'retry budget'):
            execution.retry(self.f.db,'validation',current,'Main changes did not grant a retry')
        self.advance()
        with patch.object(retarget,'MAX_LINEAGE_BATCHES',len(ids)):
            with self.assertRaisesRegex(ValueError,'history exceeds its inspection bound'):
                self.move(current)

    def test_stale_or_same_target_active_stage_pause_and_publication_intent_rejected(self):
        with self.assertRaisesRegex(ValueError,'advance main'):
            self.move()
        self.advance()
        with self.assertRaisesRegex(ValueError,'proposal or manifest changed'):
            self.move(expected_receipt_digest='0'*64)
        with closing(staging.connect(self.f.db)) as db,db:
            db.execute("UPDATE batches SET status='reviewing'")
        with self.assertRaisesRegex(ValueError,'idle sealed'):
            self.move()
        with closing(staging.connect(self.f.db)) as db,db:
            db.execute("UPDATE batches SET status='review-required'")
            db.execute('UPDATE staging_config SET paused=1')
        with self.assertRaisesRegex(ValueError,'owner pause'):
            self.move()
        with closing(staging.connect(self.f.db)) as db,db:
            db.execute('UPDATE staging_config SET paused=0')
            staging.record(db,'publication-intended',{'batch':self.batch})
        with self.assertRaisesRegex(ValueError,'publication intent'):
            self.move()

    def test_changed_successor_obligations_or_missing_event_fail_history(self):
        self.advance()
        result=self.move()
        manifest=json.loads(self.row(result['batch'])['manifest'])
        with closing(staging.connect(self.f.db)) as db,db:
            changed=copy.deepcopy(manifest)
            changed['obligations']={}
            with self.assertRaises(ValueError):retarget.require_history(db,changed)
            db.execute('DELETE FROM history WHERE kind=?',(retarget.EVENT,))
            with self.assertRaisesRegex(ValueError,'exact history'):
                retarget.require_history(db,manifest)

    def test_normalized_handoff_retargets_semantic_proposal_not_generated_metadata(self):
        receipt=copy.deepcopy(self.fixture.receipt)
        root=Path(self.row(self.batch)['worktree'])
        generated='trusted-generated-inventory.json'
        (root/generated).write_text('generated metadata outside editor scope\n')
        staging.git(root,'add',generated)
        staging.git(root,'commit','-qm','Normalize trusted inventory')
        receipt.update(proposal_commit=receipt['commit'],commit=staging.git(root,'rev-parse','HEAD'),
                       tree=staging.git(root,'rev-parse','HEAD^{tree}'),normalization=[{'retained':'old'}])
        with closing(staging.connect(self.f.db)) as db,db:
            db.execute("UPDATE batches SET status='validated-handoff',receipt=? WHERE id=?",(json.dumps(receipt),self.batch))
        self.advance()
        moved=self.move()['batch']
        sealed=self.seal(moved)
        self.assertEqual(sealed['manifest'][retarget.KEY]['prior_commit'],receipt['proposal_commit'])
        self.assertEqual(sealed['manifest'][retarget.KEY]['prior_receipt_digest'],staging.digest(receipt))
        self.assertNotIn(generated,staging.git(self.f.repo,'ls-tree','--name-only',sealed['commit']).splitlines())
        self.assertNotIn('normalization',sealed)
        self.assertEqual(json.loads(self.row(self.batch)['receipt']),receipt)

    def test_old_target_diagnostic_cannot_be_reused_after_retarget(self):
        import card_agent_optimistic_diagnostic as diagnostic
        scoped=self.fixture.amend()['batch']
        self.seal(scoped)
        with closing(staging.connect(self.f.db)) as db,db:
            staging.record(db,'combined-validation-failed',{'batch':self.batch,
                'receipt':self.fixture.receipt,'evidence':str(self.f.root/'old-evidence')})
        self.advance()
        moved=self.move(scoped)['batch']
        self.seal(moved)
        with self.assertRaisesRegex(ValueError,'diagnostic baseline changed'):
            diagnostic.diagnose(self.f.db,moved,self.f.root/'diagnostic-after-retarget')

    def test_new_target_handoff_requires_its_own_exact_gate(self):
        self.advance()
        moved=self.move()['batch']
        receipt=self.seal(moved)
        receipt['proposal_commit']=receipt['commit']
        log=self.f.root/'fresh-check.log'
        log.write_text('fresh checks completed\n')
        receipt['normalization']=[{'command':['fresh-normalization'],'log':reports.describe(log),
                                  'commit':receipt['commit']} for _ in range(3)]
        gate=self.f.root/'fresh-gate.json'
        gate.write_text(json.dumps({'schema_version':1,'lane':'required','verification_lane':'production-integration',
            'failures':[],'failed_stage':None,'worktree_changed':False,'budgets_enforced':True,
            'git':{'commit':receipt['commit']},
            'stages':[{'name':name,'result_code':0} for name in sorted(baseline.STAGES)]}))
        receipt['validation']={'commit':receipt['commit'],'tree':receipt['tree'],
            'checks':[{'command':['focused'],'log':reports.describe(log)} for _ in range(3)]+
                     [{'command':['scripts/verify.sh','--report',str(gate)],'log':reports.describe(log)}],
            'gate':reports.describe(gate),'gate_proof':baseline.gate_proof(self.f.repo,receipt['commit'],gate)}
        receipt['status']='validated-consolidation'
        with closing(staging.connect(self.f.db)) as db,db:
            db.execute("UPDATE batches SET status='validated-handoff',receipt=? WHERE id=?",(json.dumps(receipt),moved))
            staging.record(db,'combined-validation-passed',
                           {'batch':moved,'receipt_digest':staging.digest(receipt)})
        accepted=handoff.proof(self.f.db,moved,self.f.repo,self.main)
        self.assertEqual(accepted['gate_proof']['tested_commit'],receipt['commit'])
        with self.assertRaisesRegex(ValueError,'expected main moved'):
            handoff.proof(self.f.db,moved,self.f.repo,self.f.base)
        with closing(staging.connect(self.f.db)) as db,db:
            db.execute("DELETE FROM history WHERE kind='combined-validation-passed' AND json_extract(payload,'$.batch')=?",(moved,))
        with self.assertRaisesRegex(ValueError,'combined-validation-passed'):
            handoff.proof(self.f.db,moved,self.f.repo,self.main)

    def test_retained_live_stage_owner_blocks_target_successor(self):
        legacy=cutover_fixtures.CutoverTests()
        legacy.setUp()
        self.addCleanup(legacy.doCleanups)
        jobs=[p['job'] for p in self.fixture.manifest['packets']]+[self.f.job('peer',2)]
        fence=cutover.reserve(legacy.db,jobs,legacy.owner)
        with closing(staging.connect(self.f.db)) as db,db:
            staging.record(db,'legacy-canary-fence',fence)
        with closing(store.connect(legacy.db)) as db,db:
            db.execute('CREATE TABLE queue_control(singleton INTEGER,leasing_paused INTEGER)')
            db.execute('INSERT INTO queue_control VALUES(1,0)')
            store.record_event(db,'fleet-resource','retained','reserved',{
                'owner':{'stage':f'optimistic-review:{self.f.db.resolve()}:{self.batch}'}})
        self.advance()
        for stage in ('optimistic-review', 'optimistic-integrator', 'optimistic-preflight'):
            with self.subTest(stage=stage):
                owner = f'{stage}:{self.f.db.resolve()}:{self.batch}' + (':r1' if stage != 'optimistic-review' else '')
                with closing(store.connect(legacy.db)) as db,db:
                    db.execute("UPDATE events SET payload_json=? WHERE entity_type='fleet-resource'",
                               (json.dumps({'owner': {'stage': owner}}),))
                with self.assertRaisesRegex(ValueError,'stopped prior stage owners'):
                    self.move()
        self.assertEqual(self.row(self.batch)['status'],'review-required')


if __name__ == '__main__':
    unittest.main()
