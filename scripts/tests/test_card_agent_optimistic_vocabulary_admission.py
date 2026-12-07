from contextlib import closing
import copy
import json
import unittest
from unittest.mock import patch

import card_agent_optimistic as staging
import card_agent_optimistic_vocabulary_admission as admission
import card_agent_store as store
from card_agent_fixtures import OPTIMISTIC_RESOURCES as fixtures


class AdmissionTests(unittest.TestCase):
    def setUp(self):
        self.f=fixtures.OptimisticResourceTests(); self.f.setUp(); self.addCleanup(self.f.doCleanups)
        self.f.batch('review-required')
        with closing(staging.connect(self.f.db)) as db:
            fences=[json.loads(r[0]) for r in db.execute("SELECT payload FROM history WHERE kind='legacy-canary-fence'")]
        self.evidence={'fences':fences,'request_event':111,'context':{'source_commit':'original'}}
        self.proof=patch.object(admission,'request',return_value=self.evidence)
        self.proof.start(); self.addCleanup(self.proof.stop)
        self.plan=admission.plan(self.f.legacy,self.f.db,'batch',111)
        self.decision={'plan_digest':self.plan['plan_digest'],'authority':'authority','approved_by':'operator',
                       'reason':'Exact additive vocabulary proof only',
                       'strategy':'additive-card-vocabulary-retain-pinned-engine'}

    def records(self):
        with closing(store.connect(self.f.legacy)) as db:
            return [tuple(r) for r in db.execute('SELECT * FROM owner_reservations')]

    def test_planning_does_not_reserve_and_apply_is_idempotent(self):
        before=self.records()
        self.assertEqual(len(before),2)
        self.assertFalse(self.plan['acceptance'])
        self.assertEqual(admission.admit(self.plan,self.decision)['status'],'admitted')
        self.assertEqual(admission.admit(self.plan,self.decision)['status'],'already-admitted')
        self.assertEqual(len(self.records()),3)
        with closing(staging.connect(self.f.db)) as db:
            self.assertEqual(db.execute('SELECT status FROM batches').fetchone()[0],'review-required')
            self.assertEqual(db.execute("SELECT count(*) FROM history WHERE kind='combined-validation-passed'").fetchone()[0],0)

    def test_existing_lane_claim_is_not_overwritten(self):
        before=self.records()
        with closing(store.connect(self.f.legacy)) as db,db:
            db.execute('INSERT INTO claims VALUES(?,?)',(admission.CLAIM,'lane-B'))
        with self.assertRaisesRegex(ValueError,'existing owner'):
            admission.admit(self.plan,self.decision)
        self.assertEqual(self.records(),before)

    def test_competing_reservation_is_not_overwritten(self):
        with closing(store.connect(self.f.legacy)) as db,db:
            db.execute('INSERT INTO owner_reservations VALUES(?,?,?,NULL,?,?)',(admission.CLAIM,'peer','held','old','old'))
        before=self.records()
        with self.assertRaisesRegex(ValueError,'existing owner'):
            admission.admit(self.plan,self.decision)
        self.assertEqual(self.records(),before)

    def test_pause_or_active_validation_blocks_admission(self):
        for query in ('UPDATE staging_config SET paused=1',"UPDATE batches SET status='validating'"):
            with closing(staging.connect(self.f.db)) as db,db: db.execute(query)
            with self.assertRaisesRegex(ValueError,'unpaused idle'):
                admission.admit(self.plan,self.decision)
            with closing(staging.connect(self.f.db)) as db,db:
                db.execute('UPDATE staging_config SET paused=0')
                db.execute("UPDATE batches SET status='review-required'")
        self.assertEqual(len(self.records()),2)

    def test_changed_source_or_authority_rejects_plan(self):
        changed=copy.deepcopy(self.evidence);changed['context']['source_commit']='different'
        with patch.object(admission,'request',return_value=changed),self.assertRaisesRegex(ValueError,'source or authority'):
            admission.admit(self.plan,self.decision)
        with closing(store.connect(self.f.legacy)) as db,db:
            db.execute("UPDATE queue_control SET lease_authority='different'")
        with self.assertRaisesRegex(ValueError,'source or authority'):
            admission.admit(self.plan,self.decision)
        self.assertEqual(len(self.records()),2)

    def test_event_failure_rolls_back_reservation(self):
        with patch.object(store,'record_event',side_effect=RuntimeError('interrupted')),self.assertRaises(RuntimeError):
            admission.admit(self.plan,self.decision)
        self.assertEqual(len(self.records()),2)

    def test_replay_cannot_repair_changed_ownership_or_decision(self):
        admission.admit(self.plan,self.decision)
        with self.assertRaisesRegex(ValueError,'immutable'):
            admission.admit(self.plan,{**self.decision,'reason':'another reason'})
        with closing(store.connect(self.f.legacy)) as db,db:
            db.execute('UPDATE owner_reservations SET owner=? WHERE claim_key=?',('peer',admission.CLAIM))
        with self.assertRaisesRegex(ValueError,'ownership changed'):
            admission.admit(self.plan,self.decision)

    def test_malformed_approval_or_plan_is_not_authority(self):
        with self.assertRaisesRegex(ValueError,'decision required'):
            admission.admit(self.plan,{**self.decision,'strategy':'skip-proof'})
        with self.assertRaisesRegex(ValueError,'digest changed'):
            admission.admit({**self.plan,'acceptance':True},self.decision)

    def test_missing_real_request_cannot_create_authority(self):
        self.proof.stop()
        with self.assertRaisesRegex(ValueError,'missing checked'):
            admission.plan(self.f.legacy,self.f.db,'batch',111)
        self.assertEqual(len(self.records()),2)

    def test_resolve_requires_retained_host_authority_and_live_claim(self):
        self.assertIsNone(admission.resolve(self.f.db,'batch'))
        binding=admission.admit(self.plan,self.decision)['binding']
        self.assertEqual(admission.resolve(self.f.db,'batch'),binding)
        with closing(store.connect(self.f.legacy)) as db,db:
            db.execute('DELETE FROM owner_reservations WHERE claim_key=?',(admission.CLAIM,))
        with self.assertRaisesRegex(ValueError,'ownership changed'):
            admission.resolve(self.f.db,'batch')

    def test_resolve_recomputes_evidence_after_validation_starts(self):
        binding=admission.admit(self.plan,self.decision)['binding']
        with closing(staging.connect(self.f.db)) as db,db:
            db.execute("UPDATE batches SET status='validating'")
        self.assertEqual(admission.resolve(self.f.db,'batch'),binding)
        with patch.object(admission,'request',return_value={**self.evidence,'changed':True}):
            with self.assertRaisesRegex(ValueError,'evidence changed'):
                admission.resolve(self.f.db,'batch')

    def test_release_requires_verified_settlement_and_is_replayable(self):
        binding=admission.admit(self.plan,self.decision)['binding']
        settled={'batch':'batch','binding':{},'ledger':'ledger','publication':{'digest':'publication'}}
        with closing(staging.connect(self.f.db)) as target,target:
            receipt=json.loads(target.execute('SELECT receipt FROM batches').fetchone()[0])
            receipt['vocabulary']={'authority':binding}
            target.execute("UPDATE batches SET status='settled',receipt=?",(json.dumps(receipt),))
            staging.record(target,'batch-settled',settled)
        with closing(store.connect(self.f.legacy)) as owner,owner, closing(staging.connect(self.f.db)) as target,target:
            owner.execute('BEGIN IMMEDIATE'); target.execute('BEGIN IMMEDIATE')
            with patch('card_agent_optimistic_publication.verify_bound_receipt',return_value=None):
                with self.assertRaisesRegex(ValueError,'durable publication'):
                    admission.release_settled(owner,target,settled)
            with patch('card_agent_optimistic_publication.verify_bound_receipt',return_value={'verified':True}):
                admission.release_settled(owner,target,settled)
                admission.release_settled(owner,target,settled)
        self.assertEqual(len(self.records()),2)
        self.assertEqual(admission.resolve(self.f.db,'batch'),binding)
        with closing(staging.connect(self.f.db)) as target,target:
            target.execute("DELETE FROM history WHERE kind='batch-settled'")
        with self.assertRaisesRegex(ValueError,'exact settlement'):
            admission.resolve(self.f.db,'batch')


if __name__=='__main__': unittest.main()
