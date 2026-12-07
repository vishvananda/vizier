from contextlib import closing
import hashlib
import json
import subprocess
import sys
import unittest

import card_agent_optimistic_frontier as frontier
import card_agent_optimistic_intake as intake
import card_agent_store as store
import test_card_agent_optimistic_intake as fixtures


class FrontierTests(unittest.TestCase):
    def setUp(self):
        fixtures.IntakeTests.setUp(self)
        self.jobs=fixtures.IntakeTests.plan(self)['inputs']['jobs']
        with closing(store.connect(self.legacy)) as db,db:
            digest=hashlib.sha256(self.snapshot.read_bytes()).hexdigest()
            source=db.execute("INSERT INTO sources(kind,name,digest,uri,created_at) VALUES('oracle','test',?,?,'old')",
                (digest,str(self.snapshot))).lastrowid
            db.execute("INSERT INTO set_inventory VALUES('TST',?,NULL,8,0,'old')",(source,))
            db.execute('UPDATE card_identities SET source_id=?',(source,))
            db.execute("INSERT INTO waves VALUES('old-wave','TST',?,1,'old')",(self.base,))
            for job in self.jobs:
                intake.packets.sources.coordinator.insert_job(db,'old-wave',job)
            db.execute("UPDATE jobs SET status='needs_review'")

    def plan(self,**kwargs):
        return frontier.plan(self.legacy,self.snapshot,['TST'],**kwargs)

    def test_readonly_complete_evidence_and_no_fresh_exclusion_change(self):
        with closing(intake.readonly(self.legacy)) as db:
            before='\n'.join(db.iterdump())
            excluded=intake.packets.excluded_oracles(db,['TST'])
        report=self.plan()
        self.assertEqual(len(report['cards']),8)
        self.assertEqual({r['classification'] for r in report['cards']},{'investigation-only'})
        self.assertEqual(report['authority'],{'transfer':False,'retry':False,'candidate_reuse_verified':False,'budget_reset':False})
        self.assertEqual(len(report['evidence']['jobs']),2)
        self.assertIn('sha256',report['evidence']['jobs'][0]['job_json'])
        with closing(intake.readonly(self.legacy)) as db:
            self.assertEqual(before,'\n'.join(db.iterdump()))
            self.assertEqual(excluded,intake.packets.excluded_oracles(db,['TST']))

    def test_active_job_and_expired_reservation_stay_active(self):
        with closing(store.connect(self.legacy)) as db,db:
            db.execute("UPDATE jobs SET status='leased',worker='owned' WHERE id=?",(self.jobs[0]['job_id'],))
            oracle=self.jobs[1]['cards'][0]['oracle_id']
            db.execute("INSERT INTO owner_reservations VALUES(?, 'old-owner','retained',-1,'old','old')",('oracle:'+oracle,))
        report=self.plan()
        active={r['oracle_id'] for r in report['cards'] if r['classification']=='active-owner'}
        self.assertTrue({c['oracle_id'] for c in self.jobs[0]['cards']} <= active)
        self.assertIn(oracle,active)

    def test_overlapping_path_reservation_is_active_not_candidate_authority(self):
        with closing(store.connect(self.legacy)) as db,db:
            key='path:'+self.jobs[0]['path_grant']['exact'][0]
            db.execute("INSERT INTO owner_reservations VALUES(?,'other-owner','retained',NULL,'old','old')",(key,))
        report=self.plan()
        self.assertEqual(sum(r['classification']=='active-owner' for r in report['cards']),4)
        self.assertIn(key,{r['claim_key'] for r in report['evidence']['claims']})

    def attempt(self,finished=True):
        with closing(store.connect(self.legacy)) as db,db:
            db.execute('INSERT INTO attempts VALUES(?,?,?,?,?,?,?,?,?,?,?)',
                ('attempt',self.jobs[0]['job_id'],1,'editor','needs_review' if finished else 'editing','worker',self.base,
                 json.dumps({'usage':{'estimated_usd':0.08,'input_tokens':100,'output_tokens':10},'private_prompt':'never export'}),
                 'old','old','done' if finished else None))

    def test_unique_attempt_spend_references_and_changed_evidence_digest(self):
        before=self.plan()['evidence_digest']
        self.attempt()
        report=self.plan()
        self.assertNotEqual(before,report['evidence_digest'])
        self.assertEqual(len(report['evidence']['spend']),1)
        self.assertEqual(report['evidence']['spend'][0]['usage']['estimated_usd'],0.08)
        self.assertNotIn('never export',json.dumps(report))
        self.assertEqual(len(report['cards']),8)

    def test_unfinished_attempt_blocks_even_terminal_job(self):
        self.attempt(False)
        report=self.plan()
        self.assertEqual(sum(r['classification']=='active-owner' for r in report['cards']),4)

    def test_candidate_is_only_proposed_never_verified(self):
        self.attempt()
        with closing(store.connect(self.legacy)) as db,db:
            db.execute("INSERT INTO artifacts VALUES('bundle','application/octet-stream',1,'file:///not-present','old')")
            db.execute('INSERT INTO candidates VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?)',
                ('candidate',self.jobs[0]['job_id'],'attempt',1,self.base,'c'*40,'d'*40,'bundle','verified','{}',None,'old','old'))
        report=self.plan()
        self.assertEqual(sum(r['classification']=='reusable-candidate-proposed' for r in report['cards']),4)
        self.assertFalse(report['authority']['candidate_reuse_verified'])
        self.assertIn('requires existing',report['cards'][0]['reasons'][0])
        with closing(store.connect(self.legacy)) as db,db:
            db.execute("UPDATE candidates SET status='failed'")
        self.assertEqual({r['classification'] for r in self.plan()['cards']},{'investigation-only'})

    def test_bounds_and_snapshot_pin_mismatch_reject(self):
        with self.assertRaisesRegex(ValueError,'bounded'):
            self.plan(max_cards=4)
        with self.snapshot.open('ab') as stream:
            stream.write(b'changed')
        with self.assertRaisesRegex(ValueError,'pins'):
            self.plan()

    def test_cli_only_prints_evidence(self):
        command=[sys.executable,str(frontier.__file__).replace('card_agent_optimistic_frontier.py','card-agent-optimistic-frontier.py'),
                 '--database',str(self.legacy),'--snapshot',str(self.snapshot),'--sets','TST']
        result=subprocess.run(command,check=True,capture_output=True,text=True,timeout=15)
        self.assertEqual(json.loads(result.stdout)['contract'],frontier.CONTRACT)
