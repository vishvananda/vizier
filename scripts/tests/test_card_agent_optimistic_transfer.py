from contextlib import closing
import json
import gzip
import hashlib
import subprocess
import sys
import unittest
from unittest.mock import patch

import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_optimistic_dispatch as dispatch
import card_agent_optimistic_execution as execution
import card_agent_optimistic_frontier as frontier
import card_agent_optimistic_intake as intake
import card_agent_optimistic_transfer_plan as planning
import card_agent_optimistic_transfer as transfer
import card_agent_lane_claims as lane_claims
import card_agent_claim_ready as claim_ready
import card_agent_store as store
import test_card_agent_optimistic_frontier as fixtures


class TransferTests(unittest.TestCase):
    def setUp(self):
        fixtures.FrontierTests.setUp(self)
        inventory=frontier.plan(self.legacy,self.snapshot,['TST'])
        approval={'inventory_digest':inventory['evidence_digest'],
            'oracle_ids':sorted(c['oracle_id'] for job in self.jobs for c in job['cards']),
            'source_jobs':sorted(j['job_id'] for j in self.jobs),'max_cards':8,'max_source_jobs':16,
            'owner':'optimistic-canary-transferred','approved_by':'operator','reason':'new checked handoff'}
        self.plan=planning.plan(self.legacy,self.database,self.snapshot,['TST'],approval)
        self.decision={'plan_digest':self.plan['plan_digest'],'decision':'handoff-investigation',
            'authority':None,
            'approved_by':'trusted operator','reason':'retain prior history and authorize new bounded investigation implementation',
            'max_editor_attempts':1}

    def prepare(self):
        return transfer.prepare(self.plan,self.decision)

    def test_real_generated_admission_retains_claims_jobs_attempts_and_spend(self):
        value=self.prepare()
        with closing(intake.readonly(self.legacy)) as db:
            original={table:[tuple(r) for r in db.execute('SELECT * FROM '+table+' ORDER BY rowid')]
                      for table in ('jobs','claims','attempts','job_cards')}
        result=transfer.apply(self.database,value)
        self.assertEqual(result['status'],'admitted')
        self.assertEqual(transfer.apply(self.database,value)['status'],'already-admitted')
        with closing(intake.readonly(self.legacy)) as db:
            for table,rows in original.items():
                self.assertEqual(rows,[tuple(r) for r in db.execute('SELECT * FROM '+table+' ORDER BY rowid')])
            self.assertEqual(db.execute('SELECT COUNT(*) FROM owner_reservations').fetchone()[0],8)
            cutover.require(db,transfer.reservation(value))
            self.assertEqual(len(intake.packets.excluded_oracles(db,['TST'])),8)
        for job in value['jobs']:
            self.assertTrue(any(p.startswith('fixtures/card-support/') for p in job['path_grant']['exact']))
            with closing(staging.connect(self.database)) as db:
                binding=dispatch.approved(db,job['job_id'])
                self.assertEqual(binding['approval'],value['manifest_digest'])

    def test_crash_after_disposition_reservation_replays_without_new_disposition(self):
        value=self.prepare()
        with patch.object(staging,'admit_in_transaction',side_effect=RuntimeError('interrupted')):
            with self.assertRaises(RuntimeError):
                transfer.apply(self.database,value)
        with closing(intake.readonly(self.legacy)) as db:
            self.assertEqual(transfer.pending(db,value['owner']),value)
            self.assertTrue(transfer.blocked_job(db,self.jobs[0]['job_id']))
        with patch.object(transfer,'prepare',side_effect=AssertionError('must replay exact intent')):
            self.assertEqual(transfer.apply(self.database,value)['status'],'admitted')

    def test_campaign_waits_for_interrupted_transfer_intent(self):
        import card_agent_optimistic_campaign as campaign
        campaign.approve(self.database,self.legacy,self.repo,self.snapshot,{'sets':['TST'],
            'max_total_cards':16,'max_cohorts':2,'owner_prefix':'optimistic-canary-other-campaign',
            'approved_by':'test','reason':'bounded normal intake'})
        value=self.prepare()
        with patch.object(staging,'admit_in_transaction',side_effect=RuntimeError('interrupted')):
            with self.assertRaises(RuntimeError):
                transfer.apply(self.database,value)
        with patch.object(intake,'plan',side_effect=AssertionError('no competing cohort')):
            result=campaign.tick(self.database,self.legacy,'optimistic-canary-other-campaign')
        self.assertEqual(result['status'],'held')
        self.assertEqual(result['owner'],value['owner'])

    def test_crash_after_staging_commit_repairs_only_missing_legacy_receipt(self):
        value=self.prepare()
        original=store.record_event
        def fail(db,entity,identity,kind,payload):
            if kind==transfer.COMPLETED:
                raise RuntimeError('transport commit lost')
            return original(db,entity,identity,kind,payload)
        with patch.object(store,'record_event',side_effect=fail):
            with self.assertRaises(RuntimeError):
                transfer.apply(self.database,value)
        with patch.object(staging,'admit_in_transaction',side_effect=AssertionError('no duplicate admission')):
            self.assertEqual(transfer.apply(self.database,value)['status'],'already-admitted')

    def test_old_nonlane_and_special_scope_jobs_cannot_be_leased(self):
        value=self.prepare()
        transfer.apply(self.database,value)
        with closing(intake.readonly(self.legacy)) as db:
            row=db.execute('SELECT * FROM jobs WHERE id=?',(self.jobs[0]['job_id'],)).fetchone()
            self.assertFalse(lane_claims.ready(db,row,None))
            self.assertFalse(claim_ready.ready(db,row,None,scope_proposal=row['id']))

    def test_nonlane_respects_reservation_even_without_transfer_marker(self):
        with closing(store.connect(self.legacy)) as db,db:
            row=db.execute('SELECT * FROM jobs WHERE id=?',(self.jobs[0]['job_id'],)).fetchone()
            self.assertTrue(lane_claims.ready(db,row,None))
            db.execute("INSERT INTO owner_reservations VALUES(?,'other-owner','retained',NULL,'old','old')",
                ('oracle:'+self.jobs[0]['cards'][0]['oracle_id'],))
            self.assertFalse(lane_claims.ready(db,row,None))

    def test_changed_history_stops_new_starts_and_changed_manifest_replay(self):
        value=self.prepare()
        transfer.apply(self.database,value)
        with closing(store.connect(self.legacy)) as db,db:
            db.execute("UPDATE jobs SET failure_reason='changed after disposition' WHERE id=?",(self.jobs[0]['job_id'],))
        with closing(intake.readonly(self.legacy)) as db:
            with self.assertRaisesRegex(ValueError,'source jobs'):
                cutover.require(db,transfer.reservation(value))
        changed={**value,'disposition':{**value['disposition'],'reason':'different'}}
        changed['manifest_digest']=transfer.manifest_digest(changed)
        with self.assertRaisesRegex(ValueError,'different exact intent'):
            transfer.apply(self.database,changed)

    def test_explicit_new_editor_allowance_does_not_reset_old_attempts(self):
        fixtures.FrontierTests.attempt(self)
        approval={**self.plan['approval'],'inventory_digest':frontier.plan(self.legacy,self.snapshot,['TST'])['evidence_digest']}
        self.plan=planning.plan(self.legacy,self.database,self.snapshot,['TST'],approval)
        self.decision['plan_digest']=self.plan['plan_digest']
        value=self.prepare()
        transfer.apply(self.database,value)
        with closing(intake.readonly(self.legacy)) as db:
            old=db.execute("SELECT state_json FROM attempts WHERE id='attempt'").fetchone()
            self.assertEqual(json.loads(old[0])['usage']['estimated_usd'],0.08)
            self.assertEqual(db.execute('SELECT COUNT(*) FROM attempts').fetchone()[0],1)
        job=value['jobs'][0]['job_id']
        with closing(staging.connect(self.database)) as db,db:
            db.execute("UPDATE packets SET status='parked' WHERE id=?",(job,))
        with self.assertRaisesRegex(ValueError,'budget exhausted'):
            execution.retry(self.database,'editor',job,'new retry not authorized')

    def test_global_pause_no_disposition_or_reservation(self):
        value=self.prepare()
        with closing(store.connect(self.legacy)) as db,db:
            db.execute('UPDATE queue_control SET leasing_paused=1')
        self.assertEqual(transfer.apply(self.database,value)['status'],'held')
        with closing(intake.readonly(self.legacy)) as db:
            self.assertIsNone(transfer.pending(db,value['owner']))
            self.assertEqual(db.execute('SELECT COUNT(*) FROM owner_reservations').fetchone()[0],0)

    def test_foundation_or_missing_catalog_route_is_explicit_not_silently_dropped(self):
        original=intake.packets.sources.catalog_pool
        def pool(*args,**kwargs):
            inputs,jobs,verified=original(*args,**kwargs)
            return inputs,{},verified
        with patch.object(intake.packets.sources,'catalog_pool',side_effect=pool):
            value=self.prepare()
        self.assertEqual(value['status'],'route-required')
        self.assertEqual(len(value['unsupported_oracles']),8)
        self.assertIn('foundation',value['route'])
        self.assertFalse(value['apply_authorized'])
        with self.assertRaises(ValueError):
            transfer.apply(self.database,value)

    def test_tampered_grants_are_not_admitted(self):
        value=self.prepare()
        value['jobs'][0]['path_grant']['exact'].append('forbidden.rs')
        value['manifest_digest']=transfer.manifest_digest(value)
        with self.assertRaises(ValueError):
            transfer.apply(self.database,value)

    def test_changed_selected_attempt_or_queue_authority_blocks(self):
        value=self.prepare()
        fixtures.FrontierTests.attempt(self)
        with self.assertRaisesRegex(ValueError,'selected transfer lineage'):
            transfer.apply(self.database,value)
        with closing(store.connect(self.legacy)) as db,db:
            db.execute("UPDATE queue_control SET lease_authority='other-authority'")
        with self.assertRaisesRegex(ValueError,'lease authority'):
            transfer.apply(self.database,value)

    def test_unrelated_frontier_progress_does_not_invalidate_selected_handoff(self):
        # Add a real third generated historical packet, while selecting only the original eight cards.
        cards=[json.loads(line) for line in gzip.decompress(self.snapshot.read_bytes()).splitlines()]
        for index in range(9,13):
            cards.append({**cards[0],'oracle_id':f'30000000-0000-4000-8000-{index:012d}',
                'id':f'printing-{index}','name':f'Card {index}','collector_number':str(index)})
        packed=gzip.compress(('\n'.join(json.dumps(c) for c in cards)+'\n').encode(),mtime=0)
        self.snapshot.write_bytes(packed)
        checksum=hashlib.sha256(packed).hexdigest()
        (self.repo/'fixtures/cards/sets/TST/audit.json').write_text(json.dumps({'schema_version':3,
            'cards':[{'oracle_id':c['oracle_id'],'name':c['name'],'status':'parsed','blockers':[]} for c in cards]}))
        (self.repo/'fixtures/cards/sets/TST/candidates.jsonl').write_text('\n'.join(json.dumps(c) for c in cards)+'\n')
        path=self.repo/'fixtures/card-support/TST/collection.json'
        value=json.loads(path.read_text())
        path.write_text(json.dumps({**value,'oracle_card_count':12,'membership_source_sha256':checksum}))
        path=self.repo/'research/snapshot-manifest.json'
        value=json.loads(path.read_text())
        value['entries']['default_cards']['sha256']=checksum
        path.write_text(json.dumps(value))
        staging.git(self.repo,'add','.')
        staging.git(self.repo,'commit','-qm','Expanded retained source fixture')
        base=staging.git(self.repo,'rev-parse','HEAD')
        with closing(staging.connect(self.database)) as db,db:
            db.execute('UPDATE staging_config SET base=?',(base,))
        _,possible,_=intake.packets.sources.catalog_pool(self.repo,base,self.snapshot,['TST'],
            excluded_oracles=[c['oracle_id'] for c in cards[:8]])
        extra=intake.packets.packet_identity(list(possible.values())[-1])
        with closing(store.connect(self.legacy)) as db,db:
            source=db.execute('SELECT id FROM sources LIMIT 1').fetchone()[0]
            db.execute('UPDATE sources SET digest=?',(checksum,))
            db.execute('UPDATE set_inventory SET total_cards=12')
            for card in cards[8:]:
                db.execute("INSERT INTO card_identities VALUES(?,?,'unsupported',?,'old','old')",(card['oracle_id'],card['name'],source))
                db.execute("INSERT INTO card_sets VALUES(?,'TST','',?)",(card['oracle_id'],source))
            db.execute("INSERT INTO waves VALUES('extra-wave','TST',?,1,'old')",(base,))
            intake.packets.sources.coordinator.insert_job(db,'extra-wave',extra)
            db.execute("UPDATE jobs SET status='needs_review' WHERE id=?",(extra['job_id'],))
        approval={**self.plan['approval'],'inventory_digest':frontier.plan(self.legacy,self.snapshot,['TST'])['evidence_digest']}
        self.plan=planning.plan(self.legacy,self.database,self.snapshot,['TST'],approval)
        self.decision['plan_digest']=self.plan['plan_digest']
        prepared=self.prepare()
        with closing(store.connect(self.legacy)) as db,db:
            db.execute("UPDATE card_identities SET implementation_status='needs_review' WHERE oracle_id=?",(cards[-1]['oracle_id'],))
            db.execute('INSERT INTO attempts VALUES(?,?,?,?,?,?,?,?,?,?,?)',('unrelated-attempt',extra['job_id'],1,
                'editor','needs_review','worker',base,json.dumps({'usage':{'estimated_usd':0.42}}),'old','old','done'))
        self.assertNotEqual(frontier.plan(self.legacy,self.snapshot,['TST'])['evidence_digest'],approval['inventory_digest'])
        self.assertEqual(self.prepare(),prepared)
        self.assertEqual(transfer.apply(self.database,prepared)['status'],'admitted')

    def test_cli_help(self):
        result=subprocess.run([sys.executable,str(transfer.__file__).replace('card_agent_optimistic_transfer.py','card-agent-optimistic-transfer.py'),'--help'],
            capture_output=True,text=True,check=True,timeout=15)
        self.assertIn('old spend/attempts never reset',' '.join(result.stdout.split()))
