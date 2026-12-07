"""Native class seeds retain dispatch fences without spending model capacity."""

from contextlib import closing
import json
import os
import unittest
from unittest.mock import Mock, patch

from pathlib import Path
import platform
import sys
import tempfile

import card_agent_class_assignment as class_assignment
import card_agent_class_review as class_review
import card_agent_fleet_resources as fleet
import card_agent_optimistic as staging
import card_agent_optimistic_dispatch as dispatch
import card_agent_optimistic_dispatch_recovery as dispatch_recovery
import card_agent_optimistic_execution as execution
import card_agent_optimistic_intake as intake
import card_agent_optimistic_remote_packet_review as remote
import card_agent_optimistic_resource_recovery as resource_recovery
import card_agent_store as store
from card_agent_process import bounded_run
import test_card_agent_optimistic_capability as fixtures
from test_card_agent_class_execution import TemplateRepository


class ClassDispatchTests(unittest.TestCase):
    plan = fixtures.CapabilityPlanTests.plan

    def setUp(self):
        fixtures.CapabilityPlanTests.setUp(self)
        with closing(store.connect(self.legacy)) as db, db:
            db.execute("UPDATE card_identities SET implementation_status='verified' WHERE name IN ('Card 7','Card 8')")
        self.proof.side_effect = lambda repo, base, cards: {card['oracle_id']: True for card in cards}
        # Six class cards would fill one packet; these tests need two. Applying a plan plans it again.
        capped = patch.object(class_assignment, 'CLASS_PACKET_CARDS', 4)
        capped.start()
        self.addCleanup(capped.stop)
        plan = self.plan()
        intake.apply(self.database, plan)
        self.jobs = plan['inputs']['jobs']
        self.assertEqual([len(job['cards']) for job in self.jobs], [4, 2])

    def test_native_dispatch_uses_normal_approval_and_worker_bounds_despite_model_hold(self):
        with patch.object(dispatch.backend, 'capacity_hold', return_value={'kind': 'usage-limit'}), \
                patch.object(dispatch.profiles, 'logical_host', return_value='ralph'), \
                patch.object(dispatch, 'process_identity', return_value={
                    'pid': os.getpid(), 'boot': 'test', 'start': '1', 'host': 'test'}), \
                patch.object(dispatch.subprocess, 'Popen', return_value=Mock(pid=1234)), \
                patch.object(dispatch.staging, 'git', return_value='a' * 40):
            result = dispatch.tick(self.database, self.root / 'dispatch', 1)
            again = dispatch.tick(self.database, self.root / 'dispatch', 1)
        self.assertEqual(len(result['launched']), 1)
        self.assertEqual(result['launched'][0]['role'], 'implement')
        self.assertEqual(again['launched'], [])
        with closing(staging.connect(self.database)) as db:
            launches = dispatch.launches(db)
            self.assertEqual(len(launches), 1)
            saved = next(iter(launches.values()))['intent']
            self.assertEqual(saved['approval'], dispatch.approved(db, saved['job_id'])['approval'])

    def test_native_execution_reaches_runner_without_a_model_capacity_query(self):
        job = self.jobs[0]
        with patch.object(execution.backend, 'capacity_hold', return_value={'kind': 'usage-limit'}) as hold, \
                patch.object(execution.resources, 'acquire', return_value=None), \
                patch.object(execution, 'bounded_run', side_effect=RuntimeError('runner reached')) as run, \
                patch.object(execution, 'handoff_unfinished', return_value=None), \
                self.assertRaisesRegex(RuntimeError, 'runner reached'):
            execution.run_packet(self.database, job['job_id'], self.root / 'attempt')
        hold.assert_not_called()
        run.assert_called_once()
        with closing(staging.connect(self.database)) as db:
            row = db.execute('SELECT status,job FROM packets WHERE id=?', (job['job_id'],)).fetchone()
            self.assertEqual(row['status'], 'parked')
            self.assertEqual(json.loads(row['job']), job)

    def editor_tick(self, workers, capacity_hold=None):
        with patch.object(dispatch.backend, 'capacity_hold', return_value=capacity_hold), \
                patch.object(dispatch.profiles, 'logical_host', return_value='ralph'), \
                patch.object(dispatch, 'process_identity', return_value={
                    'pid': os.getpid(), 'boot': 'test', 'start': '1', 'host': 'test'}), \
                patch.object(dispatch.subprocess, 'Popen', return_value=Mock(pid=1234)), \
                patch.object(dispatch.staging, 'git', return_value='a' * 40):
            return dispatch.tick(self.database, self.root / 'dispatch', workers)

    def test_class_editors_take_neither_an_editor_slot_nor_a_reviewers(self):
        """Three class packets held three of the six model slots on 2026-09-24; they run no model."""
        with closing(staging.connect(self.database)) as db:
            kinds = {dispatch.workload_class(row['job'], 'implement') for row in db.execute('SELECT job FROM packets')}
        self.assertEqual(kinds, {'class'})
        self.assertEqual(dispatch.workload_class(json.dumps({'job_kind': 'parsed-consumer'}), 'implement'), 'implement')
        self.assertEqual(dispatch.class_limits(2, 1)['class'], fleet.CLASS_EDITORS)
        # Two workers with one review slot leave one editor slot, and the model credential is held. Both class
        # packets start anyway: they are bounded by their own class, and hold no model credential.
        result = self.editor_tick(2, capacity_hold={'kind': 'usage-limit'})
        self.assertEqual([item['role'] for item in result['launched']], ['implement', 'implement'])
        self.assertEqual({item['job_id'] for item in result['launched']}, {job['job_id'] for job in self.jobs})

    def test_class_editors_hold_at_their_own_bound(self):
        with patch.object(fleet, 'CLASS_EDITORS', 1):
            first = self.editor_tick(2)
            again = self.editor_tick(2)
        # One of two workers is busy, so the worker count allows another; the class bound is what holds it.
        self.assertEqual(len(first['launched']), 1)
        self.assertEqual(again['launched'], [])
        self.assertEqual(len([v for v in again['launches'] if v['status'] != 'complete']), 1)

    def test_class_editor_reserves_a_build_slot_and_never_a_model(self):
        self.authority()
        job, other = self.jobs
        owner = {'stage': 'occupant', 'attempt': 'a', 'executor': 'e', 'host': 'h'}
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            db.execute("UPDATE canary_runs SET config_json=? WHERE id='template-owner'", (json.dumps({'workers': 1}),))
            fleet.reserve(db, 'model-token', owner, {'model': 1}, authority='template-owner')
        # Every model slot is taken; the class editor starts regardless and holds a `class` build slot.
        seen = []

        @execution.resources.metered('editor')
        def edit(database, identity):
            seen.append(execution.resources.resource_binding()['fleet_resource']['reservation'])
            bounded_run([sys.executable, '-c', 'pass'], check=True)
            return {'status': 'edited'}
        self.assertEqual(edit(self.database, job['job_id']), {'status': 'edited'})
        self.assertEqual(seen[0]['resources'], {'class': 1})
        self.assertFalse(seen[0]['background'])
        self.assertEqual(seen[0]['owner']['stage'], f'optimistic-editor:{self.database.resolve()}:{job["job_id"]}')
        with closing(staging.connect(self.database)) as db:
            history = [(row[0], json.loads(row[1])) for row in db.execute('SELECT kind,payload FROM history ORDER BY id')]
        self.assertEqual([kind for kind, _ in history if kind.startswith('fleet-resource-re')],
                         ['fleet-resource-reserved', 'fleet-resource-released'])
        self.assertEqual(next(value for kind, value in history if kind == 'fleet-resource-reserved')['reservation'],
                         seen[0])
        with closing(store.connect(self.legacy)) as db, db:
            self.assertEqual([item['resources'] for item in fleet.active(db)], [{'model': 1}])
            db.execute('BEGIN IMMEDIATE')
            for index in range(fleet.CLASS_EDITORS):
                fleet.reserve(db, f'class-{index}', owner, {'class': 1}, authority='template-owner')
        # The class slots full holds the next class editor, as the model slots never did.
        held = execution.resources.acquire(self.database, 'editor', other['job_id'])
        self.assertEqual(held['status'], 'held')
        self.assertIn('shared fleet capacity is occupied', held['reason'])

    def candidates(self):
        with closing(staging.connect(self.database)) as db, db:
            for index, job in enumerate(self.jobs):
                db.execute("UPDATE packets SET status='candidate',candidate=? WHERE id=?",
                           (json.dumps({'fixture': index}), job['job_id']))

    def test_native_review_needs_no_reviewer_slot_placement_or_credential(self):
        self.candidates()
        held = {'kind': 'usage-limit'}
        with patch.object(dispatch.backend, 'capacity_hold', return_value=held), \
                patch.object(dispatch.profiles, 'logical_host', return_value='local'), \
                patch.object(dispatch, 'process_identity', return_value={
                    'pid': os.getpid(), 'boot': 'test', 'start': '1', 'host': 'test'}), \
                patch.object(dispatch.subprocess, 'Popen', return_value=Mock(pid=1234)), \
                patch.object(dispatch.staging, 'git', return_value='a' * 40):
            result = dispatch.tick(self.database, self.root / 'dispatch', 2)
        # The model reviewer is held and bound to the other host, and review slots would be zero.
        self.assertEqual([item['role'] for item in result['launched']], ['review', 'review'])
        self.assertEqual({item['job_id'] for item in result['launched']}, {job['job_id'] for job in self.jobs})
        self.assertEqual(result['review_capacity_hold'], held)

    def test_a_native_review_backlog_leaves_editor_slots_alone(self):
        self.candidates()
        with closing(staging.connect(self.database)) as db:
            reviewable = [(row['id'], dispatch.workload_class(row['job'], 'review'), row['job'])
                          for row in db.execute("SELECT id,job FROM packets")]
        self.assertEqual({kind for _, kind, _ in reviewable}, {'native'})
        self.assertEqual(dispatch.workload_class(json.dumps({'job_id': 'model'}), 'review'), 'review')

    def authority(self):
        with closing(store.connect(self.legacy)) as db:
            # Fleet accounting needs a current lease authority; its review record is not under test.
            db.execute('PRAGMA foreign_keys=OFF')
            with db:
                stamp = store.now()
                store.acquire_lease_authority(db, 'template-owner')
                db.execute("INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,"
                           "config_json,started_at,updated_at) VALUES(?,'running','review',?,?,1,'{}',?,?)",
                           ('template-owner', self.base, self.base, stamp, stamp))

    def interrupted_review(self, directory, token=None):
        """A native review that stopped on an operational fault, retaining its worker slot."""
        def interrupted(*args):
            bounded_run([sys.executable, '-c', 'pass'], check=True)
            raise OSError('disk full')
        with patch.object(class_review, 'review', side_effect=interrupted), self.assertRaises(OSError):
            execution.run_packet_review(self.database, self.jobs[0]['job_id'], directory, dispatch_token=token)
        with closing(staging.connect(self.database)) as db:
            retained, = [json.loads(row[0]) for row in db.execute(
                "SELECT payload FROM history WHERE kind='fleet-resource-retained'")]
        return retained

    def test_native_review_holds_a_worker_slot_and_fails_through_the_review_failure_path(self):
        self.candidates()
        job = self.jobs[0]
        self.authority()
        with patch.object(execution.backend, 'capacity_hold', return_value={'kind': 'usage-limit'}) as hold, \
                patch.object(execution, 'bounded_run') as runner, \
                patch.object(class_review, 'review', side_effect=ValueError('rejected template')), \
                self.assertRaisesRegex(ValueError, 'rejected template'):
            execution.run_packet_review(self.database, job['job_id'], self.root / 'review')
        hold.assert_not_called()
        runner.assert_not_called()
        with closing(staging.connect(self.database)) as db:
            status = db.execute('SELECT status FROM packets WHERE id=?', (job['job_id'],)).fetchone()[0]
            history = [(row[0], json.loads(row[1])) for row in db.execute(
                'SELECT kind,payload FROM history ORDER BY id')]
        self.assertEqual(status, 'review-failed')
        start = next(value for kind, value in history if kind == 'packet-review-started')
        self.assertEqual(start['mode'], 'native')
        self.assertEqual(start['fleet_resource']['reservation']['resources'], {'class': 1})
        self.assertIn(('packet-review-failed', {'job_id': job['job_id'], 'attempt': str((self.root / 'review').resolve()),
                                                'error': 'rejected template'}), history)
        self.assertEqual([kind for kind, _ in history if kind.startswith('fleet-resource-re')],
                         ['fleet-resource-reserved', 'fleet-resource-released'])
        assignment = json.loads((self.root / 'review' / 'assignment.json').read_text())
        self.assertEqual(assignment, job)
        # A retry of the native check neither waits on the model credential nor resumes a draft.
        with patch.object(execution, 'stage_channel_hold', return_value={'channel': 'openai', 'capacity_hold': {}}):
            with self.assertRaisesRegex(ValueError, 'retains no draft'):
                execution.retry(self.database, 'packet-review', job['job_id'], 'again', resume_draft=True)
            self.assertEqual(execution.retry(self.database, 'packet-review', job['job_id'], 'again')['status'],
                             'candidate')

    def test_a_native_review_starts_while_every_model_slot_is_taken(self):
        self.candidates()
        job = self.jobs[0]
        self.authority()
        owner = {'stage': 'occupant', 'attempt': 'a', 'executor': 'e', 'host': 'h'}
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            db.execute("UPDATE canary_runs SET config_json=? WHERE id='template-owner'", (json.dumps({'workers': 1}),))
            fleet.reserve(db, 'model-token', owner, {'model': 1}, authority='template-owner')
        with patch.object(class_review, 'review', side_effect=ValueError('rejected template')), \
                self.assertRaisesRegex(ValueError, 'rejected template'):
            execution.run_packet_review(self.database, job['job_id'], self.root / 'review')
        with closing(staging.connect(self.database)) as db:
            start, = [json.loads(row[0]) for row in db.execute(
                "SELECT payload FROM history WHERE kind='packet-review-started'")]
        self.assertEqual(start['fleet_resource']['reservation']['resources'], {'class': 1})

    def test_a_retained_native_review_resource_recovers_against_the_packets_own_assignment(self):
        self.candidates()
        self.authority()
        value = self.interrupted_review(self.root / 'review')
        receipt = value['reservation']
        with patch.object(resource_recovery, 'inspect_group',
                          side_effect=lambda pgid: {'pgid': pgid, 'stopped': True, 'evidence': 'absent'}):
            released = resource_recovery.recover(self.database, receipt['token'], receipt['owner'])
        self.assertTrue(released['quiescence']['stopped'])
        with closing(staging.connect(self.database)) as db:
            row = db.execute('SELECT status,job FROM packets WHERE id=?', (self.jobs[0]['job_id'],)).fetchone()
        self.assertEqual(row['status'], 'review-failed')
        # Its retry is dispatched as the native check again, never as a model review.
        self.assertEqual(dispatch.workload_class(row['job'], 'review'), 'native')

    def test_a_stopped_native_review_dispatch_recovers_to_an_ordinary_review_failure(self):
        self.candidates()
        self.authority()
        token = 'c' * 32
        directory = (self.root / 'dispatch' / token).resolve()
        directory.mkdir(parents=True)
        with closing(staging.connect(self.database)) as db:
            row = db.execute('SELECT * FROM packets WHERE id=?', (self.jobs[0]['job_id'],)).fetchone()
        intent = {'token': token, 'job_id': row['id'], 'digest': row['digest'], 'role': 'review',
                  'candidate_digest': staging.digest(json.loads(row['candidate'])),
                  'database': str(self.database.resolve()), 'directory': str(directory),
                  'executor': staging.git(dispatch.ROOT, 'rev-parse', 'HEAD'), 'launch_mode': 'systemd-user',
                  'unit': f'vizier-optimistic-review-{token}.service', 'argv': ['/usr/bin/python3', '/worker.py'],
                  'approval': 'approved', 'retry_event': None}
        dispatch.record(self.database, 'intended', intent)
        dispatch.record(self.database, 'started', {
            'token': token, 'process': {'pid': 321, 'host': platform.node(), 'boot': 'boot', 'start': '1'},
            'systemd': {'unit': intent['unit'], 'invocation_id': 'b' * 32,
                        'control_group': '/user.slice/' + intent['unit'], 'exec_start': 'audit',
                        'executable': {'path': intent['argv'][0], 'argv': intent['argv']}}})
        value = self.interrupted_review(directory / 'attempt', token)
        with patch.object(dispatch_recovery, 'stopped_proof', return_value={'systemd': 'exact'}):
            result = dispatch_recovery.recover(
                self.database, token, expected_intent_digest=staging.digest(intent),
                expected_resource_token=value['reservation']['token'], reason='stopped native review')
        self.assertEqual(result['status'], 'review-failed')
        self.assertEqual(dispatch.status(self.database)[0]['status'], 'complete')

    def test_remote_model_reviewer_never_takes_a_template_packet(self):
        self.candidates()
        with patch.object(remote, 'channel_hold', return_value=None):
            with self.assertRaisesRegex(ValueError, 'review is native'):
                remote.prepare(self.database, self.jobs[0]['job_id'], self.root / 'remote')
            self.assertEqual(remote.prepare_next(self.database, self.root / 'remote'), {'status': 'idle'})


class NativeReviewStageTests(unittest.TestCase):
    """A template packet's review accepts its candidate unchanged, or fails like any review."""

    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.fixture = TemplateRepository(self.root)
        self.job = self.fixture.job
        self.database = self.root / 'staging.sqlite'
        staging.initialize(self.database, self.fixture.repo, self.fixture.base, 4)
        staging.admit(self.database, self.job)

    def review(self, candidate):
        staging.candidate(self.database, self.job['job_id'], candidate)
        with patch.object(execution.backend, 'capacity_hold') as hold, \
                patch.object(execution, 'bounded_run') as runner, \
                patch.object(execution, 'review_environment') as environment:
            try:
                return execution.run_packet_review(self.database, self.job['job_id'], self.root / 'review')
            finally:
                hold.assert_not_called()
                runner.assert_not_called()
                environment.assert_not_called()

    def history(self, kind):
        with closing(staging.connect(self.database)) as db:
            return [json.loads(row[0]) for row in db.execute(
                'SELECT payload FROM history WHERE kind=? ORDER BY id', (kind,))]

    def packet(self):
        with closing(staging.connect(self.database)) as db:
            return dict(db.execute('SELECT * FROM packets WHERE id=?', (self.job['job_id'],)).fetchone())

    def test_exact_candidate_is_reviewed_unchanged_with_native_evidence(self):
        candidate = self.fixture.candidate()
        result = self.review(candidate)
        self.assertEqual(result['status'], 'reviewed')
        row = self.packet()
        self.assertEqual((row['status'], json.loads(row['candidate'])), ('reviewed', candidate))
        start, = self.history('packet-review-started')
        self.assertEqual((start['mode'], start['review_base']), ('native', self.fixture.base))
        event, = self.history('packet-reviewed')
        self.assertEqual(event['implementation_digest'], event['reviewed_digest'])
        self.assertTrue(class_review.trusted_execution(event['review']['execution']))
        class_review.require_review(self.fixture.repo, self.job, candidate, event['review'])
        with closing(staging.connect(self.database)) as db:
            self.assertEqual(staging.review_base(db, self.job['job_id'], self.job), self.fixture.base)
        state = json.loads((self.root / 'review' / 'jobs' / self.job['job_id'] / 'state.json').read_text())
        self.assertEqual(state['stage'], 'reviewed')

    def test_a_candidate_off_its_descriptor_fails_closed(self):
        generated = next(iter(self.fixture.generated[self.job['cards'][0]['oracle_id']]['files']))
        candidate = self.fixture.candidate(lambda f: f.write(generated, 'edited\n'))
        with self.assertRaisesRegex(ValueError, 'assigned content'):
            self.review(candidate)
        self.assertEqual(self.packet()['status'], 'review-failed')
        self.assertEqual(self.history('packet-reviewed'), [])
        failed, = self.history('packet-review-failed')
        self.assertIn('assigned content', failed['error'])

    def test_a_base_pinned_by_an_earlier_model_review_fails_closed(self):
        candidate = self.fixture.candidate()
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'packet-review-started', {'job_id': self.job['job_id'], 'review_base': 'b' * 40})
        with self.assertRaisesRegex(ValueError, 'pinned'):
            self.review(candidate)
        self.assertEqual(self.packet()['status'], 'review-failed')
        assignment = json.loads((self.root / 'review' / 'assignment.json').read_text())
        self.assertEqual(assignment['base_ref'], 'b' * 40)

    def test_staging_accepts_only_an_exact_native_receipt(self):
        candidate = self.fixture.candidate()
        staging.candidate(self.database, self.job['job_id'], candidate)
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='reviewing' WHERE id=?", (self.job['job_id'],))
        evidence = class_review.review(self.fixture.repo, self.job, candidate)
        receipt = class_review.receipt(self.job['job_id'], candidate, evidence)
        model = {**receipt, 'execution': execution.profiles.lane_receipt('opus-packet-review')}
        with self.assertRaisesRegex(ValueError, 'native template review receipt'):
            staging.template_reviewed(self.database, self.job['job_id'], candidate, model)
        with self.assertRaisesRegex(ValueError, 'lost its exact candidate'):
            staging.template_reviewed(self.database, self.job['job_id'], {**candidate, 'commit': '0' * 40}, receipt)
        self.assertEqual(self.packet()['status'], 'reviewing')
        staging.template_reviewed(self.database, self.job['job_id'], candidate, receipt)
        self.assertEqual(self.packet()['status'], 'reviewed')


if __name__ == '__main__':
    unittest.main()
