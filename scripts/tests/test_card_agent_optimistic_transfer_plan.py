from contextlib import closing
import json
import subprocess
import sys
import unittest
from unittest.mock import patch

import card_agent_optimistic as staging
import card_agent_optimistic_frontier as frontier
import card_agent_optimistic_intake as intake
import card_agent_optimistic_transfer_plan as transfer
import card_agent_store as store
import test_card_agent_optimistic_frontier as fixtures


class TransferPlanTests(unittest.TestCase):
    def setUp(self):
        fixtures.FrontierTests.setUp(self)
        inventory=frontier.plan(self.legacy,self.snapshot,['TST'])
        self.approved={'inventory_digest':inventory['evidence_digest'],
            'oracle_ids':sorted(c['oracle_id'] for c in self.jobs[0]['cards']),
            'source_jobs':[self.jobs[0]['job_id']],'max_cards':4,'max_source_jobs':8,
            'owner':'optimistic-canary-transfer-plan','approved_by':'test operator',
            'reason':'inspect retained history before any handoff'}

    def plan(self,value=None):
        return transfer.plan(self.legacy,self.database,self.snapshot,['TST'],value or self.approved)

    def refresh(self):
        self.approved['inventory_digest']=frontier.plan(self.legacy,self.snapshot,['TST'])['evidence_digest']

    def test_historical_investigation_requires_new_disposition_not_impossible_old_receipt(self):
        with closing(intake.readonly(self.legacy)) as db:
            before='\n'.join(db.iterdump())
        report=self.plan()
        self.assertEqual(report['status'],'requires-disposition')
        self.assertEqual([r['kind'] for r in report['requirements']],['new-disposition-required'])
        self.assertFalse(any(report['authority'].values()))
        self.assertEqual(report['selection']['source_jobs'],self.approved['source_jobs'])
        self.assertEqual(len(report['evidence']['jobs']),2)
        self.assertEqual(report['plan_digest'],staging.digest({k:v for k,v in report.items() if k!='plan_digest'}))
        with closing(intake.readonly(self.legacy)) as db:
            self.assertEqual(before,'\n'.join(db.iterdump()))

    def test_exact_approval_and_changed_attempt_spend_fail_closed(self):
        fixtures.FrontierTests.attempt(self)
        with self.assertRaisesRegex(ValueError,'inventory changed'):
            self.plan()
        self.refresh()
        report=self.plan()
        self.assertEqual(report['evidence']['spend'][0]['usage']['estimated_usd'],0.08)
        self.assertIn('state_digest',report['evidence']['spend'][0])
        changed={**self.approved,'source_jobs':[self.jobs[1]['job_id']]}
        with self.assertRaisesRegex(ValueError,'source jobs'):
            self.plan(changed)

    def test_active_owner_and_partial_source_job_are_blocked(self):
        with closing(store.connect(self.legacy)) as db,db:
            db.execute("UPDATE jobs SET status='leased',worker='owned' WHERE id=?",(self.jobs[0]['job_id'],))
        self.refresh()
        report=self.plan()
        self.assertEqual(report['status'],'blocked')
        self.assertIn('source-not-quiescent',{r['kind'] for r in report['requirements']})
        value={**self.approved,'oracle_ids':self.approved['oracle_ids'][:1]}
        self.assertIn('partial-retained-lineage',{r['kind'] for r in self.plan(value)['requirements']})

    def test_existing_checked_closure_reused_but_never_apply_authority(self):
        jobs=set(self.approved['source_jobs'])
        proof={'kind':'workset-settlement','event_id':4,'digest':'b'*64,'jobs':sorted(jobs)}
        with patch.object(transfer,'retained_proofs',return_value=([proof],jobs,[])) as checked:
            report=self.plan()
        self.assertEqual(report['status'],'planned')
        self.assertEqual(report['proofs'],[proof])
        self.assertFalse(any(report['authority'].values()))
        self.assertEqual(checked.call_args.args[2],jobs)

    def test_changed_claim_and_bad_bounds_not_silently_approved(self):
        with closing(store.connect(self.legacy)) as db,db:
            db.execute("INSERT INTO owner_reservations VALUES(?,'other','retained',NULL,'old','old')",
                ('oracle:'+self.approved['oracle_ids'][0],))
        with self.assertRaisesRegex(ValueError,'inventory changed'):
            self.plan()
        for change in ({'max_cards':True},{'approved_by':''},{'max_source_jobs':0},{'owner':'legacy-owner'}):
            with self.assertRaises(ValueError):
                self.plan({**self.approved,**change})

    def test_invalid_existing_proof_is_visible_not_treated_as_no_history(self):
        with patch.object(transfer,'retained_proofs',return_value=([],set(),[
                {'kind':'existing-retirement-invalid','reason':'changed artifact'}])):
            result=self.plan()
        self.assertEqual(result['status'],'blocked')
        self.assertIn('existing-retirement-invalid',{v['kind'] for v in result['requirements']})

    def test_existing_workset_checker_gets_exact_original_scope(self):
        source=self.jobs[0]['job_id']
        with closing(store.connect(self.legacy)) as db,db:
            store.record_event(db,'workset',source,transfer.settlement.EVENT,{'retained':'checked by existing API'})
        evidence={'worksets':[{'source_id':source,'review_job_id':'review','implementation_job_id':'implementation','base_commit':self.base}],
            'members':[{'job_id':source,'lane_id':'A','generation':2}],
            'lanes':[{'id':'A','authority':'original-owner'}]}
        with closing(intake.readonly(self.legacy)) as db,patch.object(transfer.settlement,'retained',return_value={'sha256':'a'*64}) as check:
            proofs,covered,invalid=transfer.retained_proofs(db,evidence,{source})
        check.assert_called_once_with(db,source,owner='original-owner',base=self.base,lane_id='A',generation=2)
        self.assertEqual(covered,{source,'review','implementation'})
        self.assertEqual(invalid,[])
        self.assertEqual(proofs[0]['kind'],'workset-settlement')

    def test_retained_draft_reference_is_checked_not_restored(self):
        fixtures.FrontierTests.attempt(self)
        digest='e'*64
        with closing(store.connect(self.legacy)) as db,db:
            store.record_event(db,'attempt','attempt','draft-retained',{'digest':digest,'attempt_id':'attempt'})
        self.refresh()
        result=self.plan()
        self.assertEqual(result['draft_references'][0]['digest'],digest)
        self.assertIn('artifact-recovery-required',{v['kind'] for v in result['requirements']})
        self.assertFalse(result['authority']['candidate_acceptance'])

    def test_inventory_connection_requires_exact_query_only_transaction(self):
        with closing(intake.readonly(self.legacy)) as db:
            with self.assertRaisesRegex(ValueError,'query-only'):
                frontier.plan(self.legacy,self.snapshot,['TST'],connection=db)
            db.execute('PRAGMA query_only=ON')
            db.execute('BEGIN')
            frontier.plan(self.legacy,self.snapshot,['TST'],connection=db)
            self.assertTrue(db.in_transaction)
            self.assertEqual(db.execute('SELECT 1').fetchone()[0],1)

    def test_unchanged_replay_digest_and_changed_source_pin(self):
        self.assertEqual(self.plan(),self.plan())
        with closing(store.connect(self.legacy)) as db,db:
            db.execute("UPDATE sources SET digest=?",('f'*64,))
        with self.assertRaisesRegex(ValueError,'pins'):
            self.plan()

    def test_cli_help_and_smoke_are_plan_only(self):
        path=self.root/'approval.json'
        path.write_text(json.dumps(self.approved))
        command=[sys.executable,str(transfer.__file__).replace('card_agent_optimistic_transfer_plan.py','card-agent-optimistic-transfer-plan.py')]
        helptext=subprocess.run([*command,'--help'],check=True,capture_output=True,text=True,timeout=15).stdout
        self.assertIn('no apply',helptext)
        result=subprocess.run([*command,'--legacy',str(self.legacy),'--database',str(self.database),
            '--snapshot',str(self.snapshot),'--sets','TST','--approval',str(path)],
            check=True,capture_output=True,text=True,timeout=15)
        self.assertEqual(json.loads(result.stdout)['status'],'requires-disposition')
