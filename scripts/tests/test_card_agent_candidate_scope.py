"""Exact test-scope additions do not renew candidate or epoch authority."""
from contextlib import closing
import copy
import json
from pathlib import Path
import unittest
from unittest import mock

import test_card_agent_candidate_continuation as fixtures
from test_card_agent_candidate_continuation import coordinator, store
import card_agent_candidate_scope as scope
import card_agent_draft as draft
import card_agent_draft_queue as queue
import test_card_agent_epoch_repair as epoch_fixtures

TEST_PATH = 'crates/vizier-magic-wire/src/wire/checkpoint_evaluation_draw_chain_tests.rs'
SELECTOR = 'vizier-magic-wire::wire::checkpoint::tests::evaluation_tests::draw_chains::existing_fixture'


class CandidateScopeTests(unittest.TestCase):
    lease = fixtures.CandidateContinuationTests.lease
    events = fixtures.CandidateContinuationTests.events
    claim = fixtures.CandidateContinuationTests.claim
    history = fixtures.CandidateContinuationTests.history

    def git(self, *args):
        if args == ('add', '.') and not (self.repo/TEST_PATH).exists():
            path = self.repo/TEST_PATH
            path.parent.mkdir(parents=True)
            path.write_text('#[test]\nfn existing_fixture() {}\n')
            (path.parent/'linked_tests.rs').symlink_to(path.name)
        return fixtures.CandidateContinuationTests.git(self, *args)

    def setUp(self):
        fixtures.CandidateContinuationTests.setUp(self)
        self.path = self.root/'scope.json'
        self.document = {'contract': scope.CONTRACT, 'job_id': self.job['job_id'],
            'job_sha256': scope.digest(self.job), 'candidate_id': self.candidate_id,
            'candidate_commit': self.commit, 'candidate_bundle_sha256': self.candidate['bundle_sha256'],
            'validation_id': self.validation_id, 'approved_by': 'test-owner',
            'reason': 'Reduce irrelevant fixture setup; preserve all assertions, choices, replay and unchanged timing limits.',
            'added_paths': [TEST_PATH], 'added_evidence': {'compiler_tests': [], 'roundtrip_tests': [], 'runtime_tests': [SELECTOR]}}
        self.write()

    def write(self):
        self.path.write_text(json.dumps(self.document))

    def authorize(self, **options):
        return fixtures.CandidateContinuationTests.authorize(self, scope_amendment=self.path, **options)

    def current_job(self):
        with closing(store.connect(self.database)) as db:
            return json.loads(db.execute('SELECT job_json FROM jobs WHERE id=?', (self.job['job_id'],)).fetchone()[0])

    def test_exact_candidate_restores_under_added_test_grant_without_history_credit(self):
        before = self.history()
        self.authorize()
        after = self.history()
        self.assertEqual({k:v for k,v in before.items() if k != 'claims'}, {k:v for k,v in after.items() if k != 'claims'})
        self.assertEqual(len(after['claims']), len(before['claims'])+1)
        changed = self.current_job()
        self.assertEqual({k:v for k,v in changed.items() if k not in {'path_grant','evidence'}},
                         {k:v for k,v in self.job.items() if k not in {'path_grant','evidence'}})
        self.assertIn(TEST_PATH, changed['path_grant']['required'])
        self.assertIn(SELECTOR, changed['evidence']['runtime_tests'])
        envelope = self.claim()
        _, checkpoint = draft.validate_continuation(envelope, changed, 'attempt-retry')
        self.assertEqual(checkpoint['verification'], 'unverified')
        self.assertEqual([row['path'] for row in checkpoint['files']], [self.relative])
        worktree = self.root/'continued'
        self.git('worktree','add','--quiet','--detach',str(worktree),self.job['base_ref'])
        draft.restore({'worktree':worktree,'continuation':self.root/'receipt.json','continuation_notes':self.root/'notes.json'},
                      {**changed,'base_commit':changed['base_ref'],'attempt_id':'attempt-retry'},envelope)
        self.assertEqual((worktree/self.relative).read_bytes(), self.fixture.read_bytes())
        self.assertEqual((worktree/TEST_PATH).read_bytes(), (self.repo/TEST_PATH).read_bytes())
        approval = self.events('candidate-retry-authorized')[0]
        self.assertEqual(approval['prior_job']['automatic_validation_retries'], 1)
        self.assertEqual(approval['scope_amendment']['prior_job'], self.job)
        self.assertEqual(self.events(scope.EVENT)[0]['document'], self.document)
        coordinator.fail_job(self.database,self.job['job_id'],'worker-retry','fixture failure')
        with self.assertRaisesRegex(ValueError, 'another automatic editor retry'):
            coordinator.retry_job(self.database,self.job['job_id'],automatic_limit=1)

    def test_stale_binding_malformed_and_production_grants_reject(self):
        original = copy.deepcopy(self.document)
        changes = [lambda d:d.update(job_sha256='0'*64), lambda d:d.update(candidate_id='another:g1'),
            lambda d:d.update(candidate_commit='0'*40), lambda d:d.update(candidate_bundle_sha256='0'*64),
            lambda d:d.update(validation_id='old:v1'), lambda d:d.update(approved_by=' '),
            lambda d:d.update(reason=''), lambda d:d.update(job={'job_id':'replacement'}),
            lambda d:d.update(added_paths=['crates/vizier-magic-wire/src/wire/checkpoint.rs']),
            lambda d:d.update(added_paths=['policy/test-budgets.json']),
            lambda d:d.update(added_paths=['../crates/example/src/a_tests.rs']),
            lambda d:d.update(added_paths=[TEST_PATH,TEST_PATH]),
            lambda d:d.update(added_paths=['crates/vizier-magic-wire/src/wire/missing_tests.rs']),
            lambda d:d.update(added_paths=['crates/vizier-magic-wire/src/wire/linked_tests.rs']),
            lambda d:d['added_evidence'].update(runtime_tests=['wrong-package::fixture']),
            lambda d:d['added_evidence'].update(performance_workloads=[]),
            lambda d:d.update(added_paths=[self.relative])]
        for change in changes:
            with self.subTest(change=change):
                self.document=copy.deepcopy(original);change(self.document);self.write()
                with self.assertRaises((ValueError, OSError)):
                    self.authorize()
        self.assertEqual(self.events(scope.EVENT), [])
        self.assertEqual(self.current_job(),self.job)

    def test_scope_document_symlink_and_size_reject(self):
        real=self.root/'original.json';real.write_bytes(self.path.read_bytes())
        self.path.unlink();self.path.symlink_to(real)
        with self.assertRaises(OSError):self.authorize()
        self.path.unlink();self.path.write_bytes(b' '*65537)
        with self.assertRaisesRegex(ValueError,'size bound'):self.authorize()

    def test_claim_conflict_and_reservation_are_atomic(self):
        key='path:'+TEST_PATH
        with closing(store.connect(self.database)) as db,db:
            db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) SELECT 'other',wave_id,kind,route,priority,'proposed',job_json,created_at,updated_at FROM jobs LIMIT 1")
            db.execute('INSERT INTO claims VALUES(?,?,?)',(key,'other','path'))
        with self.assertRaisesRegex(ValueError,'ownership/reservation'):self.authorize()
        with closing(store.connect(self.database)) as db,db:
            db.execute('DELETE FROM claims WHERE claim_key=?',(key,))
            db.execute('INSERT INTO owner_reservations VALUES(?,?,?,?,?,?)',(key,'other','reserved',None,store.now(),store.now()))
        with self.assertRaisesRegex(ValueError,'ownership/reservation'):self.authorize()
        self.assertEqual(self.current_job(),self.job)
        with closing(store.connect(self.database)) as db,db:db.execute('UPDATE owner_reservations SET expires_epoch=-1')
        self.authorize()

    def test_scope_document_and_claim_races_reject_before_requeue(self):
        original=queue.prepare_candidate_retry
        def raced(*args,**kwargs):
            prepared=original(*args,**kwargs)
            self.document['reason']='Changed after preparation';self.write()
            return prepared
        with mock.patch.object(queue,'prepare_candidate_retry',side_effect=raced):
            with self.assertRaisesRegex(ValueError,'boundary changed'):self.authorize()
        self.assertEqual(self.current_job(),self.job)
        self.assertEqual(self.events(scope.EVENT),[])
        def reserved(*args,**kwargs):
            prepared=original(*args,**kwargs)
            with closing(store.connect(self.database)) as db,db:
                db.execute('INSERT INTO owner_reservations VALUES(?,?,?,?,?,?)',('path:'+TEST_PATH,'other','raced',None,store.now(),store.now()))
            return prepared
        with mock.patch.object(queue,'prepare_candidate_retry',side_effect=reserved):
            with self.assertRaisesRegex(ValueError,'ownership/reservation'):self.authorize()
        self.assertEqual(self.events(scope.EVENT),[])
        with closing(store.connect(self.database)) as db,db:
            db.execute('DELETE FROM owner_reservations')
        def claimed(*args,**kwargs):
            prepared=original(*args,**kwargs)
            with closing(store.connect(self.database)) as db,db:
                db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) SELECT 'other',wave_id,kind,route,priority,'proposed',job_json,created_at,updated_at FROM jobs LIMIT 1")
                db.execute('INSERT INTO claims VALUES(?,?,?)',('path:'+TEST_PATH,'other','path'))
            return prepared
        with mock.patch.object(queue,'prepare_candidate_retry',side_effect=claimed):
            with self.assertRaisesRegex(ValueError,'ownership/reservation'):self.authorize()
        self.assertEqual(self.current_job(),self.job)

    def test_claim_checks_new_owner_and_retained_document_at_issuance(self):
        self.authorize()
        store.set_leasing_paused(self.database,False,'claim')
        self.lease('worker-retry','attempt-retry')
        with closing(store.connect(self.database)) as db,db:
            db.execute('DELETE FROM claims WHERE claim_key=?',('path:'+TEST_PATH,))
        with self.assertRaisesRegex(ValueError,'every declared claim'):
            queue.retained_draft_continuation(self.database,self.job['job_id'],'worker-retry','attempt-retry',repo=self.repo)
        with closing(store.connect(self.database)) as db,db:
            db.execute('INSERT INTO claims VALUES(?,?,?)',('path:'+TEST_PATH,self.job['job_id'],'path'))
            db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) SELECT 'other',wave_id,kind,route,priority,'proposed',job_json,created_at,updated_at FROM jobs LIMIT 1")
            db.execute("UPDATE claims SET job_id='other' WHERE claim_key=?",('path:'+TEST_PATH,))
        with self.assertRaisesRegex(ValueError,'every declared claim'):
            queue.retained_draft_continuation(self.database,self.job['job_id'],'worker-retry','attempt-retry',repo=self.repo)
        with closing(store.connect(self.database)) as db,db:
            db.execute('UPDATE claims SET job_id=? WHERE claim_key=?',(self.job['job_id'],'path:'+TEST_PATH))
        self.path.write_text('{}')
        with self.assertRaisesRegex(ValueError,'missing or corrupt'):
            queue.retained_draft_continuation(self.database,self.job['job_id'],'worker-retry','attempt-retry',repo=self.repo)

    def test_amendment_is_once_per_job_and_never_automatic(self):
        with closing(store.connect(self.database)) as db:
            state=queue.candidate_retry_state(db,self.job['job_id'],self.candidate_id,self.validation_id)
        with self.assertRaises(ValueError):self.authorize(automatic_limit=1)
        self.authorize()
        with closing(store.connect(self.database)) as db:
            with self.assertRaisesRegex(ValueError,'already spent'):scope.prepare(db,self.path,state,self.repo)
        args=coordinator.argument_parser().parse_args(['retry',str(self.database),self.job['job_id'],'--scope-amendment',str(self.path)])
        self.assertEqual(args.scope_amendment,self.path)
        with self.assertRaisesRegex(ValueError,'requires candidate'):
            coordinator.retry_job(self.database,self.job['job_id'],scope_amendment=self.path)


class EpochScopeHandoffTests(unittest.TestCase):
    setUp = epoch_fixtures.EpochRepairTests.setUp
    build_once = epoch_fixtures.EpochRepairTests.build_once
    admit = epoch_fixtures.EpochRepairTests.admit
    validated_replacement = epoch_fixtures.EpochRepairTests.validated_replacement

    def retained_scope(self, *, authorized=True):
        self.admit()
        candidate_id = self.validated_replacement()
        original = self.manifest['replacements'][0]['job']
        with closing(store.connect(self.db)) as db,db:
            admitted = json.loads(epoch_fixtures.repair.pending(db,self.epoch)['payload_json'])
            candidate = dict(db.execute('SELECT * FROM candidates WHERE id=?',(candidate_id,)).fetchone())
            document = {'contract':scope.CONTRACT,'job_id':original['job_id'],'job_sha256':scope.digest(original),
                'candidate_id':candidate_id,'candidate_commit':candidate['commit_hash'],
                'candidate_bundle_sha256':candidate['bundle_digest'],'validation_id':candidate_id+':v1',
                'approved_by':'owner','reason':'Retained test-only owner decision for the admitted repair.',
                'added_paths':[TEST_PATH],
                'added_evidence':{'compiler_tests':[],'roundtrip_tests':[],'runtime_tests':[SELECTOR]}}
            current = scope.amended_job(document,original,candidate,document['validation_id'])
            path = self.root/'retained-scope.json';path.write_text(json.dumps(document))
            receipt = {'path':str(path),'sha256':store.sha256(path),'document':document,
                'prior_job':original,'job':current,'ownership':[],
                'epoch_repair':{'epoch_id':self.epoch,'manifest_digest':admitted['manifest_digest']}}
            # Seed the immutable owner and retry receipts at the completion seam;
            # CandidateScopeTests exercises their real authorization transaction.
            scope.apply(db,receipt)
            if authorized:
                store.record_event(db,'job',original['job_id'],'candidate-retry-authorized',{'scope_amendment':receipt})
        return receipt,admitted

    def test_scope_handoff_preserves_manifest_and_still_requires_verified_repair(self):
        receipt,admitted=self.retained_scope()
        path=self.root/'repair.json';before=path.read_bytes()
        with closing(store.connect(self.db)) as db,db:
            db.execute("UPDATE jobs SET status='candidate-unverified' WHERE id=?",(receipt['job']['job_id'],))
        self.assertEqual(epoch_fixtures.repair.complete(self.db,self.epoch)['status'],'waiting')
        with closing(store.connect(self.db)) as db,db:
            db.execute("UPDATE jobs SET status='verified-candidate' WHERE id=?",(receipt['job']['job_id'],))
            row=db.execute('SELECT verification_json FROM jobs WHERE id=?',(receipt['job']['job_id'],)).fetchone()
            verification=row[0]
            db.execute("UPDATE jobs SET verification_json='{}' WHERE id=?",(receipt['job']['job_id'],))
        with self.assertRaisesRegex(ValueError,'validation does not match'):
            epoch_fixtures.repair.complete(self.db,self.epoch)
        with closing(store.connect(self.db)) as db,db:
            db.execute('UPDATE jobs SET verification_json=? WHERE id=?',(verification,receipt['job']['job_id']))
        self.assertEqual(epoch_fixtures.repair.complete(self.db,self.epoch)['status'],'applied')
        self.assertEqual(path.read_bytes(),before)
        with closing(store.connect(self.db)) as db:
            applied=json.loads(db.execute("SELECT payload_json FROM events WHERE event_type='epoch-repair-applied'").fetchone()[0])
            self.assertEqual(applied['manifest_digest'],admitted['manifest_digest'])
            self.assertEqual(db.execute("SELECT COUNT(*) FROM epoch_builds").fetchone()[0],1)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE kind='semantic-review'").fetchone()[0],1)

    def test_handoff_rejects_wrong_manifest_job_or_missing_authorization(self):
        receipt,admitted=self.retained_scope(authorized=False)
        with closing(store.connect(self.db)) as db,db:
            for identity,digest in ((self.epoch,'0'*64),('another-epoch',admitted['manifest_digest'])):
                with self.assertRaisesRegex(ValueError,'exact test-scope amendment'):
                    scope.require_repair_assignment(db,receipt['prior_job'],receipt['job'],identity,digest)
            changed=copy.deepcopy(receipt['job']);changed['execution_profile']='luna-implement'
            with self.assertRaisesRegex(ValueError,'exact test-scope amendment'):
                scope.require_repair_assignment(db,receipt['prior_job'],changed,self.epoch,admitted['manifest_digest'])
        with self.assertRaisesRegex(ValueError,'no exact candidate retry authorization'):
            epoch_fixtures.repair.complete(self.db,self.epoch)
        with closing(store.connect(self.db)) as db,db:
            store.record_event(db,'job',receipt['job']['job_id'],'candidate-retry-authorized',{'scope_amendment':receipt})
        Path(receipt['path']).write_text('{}')
        with self.assertRaisesRegex(ValueError,'missing or corrupt'):
            epoch_fixtures.repair.complete(self.db,self.epoch)

    def test_active_build_prevents_scope_preparation(self):
        self.admit()
        original=self.manifest['replacements'][0]['job']
        with closing(store.connect(self.db)) as db,db:
            db.execute("UPDATE epoch_builds SET status='building'")
            with self.assertRaisesRegex(ValueError,'no active epoch build'):
                scope.prepare(db,self.root/'unused',{'prior_job':{'job_json':json.dumps(original)}},self.repo)


if __name__=='__main__':unittest.main()
