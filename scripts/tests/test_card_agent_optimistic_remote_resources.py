from contextlib import closing
import copy
import importlib.util
import json
from pathlib import Path
import sqlite3
import sys
from types import SimpleNamespace
import unittest
from unittest.mock import patch

import card_agent_optimistic as staging
import card_agent_optimistic_remote_review as remote
import card_agent_optimistic_execution as execution
import card_agent_process as process
from card_agent_fixtures import OPTIMISTIC_RESOURCES as fixtures
import test_card_agent_optimistic_remote_review as remote_fixtures

spec = importlib.util.spec_from_file_location('local_review_transport',
    Path(__file__).resolve().parents[1]/'card-agent-optimistic-review-local.py')
local = importlib.util.module_from_spec(spec)
spec.loader.exec_module(local)


class RemoteResourceTests(unittest.TestCase):
    setUp = fixtures.OptimisticResourceTests.setUp
    git = fixtures.OptimisticResourceTests.git
    job = fixtures.OptimisticResourceTests.job
    active = fixtures.OptimisticResourceTests.active
    result = remote_fixtures.RemoteReviewTests.result
    status = remote_fixtures.RemoteReviewTests.status

    def prepare(self):
        receipt = {'batch_id':'batch','manifest':{'packets':[{'job':j} for j in self.jobs],
                   'target':self.base},'review':{},'validation':{},'normalization':[],
                   'commit':self.base,'tree':self.git('rev-parse','HEAD^{tree}'),'publishable':False}
        with closing(staging.connect(self.db)) as db, db:
            db.execute('INSERT INTO batches VALUES(?,?,?,?,?)',('batch',json.dumps(receipt['manifest']),
                       'awaiting-review',str(self.repo),json.dumps(receipt)))
        return remote.prepare_review(self.db,'batch')

    def stopped(self,prepared):
        def runner(job,directory):
            process.bounded_run([sys.executable,'-c','pass'],check=True)
            return self.result(prepared)
        return local.run_local(prepared,self.root/'local-review',runner=runner)['stopped_evidence']

    def test_prepare_reserves_model_and_astra_and_result_alone_never_releases(self):
        prepared = self.prepare()
        self.assertEqual(self.active()[0]['resources'],{'model':1,'astra':1})
        self.assertEqual(self.status(),'reviewing')
        remote.accept_review(self.db,'batch',self.result(prepared))
        self.assertEqual(len(self.active()),1)
        proof = self.stopped(prepared)
        first = remote.complete_review_resource(self.db,'batch',proof)
        self.assertEqual(self.active(),[])
        self.assertEqual(remote.complete_review_resource(self.db,'batch',proof),first)

    def test_capacity_hold_does_not_mark_reviewing_or_start_attempt(self):
        with closing(sqlite3.connect(self.legacy)) as db, db:
            db.execute("INSERT INTO jobs VALUES('{}','leased')")
        self.assertEqual(self.prepare()['status'],'held')
        self.assertEqual(self.status(),'awaiting-review')
        with closing(staging.connect(self.db)) as db:
            self.assertFalse(db.execute("SELECT 1 FROM history WHERE kind='independent-review-started'").fetchone())
        self.assertEqual(self.active(),[])

    def test_refused_review_evidence_never_reserves_a_model(self):
        with patch.object(execution, 'review_job', side_effect=ValueError('evidence exceeds transport bound')):
            with self.assertRaisesRegex(ValueError, 'transport bound'):
                self.prepare()
        self.assertEqual(self.status(), 'awaiting-review')
        self.assertEqual(self.active(), [])
        with closing(staging.connect(self.db)) as db:
            self.assertFalse(db.execute("SELECT 1 FROM history WHERE kind='fleet-resource-reserved'").fetchone())

    def test_changed_proposal_releases_the_unused_review_reservation(self):
        acquire = remote.resources.acquire
        def changed(*args, **kwargs):
            result = acquire(*args, **kwargs)
            with closing(staging.connect(self.db)) as db, db:
                row = db.execute('SELECT receipt FROM batches').fetchone()
                receipt = json.loads(row[0]); receipt['normalization'] = [{'changed': True}]
                db.execute('UPDATE batches SET receipt=?', (json.dumps(receipt),))
            return result
        with patch.object(remote.resources, 'acquire', side_effect=changed):
            with self.assertRaisesRegex(ValueError, 'proposal changed'):
                self.prepare()
        self.assertEqual(self.status(), 'awaiting-review')
        self.assertEqual(self.active(), [])

    def test_transport_failure_retains_until_exact_local_stop_and_blocks_retry(self):
        prepared = self.prepare()
        remote.fail_review(self.db,'batch','Transport stopped',job_digest=prepared['job_digest'])
        self.assertEqual(len(self.active()),1)
        execution.retry(self.db,'review','batch','Retry transport')
        self.assertEqual(remote.prepare_review(self.db,'batch')['status'],'held')
        remote.complete_review_resource(self.db,'batch',self.stopped(prepared))
        self.assertEqual(self.active(),[])
        newer = remote.prepare_review(self.db,'batch')
        self.assertNotEqual(newer['job_digest'],prepared['job_digest'])

    def test_model_result_wrong_owner_live_groups_and_premature_stop_fail_closed(self):
        prepared = self.prepare()
        proof = self.stopped(prepared)
        with self.assertRaisesRegex(ValueError,'must be recorded'):
            remote.complete_review_resource(self.db,'batch',proof)
        remote.accept_review(self.db,'batch',self.result(prepared))
        bad_owner = copy.deepcopy(proof)
        bad_owner['owner']['attempt'] = 'different'
        bad_group = copy.deepcopy(proof)
        bad_group['groups'][0]['stopped'] = False
        for bad in (self.result(prepared),bad_owner,bad_group,{**proof,'stopped':False}):
            with self.subTest(proof=bad), self.assertRaises(ValueError):
                remote.complete_review_resource(self.db,'batch',bad)
        self.assertEqual(len(self.active()),1)

    def test_local_uncertain_census_does_not_create_release_evidence(self):
        prepared = self.prepare()
        with patch.object(local,'inspect_group',return_value={'pgid':99,'stopped':False,'evidence':'unavailable'}):
            proof = self.stopped(prepared)
        self.assertFalse(proof['stopped'])
        remote.accept_review(self.db,'batch',self.result(prepared))
        with self.assertRaises(ValueError):
            remote.complete_review_resource(self.db,'batch',proof)
        self.assertEqual(len(self.active()),1)

    def test_local_transport_sends_separate_stop_proof_and_retries_without_model(self):
        prepared = self.prepare()
        self.stopped(prepared)
        sent = []
        def ssh(command,**kwargs):
            self.assertEqual(command[:3],['ssh','-o','BatchMode=yes'])
            value = json.loads(kwargs['input'])
            sent.append(value)
            accepted = remote.accept_review(self.db,'batch',value['result'],stopped_evidence=value['stopped_evidence'])
            return SimpleNamespace(stdout=json.dumps(accepted))
        with patch.object(local.subprocess,'run',side_effect=ssh):
            for _ in range(2):
                local.send(prepared,self.root/'local-review',ssh='trusted-ralph',repo='/executor',database=self.db,batch='batch')
        self.assertEqual(sent[0],sent[1])
        self.assertEqual(self.active(),[])

    def test_negative_semantic_result_stays_rejected_not_transport_retry(self):
        prepared = self.prepare()
        result = self.result(prepared)
        result['result']['decision'] = 'repair'
        def runner(job,directory):
            process.bounded_run([sys.executable,'-c','pass'],check=True)
            return result
        transport = local.run_local(prepared,self.root/'negative-review',runner=runner)
        self.assertEqual(transport['result'],result)
        self.assertIsNone(transport['error'])
        with self.assertRaisesRegex(ValueError,'did not approve'):
            remote.accept_review(self.db,'batch',result,stopped_evidence=transport['stopped_evidence'])
        self.assertEqual(self.status(),'review-rejected')
        self.assertEqual(self.active(),[])

    def test_fail_and_stop_transport_replay_is_idempotent(self):
        prepared = self.prepare()
        proof = self.stopped(prepared)
        for _ in range(2):
            remote.fail_review(self.db,'batch','Transport stopped',job_digest=prepared['job_digest'],stopped_evidence=proof)
        self.assertEqual(self.active(),[])
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='independent-review-failed'").fetchone()[0],1)

    def test_invalid_model_output_is_terminal_even_when_model_process_stopped(self):
        prepared = self.prepare()
        def runner(job,directory):
            directory.mkdir()
            process.bounded_run([sys.executable,'-c','pass'],check=True)
            (directory/'failure.json').write_text(json.dumps({'contract':'card-review-failure-v1',
                'kind':'invalid-result','job_digest':prepared['job_digest'],'reason':'Invalid model output'}))
            raise ValueError('Invalid model output')
        value = local.run_local(prepared,self.root/'invalid-review',runner=runner)
        remote.fail_review(self.db,'batch',value['error'],job_digest=prepared['job_digest'],
                           stopped_evidence=value['stopped_evidence'],output_failure=value['output_failure'])
        self.assertEqual(self.status(),'review-rejected')
        self.assertEqual(self.active(),[])
        with self.assertRaises(ValueError):
            execution.retry(self.db,'review','batch','Not a transport retry')


if __name__ == '__main__':
    unittest.main()
