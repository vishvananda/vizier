from contextlib import closing
import json
from pathlib import Path
import sqlite3
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import card_agent_repair_watch as watch
import card_agent_repair_watch_read as reader
import card_agent_repair_watch_store as store
import card_agent_optimistic as staging


class OptimisticRepairWatchTests(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.path = self.root/'staging.sqlite'
        self.config = {'database':str(self.path),'worktree':str(self.root),
                       'executor_commit':'a'*40,'owner':'staging-owner'}
        with closing(sqlite3.connect(self.path)) as db, db:
            db.executescript('''
                CREATE TABLE staging_config(policy TEXT,base TEXT,paused INTEGER);
                CREATE TABLE packets(id TEXT,status TEXT,attempt TEXT);
                CREATE TABLE batches(id TEXT,status TEXT,worktree TEXT,manifest TEXT);
                CREATE TABLE history(id INTEGER PRIMARY KEY,at REAL DEFAULT (unixepoch('subsec')),kind TEXT,payload TEXT);
                INSERT INTO staging_config VALUES('card-optimistic-staging-v1','base',0);
                INSERT INTO packets VALUES('packet','parked','/retained/attempt');
            ''')
        self.inbox = store.connect(self.root/'repair.sqlite')
        self.addCleanup(self.inbox.close)

    def execute(self,sql,args=()):
        with closing(sqlite3.connect(self.path)) as db,db:
            db.execute(sql,args)

    def event(self,kind,**payload):
        self.execute('INSERT INTO history(kind,payload) VALUES(?,?)',(kind,json.dumps(payload)))

    def snapshot(self):
        with patch.object(reader.subprocess,'run',return_value=subprocess.CompletedProcess([],0,'a'*40,'')):
            return reader.optimistic_snapshot(self.config)

    def observe(self):
        result=self.snapshot()
        with self.inbox:
            store.observe(self.inbox,result)
        return result

    def healthy_driver(self, held=0):
        return {'status':'healthy','managed':[],'completed_at':1.0,
                'operations':{'campaign':{'ok':True,'result':{'status':'held'}},
                              'dispatch':{'ok':True,'result':{'status':'ticked','held_count':held}}}}

    def test_recovering_waits_only_on_a_self_reported_failure_and_a_healthy_driver(self):
        reported = {'token':'launch','status':'unknown-launch','self_reported_failure':True}
        quiet = {'token':'launch','status':'unknown-launch','self_reported_failure':False}

        self.assertTrue(reader.recovering(reported, self.healthy_driver()))
        # A driver that cannot prove a launch stopped reports it held.
        self.assertFalse(reader.recovering(reported, self.healthy_driver(held=1)))
        self.assertFalse(reader.recovering(reported, {'status':'repair-required','managed':[]}))
        self.assertFalse(reader.recovering(reported, None))
        for result in ({}, {'status':'paused','held_count':0}, {'status':'ticked'}):
            driver = self.healthy_driver()
            driver['operations']['dispatch']['result'] = result
            self.assertFalse(reader.recovering(reported, driver))
        # Nothing automatic claims a launch that recorded no failure of its own.
        self.assertFalse(reader.recovering(quiet, self.healthy_driver()))

    def test_a_self_reported_dispatch_failure_waits_for_the_driver_to_recover_it(self):
        """Three supervisor turns opened an incident the driver closed in 28s."""
        self.config.update(editor_dispatch=True, driver={'state_dir':str(self.root/'driver')})
        self.execute('ALTER TABLE packets ADD COLUMN digest TEXT')
        self.execute("UPDATE packets SET status='running',digest='digest'")
        self.event('editor-dispatch-intended',token='launch',job_id='packet',digest='digest',
                   executor='a'*40,database=str(self.path.resolve()))
        self.event('editor-dispatch-started',token='launch',process={'pid':123})
        self.event('editor-dispatch-failed',token='launch',error='timed out after 7200 seconds')

        with patch.object(reader,'driver_snapshot',return_value=self.healthy_driver()):
            snapshot=self.snapshot()
        self.assertEqual(snapshot['editor_dispatch'][0]['status'],'unknown-launch')
        self.assertEqual([f for f in snapshot['failures'] if f['scope'].startswith('optimistic:dispatch:')],[])

        with patch.object(reader,'driver_snapshot',return_value=self.healthy_driver(held=1)):
            held=self.snapshot()
        self.assertEqual([f['scope'] for f in held['failures'] if f['scope'].startswith('optimistic:dispatch:')],
                         ['optimistic:dispatch:launch'])

    def test_an_integrated_batch_raises_only_when_the_integrator_blocks(self):
        self.execute("UPDATE packets SET status='consolidating'")
        self.execute("INSERT INTO batches VALUES('batch','validation-failed','/w','{\"packets\": []}')")
        self.assertEqual(self.snapshot()['failures'],[{'scope':'optimistic:batch:batch','reason':'staging batch validation-failed'}])
        self.config['integrator']=True
        snapshot=self.snapshot()
        self.assertEqual(snapshot['failures'],[])
        self.assertTrue(watch.in_flight({'optimistic':snapshot}))
        self.event('integration-blocked',batch='batch',reason='integrator round budget of 8 is spent')
        snapshot=self.snapshot()
        self.assertEqual(snapshot['failures'],[{'scope':'optimistic:batch:batch',
            'reason':'staging integrator blocked: integrator round budget of 8 is spent'}])
        self.assertFalse(watch.in_flight({'optimistic':snapshot}))
        self.event('integration-unblocked',batch='batch',reason='fixed')
        snapshot=self.snapshot()
        self.assertEqual(snapshot['failures'],[])
        self.assertEqual(len(snapshot['progress']['optimistic:batch:batch']),1)

    def test_a_launch_before_a_drained_hotfix_is_still_live(self):
        self.config.update(editor_dispatch=True)
        self.execute('ALTER TABLE packets ADD COLUMN digest TEXT')
        self.execute("UPDATE packets SET status='running',digest='digest'")
        self.event('editor-dispatch-intended',token='launch',job_id='packet',digest='digest',
                   executor='b'*40,database=str(self.path.resolve()))
        self.event('editor-dispatch-started',token='launch',process={'pid':123})
        ancestor = subprocess.CompletedProcess([],0,'','')
        with patch.object(reader,'dispatch_worker_live',return_value=True), \
                patch.object(reader.subprocess,'run',side_effect=lambda args,**kw:
                    subprocess.CompletedProcess(args,0,'a'*40,'') if 'rev-parse' in args else ancestor):
            snapshot=reader.optimistic_snapshot(self.config)
        self.assertEqual(snapshot['editor_dispatch'][0]['status'],'running')
        self.assertEqual(snapshot['progress']['optimistic:dispatch:launch'],['dispatch-live:launch'])
        unrelated = subprocess.CompletedProcess([],1,'','')
        with patch.object(reader,'dispatch_worker_live',return_value=True), \
                patch.object(reader.subprocess,'run',side_effect=lambda args,**kw:
                    subprocess.CompletedProcess(args,0,'a'*40,'') if 'rev-parse' in args else unrelated):
            self.assertEqual(reader.optimistic_snapshot(self.config)['editor_dispatch'][0]['status'],'unknown-launch')

    def test_a_launch_that_is_still_starting_is_the_drivers_not_an_incident(self):
        """The driver records its intent about a second before the unit registers its process."""
        self.config.update(editor_dispatch=True)
        self.execute('ALTER TABLE packets ADD COLUMN digest TEXT')
        self.execute("UPDATE packets SET status='queued',digest='digest'")
        self.event('editor-dispatch-intended',token='launch',job_id='packet',digest='digest',
                   executor='a'*40,database=str(self.path.resolve()))
        with closing(sqlite3.connect(self.path)) as db:
            intended = db.execute("SELECT at FROM history WHERE kind='editor-dispatch-intended'").fetchone()[0]
        with patch.object(reader,'driver_snapshot',return_value=self.healthy_driver()), \
                patch.object(reader.time,'time',return_value=intended+5):
            young=self.snapshot()
        self.assertEqual(young['editor_dispatch'][0]['status'],'starting')
        self.assertEqual(young['failures'],[])  # neither an unknown launch nor unmanaged ready work
        with patch.object(reader,'driver_snapshot',return_value=self.healthy_driver()), \
                patch.object(reader.time,'time',return_value=intended+reader.LAUNCH_GRACE_SECONDS+1):
            old=self.snapshot()
        self.assertEqual(old['editor_dispatch'][0]['status'],'unknown-launch')
        self.assertIn('optimistic:dispatch:launch',[f['scope'] for f in old['failures']])
        # A launch that recorded its own failure is never excused as starting, however young.
        self.event('editor-dispatch-failed',token='launch',error='unit refused')
        with patch.object(reader,'driver_snapshot',return_value=self.healthy_driver(held=1)), \
                patch.object(reader.time,'time',return_value=intended+5):
            failed=self.snapshot()
        self.assertEqual(failed['editor_dispatch'][0]['status'],'unknown-launch')

    def test_a_launch_that_completes_during_the_snapshot_is_complete_not_unknown(self):
        """b003c770 and ed1e5340 recorded completion and exited between the read and the liveness probe."""
        self.config.update(editor_dispatch=True)
        self.execute('PRAGMA journal_mode=WAL')
        self.execute('ALTER TABLE packets ADD COLUMN digest TEXT')
        self.execute("UPDATE packets SET status='running',digest='digest'")
        self.event('editor-dispatch-intended',token='launch',job_id='packet',digest='digest',
                   executor='a'*40,database=str(self.path.resolve()))
        self.event('editor-dispatch-started',token='launch',process={'pid':123})

        def finishes(owner):
            # The worker's last act: record completion, then exit.
            self.event('editor-dispatch-completed',token='launch',result={'status':'held'})
            return False

        with patch.object(reader,'driver_snapshot',return_value=self.healthy_driver()), \
                patch.object(reader,'dispatch_worker_live',side_effect=finishes):
            snapshot=self.snapshot()
        entry=snapshot['editor_dispatch'][0]
        self.assertEqual((entry['status'],entry['completion_event']),('complete',3))
        self.assertEqual([f for f in snapshot['failures'] if f['scope'].startswith('optimistic:dispatch:')],[])
        self.assertEqual(snapshot['progress']['optimistic:dispatch:launch'],['dispatch-completion:3'])

        # A worker that died without recording completion is still an unknown launch.
        self.execute("DELETE FROM history WHERE kind='editor-dispatch-completed'")
        with patch.object(reader,'driver_snapshot',return_value=self.healthy_driver()), \
                patch.object(reader,'dispatch_worker_live',return_value=False):
            dead=self.snapshot()
        self.assertEqual(dead['editor_dispatch'][0]['status'],'unknown-launch')
        self.assertIn('optimistic:dispatch:launch',[f['scope'] for f in dead['failures']])

    def test_an_incident_for_a_retired_staging_database_resolves(self):
        with self.inbox:
            store.observe(self.inbox,{'failures':[{'scope':'optimistic:batch:old-canary','reason':'staging batch validation-failed'},
                                                   {'scope':'optimistic:packet:packet','reason':'staging packet parked'}],
                                      'progress':{}})
            store.observe(self.inbox,{'failures':[],'progress':{},'optimistic':{'batches':[],'packets':[{'id':'packet'}],
                                                                              'editor_dispatch':[]}})
        statuses=dict(self.inbox.execute('SELECT scope,status FROM incidents').fetchall())
        self.assertEqual(statuses['optimistic:batch:old-canary'],'resolved')
        self.assertNotEqual(statuses['optimistic:packet:packet'],'resolved')

    def test_dispatch_opt_in_only_suppresses_exact_live_registered_worker(self):
        self.config.update(manage_ready=True,editor_dispatch=True)
        self.execute('ALTER TABLE packets ADD COLUMN digest TEXT')
        self.execute("UPDATE packets SET status='queued',digest='digest'")
        self.assertTrue(self.snapshot()['failures'])  # Never-launched work stays visible.
        self.event('editor-dispatch-intended',token='launch',job_id='packet',digest='digest',
                   executor='a'*40,database=str(self.path.resolve()))
        self.event('editor-dispatch-started',token='launch',process={'pid':123})
        with patch.object(reader,'dispatch_worker_live',return_value=True):
            self.assertEqual(self.snapshot()['failures'],[])
        with patch.object(reader,'dispatch_worker_live',return_value=False):
            snapshot=self.snapshot()
        self.assertTrue(any(v['scope']=='optimistic:dispatch:launch' for v in snapshot['failures']))
        self.execute("UPDATE packets SET digest='changed'")
        with patch.object(reader,'dispatch_worker_live',return_value=True):
            self.assertTrue(self.snapshot()['failures'])

    def test_dispatch_is_opt_in_and_does_not_hide_candidate_or_parked(self):
        self.config.update(manage_ready=True)
        self.event('editor-dispatch-intended',token='launch',job_id='packet',digest='digest',
                   executor='a'*40,database=str(self.path.resolve()))
        self.event('editor-dispatch-started',token='launch',process={'pid':123})
        self.assertEqual(self.snapshot()['editor_dispatch'],[])
        self.config['editor_dispatch']=True
        self.execute('ALTER TABLE packets ADD COLUMN digest TEXT')
        self.execute("UPDATE packets SET digest='digest'")
        for status in ('parked','candidate'):
            self.execute('UPDATE packets SET status=?',(status,))
            with patch.object(reader,'dispatch_worker_live',return_value=True):
                self.assertTrue(self.snapshot()['failures'])

    def test_requeue_does_not_resolve_until_new_execution(self):
        self.observe()
        self.execute("UPDATE packets SET status='queued'")
        self.event('stage-retry',stage='editor',identity='packet',prompt='DO NOT EXPORT')
        self.observe()
        self.assertEqual(store.status(self.inbox)['incidents'][0]['status'],'pending')
        self.execute("UPDATE packets SET status='running'")
        self.event('editor-started',job_id='packet')
        value=self.observe()
        self.assertEqual(store.status(self.inbox)['incidents'][0]['status'],'resolved')
        self.assertNotIn('DO NOT EXPORT',json.dumps(value))

    def test_successor_execution_resolves_original_lineage(self):
        self.observe()
        self.execute("UPDATE packets SET status='released'")
        self.execute("INSERT INTO packets VALUES('successor','queued',NULL)")
        self.event('packet-superseded',predecessor='packet',successor='successor')
        self.observe()
        self.assertEqual(store.status(self.inbox)['incidents'][0]['status'],'pending')
        self.execute("UPDATE packets SET status='running' WHERE id='successor'")
        self.event('editor-started',job_id='successor')
        self.observe()
        self.assertEqual(store.status(self.inbox)['incidents'][0]['status'],'resolved')

    def batch_lineage(self,kind,early_execution=False):
        original={'target':'old-main','packets':[{'job':{'job_id':'packet','prompt':'DO NOT EXPORT'},
                                                 'candidate':{'commit':'retained-candidate'}}]}
        old=staging.digest(original)[:24]
        self.execute("UPDATE packets SET status='consolidating'")
        self.execute('INSERT INTO batches VALUES(?,?,?,?)',(old,'review-failed','/old',json.dumps(original)))
        self.observe()
        target=kind=='target'
        field='target_reconciliation' if target else 'scope_amendment'
        amendment={'prior_batch':old,'prior_manifest_digest':staging.digest(original)}
        if target:amendment.update(previous_target='old-main',target='new-main')
        manifest={**original,field:amendment,**({'target':'new-main'} if target else {})}
        new=staging.digest(manifest)[:24]
        self.execute('UPDATE batches SET status=? WHERE id=?',(kind+'-superseded',old))
        self.execute('INSERT INTO batches VALUES(?,?,?,?)',(new,'frozen','/new',json.dumps(manifest)))
        if early_execution:self.event('combined-validation-started',batch=new)
        self.event('consolidation-retargeted' if target else 'consolidation-scope-amended',batch=new,
                   **{'reconciliation' if target else 'amendment':amendment})
        self.event('batch-frozen',id=new,manifest_digest=staging.digest(manifest))
        return old,new

    def test_scope_batch_successor_only_resolves_after_actual_execution(self):
        old,new=self.batch_lineage('scope')
        result=self.observe()
        incident=next(i for i in store.status(self.inbox)['incidents'] if i['scope']=='optimistic:batch:'+old)
        self.assertEqual(incident['status'],'pending')
        self.assertNotIn('DO NOT EXPORT',json.dumps(result))
        self.execute("UPDATE batches SET status='validating' WHERE id=?",(new,))
        self.event('combined-validation-started',batch=new)
        self.observe()
        incident=next(i for i in store.status(self.inbox)['incidents'] if i['scope']=='optimistic:batch:'+old)
        self.assertEqual(incident['status'],'resolved')

    def test_target_batch_successor_publication_resolves_exact_predecessor(self):
        old,new=self.batch_lineage('target')
        self.observe()
        incident=next(i for i in store.status(self.inbox)['incidents'] if i['scope']=='optimistic:batch:'+old)
        self.assertEqual(incident['status'],'pending')
        self.event('publication-completed',batch=new)
        self.observe()
        incident=next(i for i in store.status(self.inbox)['incidents'] if i['scope']=='optimistic:batch:'+old)
        self.assertEqual(incident['status'],'resolved')

    def test_a_retired_blocked_batch_is_no_longer_an_incident(self):
        """dissolve-batch ends a blocked batch without integration-unblocked; four dissolved batches stayed incidents."""
        self.execute("UPDATE packets SET status='consolidating'")
        self.execute("INSERT INTO batches VALUES('batch','conflict','/w','{\"packets\": []}')")
        self.config['integrator']=True
        self.event('integration-blocked',batch='batch',reason='needs a boundary no frozen packet claims')
        self.assertEqual([f['scope'] for f in self.snapshot()['failures']],['optimistic:batch:batch'])
        for status in ('dissolved','settled'):   # superseded statuses also need successor lineage evidence
            self.execute('UPDATE batches SET status=? WHERE id=?',(status,'batch'))
            self.assertEqual(self.snapshot()['failures'],[],status)

    def test_a_dissolved_successor_keeps_its_frozen_lineage(self):
        old,new=self.batch_lineage('target')
        self.execute("UPDATE batches SET status='dissolved',manifest=json_set(manifest,'$.dissolution',"
                     "json('{\"released\":[\"packet\"]}')) WHERE id=?",(new,))
        self.snapshot()
        self.execute("UPDATE batches SET manifest=json_set(manifest,'$.packets[0].job.job_id','unrelated') "
                     "WHERE id=?",(new,))
        with self.assertRaisesRegex(ValueError,'frozen lineage or membership'):
            self.snapshot()

    def test_batch_successor_membership_and_creation_evidence_are_checked(self):
        old,new=self.batch_lineage('target')
        self.event('combined-validation-started',batch=new)
        self.execute("DELETE FROM history WHERE kind='batch-frozen'")
        with self.assertRaisesRegex(ValueError,'frozen creation'):
            self.snapshot()
        # An unrelated batch start cannot stand in for the missing transition.
        self.event('combined-validation-started',batch='unrelated')
        with self.assertRaises(ValueError):
            self.snapshot()

    def test_changed_frozen_packet_membership_cannot_resolve_predecessor(self):
        old,new=self.batch_lineage('scope')
        self.execute("UPDATE batches SET manifest=json_set(manifest,'$.packets[0].job.job_id','unrelated') WHERE id=?",(new,))
        self.event('independent-review-started',batch=new)
        with self.assertRaisesRegex(ValueError,'frozen lineage or membership'):
            self.snapshot()

    def test_execution_before_exact_successor_creation_is_not_progress(self):
        old,new=self.batch_lineage('target',early_execution=True)
        self.observe()
        incident=next(i for i in store.status(self.inbox)['incidents'] if i['scope']=='optimistic:batch:'+old)
        self.assertEqual(incident['status'],'pending')

    def test_failure_scopes_and_ready_work_are_opt_in_and_respect_pause(self):
        self.execute("UPDATE packets SET status='candidate'")
        for index,status in enumerate(('validation-failed','review-failed','review-rejected','conflict','awaiting-review')):
            self.execute('INSERT INTO batches VALUES(?,?,?,?)',(str(index),status,'/merge','{"packets":[]}'))
        self.assertEqual(len(self.snapshot()['failures']),4)
        self.config['manage_ready']=True
        self.assertEqual(len(self.snapshot()['failures']),6)
        self.execute('UPDATE staging_config SET paused=1')
        self.assertEqual(len(self.snapshot()['failures']),4)

    def test_batch_execution_and_publication_preserve_settlement_work(self):
        self.config['manage_ready']=True
        self.execute("UPDATE packets SET status='candidate'")
        self.observe()
        self.execute("UPDATE packets SET status='consolidating'")
        manifest=json.dumps({'packets':[{'job':{'job_id':'packet'}}]})
        self.execute('INSERT INTO batches VALUES(?,?,?,?)',('batch','validating','/merge',manifest))
        self.event('combined-validation-started',batch='batch')
        self.observe()
        self.assertEqual(store.status(self.inbox)['incidents'][0]['status'],'resolved')
        self.execute("UPDATE batches SET status='validated-handoff'")
        self.observe()
        self.event('publication-completed',batch='batch')
        self.observe()
        self.assertEqual(self.snapshot()['failures'],[{'scope':'optimistic:batch:batch','reason':'staging batch awaiting settlement'}])
        self.execute("UPDATE batches SET status='settled'")
        self.event('batch-settled',batch='batch')
        self.observe()
        self.assertTrue(all(i['status']=='resolved' for i in store.status(self.inbox)['incidents']))

    def test_pin_mismatch_is_an_incident_not_a_checkout_change(self):
        self.config['executor_commit']='b'*40
        result=self.snapshot()
        self.assertIn('optimistic:fleet',[f['scope'] for f in result['failures']])
        self.assertEqual(result['observed_executor'],'a'*40)

    def test_only_verified_pin_resolves_executor_incident(self):
        self.config['executor_commit']='b'*40
        self.observe()
        self.event('editor-started',job_id='packet')
        self.observe()
        incident=next(i for i in store.status(self.inbox)['incidents'] if i['scope']=='optimistic:fleet')
        self.assertNotEqual(incident['status'],'resolved')
        self.config['executor_commit']='a'*40
        self.observe()
        incident=next(i for i in store.status(self.inbox)['incidents'] if i['scope']=='optimistic:fleet')
        self.assertEqual(incident['status'],'resolved')

    def test_retained_resource_requires_its_own_release_progress(self):
        self.event('fleet-resource-retained',reservation={'token':'held-token'})
        self.observe()
        self.event('editor-started',job_id='packet')
        self.observe()
        incident=next(i for i in store.status(self.inbox)['incidents'] if i['scope']=='optimistic:resource:held-token')
        self.assertNotEqual(incident['status'],'resolved')
        self.event('fleet-resource-released',reservation={'token':'held-token'})
        self.observe()
        incident=next(i for i in store.status(self.inbox)['incidents'] if i['scope']=='optimistic:resource:held-token')
        self.assertEqual(incident['status'],'resolved')

    def test_remote_terminal_review_without_stop_receipt_needs_recovery(self):
        self.event('independent-review-started',batch='batch',mode='remote',fleet_resource={'reservation':{'token':'review-token'}})
        self.assertFalse(any(f['scope']=='optimistic:resource:review-token' for f in self.snapshot()['failures']))
        self.event('independent-review-passed',batch='batch')
        self.assertTrue(any(f['scope']=='optimistic:resource:review-token' for f in self.snapshot()['failures']))
        self.event('remote-review-resource-released',token='review-token')
        self.assertFalse(any(f['scope']=='optimistic:resource:review-token' for f in self.snapshot()['failures']))

    def test_configuration_is_explicit_and_prompt_preserves_pins(self):
        self.assertIsNone(watch.optimistic_config({}))
        for change in ({'database':'relative'}, {'executor_commit':'main'}, {'owner':''},
                       {'manage_ready':'yes'},{'editor_dispatch':'yes'}):
            with self.assertRaises(ValueError):
                watch.optimistic_config({'optimistic':{**self.config,**change}})
        self.assertTrue(watch.optimistic_config({'optimistic':{**self.config,'editor_dispatch':True}})['editor_dispatch'])
        config={'optimistic':self.config,'ssh':'ralph','database':'/legacy.sqlite','service':'queue'}
        prompt=watch.optimistic_guidance(config)
        self.assertIn('a'*40,prompt)
        self.assertIn('not authority to retire legacy lanes',prompt)
        with patch.object(watch.subprocess,'run',return_value=subprocess.CompletedProcess([],0,'{}','')) as run:
            watch.probe(config)
        self.assertIn('staging.sqlite',run.call_args.args[0][-1])
        self.assertEqual(run.call_args.args[0][-2],'ralph')

    def test_missing_staging_source_is_not_created_or_treated_as_recovery(self):
        self.observe()
        self.config['database']=str(self.root/'missing.sqlite')
        with self.assertRaises(sqlite3.OperationalError):
            self.snapshot()
        self.assertFalse((self.root/'missing.sqlite').exists())
        config={'optimistic':self.config,'ssh':'ralph','database':'/legacy.sqlite','service':'queue'}
        with patch.object(watch.subprocess,'run',side_effect=subprocess.CalledProcessError(1,['ssh'])):
            watch.poll(self.inbox,config,self.root)
        self.assertIsNotNone(store.setting(self.inbox,'poll_error'))
        self.assertEqual(store.status(self.inbox)['incidents'][0]['status'],'pending')

    def test_combined_probe_preserves_legacy_scope_and_requires_opt_in(self):
        legacy=self.root/'legacy.sqlite'
        with closing(sqlite3.connect(legacy)) as db,db:
            db.executescript('''
                CREATE TABLE pipeline_lanes(id TEXT,generation INTEGER,pause_reason TEXT,active_epoch_id TEXT);
                INSERT INTO pipeline_lanes VALUES('B',1,'legacy blocked',NULL);
                CREATE TABLE queue_control(leasing_paused INTEGER,reason TEXT);
                INSERT INTO queue_control VALUES(0,NULL);
                CREATE TABLE events(id INTEGER,entity_type TEXT,entity_id TEXT,event_type TEXT,payload_json TEXT,created_at TEXT);
                INSERT INTO events VALUES(7,'job','legacy-job','job-leased','{}','2026-09-10T00:00:00+00:00');
                CREATE TABLE lane_jobs(job_id TEXT,lane_id TEXT,generation INTEGER);
                INSERT INTO lane_jobs VALUES('legacy-job','B',1);
                CREATE TABLE epochs(id TEXT,delivery_commit TEXT);
                CREATE TABLE lane_epochs(epoch_id TEXT,lane_id TEXT);
                CREATE TABLE jobs(id TEXT,lease_expires_at TEXT,validation_lease_expires_at TEXT);
                INSERT INTO jobs VALUES('legacy-job','2999-01-01T00:00:00+00:00',NULL);
                INSERT INTO jobs VALUES('expired','2000-01-01T00:00:00+00:00',NULL);
            ''')
        def run(command,**kwargs):
            output='ActiveState=active\nResult=success\n' if command[0]=='systemctl' else 'a'*40
            return subprocess.CompletedProcess(command,0,output,'')
        with patch.object(reader.subprocess,'run',side_effect=run):
            original=reader.read(legacy,'queue')
            combined=reader.read(legacy,'queue',self.config)
        self.assertNotIn('optimistic',original)
        self.assertEqual(original['progress']['global'],combined['progress']['global'])
        self.assertEqual({f['scope'] for f in combined['failures']},{'lane:B','optimistic:packet:packet'})
        self.assertEqual(combined['progress']['optimistic:packet:packet'],[])
        self.assertEqual(original['active_leases'],1)



class VocabularyClaimWaitTests(unittest.TestCase):
    def setUp(self):
        self.directory = tempfile.TemporaryDirectory()
        root = Path(self.directory.name)
        self.legacy, self.staging = root/'legacy.sqlite', root/'staging.sqlite'
        with closing(sqlite3.connect(self.legacy)) as db, db:
            db.executescript('''
                CREATE TABLE jobs(id TEXT, status TEXT);
                CREATE TABLE lane_jobs(job_id TEXT, lane_id TEXT);
                CREATE TABLE claims(claim_key TEXT, job_id TEXT, claim_kind TEXT);
                CREATE TABLE owner_reservations(claim_key TEXT, owner TEXT);
                CREATE TABLE events(entity_type TEXT, entity_id TEXT);
                INSERT INTO jobs VALUES('repair-c','queued');
                INSERT INTO lane_jobs VALUES('repair-c','C');
                INSERT INTO claims VALUES('serialization:semantic-hash','repair-c','serialization');
            ''')
        with closing(sqlite3.connect(self.staging)) as db, db:
            db.executescript('''
                CREATE TABLE history(id INTEGER, at REAL, kind TEXT, payload TEXT);
                INSERT INTO history VALUES(1,0,'vocabulary-authority-request-prepared','{"batch":"b1"}');
            ''')
        self.staged = {'config': {'database': str(self.staging), 'owner': 'staging-owner'},
                       'batches': [{'id': 'b1', 'status': 'validation-failed'}, {'id': 'b2', 'status': 'validation-failed'}]}

    def tearDown(self):
        self.directory.cleanup()

    def legacy_sql(self, sql):
        with closing(sqlite3.connect(self.legacy)) as db, db:
            db.executescript(sql)

    def test_a_requested_batch_waits_while_another_owner_holds_the_boundary(self):
        waits = reader.claim_waits(self.legacy, self.staged)
        self.assertEqual(list(waits), ['optimistic:batch:b1'])
        self.assertEqual(waits['optimistic:batch:b1']['stage'], 'vocabulary-admission')
        self.assertIn('lane C job repair-c (queued)', waits['optimistic:batch:b1']['reason'])

    def test_a_released_or_admitted_boundary_is_not_a_wait(self):
        self.legacy_sql("DELETE FROM claims")
        self.assertEqual(reader.claim_waits(self.legacy, self.staged), {})
        self.legacy_sql("INSERT INTO owner_reservations VALUES('serialization:semantic-hash','staging-owner')")
        self.assertEqual(reader.claim_waits(self.legacy, self.staged), {})
        self.legacy_sql("UPDATE owner_reservations SET owner='someone-else'")
        self.assertIn('reservation owner someone-else', reader.claim_waits(self.legacy, self.staged)['optimistic:batch:b1']['reason'])
        self.legacy_sql("INSERT INTO claims VALUES('serialization:semantic-hash','repair-c','serialization');"
                        "INSERT INTO events VALUES('optimistic-vocabulary','b1')")
        self.assertEqual(reader.claim_waits(self.legacy, self.staged), {})

    def test_only_an_idle_sealed_batch_can_wait_for_admission(self):
        self.staged['batches'][0]['status'] = 'validating'
        self.assertEqual(reader.claim_waits(self.legacy, self.staged), {})



class StaleClaimWaitTests(unittest.TestCase):
    def setUp(self):
        from datetime import datetime, timezone
        self.now = datetime(2026, 9, 11, 3, 0, tzinfo=timezone.utc)
        self.db = sqlite3.connect(':memory:')
        self.db.row_factory = sqlite3.Row
        self.db.executescript('''
            CREATE TABLE jobs(id TEXT, status TEXT);
            CREATE TABLE lane_jobs(job_id TEXT, lane_id TEXT, generation INTEGER);
            CREATE TABLE claims(claim_key TEXT, job_id TEXT, claim_kind TEXT);
            CREATE TABLE events(id INTEGER, entity_type TEXT, entity_id TEXT, event_type TEXT, payload_json TEXT, created_at TEXT);
            INSERT INTO jobs VALUES('workset-edit-1','deferred'), ('repair-b','leased');
            INSERT INTO lane_jobs VALUES('repair-b','B',4);
            INSERT INTO claims VALUES('path:a.rs','workset-edit-1','path'), ('path:b.rs','repair-b','path');
        ''')
        self.lanes = [{'id': 'B', 'generation': 4}, {'id': 'C', 'generation': 3}]

    def tearDown(self):
        self.db.close()

    def wait(self, event, owner, claim, at, generation=3, kind='lane-repair-ownership-wait'):
        self.db.execute('INSERT INTO events VALUES(?,?,?,?,?,?)', (event, 'lane', 'C', kind, json.dumps(
            {'claim_key': claim, 'claim_owner': owner, 'generation': generation}), at))

    def test_a_long_wait_on_an_owner_no_live_lane_holds_is_reported(self):
        self.wait(1, 'workset-edit-1', 'path:a.rs', '2026-09-11T02:20:00+00:00')
        [failure] = reader.stale_claim_waits(self.db, self.lanes, now=self.now)
        self.assertEqual(failure['scope'], 'lane:C')
        self.assertIn('path:a.rs held by workset-edit-1 (deferred)', failure['reason'])
        # The identity must not change while the same wait persists.
        later = self.now.replace(hour=4)
        self.assertEqual(reader.stale_claim_waits(self.db, self.lanes, now=later), [failure])

    def test_ordinary_waits_stay_quiet(self):
        self.wait(1, 'workset-edit-1', 'path:a.rs', '2026-09-11T02:45:00+00:00')
        self.assertEqual(reader.stale_claim_waits(self.db, self.lanes, now=self.now), [])
        self.wait(2, 'repair-b', 'path:b.rs', '2026-09-11T01:00:00+00:00')
        self.assertEqual(reader.stale_claim_waits(self.db, self.lanes, now=self.now), [])

    def test_a_retired_generation_owner_is_not_live(self):
        self.db.execute("UPDATE lane_jobs SET generation=3")
        self.wait(1, 'repair-b', 'path:b.rs', '2026-09-11T01:00:00+00:00')
        self.assertEqual(len(reader.stale_claim_waits(self.db, self.lanes, now=self.now)), 1)

    def test_cleared_released_or_superseded_waits_are_not_reported(self):
        self.wait(1, 'workset-edit-1', 'path:a.rs', '2026-09-11T01:00:00+00:00')
        self.wait(2, 'workset-edit-1', 'path:a.rs', '2026-09-11T02:00:00+00:00', kind='lane-repair-ownership-cleared')
        self.assertEqual(reader.stale_claim_waits(self.db, self.lanes, now=self.now), [])
        self.db.execute('DELETE FROM events')
        self.wait(3, 'workset-edit-1', 'path:a.rs', '2026-09-11T01:00:00+00:00', generation=2)
        self.assertEqual(reader.stale_claim_waits(self.db, self.lanes, now=self.now), [])
        self.db.execute('DELETE FROM events')
        self.wait(4, 'workset-edit-1', 'path:a.rs', '2026-09-11T01:00:00+00:00')
        self.db.execute('DELETE FROM claims')
        self.assertEqual(reader.stale_claim_waits(self.db, self.lanes, now=self.now), [])


if __name__=='__main__':
    unittest.main()
