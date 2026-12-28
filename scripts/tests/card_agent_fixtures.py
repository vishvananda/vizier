"""Shared builders for card-pipeline tests.

The named fixture namespaces keep stateful builders out of test modules while
the original test files remain discovery shims.
"""

import atexit
import json
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
from types import ModuleType

from card_agent_process import git

# Fixture worktrees must start empty. The host's CoW git shim snapshots
# untracked build caches and research files into worktrees made by tests.
# Override only Git. Prepending /usr/bin also selected an older Cargo that
# ignored config includes in the configured-tool tests.
_system_git = shutil.which('git', path='/usr/bin:/bin')
if _system_git and shutil.which('git') != _system_git:
    _git_dir = tempfile.TemporaryDirectory(prefix='fixture-git-')
    atexit.register(_git_dir.cleanup)
    (Path(_git_dir.name) / 'git').symlink_to(_system_git)
    os.environ['PATH'] = _git_dir.name + os.pathsep + os.environ.get('PATH', '')


def commit(repo, message="fixture", *paths):
    """Commit selected fixture paths and return the resulting commit."""
    git(repo, "add", *(paths or (".",)))
    git(repo, "commit", "-qm", message)
    return git(repo, "rev-parse", "HEAD")


def snapshot(db, *tables):
    """Return deterministic row dictionaries for fixture comparisons."""
    return {table: [dict(row) for row in db.execute(f"SELECT * FROM {table} ORDER BY rowid")]
            for table in tables}


def runner(command, *, cwd=None, input=None, timeout=300):
    """Run a bounded fixture command and return its captured text."""
    return subprocess.run(command, cwd=cwd, input=input, text=True, capture_output=True,
                          timeout=timeout, check=True)


def _optimistic_fixtures():
    fixture = ModuleType("card_agent_fixtures.optimistic")
    import copy
    from contextlib import closing
    import hashlib
    import json
    from pathlib import Path
    import sqlite3
    import subprocess
    import tempfile
    import unittest
    from unittest.mock import patch

    import card_agent_optimistic as staging
    import card_agent_optimistic_execution as execution
    from card_agent_profiles import lane_receipt
    from test_card_agent_epoch_build import job as make_job


    class OptimisticTests(unittest.TestCase):
        def setUp(self):
            self.temp=tempfile.TemporaryDirectory();self.addCleanup(self.temp.cleanup)
            self.root=Path(self.temp.name);self.repo=self.root/'repo';self.repo.mkdir()
            self.git('init','-q');self.git('config','user.name','Test');self.git('config','user.email','test@example.invalid')
            self.path='crates/vizier-content-magic-compiler/src/oracle/shared.rs'
            file=self.repo/self.path;file.parent.mkdir(parents=True);file.write_text('base\n')
            self.git('add','.');self.git('commit','-qm','base')
            self.base=self.git('rev-parse','HEAD');self.db=self.root/'staging.sqlite'
            staging.initialize(self.db,self.repo,self.base,4)

        def git(self,*args):
            return staging.git(self.repo,*args)

        def job(self,name='alpha',number=1):
            value=make_job('DRK',name,f'00000000-0000-4000-8000-{number:012d}',self.path)
            value['base_ref']=self.base
            return value

        def candidate(self,job,text):
            self.git('checkout','--detach',self.base)
            (self.repo/self.path).write_text(text)
            self.git('add','.');self.git('commit','-qm',job['job_id'])
            sha=self.git('rev-parse','HEAD');bundle=self.root/(job['job_id']+'.bundle')
            self.git('bundle','create',str(bundle),'HEAD','^'+self.base)
            implementation={'job_id':job['job_id'],'base_commit':self.base,'commit':sha,
                   'tree':self.git('rev-parse','HEAD^{tree}'),'bundle':str(bundle),
                   'bundle_sha256':hashlib.sha256(bundle.read_bytes()).hexdigest()}
            staging.candidate(self.db,job['job_id'],implementation)
            value={**implementation,'contract':'card-edit-candidate-v1','schema_version':1,
                   'changed_paths':[self.path],'claims':job['claims'],'verification':'unverified',
                   'executor_provenance':{},'execution':lane_receipt('opus-packet-review')}
            with closing(staging.connect(self.db)) as db,db:
                db.execute("UPDATE packets SET status='reviewing' WHERE id=?",(job['job_id'],))
                staging.record(db,'packet-review-started',{'job_id':job['job_id'],
                    'implementation_digest':staging.digest(implementation)})
            receipt={'contract':'card-packet-review-v1','job_id':job['job_id'],
                     'implementation_digest':staging.digest(implementation),
                     'reviewed_digest':staging.digest(value),'result':{'decision':'completed'},
                     'execution':value['execution']}
            staging.reviewed_candidate(self.db,job['job_id'],implementation,value,receipt)
            return value

        def test_disjoint_cards_can_hold_identical_file_grants(self):
            a,b=self.job(),self.job('beta',2)
            staging.admit(self.db,a);staging.admit(self.db,b)
            with closing(staging.connect(self.db)) as db:
                self.assertEqual(db.execute('SELECT COUNT(*) FROM packets').fetchone()[0],2)
                self.assertEqual(db.execute("SELECT COUNT(*) FROM reservations WHERE key LIKE 'path:%'").fetchone()[0],0)
            self.assertEqual(staging.overlap([a,b])['path:'+self.path],[a['job_id'],b['job_id']])

        def test_same_card_is_still_exclusive(self):
            a,b=self.job(),self.job('beta',1)
            staging.admit(self.db,a)
            with self.assertRaisesRegex(ValueError,'exclusive'):
                staging.admit(self.db,b)

        def test_legacy_database_is_untouched(self):
            path=self.root/'legacy.sqlite'
            with closing(sqlite3.connect(path)) as db,db:db.execute('CREATE TABLE jobs(id TEXT)')
            with self.assertRaisesRegex(ValueError,'legacy'):
                staging.initialize(path,self.repo,self.base)
            with closing(sqlite3.connect(path)) as db:
                self.assertEqual(db.execute("SELECT name FROM sqlite_master WHERE type='table'").fetchall(),[('jobs',)])

        def test_changed_job_and_wrong_base_rejected(self):
            a=self.job();staging.admit(self.db,a)
            changed=copy.deepcopy(a);changed['contract_spec']='A different valid implementation contract.'
            with self.assertRaisesRegex(ValueError,'identity changed'):staging.admit(self.db,changed)
            changed['base_ref']='1'*40
            with self.assertRaisesRegex(ValueError,'base'):staging.admit(self.db,changed)

        def test_concurrent_reservation_is_transactional(self):
            from concurrent.futures import ThreadPoolExecutor
            def attempt(job):
                try:staging.admit(self.db,job);return True
                except ValueError:return False
            with ThreadPoolExecutor(2) as pool:
                results=list(pool.map(attempt,[self.job(),self.job('beta',1)]))
            self.assertEqual(sorted(results),[False,True])

        def test_a_batch_may_mix_assignment_bases(self):
            first=self.job();staging.admit(self.db,first);self.candidate(first,'helper_a\n')
            # Main moves on and later packets are admitted on the new base.
            old=self.base
            self.git('checkout','--detach',old);(self.repo/'later.txt').write_text('later\n')
            self.git('add','.');self.git('commit','-qm','later main');self.base=self.git('rev-parse','HEAD')
            staging.advance_base(self.db,self.base)
            second=self.job('beta',2);staging.admit(self.db,second);self.candidate(second,'helper_b\n')
            batch=staging.freeze(self.db,[first['job_id'],second['job_id']],self.base,self.root/'mixed')
            with closing(staging.connect(self.db)) as db:
                manifest=json.loads(db.execute('SELECT manifest FROM batches WHERE id=?',(batch,)).fetchone()[0])
            self.assertNotIn('base',manifest)
            self.assertEqual(manifest['bases'],sorted([old,self.base]))
            self.assertEqual([p['job']['base_ref'] for p in manifest['packets']],[old,self.base])
            # A base the target does not contain is still refused.
            third=self.job('gamma',3);staging.admit(self.db,third);self.candidate(third,'helper_c\n')
            with self.assertRaises(Exception):
                staging.freeze(self.db,[third['job_id']],old,self.root/'behind')

        def test_a_review_pinned_to_a_newer_main_delivers_a_candidate_on_that_main(self):
            """The assignment keeps its base; only the reviewed candidate's parent moves, and only as pinned."""
            job=self.job();staging.admit(self.db,job);assigned=self.base
            self.git('checkout','--detach',assigned);(self.repo/self.path).write_text('luna\n')
            self.git('add','.');self.git('commit','-qm','luna');luna=self.git('rev-parse','HEAD')
            bundle=self.root/'luna.bundle';self.git('bundle','create',str(bundle),'HEAD','^'+assigned)
            implementation={'job_id':job['job_id'],'base_commit':assigned,'commit':luna,'tree':self.git('rev-parse','HEAD^{tree}'),
                            'bundle':str(bundle),'bundle_sha256':hashlib.sha256(bundle.read_bytes()).hexdigest()}
            staging.candidate(self.db,job['job_id'],implementation)
            self.git('checkout','--detach',assigned);(self.repo/'later.txt').write_text('later\n')
            self.git('add','.');self.git('commit','-qm','later main');moved=self.git('rev-parse','HEAD')
            staging.advance_base(self.db,moved)
            def reviewed(base):
                self.git('checkout','--detach',base);(self.repo/self.path).write_text('opus on '+base[:7]+'\n')
                self.git('add','.');self.git('commit','-qm','opus');sha=self.git('rev-parse','HEAD')
                out=self.root/(base[:7]+'.bundle');self.git('bundle','create',str(out),'HEAD','^'+base)
                value={'job_id':job['job_id'],'base_commit':base,'commit':sha,'tree':self.git('rev-parse','HEAD^{tree}'),
                       'bundle':str(out),'bundle_sha256':hashlib.sha256(out.read_bytes()).hexdigest(),
                       'contract':'card-edit-candidate-v1','schema_version':1,'changed_paths':[self.path],
                       'claims':job['claims'],'verification':'unverified','executor_provenance':{},
                       'execution':lane_receipt('opus-packet-review')}
                receipt={'contract':'card-packet-review-v1','job_id':job['job_id'],
                         'implementation_digest':staging.digest(implementation),'reviewed_digest':staging.digest(value),
                         'result':{'decision':'completed'},'execution':value['execution']}
                return value,receipt
            with closing(staging.connect(self.db)) as db,db:
                db.execute("UPDATE packets SET status='reviewing' WHERE id=?",(job['job_id'],))
                staging.record(db,'packet-review-started',{'job_id':job['job_id'],'review_base':moved,
                    'implementation_digest':staging.digest(implementation)})
            # A review pinned to the moved main may not hand back work on any other base.
            stale,stale_receipt=reviewed(assigned)
            with self.assertRaisesRegex(ValueError,'differs from its packet assignment'):
                staging.reviewed_candidate(self.db,job['job_id'],implementation,stale,stale_receipt)
            value,receipt=reviewed(moved)
            staging.reviewed_candidate(self.db,job['job_id'],implementation,value,receipt)
            batch=staging.freeze(self.db,[job['job_id']],moved,self.root/'pinned')
            with closing(staging.connect(self.db)) as db:
                manifest=json.loads(db.execute('SELECT manifest FROM batches WHERE id=?',(batch,)).fetchone()[0])
                self.assertEqual(staging.review_base(db,job['job_id'],job),moved)
            self.assertEqual((manifest['base'],manifest['packets'][0]['job']['base_ref']),(moved,assigned))
            self.assertEqual(staging.prepare(self.db,batch)['status'],'merging')  # a clean merge, no conflict

        def test_a_prepare_that_could_not_record_its_result_runs_again(self):
            """2026-09-20: the last write found the database locked, and every retry refused the existing worktree."""
            a,b=self.job(),self.job('beta',2)
            for j in (a,b):staging.admit(self.db,j)
            self.candidate(a,'helper_a\n');self.candidate(b,'helper_b\n')
            root=self.root/'merge'
            batch=staging.freeze(self.db,[a['job_id'],b['job_id']],self.base,root)
            with patch.object(staging,'record',side_effect=sqlite3.OperationalError('database is locked')):
                with self.assertRaises(sqlite3.OperationalError):
                    staging.prepare(self.db,batch)
            self.assertTrue(root.exists())
            with closing(staging.connect(self.db)) as db:
                self.assertEqual(db.execute('SELECT status FROM batches WHERE id=?',(batch,)).fetchone()[0],'frozen')
                self.assertEqual(db.execute('PRAGMA journal_mode').fetchone()[0],'wal')
            self.assertEqual(staging.prepare(self.db,batch)['status'],'conflict')

        def test_conflict_retained_then_refactor_sealed_without_publication(self):
            a,b=self.job(),self.job('beta',2)
            for j in (a,b):staging.admit(self.db,j)
            ca=self.candidate(a,'helper_a\n');cb=self.candidate(b,'helper_b\n')
            root=self.root/'merge'
            batch=staging.freeze(self.db,[a['job_id'],b['job_id']],self.base,root)
            result=staging.prepare(self.db,batch)
            self.assertEqual(result['status'],'conflict')
            (root/self.path).write_text('shared_helper_for_a_and_b\n')
            staging.git(root,'add',self.path);staging.git(root,'commit','-qm','Consolidate both helpers')
            manifest=json.loads(Path(result['packet']).read_text())
            report={'target':staging.git(root,'rev-parse','HEAD'),'manifest_digest':staging.digest(manifest),
                    'obligations':manifest['obligations'],'resolutions':{key:'Both callers use the consolidated helper' for key in manifest['overlaps']},
                    'remaining_duplication':[]}
            missing=copy.deepcopy(report);missing['obligations'].pop(a['job_id'])
            with self.assertRaisesRegex(ValueError,'all original'):staging.seal(self.db,batch,missing)
            duplicate=copy.deepcopy(report);duplicate['remaining_duplication']=['helper_b']
            with self.assertRaisesRegex(ValueError,'duplication'):staging.seal(self.db,batch,duplicate)
            receipt=staging.seal(self.db,batch,report)
            self.assertFalse(receipt['publishable'])
            self.assertEqual(receipt['status'],'requires-combined-validation')
            for candidate in (ca,cb):
                staging.git(root,'merge-base','--is-ancestor',candidate['commit'],receipt['commit'])

        def test_capacity_can_be_raised_for_a_rolling_campaign(self):
            for index in range(4):
                staging.admit(self.db,self.job(f'card{index}',index+10))
            with self.assertRaisesRegex(ValueError,'capacity'):staging.admit(self.db,self.job('extra',20))
            self.assertEqual(staging.set_capacity(self.db,24),{'previous':4,'capacity':24})
            staging.admit(self.db,self.job('extra',20))
            # Two whole-backlog batches (2026-10-21): one integrating while the next is edited and reviewed.
            self.assertEqual(staging.set_capacity(self.db,256)['capacity'],256)
            with self.assertRaisesRegex(ValueError,'2–256'):staging.set_capacity(self.db,257)

        def test_the_base_advances_only_to_a_descendant(self):
            a=self.job();staging.admit(self.db,a)
            (self.repo/self.path).write_text('main moved\n')
            self.git('commit','-qam','Main moves');moved=self.git('rev-parse','HEAD')
            self.assertEqual(staging.advance_base(self.db,moved),{'previous':self.base,'base':moved})
            with self.assertRaisesRegex(ValueError,'base'):staging.admit(self.db,self.job('beta',2))
            self.git('checkout','-q','--orphan','other');self.git('commit','-qm','Unrelated','--allow-empty')
            with self.assertRaises(subprocess.CalledProcessError):
                staging.advance_base(self.db,self.git('rev-parse','HEAD'))

        def test_capacity_pause_and_immutable_candidate(self):
            a=self.job();staging.admit(self.db,a);value=self.candidate(a,'changed\n')
            staging.candidate(self.db,a['job_id'],value)
            changed={**value,'tree':'0'*40}
            with self.assertRaisesRegex(ValueError,'immutable'):staging.candidate(self.db,a['job_id'],changed)
            with closing(staging.connect(self.db)) as db,db:db.execute('UPDATE staging_config SET paused=1')
            with self.assertRaisesRegex(ValueError,'paused'):staging.admit(self.db,self.job('beta',2))

        def test_validation_failure_blocks_publication(self):
            import sys
            a=self.job();staging.admit(self.db,a);self.candidate(a,'implementation\n')
            root=self.root/'merge';batch=staging.freeze(self.db,[a['job_id']],self.base,root)
            prepared=staging.prepare(self.db,batch)
            manifest=json.loads(Path(prepared['packet']).read_text())
            staging.seal(self.db,batch,{'target':staging.git(root,'rev-parse','HEAD'),
                'manifest_digest':staging.digest(manifest),'obligations':manifest['obligations'],
                'resolutions':{},'remaining_duplication':[]})
            with patch('card_agent_snapshots.materialize'),patch.object(execution,'normalize_publication'),patch.object(execution,'validation_commands',
                    return_value=[(sys.executable,'-c','raise SystemExit(1)')]):
                with self.assertRaises(subprocess.CalledProcessError):execution.validate(self.db,batch)
            with closing(staging.connect(self.db)) as db:
                self.assertEqual(db.execute('SELECT status FROM batches').fetchone()[0],'validation-failed')
                self.assertTrue(db.execute("SELECT 1 FROM history WHERE kind='combined-validation-failed'").fetchone())

        def test_failed_packet_parks_without_blocking_another_packet(self):
            a,b=self.job(),self.job('beta',2)
            for j in (a,b):staging.admit(self.db,j)
            with patch.object(execution,'bounded_run',side_effect=subprocess.CalledProcessError(1,['worker'])):
                with self.assertRaises(subprocess.CalledProcessError):
                    execution.run_packet(self.db,a['job_id'],self.root/'attempt')
            with closing(staging.connect(self.db)) as db:
                statuses=dict(db.execute('SELECT id,status FROM packets').fetchall())
            self.assertEqual(statuses[a['job_id']],'parked')
            self.assertEqual(statuses[b['job_id']],'queued')

        def test_frozen_packet_cannot_enter_two_batches(self):
            a=self.job();staging.admit(self.db,a);self.candidate(a,'implementation\n')
            staging.freeze(self.db,[a['job_id']],self.base,self.root/'first')
            with self.assertRaisesRegex(ValueError,'Opus-reviewed candidates'):
                staging.freeze(self.db,[a['job_id']],self.base,self.root/'second')

        def test_schema_claims_overlap_and_only_cards_stay_exclusive(self):
            a,b,c=self.job(),self.job('beta',2),self.job('gamma',3)
            for j in (a,b):j['claims']['serialized_boundaries']=['snapshot-codec']
            c['cards']=b['cards']
            # Full foundation contract validation has separate coverage. Isolate the
            # scheduler's reservation policy from those evidence requirements here.
            with patch.object(staging.contract,'parse_job'):
                staging.admit(self.db,a)
                staging.admit(self.db,b)
                with self.assertRaisesRegex(ValueError,'oracle:'):
                    staging.admit(self.db,c)
            with closing(staging.connect(self.db)) as db:
                keys=[r[0] for r in db.execute('SELECT key FROM reservations')]
            self.assertFalse([k for k in keys if k.startswith('serialization:')])

        def test_only_an_open_grant_job_may_arrive_before_its_parent(self):
            waiting=self.job();waiting['dependencies']=['parent-job']
            with self.assertRaisesRegex(ValueError,'prerequisites'):
                staging.admit(self.db,waiting)
            opened=self.job('beta',2);opened['dependencies']=['parent-job']
            opened['path_grant']={**opened['path_grant'],'roots':['crates/'],'max_changed_files':40}
            staging.admit(self.db,opened)


    class ScopeAmendmentValidationTests(unittest.TestCase):
        def test_focused_promotion_keeps_the_sealed_amendment_witness(self):
            import card_agent_optimistic_execution as execution
            manifest = {"scope_amendment": {"cases": [
                {"oracle_id": "o-1", "case_id": "set.LEG.card-rejects-sorcery"},
                {"oracle_id": "o-1", "case_id": "set.LEG.card-second-witness"}]}}
            self.assertEqual(execution.amended_cases(manifest),
                             {"o-1": ["set.LEG.card-rejects-sorcery", "set.LEG.card-second-witness"]})
            self.assertEqual(execution.amended_cases({}), {})


    if __name__=='__main__':unittest.main()
    namespace = dict(locals())
    namespace.pop("fixture")
    fixture.__dict__.update(namespace)
    return fixture

OPTIMISTIC = _optimistic_fixtures()

def _lane_publication_fixtures():
    fixture = ModuleType("card_agent_fixtures.lane_publication")
    """Lane acceptance holds ownership until the trusted publisher records delivery."""

    from contextlib import closing
    import importlib
    import json
    import unittest
    from unittest import mock

    import test_card_agent_publish as publication
    from test_card_agent_canary import seed_frozen_review
    import card_agent_lanes as lanes
    import card_agent_lane_publication as lane_publication
    import card_agent_publish as publisher
    import card_agent_semantic_gate as semantic
    import card_agent_store as store

    epoch = importlib.import_module("card_agent_epoch")
    builder = importlib.import_module("card-agent-epoch-build")


    class LanePublicationTests(unittest.TestCase):
        def setUp(self):
            self.fixture = publication.TrustedPublisherTests()
            self.fixture.setUp()
            self.addCleanup(self.fixture.doCleanups)
            self.db, self.repo, self.root = self.fixture.database, self.fixture.repo, self.fixture.root
            self.base, self.target, self.build = self.fixture.base, self.fixture.target, self.fixture.build
            self.owner = "lane-parent"
            seed_frozen_review(self.db, self.root, self.base)
            with closing(store.connect(self.db)) as db, db:
                stamp = store.now()
                store.acquire_lease_authority(db, self.owner)
                db.execute("INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,"
                    "config_json,started_at,updated_at) VALUES(?,'running','arn-atq-review',?,?,2,'{}',?,?)",
                    (self.owner, self.base, self.base, stamp, stamp))
                db.execute("UPDATE queue_control SET leasing_paused=0")
                source_id = db.execute("INSERT INTO sources(kind,name,digest,uri,created_at) VALUES('test','DRK',?,'test',?)",
                                       ("b" * 64, stamp)).lastrowid
                db.execute("INSERT OR REPLACE INTO set_inventory(set_code,source_id,total_cards,implemented_cards,updated_at) "
                           "VALUES('DRK',?,10,0,?)", (source_id, stamp))
                self.epoch_id = db.execute("SELECT epoch_id FROM epoch_builds WHERE id=?", (self.build,)).fetchone()[0]
                row = db.execute("SELECT j.* FROM jobs j JOIN candidates c ON c.job_id=j.id JOIN epoch_candidates ec "
                                 "ON ec.candidate_id=c.id WHERE ec.epoch_id=?", (self.epoch_id,)).fetchone()
                self.job_id = row["id"]
                self.job = json.loads(row["job_json"])
                self.candidate_id = db.execute("SELECT candidate_id FROM epoch_candidates WHERE epoch_id=?", (self.epoch_id,)).fetchone()[0]
                db.execute("UPDATE jobs SET status='verified-candidate' WHERE id=?", (self.job_id,))
                db.execute("UPDATE candidates SET status='verified' WHERE id=?", (self.candidate_id,))
                db.execute("UPDATE epochs SET status='frozen',integration_head=NULL,delivery_commit=NULL,source_digests_json=? WHERE id=?",
                           (store.canonical_json({"DRK": "b" * 64}), self.epoch_id))
                db.execute("UPDATE epoch_builds SET status='ready' WHERE id=?", (self.build,))
                for key, kind in store.job_requirement_rows(self.job):
                    db.execute("INSERT OR REPLACE INTO claims(claim_key,job_id,claim_kind) VALUES(?,?,?)", (key, self.job_id, kind))
                for name in ("a", "b"):
                    lanes.create_lane(db, name, self.owner, self.base, {"DRK": "b" * 64})
                lanes.bind_jobs(db, "a", 1, [self.job_id], self.owner)
                lanes.attach_epoch(db, "a", 1, self.epoch_id, self.owner)
                review_id = self.fixture.report()["semantic_reviews"][0]["job_id"]
                lanes.bind_jobs(db, "a", 1, [review_id], self.owner, role="review")

        def prepare(self):
            result = builder.accept_build(self.db, self.build, self.repo)
            self.assertEqual(result["status"], "accepted")
            with closing(store.connect(self.db)) as db, db:
                lane_publication.mark_ready(db, "a", 1, self.build, self.owner)
                return lane_publication.acquire_publisher(db, "a", 1, self.owner, "publisher", self.base)

        def publish(self, lease):
            return publisher.publish(self.db, self.build, self.repo, self.fixture.ledger, expected_main=self.base,
                                     lane_token=lease["token"], lane_owner="publisher")

        def pending(self):
            with closing(store.connect(self.db)) as db:
                self.assertEqual(db.execute("SELECT status FROM epochs WHERE id=?", (self.epoch_id,)).fetchone()[0], "frozen")
                self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.job_id,)).fetchone()[0], "verified-candidate")
                self.assertEqual(db.execute("SELECT status FROM candidates WHERE id=?", (self.candidate_id,)).fetchone()[0], "verified")
                self.assertEqual(db.execute("SELECT COUNT(*) FROM claims WHERE job_id=?", (self.job_id,)).fetchone()[0],
                                 len(store.job_requirement_rows(self.job)))

        def test_acceptance_and_waiting_publisher_retain_claims_and_unpublished_inventory(self):
            with closing(store.connect(self.db)) as db:
                inventory = [tuple(row) for row in db.execute("SELECT * FROM card_identities ORDER BY oracle_id")]
                capabilities = [tuple(row) for row in db.execute("SELECT * FROM capabilities ORDER BY id")]
            self.prepare()
            self.pending()
            self.assertEqual(publisher.accepted_proof(self.db, self.build, self.repo)["delivery_commit"], self.target)
            with self.assertRaisesRegex(ValueError, "publication receipt"):
                epoch.complete_epoch(self.db, self.epoch_id, self.target, self.repo)
            with closing(store.connect(self.db)) as db:
                self.assertEqual([tuple(row) for row in db.execute("SELECT * FROM card_identities ORDER BY oracle_id")], inventory)
                self.assertEqual([tuple(row) for row in db.execute("SELECT * FROM capabilities ORDER BY id")], capabilities)

        def test_only_published_receipt_promotes_cohort_atomically(self):
            lease = self.prepare()
            receipt = self.publish(lease)
            self.pending()  # The Git side effect alone does not publish DB capabilities.
            with closing(store.connect(self.db)) as db, db:
                receipt_digest = json.loads(db.execute("SELECT payload_json FROM events WHERE event_type='publication-completed'").fetchone()[0])["digest"]
                lane_publication.finish_publication(db, lease["token"], "publisher", self.base, self.target,
                                                    receipt_digest, repo=self.repo)
            with closing(store.connect(self.db)) as db:
                self.assertEqual(db.execute("SELECT status FROM epochs WHERE id=?", (self.epoch_id,)).fetchone()[0], "completed")
                self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.job_id,)).fetchone()[0], "promoted")
                self.assertEqual(db.execute("SELECT COUNT(*) FROM claims WHERE job_id=?", (self.job_id,)).fetchone()[0], 0)
                self.assertEqual(lanes.lane(db, "a")["phase"], "published")
                self.assertEqual(lanes.lane(db, "b")["base_commit"], self.base)
                self.assertEqual(lanes.lane(db, "b")["phase"], "planning")
            self.assertEqual(publisher.verify_receipt(self.db, self.build, self.repo, self.fixture.ledger,
                                                    expected_main=self.base), receipt)

        def test_missing_wrong_and_stale_publisher_tokens_cannot_push(self):
            lease = self.prepare()
            for keywords in ({}, {"lane_token": lease["token"], "lane_owner": "foreign"}):
                with self.subTest(keywords=keywords), self.assertRaises(ValueError):
                    publisher.publish(self.db, self.build, self.repo, self.fixture.ledger, expected_main=self.base, **keywords)
            original = publisher.binding
            def fence(*args, **kwargs):
                value = original(*args, **kwargs)
                with closing(store.connect(self.db)) as db, db:
                    db.execute("UPDATE lane_publications SET lease_expires_at='2000-01-01T00:00:00+00:00' WHERE token=?", (lease["token"],))
                return value
            with mock.patch.object(publisher, "binding", side_effect=fence), self.assertRaisesRegex(ValueError, "stale publisher"):
                self.publish(lease)
            self.assertEqual(self.fixture.tip(), self.base)
            self.pending()

        def test_changed_exact_review_still_rejects_lane_acceptance(self):
            with closing(store.connect(self.db)) as db, db:
                review_id = self.fixture.report()["semantic_reviews"][0]["job_id"]
                db.execute("UPDATE jobs SET status='needs_review' WHERE id=?", (review_id,))
            with self.assertRaisesRegex(ValueError, "review is not approved"):
                builder.accept_build(self.db, self.build, self.repo)
            self.pending()

        def test_receipt_without_durable_publisher_event_cannot_promote(self):
            self.prepare()
            forged = self.root / "unpublished-receipt.json"
            forged.write_text(store.canonical_json({"contract": publisher.CONTRACT, "kind": "receipt",
                "outcome": "published", "observed_main": self.target,
                "binding": {"proof": publisher.accepted_proof(self.db, self.build, self.repo)}}))
            with closing(store.connect(self.db)) as db, db:
                checksum = store.register_artifact(db, forged, "application/json")
            with self.assertRaisesRegex(ValueError, "durable delivery"):
                epoch.complete_epoch(self.db, self.epoch_id, self.target, self.repo, publication_receipt_digest=checksum)
            self.pending()

        def test_completion_failure_rolls_back_promotion_and_lane_publication(self):
            lease = self.prepare()
            self.publish(lease)
            with closing(store.connect(self.db)) as db:
                checksum = json.loads(db.execute("SELECT payload_json FROM events WHERE event_type='publication-completed'").fetchone()[0])["digest"]
            original = store.record_event
            def fail_final_event(db, entity_type, entity_id, kind, value):
                if kind == "lane-published":
                    raise ValueError("simulated final DB failure")
                return original(db, entity_type, entity_id, kind, value)
            with closing(store.connect(self.db)) as db, mock.patch.object(store, "record_event", side_effect=fail_final_event):
                with self.assertRaisesRegex(ValueError, "simulated final DB failure"):
                    lane_publication.finish_publication(db, lease["token"], "publisher", self.base, self.target, checksum, repo=self.repo)
            self.pending()
            with closing(store.connect(self.db)) as db:
                self.assertEqual(lanes.lane(db, "a")["phase"], "publishing")
                lane_publication.finish_publication(db, lease["token"], "publisher", self.base, self.target, checksum, repo=self.repo)
                self.assertEqual(lanes.lane(db, "a")["phase"], "published")

        def test_receipted_completed_epoch_recovers_publication_state(self):
            lease = self.prepare()
            self.publish(lease)
            with closing(store.connect(self.db)) as db:
                checksum = json.loads(db.execute("SELECT payload_json FROM events WHERE event_type='publication-completed'").fetchone()[0])["digest"]
            epoch.complete_epoch(self.db, self.epoch_id, self.target, self.repo, publication_receipt_digest=checksum)
            with closing(store.connect(self.db)) as db:
                lane_publication.finish_publication(db, lease["token"], "publisher", self.base, self.target, checksum, repo=self.repo)
                self.assertEqual(lanes.lane(db, "a")["phase"], "published")

        def test_scoped_freeze_rejects_foreign_candidates_without_orphan_epoch(self):
            with closing(store.connect(self.db)) as db:
                before = db.execute("SELECT COUNT(*) FROM epochs").fetchone()[0]
            with self.assertRaises(ValueError):
                epoch.freeze_epoch(self.db, self.base, {"workflow": "test"}, self.root / "foreign.json",
                                   candidate_ids=[self.candidate_id], max_cards=4, lane_id="b", generation=1, authority=self.owner)
            with closing(store.connect(self.db)) as db:
                self.assertEqual(db.execute("SELECT COUNT(*) FROM epochs").fetchone()[0], before)
                self.assertIsNone(lanes.lane(db, "b")["active_epoch_id"])
            self.assertFalse((self.root / "foreign.json").exists())

        def test_scoped_review_enqueue_binds_without_changing_job_envelope(self):
            plan = semantic.review_job(self.repo, self.base, self.target, "Additional lane boundary", "lane-boundary", {"fresh": True})
            semantic.enqueue(self.db, "drk-wave", plan, lane_id="a", generation=1, authority=self.owner)
            semantic.enqueue(self.db, "drk-wave", plan, lane_id="a", generation=1, authority=self.owner)
            with closing(store.connect(self.db)) as db:
                self.assertEqual(lanes.job_membership(db, plan["job_id"])["lane_id"], "a")
                self.assertEqual(json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (plan["job_id"],)).fetchone()[0]), plan)
            with self.assertRaises(ValueError):
                semantic.enqueue(self.db, "drk-wave", plan, lane_id="b", generation=1, authority=self.owner)


    class LaneFreezeTests(unittest.TestCase):
        def setUp(self):
            from test_card_agent_lane_intake import LaneIntakeTests
            self.fixture = LaneIntakeTests()
            self.fixture.setUp()
            self.addCleanup(self.fixture.doCleanups)
            self.db, self.base = self.fixture.db, self.fixture.base
            self.root, self.owner = self.fixture.root, self.fixture.owner
            with closing(store.connect(self.db)) as db, db:
                self.job_id = self.fixture.first["job_id"]
                db.execute("UPDATE jobs SET status='verified-candidate' WHERE id=?", (self.job_id,))
                db.execute("UPDATE candidates SET status='verified' WHERE job_id=?", (self.job_id,))
                self.candidate_id = db.execute("SELECT id FROM candidates WHERE job_id=?", (self.job_id,)).fetchone()[0]
                lanes.bind_jobs(db, "a", 1, [self.job_id], self.owner)

        def freeze(self, lane="a"):
            return epoch.freeze_epoch(self.db, self.base, {"workflow": "test"}, self.root / f"{lane}-frozen.json",
                candidate_ids=[self.candidate_id], max_cards=4, lane_id=lane, generation=1, authority=self.owner)

        def test_freeze_and_membership_commit_together_despite_unrelated_epoch_age(self):
            with closing(store.connect(self.db)) as db, db:
                for number in range(1, 6):
                    db.execute("INSERT INTO epochs(id,epoch_number,status,base_commit,source_digests_json,workflow_versions_json,"
                        "created_at,updated_at) VALUES(?,?,'completed',?,'{}','{}',?,?)",
                        (f"peer-{number}", number, self.base, store.now(), store.now()))
                lifecycle = dict(db.execute("SELECT * FROM candidate_lifecycle WHERE candidate_id=?", (self.candidate_id,)).fetchone())
            result = self.freeze()
            with closing(store.connect(self.db)) as db:
                self.assertEqual(result["epoch_number"], 6)
                self.assertEqual(result["source_digests"], {"FEM": "a" * 64})
                self.assertEqual(lanes.lane(db, "a")["active_epoch_id"], result["epoch_id"])
                self.assertEqual(lanes.epoch_membership(db, result["epoch_id"])["lane_id"], "a")
                self.assertEqual(dict(db.execute("SELECT * FROM candidate_lifecycle WHERE candidate_id=?", (self.candidate_id,)).fetchone()), lifecycle)

        def test_attach_failure_leaves_no_frozen_epoch(self):
            with mock.patch.object(lanes, "attach_epoch", side_effect=ValueError("attach failed")), self.assertRaisesRegex(ValueError, "attach failed"):
                self.freeze()
            with closing(store.connect(self.db)) as db:
                self.assertEqual(db.execute("SELECT COUNT(*) FROM epochs").fetchone()[0], 0)
                self.assertIsNone(lanes.lane(db, "a")["active_epoch_id"])
            self.assertFalse((self.root / "a-frozen.json").exists())

        def test_new_inventory_does_not_retarget_retained_lane_source(self):
            with closing(store.connect(self.db)) as db, db:
                newer = db.execute("INSERT INTO sources(kind,name,digest,uri,created_at) VALUES('test','FEM',?,'test',?)",
                                   ("c" * 64, store.now())).lastrowid
                db.execute("UPDATE set_inventory SET source_id=? WHERE set_code='FEM'", (newer,))
            self.assertEqual(self.freeze()["source_digests"], {"FEM": "a" * 64})
    namespace = dict(locals())
    namespace.pop("fixture")
    fixture.__dict__.update(namespace)
    return fixture

LANE_PUBLICATION = _lane_publication_fixtures()

def _optimistic_resources_fixtures():
    fixture = ModuleType("card_agent_fixtures.optimistic_resources")
    from contextlib import closing
    import json
    from pathlib import Path
    import sqlite3
    import subprocess
    import sys
    from types import SimpleNamespace
    import unittest
    from unittest.mock import patch

    import card_agent_fleet_resources as fleet
    import card_agent_optimistic as staging
    import card_agent_optimistic_cutover as cutover
    import card_agent_optimistic_execution as execution
    import card_agent_optimistic_resources as resources
    import card_agent_process as process
    import card_agent_model_group_proof as model_proof
    fixtures = OPTIMISTIC
    import test_card_agent_optimistic_cutover as cutover_fixtures


    class OptimisticResourceTests(unittest.TestCase):
        git = fixtures.OptimisticTests.git
        job = fixtures.OptimisticTests.job

        def setUp(self):
            fixtures.OptimisticTests.setUp(self)
            legacy = cutover_fixtures.CutoverTests()
            self.addCleanup(legacy.doCleanups)
            legacy.setUp()
            self.legacy = legacy.db
            self.jobs = [self.job(), self.job('beta', 2)]
            with closing(sqlite3.connect(self.legacy)) as db, db:
                db.executescript('''
                    CREATE TABLE queue_control(singleton INTEGER,lease_authority TEXT,leasing_paused INTEGER);
                    INSERT INTO queue_control VALUES(1,'authority',0);
                    CREATE TABLE canary_runs(id TEXT,config_json TEXT);
                    INSERT INTO canary_runs VALUES('authority','{"workers":1,"validators":1}');
                    CREATE TABLE jobs(job_json TEXT,status TEXT);
                    CREATE TABLE epoch_builds(status TEXT);
                ''')
            cutover.reserve(self.legacy, self.jobs, legacy.owner)
            for job in self.jobs:
                cutover.admit(self.db, self.legacy, legacy.owner, job)
            self.identity = self.jobs[0]['job_id']

        def active(self):
            with closing(sqlite3.connect(self.legacy)) as db:
                return fleet.active(db)

        def batch(self, status):
            manifest = {'packets': [{'job': job} for job in self.jobs]}
            receipt = {'manifest': manifest}
            with closing(staging.connect(self.db)) as db, db:
                db.execute('INSERT INTO batches VALUES(?,?,?,?,?)',
                    ('batch', json.dumps(manifest), status, str(self.repo), json.dumps(receipt)))

        def test_capacity_wait_does_not_start_editor_or_create_directory(self):
            with closing(sqlite3.connect(self.legacy)) as db, db:
                db.execute("INSERT INTO jobs VALUES('{}','leased')")
            directory = self.root / 'unused-attempt'
            value = execution.run_packet(self.db, self.identity, directory)
            self.assertEqual(value['status'], 'held')
            self.assertFalse(directory.exists())
            with closing(staging.connect(self.db)) as db:
                row = db.execute('SELECT status,attempt FROM packets WHERE id=?', (self.identity,)).fetchone()
                self.assertEqual(tuple(row), ('queued', None))
                self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='editor-started'").fetchone()[0], 0)
            self.assertEqual(self.active(), [])

        def quick(self, connect):
            def opened(path):
                db = connect(path)
                db.execute('PRAGMA busy_timeout=50')
                return db
            return opened

        def test_a_locked_coordinator_is_a_capacity_wait(self):
            # Editor dispatch 57a488ca (2026-10-22) died 'database is locked' in BEGIN IMMEDIATE before any
            # reservation and recorded repair-required.
            for path, module in ((self.legacy, resources.store), (self.db, staging)):
                with self.subTest(path=path.name), closing(sqlite3.connect(path)) as writer:
                    writer.execute('BEGIN IMMEDIATE')
                    directory = self.root / f'locked-{path.stem}'
                    with patch.object(module, 'connect', self.quick(module.connect)):
                        value = execution.run_packet(self.db, self.identity, directory)
                    writer.rollback()
                    self.assertEqual(value['status'], 'held')
                    self.assertIn('resource coordinator is busy', value['reason'])
                    self.assertFalse(directory.exists())
                    self.assertEqual(self.active(), [])
                    with closing(staging.connect(self.db)) as db:
                        row = db.execute('SELECT status,attempt FROM packets WHERE id=?', (self.identity,)).fetchone()
                        self.assertEqual(tuple(row), ('queued', None))
                        self.assertEqual(db.execute(
                            "SELECT COUNT(*) FROM history WHERE kind IN ('editor-started','fleet-resource-reserved')"
                        ).fetchone()[0], 0)
            value = resources.acquire(self.db, 'editor', self.identity)
            self.assertEqual(value['reservation']['resources'], {'model': 1})
            resources.finish(value, [])

        def test_other_coordinator_errors_still_fail(self):
            def broken(path):
                db = sqlite3.connect(':memory:')
                db.execute('BEGIN')   # BEGIN IMMEDIATE inside a transaction is not a lock wait
                return db
            with patch.object(resources.store, 'connect', broken):
                with self.assertRaisesRegex(sqlite3.OperationalError, 'within a transaction'):
                    resources.acquire(self.db, 'editor', self.identity)

        def test_validation_capacity_wait_leaves_review_required(self):
            self.batch('review-required')
            with closing(sqlite3.connect(self.legacy)) as db, db:
                db.execute("INSERT INTO epoch_builds VALUES('building')")
            with patch.object(execution.tempfile, 'mkdtemp', side_effect=AssertionError('must not start')):
                self.assertEqual(execution.validate(self.db, 'batch')['status'], 'held')
            with closing(staging.connect(self.db)) as db:
                self.assertEqual(db.execute('SELECT status FROM batches').fetchone()[0], 'review-required')

        def test_local_review_wait_keeps_awaiting_review(self):
            self.batch('awaiting-review')
            with closing(sqlite3.connect(self.legacy)) as db, db:
                db.execute("INSERT INTO jobs VALUES('{}','leased')")
            self.assertEqual(execution.independent_review(self.db, 'batch', self.root/'review')['status'], 'held')
            with closing(staging.connect(self.db)) as db:
                self.assertEqual(db.execute('SELECT status FROM batches').fetchone()[0], 'awaiting-review')

        def test_global_pause_holds_even_when_staging_is_resumed(self):
            with closing(sqlite3.connect(self.legacy)) as db, db:
                db.execute('UPDATE queue_control SET leasing_paused=1')
            self.assertEqual(execution.run_packet(self.db, self.identity, self.root/'pause')['status'], 'held')
            self.assertEqual(self.active(), [])

        def test_normal_process_and_semantic_failure_release_exact_owner(self):
            seen = []
            @resources.metered('editor')
            def run(database, identity):
                seen.append(resources.resource_binding()['fleet_resource']['reservation'])
                process.bounded_run([sys.executable, '-c', 'pass'], check=True)
                raise ValueError('semantic failure')
            with self.assertRaisesRegex(ValueError, 'semantic failure'):
                run(self.db, self.identity)
            self.assertEqual(self.active(), [])
            with closing(staging.connect(self.db)) as db:
                saved = json.loads(db.execute("SELECT payload FROM history WHERE kind='fleet-resource-released'").fetchone()[0])
            self.assertEqual(saved['reservation'], seen[0])
            self.assertTrue(saved['quiescence']['stopped'])

        def test_operational_or_uncertain_cleanup_retains_token_and_prevents_restart(self):
            @resources.metered('editor')
            def run(database, identity):
                raise process.OperationalFailure('child', ['runner'], 'cleanup unknown')
            with self.assertRaises(process.OperationalFailure):
                run(self.db, self.identity)
            self.assertEqual(len(self.active()), 1)
            self.assertEqual(execution.run_packet(self.db, self.identity, self.root/'retry')['status'], 'held')
            self.assertFalse((self.root/'retry').exists())

        def test_live_fence_changes_fail_closed(self):
            with closing(sqlite3.connect(self.legacy)) as db, db:
                db.execute("UPDATE owner_reservations SET owner='other'")
            with self.assertRaisesRegex(ValueError, 'reservation changed'):
                execution.run_packet(self.db, self.identity, self.root/'invalid')
            self.assertFalse((self.root/'invalid').exists())

        def test_validation_reserves_both_deterministic_resources(self):
            self.batch('review-required')
            value = resources.acquire(self.db, 'validation', 'batch')
            self.assertEqual(value['reservation']['resources'], {'validator': 1, 'integration': 1})
            resources.finish(value, [])
            self.assertEqual(self.active(), [])

        def test_local_review_start_binds_exact_resource_and_releases_after_review(self):
            self.batch('awaiting-review')
            def review_run(*args):
                process.bounded_run([sys.executable, '-c', 'pass'], check=True)
                return {'result': 'retained'}
            with closing(staging.connect(self.db)) as db, db:
                receipt = {'manifest': {'packets': [{'job': job} for job in self.jobs]},
                           'commit': self.base, 'tree': 'tree'}
                db.execute('UPDATE batches SET receipt=?', (json.dumps(receipt),))
            with patch.object(execution, 'review_job', return_value={}), \
                    patch.object(execution, 'module', return_value=SimpleNamespace(run=review_run)), \
                    patch.object(execution.review, 'gate'):
                execution.independent_review(self.db, 'batch', self.root/'review')
            self.assertEqual(self.active(), [])
            with closing(staging.connect(self.db)) as db:
                started = json.loads(db.execute("SELECT payload FROM history WHERE kind='independent-review-started'").fetchone()[0])
                released = json.loads(db.execute("SELECT payload FROM history WHERE kind='fleet-resource-released'").fetchone()[0])
            self.assertEqual(started['fleet_resource']['reservation'], released['reservation'])
            self.assertEqual(released['reservation']['resources'], {'model': 1, 'astra': 1})

        def test_success_with_uncertain_group_census_retains_capacity(self):
            @resources.metered('editor')
            def run(database, identity):
                process.bounded_run([sys.executable, '-c', 'pass'], check=True)
                return 'candidate'
            with patch.object(process, 'inspect_group', return_value={'stopped': False, 'evidence': 'census denied'}):
                self.assertEqual(run(self.db, self.identity), 'candidate')
            self.assertEqual(len(self.active()), 1)

        def editor_with_proof(self, complete):
            directory = (self.root/'editor').resolve()
            def runner(command, **kwargs):
                path = kwargs['env'][model_proof.ENV]
                if complete:
                    with process.observe_groups() as groups:
                        process.bounded_run([sys.executable, '-c', 'pass'], check=True)
                    invocation = model_proof.started(Path(path), groups[0]['pgid'])
                    model_proof.finished(Path(path), invocation)
                candidate = directory/'jobs'/self.identity/'candidate.json'
                candidate.parent.mkdir(parents=True)
                candidate.write_text('{}')
            with patch.object(execution, 'bounded_run', side_effect=runner), patch.object(staging, 'candidate'):
                execution.run_packet(self.db, self.identity, directory)

        def test_editor_release_requires_detached_model_proof(self):
            self.editor_with_proof(False)
            self.assertEqual(len(self.active()), 1)

        def test_editor_releases_after_both_runner_and_model_proof(self):
            self.editor_with_proof(True)
            self.assertEqual(self.active(), [])


    if __name__ == '__main__':
        unittest.main()
    namespace = dict(locals())
    namespace.pop("fixture")
    fixture.__dict__.update(namespace)
    return fixture

OPTIMISTIC_RESOURCES = _optimistic_resources_fixtures()

def _worksets_fixtures():
    fixture = ModuleType("card_agent_fixtures.worksets")
    import base64
    from contextlib import closing
    import copy
    import hashlib
    import json
    from pathlib import Path
    import tempfile
    import unittest
    from unittest import mock

    from test_card_agent_epoch_build import create_repo, job, seed_candidate, ORACLES, output
    from test_card_agent_astra import bridge, review
    import card_agent_store as store
    import card_agent_worksets as intake
    import card_agent_workset_contract as contract
    import card_agent_supervisor_contract as repair
    from card_agent_workset_admission import admit
    from card_agent_workset_recheck import recheck
    from card_agent_review import digest
    from card_agent_profiles import invocation, lane_receipt


    class WorksetTests(unittest.TestCase):
        def setUp(self):
            temporary = tempfile.TemporaryDirectory()
            self.addCleanup(temporary.cleanup)
            self.root = Path(temporary.name)
            self.repo, self.base = create_repo(self.root / "repo")
            self.db = self.root / "queue.sqlite"
            self.source = self.seed("first", ORACLES[0])
            store.set_leasing_paused(self.db, True, "workset tests")

        def seed(self, name, oracle):
            value = job("FEM", name, oracle, f"compliance/cases/sets/FEM/{name}.mtg")
            seed_candidate(self.db, self.root, self.repo, self.base, value)
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE jobs SET status='needs_review',automatic_edit_retries=1 WHERE id=?", (value["job_id"],))
                db.execute("UPDATE candidates SET status='needs_review' WHERE job_id=?", (value["job_id"],))
                for key, kind in store.job_requirement_rows(value):
                    db.execute("INSERT INTO claims(claim_key,job_id,claim_kind) VALUES(?,?,?)", (key, value["job_id"], kind))
            return value

        def plan(self, source=None):
            return intake.enqueue(self.db, (source or self.source)["job_id"], self.base, repo=self.repo)

        def result(self, plan, decision="admit"):
            original = contract.context(plan)[1]
            return {"decision": decision, "summary": "Use the existing card-local owner and retain the real witness.",
                    "assignment": {key: copy.deepcopy(original[key]) for key in repair.ASSIGNMENT_FIELDS} if decision == "admit" else None}

        def finish(self, plan, result, *, authority=None):
            if authority is None:
                store.set_leasing_paused(self.db, False, "")
            envelope = bridge.dispatch(self.db, self.root / "artifacts", {
                "operation": "claim", "worker": "local-review", "authority": authority})
            self.assertEqual(envelope["job"]["job_id"], plan["job_id"])
            lease = dict(job_id=plan["job_id"], worker="local-review", attempt_id=envelope["attempt_id"], authority=authority)
            receipt = {"policy": review.contract_for(plan).POLICY, "job_digest": digest(plan), "commit": self.base,
                       "tree": output(("git", "rev-parse", self.base + "^{tree}"), self.repo),
                       "execution": lane_receipt(plan["execution_profile"]), "wall_seconds": 1, "result": result}
            for name, value in (("review.json", receipt),
                                ("state.json", {**invocation(plan["execution_profile"]), "stage": "editing"})):
                data = json.dumps(value).encode()
                bridge.dispatch(self.db, self.root / "artifacts", {"operation": "put", **lease, "name": name,
                    "data": base64.b64encode(data).decode(), "sha256": hashlib.sha256(data).hexdigest()})
            bridge.dispatch(self.db, self.root / "artifacts", {"operation": "finish", **lease})
            if authority is None:
                store.set_leasing_paused(self.db, True, "collect reviewed intake")

        def test_two_disjoint_reviews_preserve_sources_and_leave_publication_slot(self):
            second = self.seed("second", ORACLES[1])
            first_plan, second_plan = self.plan(), self.plan(second)
            self.assertEqual(self.plan(), first_plan)
            self.assertNotEqual(first_plan["job_id"], second_plan["job_id"])
            with closing(store.connect(self.db)) as db:
                self.assertEqual(db.execute("SELECT COUNT(*) FROM card_worksets").fetchone()[0], 2)
                self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE status='needs_review'").fetchone()[0], 2)
                self.assertEqual(db.execute("SELECT SUM(automatic_edit_retries) FROM jobs").fetchone()[0], 2)
                for source in (self.source, second):
                    self.assertTrue(db.execute("SELECT 1 FROM claims WHERE job_id=?", (source["job_id"],)).fetchone())
            third = self.seed("third", "00000000-0000-4000-8000-000000000003")
            with self.assertRaisesRegex(ValueError, "capacity reserved"):
                self.plan(third)

        def test_owning_conflict_blocks_one_source_not_its_peer(self):
            second = self.seed("second", ORACLES[1])
            with closing(store.connect(self.db)) as db, db:
                key = "path:" + self.source["path_grant"]["exact"][0]
                db.execute("UPDATE claims SET job_id=? WHERE claim_key=?", (second["job_id"], key))
                found = {r["source_id"]: r for r in intake.scan(db, self.base)}
            self.assertEqual(found[self.source["job_id"]]["status"], "owner-conflict")
            self.assertEqual(found[second["job_id"]]["status"], "reviewable")
            with self.assertRaisesRegex(ValueError, "owner conflict"):
                self.plan()
            self.plan(second)

        def test_review_uses_existing_local_runner_and_retains_ready_assignment(self):
            plan = self.plan()
            self.assertIs(review.contract_for(plan), contract)
            self.finish(plan, self.result(plan))
            outcome = intake.collect(self.db, self.source["job_id"], self.repo)
            self.assertEqual(outcome["status"], "ready", outcome)
            self.assertEqual(intake.collect(self.db, self.source["job_id"], self.repo), outcome)
            with closing(store.connect(self.db)) as db:
                self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.source["job_id"],)).fetchone()[0], "needs_review")
                self.assertEqual(db.execute("SELECT COUNT(*) FROM candidates").fetchone()[0], 1)
                self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE status='queued'").fetchone()[0], 0)

        def test_unicode_source_and_assignment_use_supersession_digest(self):
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE jobs SET failure_reason=? WHERE id=?",
                           ("The fixture couldn’t pay the cost", self.source["job_id"]))
            plan = self.plan()
            result = self.result(plan)
            result["assignment"]["contract_spec"] += " Preserve the creature’s summoning-sickness proof."
            self.finish(plan, result)
            self.assertEqual(intake.collect(self.db, self.source["job_id"], self.repo)["status"], "ready")
            outcome = admit(self.db, self.source["job_id"], self.repo, self.root / "receipts")
            self.assertEqual(outcome["status"], "admitted")
            with closing(store.connect(self.db)) as db:
                self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts").fetchone()[0], 1)
                self.assertEqual(db.execute("SELECT automatic_edit_retries FROM jobs WHERE id=?",
                                           (outcome["job_id"],)).fetchone()[0], 1)

        def test_recheck_retains_approval_and_editor_budget_after_tooling_failure(self):
            plan = self.plan()
            self.finish(plan, self.result(plan))
            intake.collect(self.db, self.source["job_id"], self.repo)
            from card_agent_workset_refill import park
            park(self.db, self.source["job_id"], "replacement proposal changed", owner=None, base=self.base)
            with closing(store.connect(self.db)) as db:
                before = intake.supersession.snapshot(db, self.source["job_id"])
            result = recheck(self.db, self.source["job_id"], self.repo, reason="Correct Unicode admission digests")
            self.assertEqual(result["status"], "ready")
            self.assertEqual(result["review_job_id"], plan["job_id"])
            with closing(store.connect(self.db)) as db:
                self.assertEqual(intake.supersession.snapshot(db, self.source["job_id"]), before)
                self.assertEqual(db.execute("SELECT COUNT(*) FROM attempts").fetchone()[0], 1)
                self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='workset-admission-rechecked'").fetchone()[0], 1)
            outcome = admit(self.db, self.source["job_id"], self.repo, self.root / "receipts")
            self.assertEqual(outcome["status"], "admitted")
            with self.assertRaisesRegex(ValueError, "never-admitted"):
                recheck(self.db, self.source["job_id"], self.repo, reason="Do not reset the editor")

        def test_recheck_rejects_refusal_live_queue_and_changed_source(self):
            plan = self.plan()
            self.finish(plan, self.result(plan, "park"))
            intake.collect(self.db, self.source["job_id"], self.repo)
            with self.assertRaisesRegex(ValueError, "refusal or foundation gap"):
                recheck(self.db, self.source["job_id"], self.repo, reason="Cannot override review")
            store.set_leasing_paused(self.db, False, "test live queue")
            with self.assertRaisesRegex(ValueError, "paused, quiescent"):
                recheck(self.db, self.source["job_id"], self.repo, reason="Cannot change active queue")
            store.set_leasing_paused(self.db, True, "test source integrity")
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE jobs SET failure_reason='changed source' WHERE id=?", (self.source["job_id"],))
            with self.assertRaisesRegex(ValueError, "source changed"):
                recheck(self.db, self.source["job_id"], self.repo, reason="Cannot reinterpret source")
            with closing(store.connect(self.db)) as db:
                self.assertEqual(db.execute("SELECT status FROM card_worksets").fetchone()[0], "parked")
                self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='workset-admission-rechecked'").fetchone()[0], 0)

        def test_refusal_is_durable_and_does_not_relaunch(self):
            plan = self.plan()
            self.finish(plan, self.result(plan, "refused"))
            self.assertEqual(intake.collect(self.db, self.source["job_id"], self.repo)["status"], "parked")
            self.assertEqual(self.plan(), plan)
            with self.assertRaisesRegex(ValueError, "cannot reset across bases"):
                intake.enqueue(self.db, self.source["job_id"], "f" * 40)

        def test_failed_intake_preserves_its_actual_diagnostic(self):
            plan = self.plan()
            detail = "review output rejected: contract_spec exceeds 4000 characters"
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE jobs SET status='failed',failure_reason=? WHERE id=?", (detail, plan["job_id"]))
            outcome = intake.collect(self.db, self.source["job_id"], self.repo)
            self.assertEqual(outcome["status"], "parked")
            self.assertEqual(outcome["reason"], detail)

        def test_one_explicit_reopening_preserves_original_jobs_and_attempt_counts(self):
            from card_agent_supervisor import evidence
            plan = self.plan()
            header, _ = contract.context(plan)
            header["authority"] = repair.AUTHORITY
            plan["evidence"][0] = evidence("workset-context", header)
            plan["evidence"] = [item for item in plan["evidence"] if item["label"] != "execution-tooling"]
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE jobs SET job_json=? WHERE id=?", (json.dumps(plan), plan["job_id"]))
            self.finish(plan, self.result(plan, "park"))
            intake.collect(self.db, self.source["job_id"], self.repo)
            next_plan = intake.enqueue(self.db, self.source["job_id"], self.base, repo=self.repo,
                                       reopen_reason="Provide renderer authority and retained cases")
            self.assertNotEqual(next_plan["job_id"], plan["job_id"])
            with closing(store.connect(self.db)) as db:
                self.assertEqual(db.execute("SELECT job_json FROM jobs WHERE id=?", (plan["job_id"],)).fetchone()[0], json.dumps(plan))
                self.assertEqual(db.execute("SELECT automatic_edit_retries FROM jobs WHERE id=?", (self.source["job_id"],)).fetchone()[0], 1)
            self.finish(next_plan, self.result(next_plan, "park"))
            intake.collect(self.db, self.source["job_id"], self.repo)
            with self.assertRaisesRegex(ValueError, "budget exhausted"):
                intake.enqueue(self.db, self.source["job_id"], self.base, reopen_reason="Try again")

        def test_reopening_requires_new_inputs_not_just_another_request(self):
            plan = self.plan()
            self.finish(plan, self.result(plan, "park"))
            intake.collect(self.db, self.source["job_id"], self.repo)
            with self.assertRaisesRegex(ValueError, "changed intake"):
                intake.enqueue(self.db, self.source["job_id"], self.base, reopen_reason="Try again")
            with closing(store.connect(self.db)) as db:
                self.assertEqual(db.execute("SELECT COUNT(*) FROM jobs WHERE kind='supervisor'").fetchone()[0], 1)

        def test_renderer_permission_is_bound_to_workset_policy_and_compiler_evidence(self):
            from card_agent_supervisor import evidence
            from test_card_agent_supervisor_policy import SupervisorCompilerPolicyTests
            owner = "crates/vizier-content-magic/src/rules_text/numeric_render.rs"
            path = self.repo / owner
            path.parent.mkdir(parents=True)
            path.write_text("// existing renderer owner\n")
            output(("git", "add", "."), self.repo)
            output(("git", "commit", "-m", "Renderer owner"), self.repo)
            target = output(("git", "rev-parse", "HEAD"), self.repo)
            plan = self.plan()
            plan["base_ref"] = target
            result = self.result(plan)
            assignment = result["assignment"]
            assignment["path_grant"]["exact"].append(owner)
            with self.assertRaisesRegex(ValueError, "compiler repairs require"):
                contract.checked_assignment(plan, result, self.repo)
            SupervisorCompilerPolicyTests.compiler_evidence(assignment)
            self.assertIn(owner, contract.checked_assignment(plan, result, self.repo)["path_grant"]["exact"])
            self.assertFalse(repair.allowed_path(owner, self.source, self.repo, target))
            self.assertFalse(repair.allowed_path(owner.replace("numeric_render", "new_owner"), self.source,
                                                self.repo, target, authority=contract.AUTHORITY))
            header, _ = contract.context(plan)
            header["authority"] = repair.AUTHORITY
            plan["evidence"][0] = evidence("workset-context", header)
            with self.assertRaisesRegex(ValueError, "exceeds authority"):
                contract.checked_assignment(plan, result, self.repo)
            header["authority"] = {**contract.AUTHORITY, "max_total_paths": 96}
            plan["evidence"][0] = evidence("workset-context", header)
            with self.assertRaisesRegex(ValueError, "unknown recorded"):
                contract.checked_assignment(plan, result, self.repo)

        def test_admission_transfers_exact_claims_and_preserves_recovery_budget(self):
            plan = self.plan()
            self.finish(plan, self.result(plan))
            intake.collect(self.db, self.source["job_id"], self.repo)
            outcome = admit(self.db, self.source["job_id"], self.repo, self.root / "receipts")
            self.assertEqual(outcome["status"], "admitted")
            again = admit(self.db, self.source["job_id"], self.repo, self.root / "receipts")
            self.assertEqual(again["status"], "already-admitted")
            with closing(store.connect(self.db)) as db, db:
                row = db.execute("SELECT * FROM jobs WHERE id=?", (outcome["job_id"],)).fetchone()
                self.assertEqual(row["status"], "queued")
                self.assertEqual(row["automatic_edit_retries"], 1)
                self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.source["job_id"],)).fetchone()[0], "superseded")
                claims = {r[0] for r in db.execute("SELECT claim_key FROM claims WHERE job_id=?", (outcome["job_id"],))}
                self.assertEqual(claims, {key for key, _ in store.job_requirement_rows(self.source)})
                self.assertEqual(db.execute("SELECT COUNT(*) FROM job_supersessions").fetchone()[0], 1)
                db.execute("UPDATE jobs SET status='needs_review' WHERE id=?", (outcome["job_id"],))
            with self.assertRaisesRegex(ValueError, "budget exhausted"):
                intake.enqueue(self.db, outcome["job_id"], self.base)

        def test_late_owner_conflict_defers_without_partial_transfer(self):
            plan = self.plan()
            self.finish(plan, self.result(plan))
            intake.collect(self.db, self.source["job_id"], self.repo)
            second = self.seed("second", ORACLES[1])
            key = "path:" + self.source["path_grant"]["exact"][0]
            with closing(store.connect(self.db)) as db, db:
                db.execute("INSERT INTO owner_reservations(claim_key,owner,reason,created_at,updated_at) VALUES(?,?,?,?,?)",
                           (key, second["job_id"], "Concurrent reserved owner", store.now(), store.now()))
            result = admit(self.db, self.source["job_id"], self.repo, self.root / "receipts")
            self.assertEqual(result["status"], "owner-conflict")
            with closing(store.connect(self.db)) as db:
                self.assertEqual(db.execute("SELECT COUNT(*) FROM job_supersessions").fetchone()[0], 0)
                self.assertEqual(db.execute("SELECT status FROM jobs WHERE id=?", (self.source["job_id"],)).fetchone()[0], "needs_review")

        def test_source_change_parks_completed_review(self):
            plan = self.plan()
            self.finish(plan, self.result(plan))
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE jobs SET automatic_edit_retries=2 WHERE id=?", (self.source["job_id"],))
            result = intake.collect(self.db, self.source["job_id"], self.repo)
            self.assertEqual(result["status"], "parked")
            self.assertIn("source changed", result["reason"])

        def test_contract_rejects_identity_changes_and_weakened_evidence(self):
            plan = self.plan()
            for change in (lambda a: a.update(cards=[]), lambda a: a.update(base_ref="f" * 40),
                           lambda a: a["path_grant"].update(required=[]),
                           lambda a: a["evidence"].update(set_cases=[]),
                           lambda a: a["claims"].update(source_domains=[])):
                result = self.result(plan)
                change(result["assignment"])
                with self.assertRaises(ValueError):
                    contract.parse_result(result, plan)
            wrong = self.result(plan)
            wrong["assignment"]["path_grant"]["exact"].append("crates/vizier-magic-state/src/state/codec.rs")
            wrong["assignment"]["path_grant"]["max_changed_files"] = 2
            with self.assertRaisesRegex(ValueError, "exceeds authority"):
                contract.checked_assignment(plan, wrong, self.repo)

        def test_wrong_authority_and_live_offline_admission_are_rejected(self):
            with closing(store.connect(self.db)) as db, db:
                store.acquire_lease_authority(db, "canary-owner")
            with self.assertRaisesRegex(ValueError, "another lease authority"):
                self.plan()
            with self.assertRaisesRegex(ValueError, "not running"):
                intake.enqueue(self.db, self.source["job_id"], self.base, owner="canary-owner")

        def test_format_correction_cannot_change_substantive_plan(self):
            plan = self.plan()
            original = self.result(plan)
            corrected = copy.deepcopy(original)
            corrected["assignment"]["contract_spec"] = "Different work"
            with self.assertRaisesRegex(ValueError, "substantive"):
                contract.preserve_result(original, corrected)
            with self.assertRaisesRegex(ValueError, "decision"):
                contract.preserve_result(original, self.result(plan, "park"))

        def test_old_assignment_review_binds_only_to_an_accepted_descendant(self):
            original_base = self.base
            output(("git", "commit", "--allow-empty", "-m", "Accepted next base"), self.repo)
            self.base = output(("git", "rev-parse", "HEAD"), self.repo)
            with self.assertRaisesRegex(ValueError, "accepted delivery chain or reviewed ancestor baseline"):
                self.plan()
            with closing(store.connect(self.db)) as db, db:
                stamp = store.now()
                db.execute("INSERT INTO epochs(id,epoch_number,status,base_commit,delivery_commit,source_digests_json,"
                           "workflow_versions_json,created_at,updated_at) VALUES('accepted',1,'completed',?,?,'{}','{}',?,?)",
                           (original_base, self.base, stamp, stamp))
                db.execute("INSERT INTO epoch_builds(id,epoch_id,build_number,status,executor,branch,worktree,"
                           "frozen_base,delivery_commit,started_at,updated_at) "
                           "VALUES('accepted-build','accepted',1,'accepted','test','test','test',?,?,?,?)",
                           (original_base, self.base, stamp, stamp))
                found = intake.scan(db, self.base)
            self.assertEqual(found[0]["status"], "reviewable")
            plan = self.plan()
            self.assertEqual(contract.context(plan)[1]["base_ref"], original_base)
            self.assertEqual(plan["base_ref"], self.base)
            self.finish(plan, self.result(plan))
            intake.collect(self.db, self.source["job_id"], self.repo)
            result = admit(self.db, self.source["job_id"], self.repo, self.root / "receipts")
            with closing(store.connect(self.db)) as db:
                row = db.execute("SELECT j.job_json,w.base_commit FROM jobs j JOIN waves w ON w.id=j.wave_id "
                                 "WHERE j.id=?", (result["job_id"],)).fetchone()
                original = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (self.source["job_id"],)).fetchone()[0])
            self.assertEqual(json.loads(row[0])["base_ref"], self.base)
            self.assertEqual(row[1], self.base)
            self.assertEqual(original["base_ref"], original_base)
    namespace = dict(locals())
    namespace.pop("fixture")
    fixture.__dict__.update(namespace)
    return fixture

WORKSETS = _worksets_fixtures()

def _reconciliation_patch_fixtures():
    fixture = ModuleType("card_agent_fixtures.reconciliation_patch")
    """Exact checkpoint artifacts, immutable history and one-use patch approval."""

    import copy
    from contextlib import closing
    import json
    from pathlib import Path
    import subprocess
    import tempfile
    import unittest
    from unittest import mock

    import test_card_agent_lane_observation as fixtures
    import card_agent_epoch_checkpoint as checkpoints
    import card_agent_lanes as lanes
    import card_agent_publish as publisher
    import card_agent_reconciliation_patch as patch
    import card_agent_reports as reports
    import card_agent_review as review
    from card_agent_profiles import invocation, lane_receipt
    import card_agent_semantic_gate as semantic
    import card_agent_store as store

    builder = fixtures.builder
    helpers = fixtures.helpers
    SOURCE = "crates/vizier-magic/src/game/upstream_inventory.rs"
    ORIGINAL = "pub fn production() -> u32 { 7 }\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn witness() { assert_eq!(2, 1); }\n}\n"
    FIXED = ORIGINAL.replace("assert_eq!(2, 1)", "assert_eq!(1, 1)")
    TESTS = ["vizier-magic::game::upstream_inventory::tests::witness"]


    class ReconciliationPatchTests(unittest.TestCase):
        def setUp(self):
            self.fixture = fixtures.LaneObservationTests()
            self.fixture.setUp()
            self.addCleanup(self.fixture.doCleanups)
            self.db, self.repo, self.root = self.fixture.db, self.fixture.repo, self.fixture.root
            self.epoch_id, self.owner = self.fixture.fixture.epoch_id, self.fixture.owner
            self.scope = {"lane_id": "a", "generation": 1, "authority": self.owner}
            external = self.fixture.external
            path = external / SOURCE
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(ORIGINAL)
            publisher.git(external, "add", SOURCE)
            publisher.git(external, "commit", "-qm", "Introduce upstream fixture")
            self.observed = publisher.git(external, "rev-parse", "HEAD")
            publisher.git(external, "push", "--quiet", "origin", "HEAD:refs/heads/main")
            self.fixture.prepare()
            def fail(command, cwd, log, stage):
                if stage == "rebase-production-gate":
                    path = Path(command[command.index("--report") + 1])
                    path.write_text(json.dumps({"schema_version": 1, "verification_lane": "production-integration",
                        "failures": [{"stage": "workspace-tests", "reason": "upstream witness assertion"}],
                        "worktree_changed": False, "budgets_enforced": True,
                        "git": {"commit": publisher.git(cwd, "rev-parse", "HEAD")}}))
                    log.write("upstream_inventory::tests::witness failed: assertion\n")
                    log.flush()
                    error = subprocess.CalledProcessError(1, command)
                    error.stage_metrics = {"stage": stage, "status": "failed", "gate_report": reports.describe(path)}
                    raise error
                return self.fixture.stage(command, cwd, log, stage)
            with mock.patch.object(builder, "materialize_snapshots"), mock.patch.object(builder, "require_capacity"), \
                 mock.patch.object(builder, "review_epoch", side_effect=self.fixture.approve):
                self.failed = builder.build_epoch(self.db, self.epoch_id, self.root / "failed-patch-worktree",
                    "card-agent/epoch-patch-failure", self.root / "failed-patch.json", repo=self.repo,
                    current_main=self.observed, stage_runner=fail)
            self.assertEqual(self.failed["status"], "failed", self.failed["reason"])
            self.assertEqual(self.failed["rebase_count"], 1)
            self.contexts, self.epoch = builder.epoch_context(self.db, self.epoch_id)
            self.checkpoint = checkpoints.restore(self.db, self.epoch, self.contexts, self.repo)
            self.patchtree = self.root / "independent-patch"
            publisher.git(self.repo, "worktree", "add", "--detach", str(self.patchtree), self.checkpoint["target"])
            (self.patchtree / SOURCE).write_text(FIXED)
            publisher.git(self.patchtree, "commit", "-qam", "Fix upstream test fixture")
            self.commit = publisher.git(self.patchtree, "rev-parse", "HEAD")
            with closing(store.connect(self.db)) as db:
                lanes.pause_lane(db, "a", 1, "Retained exact-tree gate failed", self.owner)

        def plan(self):
            return patch.plan(self.db, self.epoch_id, self.repo, self.scope, self.commit, TESTS)

        def approve(self):
            job = patch.enqueue(self.db, self.plan(), self.repo, self.root / "approval-artifacts", self.scope)
            header, _ = patch.context(job)
            result = {"decision": "approve", "summary": "Fixture-only approval of the exact test patch.",
                "subject_digest": header["subject_digest"], "patch_commit": job["base_ref"], "paths": job["scope"],
                "tests": TESTS, "compatibility": "unchanged", "evidence": [item["label"] for item in job["evidence"]]}
            receipt = {"policy": patch.POLICY, "job_digest": review.digest(job), "commit": job["base_ref"],
                "tree": header["patch"]["tree"], "result": result,
                "execution": lane_receipt(job["execution_profile"])}
            path = self.root / "astra-approval.json"
            path.write_text(json.dumps(receipt))
            with closing(store.connect(self.db)) as db, db:
                db.execute("INSERT INTO attempts(id,job_id,attempt_number,kind,stage,worker,base_commit,state_json,started_at,updated_at,finished_at) "
                    "VALUES(?,?,1,'supervisor','investigated','fixture-astra',?,?, 'then','then','then')",
                    (job["job_id"] + "-attempt", job["job_id"], job["base_ref"],
                     json.dumps(invocation(job["execution_profile"]))))
                db.execute("UPDATE jobs SET status='investigated',result_json=? WHERE id=?", (json.dumps(receipt), job["job_id"]))
                checksum = store.register_artifact(db, path, "application/json")
                store.record_event(db, "job", job["job_id"], "supervisor-finished", {"artifact_digest": checksum})
            return job

        def admit(self):
            job = self.approve()
            self.job = job
            return patch.admit(self.db, job["job_id"], self.repo, self.root / "admitted-artifacts", self.scope)

        def reserve(self):
            value = self.admit()
            with closing(store.connect(self.db)) as db:
                lanes.resume_lane(db, "a", 1, self.owner)
            prepared = patch.prepare_build(self.db, self.epoch, self.contexts, self.repo, self.observed, self.checkpoint)
            self.assertTrue(prepared["apply"])
            number = self.failed["build_id"].rsplit("-", 1)[-1]
            build_id = f"{self.epoch_id}:build-{int(number) + 1}"
            worktree = self.root / "patched-build"
            with closing(store.connect(self.db)) as db, db:
                db.execute("BEGIN IMMEDIATE")
                patch.reserve_build(db, self.epoch_id, build_id)
                db.execute("INSERT INTO epoch_builds(id,epoch_id,build_number,status,executor,branch,worktree,frozen_base,started_at,updated_at) "
                    "VALUES(?,?,?,'building','fixture','card-agent/epoch-patched',?,?,?,?)",
                    (build_id, self.epoch_id, int(number) + 1, str(worktree), self.epoch["base_commit"], store.now(), store.now()))
            publisher.git(self.repo, "worktree", "add", "-b", "card-agent/epoch-patched", str(worktree), self.checkpoint["target"])
            return value, build_id, worktree

        def test_observed_main_only_owner_and_all_old_rows_survive(self):
            self.assertNotEqual(subprocess.run(("git", "cat-file", "-e", self.epoch["base_commit"] + ":" + SOURCE),
                cwd=self.repo, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode, 0)
            with closing(store.connect(self.db)) as db:
                before = {table: [tuple(row) for row in db.execute("SELECT * FROM " + table)]
                    for table in ("candidates", "claims", "epoch_candidates", "epoch_builds", "pipeline_lanes")}
            value = self.admit()
            self.assertEqual(value["required_tests"], TESTS)
            self.assertEqual(patch.admit(self.db, self.job["job_id"], self.repo, self.root / "admitted-artifacts", self.scope), value)
            with closing(store.connect(self.db)) as db:
                self.assertTrue(patch.can_resume(db, self.epoch_id, self.failed["build_id"]))
                for table, rows in before.items():
                    self.assertEqual([tuple(row) for row in db.execute("SELECT * FROM " + table)], rows, table)
                original = value["subject"]["prior_events"][0]
                with db:
                    db.execute("UPDATE events SET payload_json='{}' WHERE id=?", (original["id"],))
                with self.assertRaisesRegex(ValueError, "historical receipt"):
                    patch.checked(db, value)

        def test_pending_approval_is_stable_across_its_own_lease(self):
            job = patch.enqueue(self.db, self.plan(), self.repo, self.root / "pending", self.scope)
            with closing(store.connect(self.db)) as db, db:
                self.assertEqual(patch.pending_status(db, self.epoch_id)["status"], "waiting-integration-approval")
                db.execute("UPDATE jobs SET status='leased' WHERE id=?", (job["job_id"],))
                store.record_event(db, "job", job["job_id"], "heartbeat", {})
                self.assertEqual(patch.retained_packet(db, job["job_id"], self.repo, **self.scope)[0], job)
            self.assertEqual(patch.enqueue(self.db, job, self.repo, self.root / "pending", self.scope), job)

        def test_one_apply_final_review_and_pending_resume_without_new_rebase(self):
            value, build_id, worktree = self.reserve()
            stage = patch.apply_patch(self.db, self.epoch_id, build_id, worktree)
            self.assertEqual(publisher.git(worktree, "rev-parse", "HEAD"), self.commit)
            with self.assertRaisesRegex(ValueError, "only once"):
                patch.apply_patch(self.db, self.epoch_id, build_id, worktree)
            boundary = checkpoints.retain(self.db, self.epoch, self.contexts, worktree, self.root / "review-corrected", {
                **{key: self.checkpoint[key] for key in ("primary_tree", "alternate_tree", "publication_base", "rebase_count")},
                "semantic_reviews": [], "stages": self.checkpoint["stages"] + [stage]})
            job = semantic.review_job(worktree, self.observed, boundary["target"], "Review exact patched tree",
                f"epoch-{self.epoch_id}", {"candidate_ids": boundary["candidate_ids"], "stages": boundary["stages"]})
            with closing(store.connect(self.db)) as db, db:
                authorized = patch.review_authorization(db, job, patch.history(db, self.epoch_id))
                self.assertIsNotNone(authorized)
                patch.require_enqueue(db, job, authorized, review.digest(value), self.scope)
                self.assertIsNone(patch.review_authorization(db, job, patch.history(db, self.epoch_id)))
                db.execute("UPDATE epoch_builds SET status='waiting-review' WHERE id=?", (build_id,))
            restored = checkpoints.restore(self.db, self.epoch, self.contexts, self.repo)
            wrapper = patch.prepare_build(self.db, self.epoch, self.contexts, self.repo, self.observed, restored)
            self.assertFalse(wrapper["apply"])
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE epoch_builds SET status='failed' WHERE id=?", (build_id,))
            with self.assertRaisesRegex(ValueError, "allowance is spent"):
                patch.prepare_build(self.db, self.epoch, self.contexts, self.repo, self.observed, restored)

        def test_changed_candidate_path_foreign_claim_and_generation_fail_closed(self):
            with closing(store.connect(self.db)) as db, db:
                candidate = db.execute("SELECT candidate_id FROM epoch_candidates WHERE disposition='selected' LIMIT 1").fetchone()[0]
                db.execute("INSERT INTO candidate_paths(candidate_id,path) VALUES(?,?)", (candidate, SOURCE))
            with self.assertRaisesRegex(ValueError, "selected candidate path"):
                self.plan()
            with closing(store.connect(self.db)) as db, db:
                db.execute("DELETE FROM candidate_paths WHERE path=?", (SOURCE,))
                source_job = db.execute("SELECT id FROM jobs LIMIT 1").fetchone()[0]
                db.execute("INSERT INTO claims(claim_key,job_id,claim_kind) VALUES(?,?,'path')", ("path:" + SOURCE, source_job))
            with self.assertRaises(ValueError):
                self.plan()
            with self.assertRaisesRegex(ValueError, "generation"):
                patch.plan(self.db, self.epoch_id, self.repo, {**self.scope, "generation": 2}, self.commit, TESTS)

        def test_six_reviews_reject_and_five_reserves_one(self):
            with closing(store.connect(self.db)) as db, db:
                original = dict(db.execute("SELECT * FROM jobs WHERE kind='semantic-review' LIMIT 1").fetchone())
                count = len(patch.history(db, self.epoch_id))
                for index in range(count, 6):
                    job = {**json.loads(original["job_json"]), "job_id": "old-review-" + str(index)}
                    db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                        "VALUES(?,?,'semantic-review','D',1,'reviewed',?,'old','old')", (job["job_id"], original["wave_id"], json.dumps(job)))
            with self.assertRaisesRegex(ValueError, "budget exhausted"):
                self.plan()
            with closing(store.connect(self.db)) as db, db:
                db.execute("DELETE FROM jobs WHERE id='old-review-5'")
            self.assertEqual(len(patch.context(self.plan())[1]["prior_review_ids"]), 5)

        def test_stale_preparation_rejects_parent_change_not_peer_heartbeat(self):
            original = patch.patch_proof
            def peer(*args):
                value = original(*args)
                with closing(store.connect(self.db)) as db, db:
                    store.record_event(db, "lane", "b", "peer-heartbeat", {})
                return value
            with mock.patch.object(patch, "patch_proof", side_effect=peer):
                job = self.plan()
                patch.enqueue(self.db, job, self.repo, self.root / "peer", self.scope)
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE canary_runs SET current_base=? WHERE id=?", (self.observed, self.owner))
            with self.assertRaisesRegex(ValueError, "parent changed"):
                with closing(store.connect(self.db)) as db:
                    patch.retained_packet(db, job["job_id"], self.repo, **self.scope)

        def test_refuses_production_changes_wrong_parent_and_escaping_test_module(self):
            saved = patch.context(self.plan())[1]
            (self.patchtree / SOURCE).write_text(FIXED.replace("{ 7 }", "{ 8 }"))
            publisher.git(self.patchtree, "commit", "-qam", "Change production")
            wrong = publisher.git(self.patchtree, "rev-parse", "HEAD")
            with self.assertRaisesRegex(ValueError, "sole parent"):
                patch.patch_proof(self.repo, saved, wrong, TESTS)
            publisher.git(self.patchtree, "commit", "--amend", "--no-edit", "-q")
            with self.assertRaisesRegex(ValueError, "cannot escape"):
                patch._test_region(FIXED + "pub fn escape() {}\n")
            self.assertNotEqual(patch._test_region(ORIGINAL), patch._test_region(FIXED.replace("{ 7 }", "{ 8 }")))

        def test_live_builder_and_publisher_intent_reject(self):
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE epoch_builds SET status='building' WHERE id=?", (self.failed["build_id"],))
            with self.assertRaisesRegex(ValueError, "quiescent"):
                self.plan()
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE epoch_builds SET status='failed' WHERE id=?", (self.failed["build_id"],))
                store.record_event(db, "epoch-build", self.failed["build_id"], "publication-intended", {})
            with self.assertRaisesRegex(ValueError, "publisher"):
                self.plan()

        def test_corrupt_or_wrong_model_receipt_rejects_without_admission(self):
            job = self.approve()
            with closing(store.connect(self.db)) as db, db:
                db.execute("UPDATE attempts SET state_json=? WHERE job_id=?", (json.dumps({"model": "gpt-5.6-luna", "reasoning_effort": "max"}), job["job_id"]))
            with self.assertRaisesRegex(ValueError, "tree, task, lane contract or runtime"):
                patch.admit(self.db, job["job_id"], self.repo, self.root / "bad", self.scope)
            with closing(store.connect(self.db)) as db:
                self.assertIsNone(patch.ticket(db, self.epoch_id))

        def test_second_patch_cannot_replan_same_failed_boundary(self):
            job = patch.enqueue(self.db, self.plan(), self.repo, self.root / "first", self.scope)
            header, saved = patch.context(job)
            altered = copy.deepcopy(header["patch"])
            altered["tests"] = [*TESTS, "vizier-magic::game::upstream_inventory::tests::witness_extra"]
            changed = patch._packet(saved, altered)
            with self.assertRaisesRegex(ValueError, "allowance already spent"):
                patch.enqueue(self.db, changed, self.repo, self.root / "second", self.scope)


    class TestRegionTests(unittest.TestCase):
        def test_raw_strings_nested_comments_and_literals_do_not_hide_escape(self):
            body = 'let raw = r##"{ \\" }"##; /* } /* nested { */ */ let quoted = "}"; let ch = \'}\';'
            safe = ORIGINAL.replace("assert_eq!(2, 1);", body)
            self.assertEqual(patch._test_region(safe), patch._test_region(ORIGINAL))
            with self.assertRaisesRegex(ValueError, "cannot escape"):
                patch._test_region(safe + "pub fn runtime_escape() {}\n")

        def test_fake_cfg_marker_in_a_raw_string_is_not_a_test_module(self):
            source = 'const DOC: &str = r##"\n' + ORIGINAL[ORIGINAL.index("#[cfg(test)]"):] + '"##;\n'
            with self.assertRaisesRegex(ValueError, "one existing"):
                patch._test_region(source)


    class ExternalModuleTests(unittest.TestCase):
        def setUp(self):
            temporary = tempfile.TemporaryDirectory()
            self.addCleanup(temporary.cleanup)
            self.repo = Path(temporary.name)
            publisher.git(self.repo, "init", "-q")
            publisher.git(self.repo, "config", "user.name", "Test fixture")
            publisher.git(self.repo, "config", "user.email", "fixture@example.test")
            self.source = "crates/vizier-magic/src/adventure_tests.rs"
            self.owner = "crates/vizier-magic/src/lib.rs"
            self.write(self.owner, "pub fn production() {}\n#[cfg(test)]\nmod adventure_tests;\n")
            self.write(self.source, "#[test]\nfn witness() { assert_eq!(2, 1); }\n")
            self.commit("Retain external test module")
            self.base = publisher.git(self.repo, "rev-parse", "HEAD")

        def write(self, name, content):
            path = self.repo / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(content)

        def commit(self, message):
            publisher.git(self.repo, "add", ".")
            publisher.git(self.repo, "commit", "-qm", message)
            return publisher.git(self.repo, "rev-parse", "HEAD")

        def proof(self, commit):
            saved = {"checkpoint": {"target": self.base, "tree": publisher.exact_commit(self.repo, self.base)},
                "reconciliation": {"observation": {"observed_main": self.base}}, "state": {"paths": []}}
            return patch.patch_proof(self.repo, saved, commit, ["vizier-magic::adventure_tests::witness"])

        def test_external_test_body_has_exact_unchanged_parent_proof(self):
            self.write(self.source, "#[test]\nfn witness() { assert_eq!(1, 1); }\n")
            result = self.proof(self.commit("Fix external fixture"))
            proof = result["files"][self.source]["test_module"]
            self.assertEqual(proof["parent"], self.owner)
            self.assertEqual(proof["parent_blob"], publisher.git(self.repo, "rev-parse", self.base + ":" + self.owner))

        def test_changed_parent_cannot_certify_external_test_body(self):
            self.write(self.owner, "pub fn production() {}\nmod adventure_tests;\n")
            self.write(self.source, "#[test]\nfn witness() { assert_eq!(1, 1); }\n")
            with self.assertRaisesRegex(ValueError, "cfg\\(test\\) declaration"):
                self.proof(self.commit("Remove test-only parent guard"))

        def test_non_test_module_and_aliased_inclusion_are_rejected(self):
            self.write(self.owner, "mod adventure_tests;\n")
            self.base = self.commit("Production module is not a test owner")
            self.write(self.source, "#[test]\nfn witness() { assert_eq!(1, 1); }\n")
            with self.assertRaisesRegex(ValueError, "cfg\\(test\\) declaration"):
                self.proof(self.commit("Edit production-included file"))

        def test_alternate_path_cargo_target_and_include_are_rejected(self):
            for number, (name, content) in enumerate((
                ("crates/vizier-magic/src/alternate.rs", '#[path = "adventure_tests.rs"]\nmod production_alias;\n'),
                ("crates/vizier-magic/Cargo.toml", '[lib]\npath = "src/adventure_tests.rs"\n'),
                ("crates/vizier-magic/src/generated.rs", 'include!(concat!("adventure_", "tests.rs"));\n'),
            )):
                with self.subTest(name=name):
                    self.write(name, content)
                    self.base = self.commit("Retain alternate inclusion " + str(number))
                    self.write(self.source, "#[test]\nfn witness() { assert_eq!(1, " + str(number + 3) + "); }\n")
                    with self.assertRaisesRegex(ValueError, "alternate|ambiguous"):
                        self.proof(self.commit("Edit ambiguous included source " + str(number)))
                    (self.repo / name).unlink()
                    self.base = self.commit("Remove test-only alternate inclusion")


    class ContractNormalizationTests(unittest.TestCase):
        def setUp(self):
            saved = {"checkpoint": {"target": "a" * 40, "tree": "d" * 40, "publication_base": "e" * 40, "rebase_count": 1},
                "failed_build": {"id": "epoch-0001:build-11"}, "state": {"epoch": {"id": "epoch-0001"},
                "jobs": [{"id": "retained-source"}], "candidate_ids": ["candidate-original"]},
                "failure_summary": {}, "prior_review_ids": ["old-review"]}
            source = {"parent": "a" * 40, "commit": "b" * 40, "tree": "c" * 40, "tests": TESTS,
                "files": {SOURCE: {"before": "1" * 40, "after": "2" * 40},
                    "crates/vizier-magic/src/adventure_tests.rs": {"before": "3" * 40, "after": "4" * 40,
                        "test_module": {"kind": "external-cfg-test-module", "parent": "crates/vizier-magic/src/lib.rs",
                            "parent_blob": "5" * 40, "declaration": "#[cfg(test)]\nmod adventure_tests;"}}}}
            self.job = patch._packet(saved, source)
            self.canonical = {"decision": "approve", "summary": "Approve the exact unchanged-semantics fixture repair.",
                "subject_digest": review.digest(saved), "patch_commit": self.job["base_ref"], "paths": self.job["scope"],
                "tests": TESTS, "compatibility": "unchanged", "evidence": [item["label"] for item in self.job["evidence"]]}
            self.original = {**copy.deepcopy(self.canonical), "paths": copy.deepcopy(source["files"])}

        def test_exact_full_files_map_canonicalizes_without_mutating_model_bytes(self):
            before = copy.deepcopy(self.original)
            self.assertEqual(patch.parse_result(self.original, self.job), self.canonical)
            self.assertEqual(self.original, before)
            self.assertEqual(patch.parse_result(self.canonical, self.job), self.canonical)

        def test_changed_blob_parent_proof_extra_or_missing_paths_reject(self):
            for change in ("before", "after", "parent", "extra", "missing"):
                with self.subTest(change=change):
                    altered = copy.deepcopy(self.original)
                    if change in {"before", "after"}:
                        altered["paths"][SOURCE][change] = "9" * 40
                    elif change == "parent":
                        altered["paths"]["crates/vizier-magic/src/adventure_tests.rs"]["test_module"]["parent_blob"] = "9" * 40
                    elif change == "extra":
                        altered["paths"]["another.rs"] = altered["paths"][SOURCE]
                    else:
                        del altered["paths"][SOURCE]
                    with self.assertRaisesRegex(ValueError, "exact granted file proof"):
                        patch.parse_result(altered, self.job)
                    with self.assertRaises(ValueError):
                        patch.preserve_result_for_job(altered, self.canonical, self.job)

        def test_format_preservation_requires_job_binding_for_equivalent_map(self):
            patch.preserve_result_for_job(self.original, self.canonical, self.job)
            with self.assertRaisesRegex(ValueError, "substantive disposition"):
                patch.preserve_result(self.original, self.canonical)
            altered = {**self.canonical, "decision": "refused"}
            with self.assertRaisesRegex(ValueError, "substantive disposition"):
                patch.preserve_result_for_job(self.original, altered, self.job)


    if __name__ == "__main__":
        unittest.main()
    namespace = dict(locals())
    namespace.pop("fixture")
    fixture.__dict__.update(namespace)
    return fixture

def __getattr__(name):
    if name != "RECONCILIATION_PATCH":
        raise AttributeError(name)
    fixture = _reconciliation_patch_fixtures()
    globals()[name] = fixture
    return fixture
