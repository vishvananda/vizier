from contextlib import closing
import json
import os
from pathlib import Path
import subprocess
import time
import tempfile
import unittest
from unittest.mock import Mock, patch

import card_agent_optimistic as staging
import card_agent_optimistic_driver as driver
import card_agent_optimistic_dispatch as dispatch
import card_agent_repair_watch_read as reader
import card_agent_repair_watch as watch
import test_card_agent_optimistic_dispatch as fixtures


class DriverTests(unittest.TestCase):
    plan = fixtures.DispatchTests.plan
    admit = fixtures.DispatchTests.admit

    def setUp(self):
        fixtures.DispatchTests.setUp(self)
        self.admit()
        self.state.mkdir()
        self.config = {'database':str(self.database), 'legacy':str(self.legacy),
            'worktree':str(dispatch.ROOT), 'executor_commit':'a'*40, 'state_dir':str(self.state),
            'owner_prefix':'optimistic-canary-driver-test', 'max_workers':2, 'interval_seconds':30}
        self.optimistic = {k:self.config[k] for k in ('database','worktree','executor_commit')}
        self.optimistic.update(owner='test',manage_ready=True,editor_dispatch=True,
            driver={k:self.config[k] for k in ('legacy','state_dir','owner_prefix','max_workers','interval_seconds')})

    def tick(self, failure=None):
        with patch.object(driver,'verify_pin'), patch.object(driver.campaign,'tick',
                return_value={'status':'held'},side_effect=failure), patch.object(dispatch,'tick',
                return_value={'status':'ticked','launched':[]}) as launch:
            result = driver.tick(self.config,1)
        launch.assert_called_once_with(str(self.database),self.state/'workers',2,launch_mode='systemd-user')
        return result

    def read_driver(self):
        with closing(driver.intake.readonly(self.database)) as db, patch.object(reader,'dispatch_worker_live',return_value=True):
            return reader.driver_snapshot(db,self.optimistic)

    def test_healthy_approved_queue_coverage(self):
        report = self.tick()
        self.assertEqual(len(report['managed']),2)
        self.assertEqual(self.read_driver()['status'],'healthy')
        self.assertEqual(set(self.read_driver()['managed']),{v['job_id'] for v in self.jobs})
        self.assertEqual(watch.optimistic_config({'optimistic':self.optimistic}),self.optimistic)

    def test_each_operation_reports_its_seconds_and_a_flag_profiles_one_tick(self):
        report = self.tick()
        self.assertTrue(all(isinstance(v['seconds'], float) for v in report['operations'].values()))
        self.assertFalse((self.state/'profiles').exists())
        (self.state/'profile-next-tick').touch()
        self.tick()
        self.assertFalse((self.state/'profile-next-tick').exists())
        self.assertEqual(sorted(v.name for v in (self.state/'profiles').iterdir()),
                         ['1-campaign.prof', '1-dispatch.prof'])
        self.tick()
        self.assertEqual(len(list((self.state/'profiles').iterdir())), 2)

    def test_an_unapproved_packet_is_reported_and_the_driver_stays_healthy(self):
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET digest='changed' WHERE id=?", (self.jobs[0]['job_id'],))
        report = self.tick()
        self.assertTrue(report['operations']['dispatch']['ok'])
        self.assertEqual([item['job_id'] for item in report['managed']], [self.jobs[1]['job_id']])
        self.assertEqual([item['job_id'] for item in report['unapproved']], [self.jobs[0]['job_id']])
        self.assertEqual(self.read_driver()['status'], 'healthy')

    def test_the_supervisor_accepts_the_driver_discovery_setting_and_operation(self):
        setting = {'intake': str(self.root/'intake'), 'max_fixes': 1}
        self.config['discovery'] = setting
        self.optimistic['driver']['discovery'] = setting
        with patch.object(driver.discovery, 'tick', return_value={'status': 'held', 'reason': 'test'}):
            report = self.tick()
        self.assertEqual(set(report['operations']), {'campaign', 'discovery', 'dispatch'})
        self.assertEqual(watch.optimistic_config({'optimistic': self.optimistic}), self.optimistic)
        snapshot = self.read_driver()
        self.assertEqual((snapshot['status'], snapshot.get('config_drift')), ('healthy', None))
        for bad in ({'intake': 'relative', 'max_fixes': 1}, {'intake': setting['intake'], 'max_fixes': 99}):
            with self.assertRaises(ValueError):
                watch.optimistic_config({'optimistic': {**self.optimistic,
                                                        'driver': {**self.optimistic['driver'], 'discovery': bad}}})

    def test_healthy_driver_covers_candidate_as_opus_review_work(self):
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='candidate',candidate=? WHERE id=?",
                       (json.dumps({'retained': 'luna'}), self.jobs[0]['job_id']))
        report = self.tick()
        managed = {item['job_id']: item for item in report['managed']}
        self.assertEqual(managed[self.jobs[0]['job_id']]['role'], 'review')
        self.assertIn('candidate_digest', managed[self.jobs[0]['job_id']])
        self.assertEqual(managed[self.jobs[1]['job_id']]['role'], 'implement')
        self.assertEqual(set(self.read_driver()['managed']), {v['job_id'] for v in self.jobs})

    def test_a_failed_launch_is_recovered_before_dispatch(self):
        intent = {'job_id': self.jobs[0]['job_id'], 'token': 'failed-launch'}
        launches = {'failed-launch': {'intent': intent, 'started': {}, 'failed': {'error': 'timeout'}},
                    'done': {'intent': {'job_id': 'x'}, 'started': {}, 'failed': {}, 'completed': {}},
                    'live': {'intent': {'job_id': 'y'}, 'started': {}}}
        events = [(7, 'editor-started', {'dispatch_token': 'failed-launch',
                                         'fleet_resource': {'reservation': {'token': 'optimistic-token'}}})]
        import card_agent_optimistic_dispatch_recovery as recovery
        import card_agent_optimistic_resource_recovery as resources
        with patch.object(dispatch, 'launches', return_value=launches), \
                patch.object(resources, 'events', return_value=events), \
                patch.object(recovery, 'recover') as recover:
            self.assertEqual(driver.recover_failed(self.database),
                             {'status': 'recovered', 'recovered_count': 1, 'held_count': 0})
        recover.assert_called_once_with(self.database, 'failed-launch', expected_intent_digest=staging.digest(intent),
                                        expected_resource_token='optimistic-token', reason=driver.RECOVERY_REASON)
        with patch.object(dispatch, 'launches', return_value=launches), \
                patch.object(resources, 'events', return_value=events), \
                patch.object(recovery, 'recover', side_effect=ValueError('worker remains live')):
            self.assertEqual(driver.recover_failed(self.database)['held_count'], 1)
        with patch.object(driver, 'recover_failed', return_value={'status': 'recovered', 'recovered_count': 1,
                                                                   'held_count': 0}):
            report = self.tick()
        self.assertEqual(set(report['operations']), {'campaign', 'dispatch'})
        self.assertEqual(report['operations']['dispatch']['result']['recovered_count'], 1)

    def test_the_status_reports_every_continuation_and_its_error(self):
        """2026-10-22: the voting foundation was continued by the driver, but driver.json kept only the stuck-review
        count, so neither that continuation nor a failing one showed in the status."""
        with patch.object(driver, 'continue_provider_editors', return_value=2), \
                patch.object(driver, 'continue_unfinished_foundation_editors', side_effect=RuntimeError('no database')):
            result = self.tick()['operations']['dispatch']['result']
        self.assertEqual(result['continued_editor_count'], 2)
        self.assertEqual(result['continue_foundation_editor_error'], 'no database')

    def test_a_failed_pre_stage_launch_uses_checked_no_resource_recovery(self):
        intent = {'job_id': self.jobs[0]['job_id'], 'token': 'pre-stage-failure'}
        launches = {'pre-stage-failure': {
            'intent': intent,
            'started': {'systemd': {'unit': 'exact'}},
            'failed': {'error': 'database is locked', 'repair_required': True},
        }}
        import card_agent_optimistic_dispatch_recovery as recovery
        import card_agent_optimistic_resource_recovery as resources
        with patch.object(dispatch, 'launches', return_value=launches), \
                patch.object(resources, 'events', return_value=[]), \
                patch.object(recovery, 'recover') as recover:
            self.assertEqual(driver.recover_failed(self.database),
                             {'status': 'recovered', 'recovered_count': 1, 'held_count': 0})
        recover.assert_called_once_with(
            self.database, 'pre-stage-failure',
            expected_intent_digest=staging.digest(intent),
            expect_no_resource=True, reason=driver.RECOVERY_REASON)

    def test_a_pre_stage_launch_that_reserved_recovers_with_its_exact_token(self):
        """An owner pause between the reservation and the stage start (corpus-fnd-71d6f122, 2026-10-24)."""
        intent = {'job_id': self.jobs[0]['job_id'], 'token': 'paused-launch', 'role': 'review'}
        launches = {'paused-launch': {'intent': intent, 'started': {'systemd': {'unit': 'exact'}},
                                      'failed': {'error': 'new packet reviews are paused', 'repair_required': True}}}
        reserved = lambda number, token, identity=self.jobs[0]['job_id']: (  # noqa: E731
            number, 'fleet-resource-reserved', {'identity': identity, 'reservation': {'token': token}})
        events = [reserved(3, 'optimistic-earlier'), (5, 'editor-dispatch-started', {'token': 'paused-launch'}),
                  reserved(6, 'optimistic-other', 'another-packet'), reserved(7, 'optimistic-exact'),
                  (9, 'editor-dispatch-failed', {'token': 'paused-launch'}), reserved(10, 'optimistic-later')]
        import card_agent_optimistic_dispatch_recovery as recovery
        import card_agent_optimistic_resource_recovery as resources
        with patch.object(dispatch, 'launches', return_value=launches), \
                patch.object(resources, 'events', return_value=events), \
                patch.object(recovery, 'recover') as recover:
            self.assertEqual(driver.recover_failed(self.database)['recovered_count'], 1)
        recover.assert_called_once_with(self.database, 'paused-launch', expected_intent_digest=staging.digest(intent),
                                        expected_resource_token='optimistic-exact', reason=driver.RECOVERY_REASON)
        events.insert(4, reserved(8, 'optimistic-second'))
        with patch.object(dispatch, 'launches', return_value=launches), \
                patch.object(resources, 'events', return_value=sorted(events)), \
                patch.object(recovery, 'recover') as recover:
            self.assertEqual(driver.recover_failed(self.database)['held_count'], 1)
        recover.assert_not_called()

    def test_campaign_error_still_dispatches_but_does_not_hide_repair(self):
        report = self.tick(ValueError('intent needs repair'))
        self.assertTrue(report['operations']['dispatch']['ok'])
        self.assertFalse(report['operations']['campaign']['ok'])
        self.assertEqual(self.read_driver()['status'],'repair-required')

    def test_stale_dead_and_wrong_pin_fail_closed(self):
        report = self.tick()
        report['completed_at'] = time.time()-1000
        driver.write_status(self.state/'driver.json',report)
        self.assertEqual(self.read_driver()['managed'],[])
        report = self.tick()
        report['config']['executor_commit']='b'*40
        driver.write_status(self.state/'driver.json',report)
        self.assertEqual(self.read_driver()['status'],'repair-required')
        self.tick()
        with closing(driver.intake.readonly(self.database)) as db, patch.object(reader,'dispatch_worker_live',return_value=False):
            self.assertEqual(reader.driver_snapshot(db,self.optimistic)['managed'],[])

    def test_in_progress_keeps_recent_same_process_success_only(self):
        previous = self.tick()
        report = {**previous,'completed_at':None,'operations':{},'previous':previous}
        driver.write_status(self.state/'driver.json',report)
        self.assertEqual(self.read_driver()['status'],'healthy')
        report['process']={**previous['process'],'pid':previous['process']['pid']+1}
        driver.write_status(self.state/'driver.json',report)
        # A new process still inherits none of the old report's success. It is
        # a restart, though, not a degradation: live and fresh it is starting,
        # and only a dead or stale one is repair. See RestartWindowTests.
        self.assertEqual(self.read_driver()['status'],'starting')
        with closing(driver.intake.readonly(self.database)) as db, \
                patch.object(reader,'dispatch_worker_live',return_value=False):
            self.assertEqual(reader.driver_snapshot(db,self.optimistic)['status'],'repair-required')

    def test_retry_and_digest_change_invalidate_managed_binding(self):
        self.tick()
        with closing(staging.connect(self.database)) as db,db:
            staging.record(db,'stage-retry',{'stage':'editor','identity':self.jobs[0]['job_id']})
            db.execute("UPDATE packets SET digest='changed' WHERE id=?",(self.jobs[1]['job_id'],))
        self.assertEqual(self.read_driver()['managed'],[])

    def test_unknown_launch_not_managed(self):
        with patch.object(dispatch,'status',return_value=[{'job_id':self.jobs[0]['job_id'],'status':'unknown-launch'}]):
            report=self.tick()
        self.assertEqual([v['job_id'] for v in report['managed']],[self.jobs[1]['job_id']])

    def test_supervisor_hides_only_healthy_exact_managed_queue(self):
        report=self.tick()
        def observe():
            with patch.object(reader,'dispatch_worker_live',return_value=True), \
                    patch.object(reader.subprocess,'run',return_value=Mock(stdout='a'*40)):
                return reader.optimistic_snapshot(self.optimistic)
        packet_scopes={'optimistic:packet:'+v['job_id'] for v in self.jobs}
        self.assertFalse(packet_scopes & {v['scope'] for v in observe()['failures']})
        report['completed_at']=time.time()-1000
        driver.write_status(self.state/'driver.json',report)
        failures={v['scope'] for v in observe()['failures']}
        self.assertTrue(packet_scopes <= failures)
        self.assertIn('optimistic:driver',failures)
        self.tick()
        with closing(staging.connect(self.database)) as db,db:
            staging.record(db,'editor-dispatch-intended',{'token':'unknown','job_id':self.jobs[0]['job_id'],
                'digest':self.jobs[0].get('digest','unused'),'directory':str(self.state)})
        # A launch this young is still starting: the driver's, with its packet managed, not an incident.
        self.assertFalse({'optimistic:packet:'+self.jobs[0]['job_id'],'optimistic:dispatch:unknown'}
                         & {v['scope'] for v in observe()['failures']})
        # One that never registers a worker is nobody's once the grace has passed.
        with patch.object(reader,'LAUNCH_GRACE_SECONDS',0):
            failures={v['scope'] for v in observe()['failures']}
        self.assertIn('optimistic:packet:'+self.jobs[0]['job_id'],failures)
        self.assertIn('optimistic:dispatch:unknown',failures)

    def test_pin_and_config_fail_before_operation(self):
        with patch.object(staging,'git',return_value='b'*40), patch.object(driver.campaign,'tick') as call:
            with self.assertRaisesRegex(ValueError,'executor'):
                driver.tick(self.config,1)
            call.assert_not_called()
        with self.assertRaises(ValueError):
            driver.configuration({**self.config,'arbitrary_module':'anything'})
        with self.assertRaises(ValueError):
            watch.optimistic_config({'optimistic':{**self.optimistic,'editor_dispatch':False}})
        # The supervisor mirrors the driver's settings, so it must accept every worker count the driver does:
        # a mirror it refuses stops the supervisor from reading anything (2026-09-20, five workers against a bound of 4).
        mirrored = lambda count: {**self.optimistic, 'driver': {**self.optimistic['driver'], 'max_workers': count}}
        for count in range(1, dispatch.MAX_WORKERS + 1):
            driver.configuration({**self.config, 'max_workers': count})
            watch.optimistic_config({'optimistic': mirrored(count)})
        for refused in (0, dispatch.MAX_WORKERS + 1):
            with self.assertRaises(ValueError):
                watch.optimistic_config({'optimistic': mirrored(refused)})
            with self.assertRaises(ValueError):
                driver.configuration({**self.config, 'max_workers': refused})

    def test_class_admission_setting_reaches_the_campaign_tick(self):
        driver.configuration({**self.config, 'class_admission': False})
        with self.assertRaises(ValueError):
            driver.configuration({**self.config, 'class_admission': 'no'})
        with patch.object(driver, 'verify_pin'), patch.object(driver.campaign, 'tick', return_value={'status': 'held'}) as tick, \
                patch.object(driver, 'recover_then_dispatch', return_value={'status': 'ticked', 'launched': []}):
            driver.tick({**self.config, 'class_admission': False}, 1)
            self.assertIs(tick.call_args.kwargs['class_admission'], False)
            driver.tick(dict(self.config), 2)
            self.assertIs(tick.call_args.kwargs['class_admission'], True)

    def test_cohort_admission_can_be_held_without_touching_concurrency(self):
        """Draining to a clean stop: nothing new arrives, everything admitted finishes at full concurrency."""
        driver.configuration({**self.config, 'admit_cohorts': True})
        with self.assertRaises(ValueError):
            driver.configuration({**self.config, 'admit_cohorts': 'yes'})
        with patch.object(driver, 'verify_pin'), patch.object(driver.campaign, 'tick') as admitted, \
                patch.object(driver, 'recover_then_dispatch', return_value={'status': 'ticked', 'launched': []}):
            report = driver.tick({**self.config, 'admit_cohorts': False}, 1)
            admitted.assert_not_called()
            self.assertEqual(report['operations']['campaign']['result']['status'], 'held')
            self.assertIn('admission is held', report['operations']['campaign']['result']['reason'])
            # Dispatch is untouched, so the workers already admitted keep running at the configured width.
            self.assertEqual(report['operations']['dispatch']['result']['status'], 'ticked')
            self.assertEqual(driver.tick({**self.config, 'admit_cohorts': False}, 2)['config']['max_workers'],
                             self.config['max_workers'])
        with patch.object(driver, 'verify_pin'), \
                patch.object(driver.campaign, 'tick', return_value={'status': 'admitted'}) as admitted, \
                patch.object(driver, 'recover_then_dispatch', return_value={'status': 'ticked', 'launched': []}):
            driver.tick(self.config, 3)
            admitted.assert_called_once()

    def test_single_driver_lock(self):
        from card_agent_process import flock
        with flock(self.state/'driver.lock', blocking=False):
            with patch.object(driver,'verify_pin'),patch.object(driver,'tick') as tick:
                with self.assertRaises(BlockingIOError):
                    driver.run(self.config,once=True)
                tick.assert_not_called()

    def test_systemd_submission_independent_and_ambiguous_retained(self):
        with patch.object(staging,'git',return_value='a'*40), patch.object(dispatch.subprocess,'run') as run:
            value=dispatch.tick(self.database,self.state,1,launch_mode='systemd-user')
        command=run.call_args.args[0]
        self.assertEqual(command[:2],['systemd-run','--user'])
        self.assertNotIn('--collect',command)
        self.assertIn('--property=Restart=no',command)
        self.assertIn('--property=CollectMode=inactive',command)
        self.assertIn('--property=KillMode=control-group',command)
        self.assertEqual(len(value['launched']),1)
        with patch.object(dispatch.subprocess,'run') as run:
            self.assertEqual(dispatch.tick(self.database,self.state,1,launch_mode='systemd-user')['launched'],[])
            run.assert_not_called()

    def test_systemd_timeout_does_not_relaunch(self):
        with patch.object(staging,'git',return_value='a'*40), patch.object(dispatch.subprocess,'run',side_effect=subprocess.TimeoutExpired('systemd-run',15)):
            with self.assertRaises(subprocess.TimeoutExpired):
                dispatch.tick(self.database,self.state,1,launch_mode='systemd-user')
        with patch.object(dispatch.subprocess,'run') as run:
            self.assertEqual(dispatch.tick(self.database,self.state,1,launch_mode='systemd-user')['launched'],[])
            run.assert_not_called()

    def test_systemd_registration_before_resource_acquisition(self):
        with patch.object(staging,'git',return_value='a'*40),patch.object(dispatch.subprocess,'run'):
            token=dispatch.tick(self.database,self.state,1,launch_mode='systemd-user')['launched'][0]['token']
        owned={'unit':'unit','invocation_id':'c'*32,'control_group':'/unit','exec_start':'raw','executable':{}}
        def check(*args,**kwargs):
            with closing(staging.connect(self.database)) as db:
                self.assertEqual(dispatch.launches(db)[token]['started']['systemd'],owned)
            return {'status':'held'}
        with patch.object(staging,'git',return_value='a'*40),patch.object(dispatch,'systemd_identity',return_value=owned),patch.object(dispatch.execution,'run_packet',side_effect=check):
            dispatch.worker(self.database,token)


class SystemdRegistrationTests(unittest.TestCase):
    def test_managed_wait_preserves_existing_incident_without_turn_or_resolution(self):
        import card_agent_repair_watch_store as store
        with tempfile.TemporaryDirectory() as temporary:
            with closing(store.connect(Path(temporary)/'repair.sqlite')) as db,db:
                scope='optimistic:packet:queued'
                store.observe(db,{'failures':[{'scope':scope,'reason':'staging packet queued'}],'progress':{}})
                original=dict(db.execute('SELECT * FROM incidents').fetchone())
                store.observe(db,{'failures':[],'progress':{},'optimistic':{'managed_ready':[scope]}})
                self.assertEqual(store.pending(db),[])
                retained=dict(db.execute('SELECT * FROM incidents').fetchone())
                self.assertEqual(retained['tries'],original['tries'])
                self.assertEqual(retained['status'],original['status'])
                store.observe(db,{'failures':[{'scope':scope,'reason':'staging packet queued'}],'progress':{},
                                  'optimistic':{'managed_ready':[]}})
                self.assertEqual(len(store.pending(db)),1)

    def test_public_dashboard_and_status_show_driver_health(self):
        import card_agent_dashboard_repair as dashboard
        import card_agent_repair_watch_store as store
        with tempfile.TemporaryDirectory() as temporary:
            state=Path(temporary)
            with closing(store.connect(state/'repair.sqlite')) as db,db:
                store.observe(db,{'failures':[],'progress':{},'optimistic':{'driver':{
                    'status':'healthy','completed_at':time.time(),'managed':['one'],
                    'operations':{'private':'not public'}}}})
                self.assertEqual(store.status(db)['driver']['status'],'healthy')
            public=dashboard.read(state)['driver']
            self.assertEqual(public['managed_packets'],1)
            self.assertNotIn('operations',public)

    def test_exact_unit_mainpid_command_and_executable(self):
        intent={'unit':'worker.service','argv':['/usr/bin/python3','/worker.py']}
        values={'Id':'worker.service','LoadState':'loaded','MainPID':str(os.getpid()),
            'InvocationID':'b'*32,'ControlGroup':'/user/worker.service','ExecStart':'raw audit',
            'KillMode':'control-group','Delegate':'no','Type':'exec','Restart':'no'}
        def capture():
            return Mock(stdout='\n'.join(k+'='+v for k,v in values.items()))
        with patch.object(dispatch.subprocess,'run',side_effect=lambda *a,**k:capture()), \
                patch.object(Path,'read_bytes',return_value=b'/usr/bin/python3\0/worker.py\0'), \
                patch.object(dispatch.systemd,'stable_exec_start',return_value={'path':intent['argv'][0],'argv':intent['argv']}):
            receipt=dispatch.systemd_identity(intent,os.getpid())
            self.assertEqual(receipt['exec_start'],'raw audit')
            for key,bad in [('Id','other.service'),('MainPID','1'),('Restart','always'),('Delegate','yes'),('InvocationID','bad')]:
                old=values[key]
                values[key]=bad
                with self.assertRaises(ValueError):
                    dispatch.systemd_identity(intent,os.getpid())
                values[key]=old


class HeldDriverTests(unittest.TestCase):
    """A driver the operator stopped at an idle boundary is not a failure.

    `idle-boundary-watcher` waits for zero editors, stops the coordinator and
    driver at the review boundary, and restarts both if review does not
    approve. Reporting that as `optimistic:driver` repair invited a supervisor
    to restart the driver and break the operator's held boundary; incident
    a6d5da03 reached seven attempts against exactly that hold.
    """

    plan = fixtures.DispatchTests.plan
    admit = fixtures.DispatchTests.admit
    setUp = DriverTests.setUp
    tick = DriverTests.tick

    def observe(self):
        with patch.object(reader,'dispatch_worker_live',return_value=True), \
                patch.object(reader.subprocess,'run',return_value=Mock(stdout='a'*40)):
            return reader.optimistic_snapshot(self.optimistic)

    def stop_driver(self):
        report = self.tick()
        report['completed_at'] = time.time()-1000
        driver.write_status(self.state/'driver.json',report)

    def drain_packets(self, status='candidate'):
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE packets SET status=?',(status,))

    def test_stopped_driver_with_nothing_waiting_is_idle(self):
        self.stop_driver()
        self.drain_packets()
        snapshot = self.observe()
        self.assertNotIn('optimistic:driver',{v['scope'] for v in snapshot['failures']})
        self.assertEqual(snapshot['driver']['status'],'idle')
        self.assertEqual(snapshot['driver']['managed'],[])

    def test_queued_work_still_reopens_the_driver_incident(self):
        self.stop_driver()
        self.drain_packets('queued')
        snapshot = self.observe()
        self.assertIn('optimistic:driver',{v['scope'] for v in snapshot['failures']})
        self.assertEqual(snapshot['driver']['status'],'repair-required')

    def test_running_work_still_reopens_the_driver_incident(self):
        self.stop_driver()
        self.drain_packets('running')
        self.assertIn('optimistic:driver',{v['scope'] for v in self.observe()['failures']})

    def test_a_parked_packet_alone_does_not_demand_the_driver(self):
        self.stop_driver()
        self.drain_packets('parked')
        snapshot = self.observe()
        scopes = {v['scope'] for v in snapshot['failures']}
        self.assertNotIn('optimistic:driver',scopes)
        self.assertTrue({'optimistic:packet:'+v['job_id'] for v in self.jobs} <= scopes)


class RestartWindowTests(unittest.TestCase):
    """A driver that just restarted is starting, not degraded.

    `tick` attaches the previous process's completed report to its first
    in-progress tick, so the identities differ by construction and this read
    raised on every restart. Incident f20e7b8d recurred from 2026-09-12 that
    way, and fired again when the operator's idle-boundary watcher released
    its review hold and restarted the driver.
    """

    plan = fixtures.DispatchTests.plan
    admit = fixtures.DispatchTests.admit
    setUp = DriverTests.setUp
    tick = DriverTests.tick
    read_driver = DriverTests.read_driver

    def in_progress(self, *, restarted=False, **changes):
        previous = self.tick()
        report = {**previous,'completed_at':None,'operations':{},'managed':[],
                  'started_at':time.time(),'previous':previous, **changes}
        if restarted:
            # A new process writes its own identity beside the old report.
            report['process'] = {**previous['process'],'pid':previous['process']['pid']+1}
        driver.write_status(self.state/'driver.json',report)
        return report

    def test_a_restarted_driver_reports_starting_not_repair(self):
        self.in_progress(restarted=True)
        snapshot = self.read_driver()
        self.assertEqual(snapshot['status'],'starting')
        self.assertEqual(snapshot['managed'],[])

    def test_a_first_ever_tick_without_previous_reports_starting(self):
        report = self.in_progress()
        report.pop('previous')
        driver.write_status(self.state/'driver.json',report)
        self.assertEqual(self.read_driver()['status'],'starting')

    def test_starting_raises_no_incident_even_with_queued_work(self):
        self.in_progress(restarted=True)
        with patch.object(reader,'dispatch_worker_live',return_value=True), \
                patch.object(reader.subprocess,'run',return_value=Mock(stdout='a'*40)):
            snapshot = reader.optimistic_snapshot(self.optimistic)
        self.assertNotIn('optimistic:driver',{v['scope'] for v in snapshot['failures']})
        self.assertEqual(snapshot['driver']['status'],'starting')

    def test_a_start_that_never_completes_expires_into_stale(self):
        self.in_progress(restarted=True,started_at=time.time()-10000)
        self.assertEqual(self.read_driver()['status'],'repair-required')

    def test_a_failed_operation_in_flight_still_fails_closed(self):
        self.in_progress(operations={'campaign':{'ok':False,'error':'boom'}})
        self.assertEqual(self.read_driver()['status'],'repair-required')

    def test_same_run_in_progress_still_reads_its_previous_success(self):
        self.in_progress()
        self.assertEqual(self.read_driver()['status'],'healthy')
