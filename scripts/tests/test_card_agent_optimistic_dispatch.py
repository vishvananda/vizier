from contextlib import closing
import json
import os
import sqlite3
import subprocess
import sys
import unittest
from unittest.mock import patch, Mock

import card_agent_optimistic as staging
import card_agent_fleet_resources as fleet
import card_agent_optimistic_dispatch as dispatch
import card_agent_optimistic_intake as intake
import card_agent_store as store
from card_agent_process import bounded_run, journal_groups
import test_card_agent_optimistic_intake as intake_fixtures


class DispatchTests(unittest.TestCase):
    plan = intake_fixtures.IntakeTests.plan

    def setUp(self):
        intake_fixtures.IntakeTests.setUp(self)
        identity = patch.object(dispatch, 'process_identity', return_value={
            'pid':os.getpid(), 'boot':'test-boot', 'start':'123', 'host':'test-host'})
        identity.start()
        self.addCleanup(identity.stop)
        host = patch.object(dispatch.profiles, 'logical_host', return_value='ralph')
        host.start()
        self.addCleanup(host.stop)
        capacity = patch.object(dispatch.backend, 'capacity_hold', return_value=None)
        capacity.start()
        self.addCleanup(capacity.stop)

    def admit(self):
        manifest = self.plan()
        intake.apply(self.database, manifest)
        self.jobs = manifest['inputs']['jobs']
        self.state = self.root/'dispatch'

    def launch(self, limit=1):
        with patch.object(dispatch.subprocess, 'Popen', return_value=Mock(pid=1234)):
            # Mocking subprocess.Popen globally also intercepts git; pin only this lookup.
            with patch.object(dispatch.staging, 'git', return_value='a'*40):
                return dispatch.tick(self.database, self.state, limit)

    def worker(self, token, result=None, error=None):
        with patch.object(dispatch.staging, 'git', return_value='a'*40), \
             patch.object(dispatch.execution, 'run_packet', return_value=result, side_effect=error) as run:
            value = dispatch.worker(self.database, token)
            return value, run

    def test_completed_approval_exact_jobs_and_duplicate_tick(self):
        self.admit()
        # Four workers: three model slots beside the integrator's, one kept for review and two for editors.
        first = self.launch(4)
        self.assertEqual(len(first['launched']), 2)
        self.assertEqual({item['role'] for item in first['launched']}, {'implement'})
        second = self.launch(4)
        self.assertEqual(second['launched'], [])
        self.assertEqual(second['status'], 'repair-required')
        self.assertTrue(all(v['repair_required'] for v in dispatch.status(self.database)))

    def test_worker_binds_exact_intent_and_attempt_path(self):
        self.admit()
        token = self.launch()['launched'][0]['token']
        _, run = self.worker(token)
        run.assert_called_once_with(self.database.resolve(), self.jobs[0]['job_id'],
                                    self.state.resolve()/token/'attempt', dispatch_token=token)
        self.assertEqual(dispatch.status(self.database)[0]['status'], 'complete')
        with self.assertRaisesRegex(ValueError, 'unstarted'):
            self.worker(token)

    def test_worker_retries_a_locked_completion_record(self):
        self.admit()
        token = self.launch()['launched'][0]['token']
        original = dispatch.record
        attempts = 0

        def locked_once(database, kind, value):
            nonlocal attempts
            if kind == 'completed':
                attempts += 1
                if attempts == 1:
                    raise sqlite3.OperationalError('database is locked')
            return original(database, kind, value)

        with patch.object(dispatch, 'record', side_effect=locked_once), \
             patch.object(dispatch.time, 'sleep') as sleep:
            self.worker(token, {'status': 'candidate'})
        self.assertEqual(attempts, 2)
        sleep.assert_called_once_with(1)
        self.assertEqual(dispatch.status(self.database)[0]['status'], 'complete')

    def test_two_opus_slots_drain_an_unreviewed_luna_backlog(self):
        self.admit()
        with closing(staging.connect(self.database)) as db, db:
            rows = db.execute("SELECT id FROM packets ORDER BY rowid LIMIT 2").fetchall()
            for index, row in enumerate(rows):
                db.execute("UPDATE packets SET status='candidate',candidate=? WHERE id=?",
                           (json.dumps({'fixture': index}), row[0]))
        # Four workers: three model slots beside the integrator's, two of them reviewing.
        launched = self.launch(4)['launched']
        self.assertEqual(len(launched), 2)
        self.assertEqual([item['role'] for item in launched], ['review', 'review'])
        token = launched[0]['token']
        with patch.object(dispatch.staging, 'git', return_value='a'*40), \
             patch.object(dispatch.execution, 'run_packet_review', return_value={'status':'reviewed'}) as review_run:
            dispatch.worker(self.database, token)
        review_run.assert_called_once_with(self.database.resolve(), rows[0][0],
                                           self.state.resolve()/token/'attempt', dispatch_token=token)

    def test_a_queued_harvest_packet_is_edited_before_older_queued_packets(self):
        queued = [("ice-cap-1", "implement", {}), ("ice-cap-2", "implement", {}), ("leg-ev-1", "implement", {}),
                  ("ice-cap-3", "implement", {}), ("ice-ev-2", "implement", {})]
        self.assertEqual([item[0] for item in dispatch.harvest_first(queued)],
                         ["leg-ev-1", "ice-ev-2", "ice-cap-1", "ice-cap-2", "ice-cap-3"])

    def test_a_deep_review_backlog_takes_every_slot_but_one(self):
        """A waiting candidate ages while main moves; editors must not outrun the reviewers."""
        slots = dispatch.review_slots
        self.assertEqual([slots(4, backlog) for backlog in (0, 1, 2, 5, 6, 24)], [1, 1, 2, 2, 3, 3])
        # Every worker but one may review a deep backlog, up to MAX_REVIEWERS; the rest implement.
        self.assertEqual([slots(workers, 24) for workers in (5, 6)], [4, 4])
        self.assertEqual([workers - slots(workers, 24) for workers in (4, 5, 6)], [1, 1, 2])
        self.assertEqual([slots(3, 24), slots(2, 24), slots(1, 24), slots(1, 0)], [2, 1, 1, 0])
        self.assertEqual(slots(4, 24, held=True), 0)
        # A packet review reserves its large-model slot as background work, which may fill every slot but the
        # last, so the fleet must hold one more than the reviewers a deep backlog runs.
        self.assertGreater(fleet.DEFAULTS['astra'], dispatch.MAX_REVIEWERS)

    def test_foundation_editors_do_not_take_the_reviewers_slots(self):
        """Two Sol foundation editors held both review slots for hours on 2026-09-24 while candidates waited."""
        foundation = json.dumps({'execution_profile': 'sol-foundation-edit', 'job_kind': 'typed-foundation'})
        luna = json.dumps({'job_kind': 'parsed-consumer'})
        self.assertEqual(dispatch.workload_class(foundation, 'implement'), 'foundation')
        self.assertEqual(dispatch.workload_class(luna, 'implement'), 'implement')
        with patch.object(dispatch.execution, 'native_review', return_value=False):
            self.assertEqual(dispatch.workload_class(luna, 'review'), 'review')
            self.assertEqual(dispatch.workload_class(foundation, 'review'), 'review')
        # Six workers with an ordinary backlog: five model slots beside the integrator's, two reviewers, at most
        # three foundations, editors share three; no-model class editors have their own bound, the fleet's
        # `class` resource, outside all of them, and native reviews take any of the six.
        self.assertEqual(dispatch.class_limits(6, 2),
                         {'model': 5, 'review': 2, 'foundation': 3, 'implement': 3, 'native': 6,
                          'class': fleet.CLASS_EDITORS, 'migration': dispatch.MIGRATION_SLOTS})
        self.assertEqual(dispatch.class_limits(6, 4),
                         {'model': 5, 'review': 4, 'foundation': 1, 'implement': 1, 'native': 6,
                          'class': fleet.CLASS_EDITORS, 'migration': 1})
        self.assertEqual(dispatch.class_limits(1, 1)['foundation'], 0)
        self.assertEqual(dispatch.class_limits(1, 1)['class'], fleet.DEFAULTS['class'])

    def running(self, *launches):
        """Report these (packet id, role, job) launches as running, each a running packet row."""
        with closing(staging.connect(self.database)) as db, db:
            for identity, _, job in launches:
                db.execute("INSERT OR IGNORE INTO packets(id,job,digest,status) VALUES(?,?,'fixture','running')",
                           (identity, json.dumps(job)))
        return patch.object(dispatch, 'status', return_value=[
            {'token': f'running-{index}', 'job_id': identity, 'role': role, 'status': 'running',
             'intent_digest': 'fixture', 'directory': '/unused', 'repair_required': False}
            for index, (identity, role, _) in enumerate(launches)])

    def test_model_work_leaves_the_integrator_its_slot(self):
        """On 2026-10-17 five editors and a packet review held all six model slots; the integrator waited."""
        self.admit()
        luna = {'job_kind': 'parsed-consumer'}
        foundation = {'execution_profile': 'sol-foundation-edit', 'job_kind': 'typed-foundation'}
        five = (('review-1', 'review', luna), ('luna-1', 'implement', luna), ('luna-2', 'implement', luna),
                ('luna-3', 'implement', luna), ('foundation-1', 'implement', foundation))
        native_class = lambda job: job.get('job_id') == self.jobs[1]['job_id']
        with patch.object(dispatch.execution, 'native_review', return_value=False), self.running(*five):
            # The Luna editors are under their own bound (four of five beside one reviewer), but five model
            # holders already run: the sixth worker slot is the integrator's.
            self.assertEqual(self.launch(dispatch.MAX_WORKERS)['launched'], [])
            # No-model work still takes the sixth worker slot.
            with patch.object(dispatch.resources, 'editor_is_native', side_effect=native_class):
                launched = self.launch(dispatch.MAX_WORKERS)['launched']
        self.assertEqual([item['job_id'] for item in launched], [self.jobs[1]['job_id']])

    def test_opus_usage_hold_keeps_candidates_and_uses_slots_for_luna(self):
        self.admit()
        with closing(staging.connect(self.database)) as db, db:
            reviewable = db.execute("SELECT id FROM packets ORDER BY rowid LIMIT 1").fetchone()[0]
            db.execute("UPDATE packets SET status='candidate',candidate=? WHERE id=?",
                       (json.dumps({'fixture': 'candidate'}), reviewable))
        review_channel = dispatch.profiles.credential_channel(
            dispatch.profiles.resolve('opus-packet-review').backend)
        with closing(staging.connect(self.database)) as db:
            queued_job = db.execute(
                "SELECT job FROM packets WHERE status='queued' ORDER BY rowid LIMIT 1"
            ).fetchone()[0]
        implement_channel = dispatch.profiles.credential_channel(
            dispatch.lane_profile(queued_job, 'implement')[1].backend)
        held = lambda channel, *rest: ({'kind': 'usage-limit', 'until': 2000}
                                       if channel == review_channel else None)
        with patch.object(dispatch.backend, 'capacity_hold', side_effect=held), \
             patch.object(dispatch.subprocess, 'Popen', return_value=Mock(pid=1234)), \
             patch.object(dispatch.staging, 'git', return_value='a'*40):
            result = dispatch.tick(self.database, self.state, 3)
        expected = [] if implement_channel == review_channel else ['implement']
        self.assertEqual([item['role'] for item in result['launched']], expected)
        self.assertIn('review_capacity_hold', result)
        with closing(staging.connect(self.database)) as db:
            self.assertEqual(db.execute('SELECT status FROM packets WHERE id=?',
                                       (reviewable,)).fetchone()[0], 'candidate')
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='packet-review-started'").fetchone()[0], 0)

    def test_systemd_worker_inherits_the_recorded_tool_environment(self):
        self.admit()
        with patch.dict(os.environ, {'PATH':'/trusted/bin','VIZIER_SRT_PATH':'/trusted/bin/srt'}), \
             patch.object(dispatch.staging, 'git', return_value='a'*40), \
             patch.object(dispatch.subprocess, 'run', return_value=subprocess.CompletedProcess([], 0)) as run:
            launched = dispatch.tick(self.database, self.state, 1, launch_mode='systemd-user')['launched']
        self.assertEqual(len(launched), 1)
        command = run.call_args.args[0]
        self.assertIn('--setenv=PATH=/trusted/bin', command)
        self.assertIn('--setenv=VIZIER_SRT_PATH=/trusted/bin/srt', command)
        with closing(staging.connect(self.database)) as db:
            intent = dispatch.launches(db)[launched[0]['token']]['intent']
        self.assertEqual(intent['environment']['PATH'], '/trusted/bin')
        self.assertEqual(intent['environment']['VIZIER_SRT_PATH'], '/trusted/bin/srt')

    def test_capacity_wait_is_complete_but_keeps_packet_and_budget(self):
        self.admit()
        token = self.launch()['launched'][0]['token']
        self.worker(token, {'status':'held'})
        with closing(staging.connect(self.database)) as db:
            self.assertEqual(db.execute('SELECT status FROM packets LIMIT 1').fetchone()[0], 'queued')
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='stage-retry'").fetchone()[0], 0)
        self.assertEqual(len(self.launch()['launched']), 1)

    def test_an_opened_successor_of_a_parked_packet_dispatches(self):
        import card_agent_contract as contract
        import card_agent_optimistic_cutover as cutover
        self.admit()
        original = self.jobs[0]
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='parked' WHERE id=?", (original['job_id'],))
        successor = {**original, 'job_id': original['job_id'] + '-open',
                     'contract_spec': 'Make every assigned card work end to end.',
                     'path_grant': {**original['path_grant'], 'roots': list(contract.OPEN_GRANT_ROOTS),
                                    'max_changed_files': contract.OPEN_GRANT_MAX_FILES}}
        cutover.supersede(self.database, original['job_id'], successor, 'Open the grant for a renderer fix.')
        with closing(intake.readonly(self.database)) as db:
            approved = dispatch.approved(db, successor['job_id'])
        self.assertEqual(approved['job_id'], successor['job_id'])
        launched = self.launch(4)['launched']
        self.assertIn(successor['job_id'], [item['job_id'] for item in launched])

    def test_parked_and_paused_never_start(self):
        self.admit()
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='parked'")
        self.assertEqual(self.launch()['launched'], [])
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE staging_config SET paused=1')
        self.assertEqual(self.launch()['status'], 'paused')

    def test_missing_approval_and_changed_assignment_fail_closed(self):
        # Each unapproved packet stops only itself: it is reported unlaunchable and the tick still completes.
        self.admit()
        with closing(staging.connect(self.database)) as db, db:
            db.execute('DELETE FROM history WHERE kind=?', (intake.COMPLETED,))
        report = self.launch()
        self.assertEqual((report['status'], report['launched']), ('ticked', []))
        self.assertIn('approval', report['reason'])
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET digest='changed'")
        report = self.launch()
        self.assertEqual(report['launched'], [])
        self.assertTrue(all('digest' in item['error'] for item in report['unlaunchable']))

    def test_an_unapproved_packet_does_not_stop_the_rest_of_the_queue(self):
        """On 2026-10-05 one fix packet without intake approval failed every dispatch tick until it was released."""
        self.admit()
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET digest='changed' WHERE id=?", (self.jobs[0]['job_id'],))
        report = self.launch(3)
        self.assertEqual([item['job_id'] for item in report['launched']], [self.jobs[1]['job_id']])
        self.assertEqual([item['job_id'] for item in report['unlaunchable']], [self.jobs[0]['job_id']])

    def test_changed_retry_authorization_blocks_worker_and_closes_its_dispatch(self):
        """A worker refusing before it registers must close its own dispatch.

        It holds the token's exclusive lock and has seen only the intent, so
        nothing started and nothing was reserved — the proof the checked
        recovery demands and cannot reconstruct afterwards. Left open, `status`
        calls it unknown-launch forever and `tick` counts it against
        max_workers, so one refusal costs a worker slot permanently.
        """
        self.admit()
        token = self.launch()['launched'][0]['token']
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'stage-retry', {'stage':'editor','identity':self.jobs[0]['job_id']})
        with self.assertRaisesRegex(ValueError, 'changed'):
            self.worker(token)
        entry = dispatch.status(self.database)[0]
        self.assertEqual(entry['status'], 'complete')
        self.assertFalse(entry['repair_required'])
        with closing(staging.connect(self.database)) as db:
            kinds = [r[0] for r in db.execute("SELECT kind FROM history WHERE kind LIKE ? ORDER BY id",
                                              (dispatch.PREFIX+'%',))]
        self.assertEqual(kinds[-2:], [dispatch.PREFIX+'recovered', dispatch.PREFIX+'completed'])
        self.assertNotIn(dispatch.PREFIX+'started', kinds)

    def test_a_worker_that_did_register_still_retains_its_unknown_launch(self):
        """The refusal path must not soften recovery for a worker that started."""
        self.admit()
        token = self.launch()['launched'][0]['token']
        with self.assertRaisesRegex(RuntimeError, 'boom'):
            self.worker(token, error=RuntimeError('boom'))
        with patch.object(dispatch, 'process_identity', side_effect=FileNotFoundError):
            entry = dispatch.status(self.database)[0]
        self.assertEqual(entry['status'], 'unknown-launch')
        self.assertTrue(entry['repair_required'])

    def test_failed_worker_retains_unknown_launch_without_restarting(self):
        self.admit()
        token = self.launch()['launched'][0]['token']
        with self.assertRaisesRegex(RuntimeError, 'failed'):
            self.worker(token, error=RuntimeError('failed'))
        with patch.object(dispatch, 'process_identity', side_effect=FileNotFoundError):
            self.assertTrue(dispatch.status(self.database)[0]['repair_required'])
        self.assertEqual(self.launch()['launched'], [])

    def test_live_worker_identity_survives_controller_restart(self):
        self.admit()
        token = self.launch()['launched'][0]['token']
        dispatch.record(self.database, 'started', {'token':token,'process':dispatch.process_identity(os.getpid())})
        self.assertEqual(dispatch.status(self.database)[0]['status'], 'running')
        self.assertEqual(self.launch()['launched'], [])
        with patch.object(dispatch, 'process_identity', return_value={'pid':os.getpid(),'start':'reused'}):
            self.assertTrue(dispatch.status(self.database)[0]['repair_required'])

    def test_different_controller_directory_cannot_duplicate_launch(self):
        self.admit()
        self.launch()
        self.state = self.root/'other'
        self.assertEqual(self.launch()['launched'], [])

    def test_spawn_failure_retains_intent(self):
        self.admit()
        with patch.object(dispatch.staging, 'git', return_value='a'*40), \
             patch.object(dispatch.subprocess, 'Popen', side_effect=OSError('spawn unknown')):
            with self.assertRaises(OSError):
                dispatch.tick(self.database, self.state, 1)
        self.assertTrue(dispatch.status(self.database)[0]['repair_required'])
        self.assertEqual(self.launch()['launched'], [])

    def test_real_resource_pause_does_not_create_attempt_or_start_model(self):
        self.admit()
        token = self.launch()['launched'][0]['token']
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('UPDATE queue_control SET leasing_paused=1')
        with patch.object(dispatch.staging, 'git', return_value='a'*40), \
             patch.object(dispatch.execution, 'bounded_run') as runner:
            result = dispatch.worker(self.database, token)
        self.assertEqual(result['status'], 'held')
        runner.assert_not_called()
        self.assertFalse((self.state/token/'attempt').exists())

    def test_changed_legacy_fence_blocks_dispatch(self):
        self.admit()
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('DELETE FROM owner_reservations')
        report = self.launch()
        self.assertEqual(report['launched'], [])
        self.assertEqual(len(report['unlaunchable']), len(self.jobs))

    @unittest.skipUnless(sys.platform.startswith('linux'), 'Ralph /proc worker identity')
    def test_real_subprocess_registers_and_completes_without_model(self):
        self.admit()
        token = self.launch()['launched'][0]['token']
        command = ('import card_agent_optimistic_dispatch as d; import sys; '
                   "d.staging.git=lambda *args: 'a'*40; "
                   "d.execution.run_packet=lambda *args,**kwargs: {'status':'held'}; "
                   'd.worker(sys.argv[1],sys.argv[2])')
        subprocess.run([sys.executable,'-c',command,str(self.database),token],
                       cwd=dispatch.ROOT, env={**os.environ,'PYTHONPATH':str(dispatch.ROOT/'scripts')},
                       capture_output=True, text=True, check=True, timeout=15)
        with closing(staging.connect(self.database)) as db:
            saved=dispatch.launches(db)[token]
        self.assertNotEqual(saved['started']['process']['pid'],os.getpid())
        self.assertTrue(saved['started']['process']['start'].isdigit())
        self.assertEqual(saved['completed']['result'],{'status':'held'})
        self.assertFalse((self.state/token/'attempt').exists())


class ProcessJournalTests(unittest.TestCase):
    @unittest.skipUnless(sys.platform.startswith('linux'), 'Ralph /proc identity')
    def test_real_linux_process_identity(self):
        value=dispatch.process_identity(os.getpid())
        self.assertEqual(value,dispatch.process_identity(os.getpid()))
        self.assertEqual(value['pid'],os.getpid())
        self.assertTrue(value['start'].isdigit())
        self.assertEqual(len(value['boot']),36)

    def test_start_and_finish_are_observed(self):
        records = []
        with journal_groups(records.append):
            bounded_run([sys.executable, '-c', 'pass'], timeout=5, check=True)
        self.assertEqual([v['kind'] for v in records], ['started','finished'])
        self.assertEqual(records[0]['pgid'], records[1]['pgid'])
        self.assertTrue(records[1]['stopped'])

    def test_failed_start_journal_cleans_up_child(self):
        records = []
        def sink(value):
            records.append(value)
            if value['kind'] == 'started':
                raise OSError('journal unavailable')
        with self.assertRaises(OSError), journal_groups(sink):
            bounded_run([sys.executable, '-c', 'import time; time.sleep(30)'], timeout=5)
        self.assertEqual(records[-1]['kind'], 'finished')
        self.assertTrue(records[-1]['stopped'])
