from contextlib import closing
import copy
import json
import os
from pathlib import Path
import platform
import tempfile
import unittest
from unittest.mock import patch

import card_agent_optimistic as staging
import card_agent_optimistic_dispatch as dispatch
import card_agent_optimistic_dispatch_recovery as recovery
import card_agent_optimistic_resources as resources
import card_agent_optimistic_systemd as systemd
import card_agent_fleet_resources as fleet
import card_agent_store as store
from card_agent_fixtures import OPTIMISTIC_RESOURCES as fixtures


class RecoveryTests(unittest.TestCase):
    git = fixtures.OptimisticResourceTests.git
    job = fixtures.OptimisticResourceTests.job
    active = fixtures.OptimisticResourceTests.active

    def setUp(self):
        fixtures.OptimisticResourceTests.setUp(self)
        self.token = 'a'*32
        self.directory = (self.root/'dispatch'/self.token).resolve()
        self.directory.mkdir(parents=True)
        self.intent = {'token':self.token,'job_id':self.identity,'digest':staging.digest(self.jobs[0]),
            'database':str(self.db.resolve()),'directory':str(self.directory),'executor':staging.git(recovery.dispatch.ROOT,'rev-parse','HEAD'),
            'launch_mode':'systemd-user','unit':'vizier-optimistic-editor-'+self.token+'.service',
            'argv':['/usr/bin/python3','/trusted/worker.py'],'approval':'approved','retry_event':None}
        self.registered = {'token':self.token,'process':{'pid':321,'host':platform.node(),'boot':'boot','start':'123'},
            'systemd':{'unit':self.intent['unit'],'invocation_id':'b'*32,
                'control_group':'/user.slice/'+self.intent['unit'],'exec_start':'original audit',
                'executable':{'path':self.intent['argv'][0],'argv':self.intent['argv']}}}
        dispatch.record(self.db,'intended',self.intent)
        dispatch.record(self.db,'started',self.registered)
        self.resource = resources.acquire(self.db,'editor',self.identity)
        attempt = self.directory/'attempt'
        attempt.mkdir()
        (attempt/'assignment.json').write_text(json.dumps(self.jobs[0]))
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='running',attempt=? WHERE id=?",(str(attempt),self.identity))
            staging.record(db,'editor-started',{'job_id':self.identity,'attempt':str(attempt),
                'attempt_id':self.identity,'dispatch_token':self.token,'fleet_resource':self.resource})

    def recover(self):
        return recovery.recover(self.db,self.token,expected_intent_digest=staging.digest(self.intent),
            expected_resource_token=self.resource['reservation']['token'],reason='exact stopped worker')

    def prove(self):
        return patch.object(recovery,'stopped_proof',return_value={'systemd':'exact','cgroup':'independently empty'})

    def test_stopped_worker_parks_retains_artifacts_and_releases_once(self):
        with self.prove() as prove:
            result=self.recover()
            self.assertEqual(self.recover(),result)
        prove.assert_called_once()
        self.assertEqual(self.active(),[])
        self.assertTrue((self.directory/'attempt'/'assignment.json').is_file())
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute('SELECT status FROM packets WHERE id=?',(self.identity,)).fetchone()[0],'parked')
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='stage-retry'").fetchone()[0],0)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='fleet-resource-retained'").fetchone()[0],0)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='fleet-resource-released'").fetchone()[0],1)

    def test_stopped_opus_review_becomes_retryable_without_losing_candidate(self):
        candidate = {'retained': 'luna-candidate'}
        self.intent.update(role='review', candidate_digest=staging.digest(candidate))
        review_resource = {**self.resource, 'stage': 'packet-review'}
        assignment = {**self.jobs[0], 'execution_profile': 'opus-packet-review'}
        (self.directory/'attempt'/'assignment.json').write_text(json.dumps(assignment))
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE history SET payload=? WHERE kind='editor-dispatch-intended'",
                       (json.dumps(self.intent),))
            db.execute("UPDATE history SET kind='packet-review-started',payload=? "
                       "WHERE kind='editor-started'", (json.dumps({
                           'job_id':self.identity,'attempt':str(self.directory/'attempt'),
                           'attempt_id':self.identity,'dispatch_token':self.token,
                           'fleet_resource':review_resource}),))
            db.execute("UPDATE history SET payload=? WHERE kind='fleet-resource-reserved'",
                       (json.dumps(review_resource),))
            db.execute("UPDATE packets SET status='reviewing',candidate=? WHERE id=?",
                       (json.dumps(candidate), self.identity))
            resource_event = db.execute("SELECT id FROM history WHERE kind='fleet-resource-reserved'").fetchone()[0]
        self.resource = review_resource
        # This fixture acquired an editor-shaped fleet receipt before converting
        # the launch; binding itself is exercised with the review-shaped record.
        with self.prove(), patch.object(recovery.resources, 'reservation',
                                        return_value=(resource_event, review_resource)):
            result = self.recover()
        self.assertEqual(result['status'], 'review-failed')
        with closing(staging.connect(self.db)) as db:
            row = db.execute('SELECT status,candidate FROM packets WHERE id=?',
                             (self.identity,)).fetchone()
            failures = db.execute("SELECT COUNT(*) FROM history "
                                  "WHERE kind='packet-review-failed'").fetchone()[0]
        self.assertEqual(row['status'], 'review-failed')
        self.assertEqual(json.loads(row['candidate']), candidate)
        self.assertEqual(failures, 1)

    def test_completed_review_with_lost_dispatch_record_is_adopted(self):
        implementation = {'retained': 'luna-candidate'}
        reviewed = {'retained': 'reviewed-candidate'}
        self.intent.update(role='review', candidate_digest=staging.digest(implementation))
        review_resource = {**self.resource, 'stage': 'packet-review'}
        assignment = {**self.jobs[0], 'execution_profile': 'opus-packet-review'}
        (self.directory/'attempt'/'assignment.json').write_text(json.dumps(assignment))
        receipt = {
            'contract': 'card-packet-review-v1',
            'job_id': self.identity,
            'implementation_digest': staging.digest(implementation),
            'reviewed_digest': staging.digest(reviewed),
            'result': {'decision': 'completed'},
        }
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE history SET payload=? WHERE kind='editor-dispatch-intended'",
                       (json.dumps(self.intent),))
            db.execute("UPDATE history SET kind='packet-review-started',payload=? "
                       "WHERE kind='editor-started'", (json.dumps({
                           'job_id': self.identity,
                           'attempt': str(self.directory/'attempt'),
                           'attempt_id': self.identity,
                           'dispatch_token': self.token,
                           'fleet_resource': review_resource,
                       }),))
            db.execute("UPDATE history SET payload=? WHERE kind='fleet-resource-reserved'",
                       (json.dumps(review_resource),))
            db.execute("UPDATE packets SET status='reviewed',candidate=? WHERE id=?",
                       (json.dumps(reviewed), self.identity))
            staging.record(db, 'packet-reviewed', {
                'job_id': self.identity,
                'implementation_digest': staging.digest(implementation),
                'reviewed_digest': staging.digest(reviewed),
                'review': receipt,
            })
            resource_event = db.execute(
                "SELECT id FROM history WHERE kind='fleet-resource-reserved'").fetchone()[0]
        self.resource = review_resource
        released = self.worker_released()
        with self.prove(), patch.object(recovery.resources, 'reservation',
                                        return_value=(resource_event, review_resource)):
            result = self.recover()
        self.assertEqual(result['status'], 'reviewed')
        self.assertEqual(result['candidate'], reviewed)
        self.assertEqual(result['review'], receipt)
        self.assertEqual(result['recovery']['adopted_release'], released)
        with closing(staging.connect(self.db)) as db:
            row = db.execute('SELECT status,candidate FROM packets WHERE id=?',
                             (self.identity,)).fetchone()
            failures = db.execute("SELECT COUNT(*) FROM history "
                                  "WHERE kind='packet-review-failed'").fetchone()[0]
            completed = dispatch.launches(db)[self.token]['completed']
        self.assertEqual(row['status'], 'reviewed')
        self.assertEqual(json.loads(row['candidate']), reviewed)
        self.assertEqual(failures, 0)
        self.assertEqual(completed, {'token': self.token, 'result': result})

    def test_a_completed_review_already_in_a_batch_recovers_its_unreleased_resource(self):
        """Dispatch 01e2416b (2026-10-25): a native review completed, its worker failed on a locked write before
        releasing its reservation, and the integrator composed a batch 3 s later. The packet was consolidating, so
        recovery refused it as neither active nor completed and the reservation was held for good."""
        candidate = {'retained': 'reviewed-candidate'}
        self.intent.update(role='review', candidate_digest=staging.digest(candidate))
        review_resource = {**self.resource, 'stage': 'packet-review'}
        assignment = {**self.jobs[0], 'execution_profile': 'opus-packet-review'}
        (self.directory/'attempt'/'assignment.json').write_text(json.dumps(assignment))
        receipt = {'contract': 'card-packet-review-v1', 'job_id': self.identity,
                   'implementation_digest': staging.digest(candidate), 'reviewed_digest': staging.digest(candidate),
                   'result': {'decision': 'completed'}}
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE history SET payload=? WHERE kind='editor-dispatch-intended'",
                       (json.dumps(self.intent),))
            db.execute("UPDATE history SET kind='packet-review-started',payload=? "
                       "WHERE kind='editor-started'", (json.dumps({
                           'job_id': self.identity, 'attempt': str(self.directory/'attempt'),
                           'attempt_id': self.identity, 'dispatch_token': self.token,
                           'fleet_resource': review_resource}),))
            db.execute("UPDATE history SET payload=? WHERE kind='fleet-resource-reserved'",
                       (json.dumps(review_resource),))
            db.execute("UPDATE packets SET status='consolidating',candidate=? WHERE id=?",
                       (json.dumps(candidate), self.identity))
            staging.record(db, 'packet-reviewed', {'job_id': self.identity,
                'implementation_digest': staging.digest(candidate), 'reviewed_digest': staging.digest(candidate),
                'review': receipt})
            resource_event = db.execute(
                "SELECT id FROM history WHERE kind='fleet-resource-reserved'").fetchone()[0]
        self.resource = review_resource
        with self.prove(), patch.object(recovery.resources, 'reservation',
                                        return_value=(resource_event, review_resource)):
            result = self.recover()
            self.assertEqual(self.recover(), result)
        self.assertEqual((result['status'], result['candidate'], result['review']), ('reviewed', candidate, receipt))
        self.assertNotIn('adopted_release', result['recovery'])
        self.assertEqual(self.active(), [])
        with closing(staging.connect(self.db)) as db:
            row = db.execute('SELECT status,candidate FROM packets WHERE id=?', (self.identity,)).fetchone()
            failures = db.execute("SELECT COUNT(*) FROM history WHERE kind='packet-review-failed'").fetchone()[0]
            released = db.execute("SELECT COUNT(*) FROM history WHERE kind='fleet-resource-released'").fetchone()[0]
        self.assertEqual((row['status'], json.loads(row['candidate'])), ('consolidating', candidate))
        self.assertEqual((failures, released), (0, 1))
        # A batch that changed the candidate is no longer this review's result.
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET candidate=? WHERE id=?", (json.dumps({'other': 1}), self.identity))
            with self.assertRaisesRegex(ValueError, 'completed review event differs'):
                recovery.binding(db, self.db.resolve(), self.token, staging.digest(self.intent),
                                 self.resource['reservation']['token'])

    def test_a_completed_editor_whose_release_failed_recovers_as_a_candidate(self):
        """Dispatch ff5d9cfa (2026-09-25): the editor's candidate was retained, then the worker failed releasing
        its reservation on a locked legacy ledger. Recovery releases it and records the candidate, not a park."""
        candidate = {'retained': 'editor-candidate'}
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='candidate',candidate=? WHERE id=?",
                       (json.dumps(candidate), self.identity))
        dispatch.record(self.db, 'failed', {'token': self.token, 'error': 'database is locked',
                                            'repair_required': True})
        with self.prove(), self.assertRaisesRegex(ValueError, 'one exact candidate retention'):
            self.recover()                     # no retention after this launch's start
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, 'candidate-retained', {'job_id': self.identity, 'digest': staging.digest(candidate),
                                                      'verification': 'unverified'})
        with self.prove():
            result = self.recover()
            self.assertEqual(self.recover(), result)
        self.assertEqual((result['status'], result['candidate']), ('candidate', candidate))
        self.assertEqual(self.active(), [])
        with closing(staging.connect(self.db)) as db:
            row = db.execute('SELECT status,candidate FROM packets WHERE id=?', (self.identity,)).fetchone()
            parked = db.execute("SELECT COUNT(*) FROM history WHERE kind='editor-parked'").fetchone()[0]
            released = db.execute("SELECT COUNT(*) FROM history WHERE kind='fleet-resource-released'").fetchone()[0]
            completed = dispatch.launches(db)[self.token]['completed']
        self.assertEqual((row['status'], json.loads(row['candidate'])), ('candidate', candidate))
        self.assertEqual((parked, released), (0, 1))
        self.assertEqual(completed, {'token': self.token, 'result': result})

    def test_an_editor_that_escalated_to_review_and_failed_its_release_recovers_as_a_candidate(self):
        """Dispatch 64b75eb5 (2026-09-28): the editor handed its reviewable draft to the packet reviewer, then its
        worker failed its last write on a locked database with the reservation still held."""
        candidate = {'reviewable': 'editor-draft'}
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='candidate',candidate=? WHERE id=?",
                       (json.dumps(candidate), self.identity))
        dispatch.record(self.db, 'failed', {'token': self.token, 'error': 'database is locked',
                                            'repair_required': True})
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, 'editor-escalated-to-review', {
                'job_id': self.identity, 'candidate_digest': staging.digest({'other': 'draft'}),
                'verification': 'unverified', 'draft': {'decision': 'needs_review'}})
        with self.prove(), self.assertRaisesRegex(ValueError, 'one exact candidate retention'):
            self.recover()                     # an escalation of some other draft is no completion
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, 'editor-escalated-to-review', {
                'job_id': self.identity, 'candidate_digest': staging.digest(candidate),
                'verification': 'unverified', 'draft': {'decision': 'needs_review'}})
        with self.prove():
            result = self.recover()
        self.assertEqual((result['status'], result['candidate']), ('candidate', candidate))
        self.assertEqual(self.active(), [])
        with closing(staging.connect(self.db)) as db:
            row = db.execute('SELECT status FROM packets WHERE id=?', (self.identity,)).fetchone()
            parked = db.execute("SELECT COUNT(*) FROM history WHERE kind='editor-parked'").fetchone()[0]
        self.assertEqual((row['status'], parked), ('candidate', 0))

    def retry_then(self, *, fail_first):
        failure = {'token': self.token, 'error': 'missing candidate', 'repair_required': True}
        if fail_first:
            dispatch.record(self.db, 'failed', failure)
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, 'stage-retry', {'stage': 'editor', 'identity': self.identity,
                                               'attempt_number': 2, 'reason': 'resume', 'previous': {}})
            db.execute("UPDATE packets SET status='queued' WHERE id=?", (self.identity,))
        if not fail_first:
            dispatch.record(self.db, 'failed', failure)

    def test_a_launch_superseded_by_a_later_retry_releases_without_parking(self):
        self.retry_then(fail_first=True)
        with self.prove():
            result = self.recover()
        self.assertEqual(result['status'], 'superseded')
        self.assertEqual(self.active(), [])
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute('SELECT status FROM packets WHERE id=?', (self.identity,)).fetchone()[0], 'queued')
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='editor-parked'").fetchone()[0], 0)

    def test_a_retry_before_the_failure_is_still_changed_authority(self):
        self.retry_then(fail_first=False)
        with self.prove(), self.assertRaisesRegex(ValueError, 'retry authority changed'):
            self.recover()
        self.assertEqual(len(self.active()), 1)

    def test_live_or_unknown_proof_does_not_park_or_release(self):
        for error in (ValueError('model child alive'),PermissionError('census denied')):
            with patch.object(recovery,'stopped_proof',side_effect=error), self.assertRaises(type(error)):
                self.recover()
        self.assertEqual(len(self.active()),1)
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute('SELECT status FROM packets WHERE id=?',(self.identity,)).fetchone()[0],'running')

    def test_pre_registration_and_post_resource_pre_stage_are_blocked(self):
        with closing(staging.connect(self.db)) as db, db:
            db.execute("DELETE FROM history WHERE kind='editor-started'")
        with self.assertRaisesRegex(ValueError,'editor-start'):
            self.recover()
        with closing(staging.connect(self.db)) as db, db:
            db.execute("DELETE FROM history WHERE kind='editor-dispatch-started'")
        with self.assertRaisesRegex(ValueError,'pre-registration'):
            self.recover()
        self.assertEqual(len(self.active()),1)

    def test_missing_model_journal_is_covered_only_by_systemd_proof(self):
        self.assertFalse((self.directory/'attempt'/'model-groups.jsonl').exists())
        with self.prove():
            self.recover()
        self.assertEqual(self.active(),[])

    def test_changed_assignment_and_missing_assignment_artifact_block(self):
        path=self.directory/'attempt'/'assignment.json'
        path.write_text('{}')
        with self.assertRaisesRegex(ValueError,'artifact'):
            self.recover()
        path.unlink()
        with self.assertRaises(FileNotFoundError):
            self.recover()

    def test_direct_launch_hard_crash_is_unsupported(self):
        self.intent['launch_mode']='direct'
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE history SET payload=? WHERE kind='editor-dispatch-intended'",(json.dumps(self.intent),))
        with self.assertRaisesRegex(ValueError,'systemd'):
            self.recover()

    def test_release_commit_without_staging_completion_is_repaired(self):
        with self.prove():
            result=self.recover()
        with closing(staging.connect(self.db)) as db, db:
            db.execute("DELETE FROM history WHERE kind IN ('editor-dispatch-recovered','editor-dispatch-completed','fleet-resource-released','editor-parked')")
            db.execute("UPDATE packets SET status='running' WHERE id=?",(self.identity,))
        with patch.object(recovery,'stopped_proof',side_effect=AssertionError('released receipt is authoritative')):
            self.assertEqual(self.recover(),result)

    def test_unrelated_legacy_release_is_not_dispatch_completion(self):
        receipt=self.resource['reservation']
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            fleet.release(db,receipt['token'],receipt['owner'],{'stopped':True,'evidence':'unrelated trusted release'})
        with self.assertRaises(ValueError):
            self.recover()

    def worker_released(self, owner=None, evidence=None):
        """Release the reservation the way a worker does as its own run fails."""
        receipt = self.resource['reservation']
        record = evidence if evidence is not None else {
            "error": "Command '['/usr/bin/python3', 'card-agent-runner.py']' returned non-zero exit status 1.",
            "groups": [{"command": ["/usr/bin/python3", "card-agent-runner.py"]}],
            "no_bounded_child_started": False,
            "scope": "bounded owned groups; runner/reviewer owns separately detached child cleanup",
        }
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            fleet.release(db, receipt['token'], owner or receipt['owner'],
                          {'stopped': True, 'evidence': json.dumps(record, sort_keys=True)})
        return record

    def test_a_worker_release_of_its_own_reservation_still_recovers(self):
        """A worker that releases its own token while failing must not strand the launch."""
        record = self.worker_released()
        with self.prove():
            result = self.recover()
        self.assertEqual(result['status'], 'parked')
        # The retained release is adopted and named, never rewritten.
        self.assertEqual(result['recovery']['adopted_release'], record)
        self.assertEqual(result['recovery']['proof'],
                         {'systemd': 'exact', 'cgroup': 'independently empty'})
        self.assertEqual(result['recovery']['dispatch_token'], self.token)
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute('SELECT status FROM packets WHERE id=?',
                                        (self.identity,)).fetchone()[0], 'parked')
            self.assertEqual(dispatch.launches(db)[self.token]['completed'],
                             {'token': self.token, 'result': result})
        # Re-running is idempotent against the completion it already recorded.
        with self.prove():
            self.assertEqual(self.recover(), result)

    def test_an_adopted_release_still_needs_this_recoverys_stopped_proof(self):
        self.worker_released()
        with patch.object(recovery, 'stopped_proof', side_effect=ValueError('worker is still live')):
            with self.assertRaisesRegex(ValueError, 'still live'):
                self.recover()
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute('SELECT status FROM packets WHERE id=?',
                                        (self.identity,)).fetchone()[0], 'running')
            self.assertNotIn('completed', dispatch.launches(db)[self.token])

    def test_only_the_reservation_owner_can_release_a_token_to_adopt(self):
        """Adoption can never reach a foreign release: the ledger refuses to record one."""
        receipt = self.resource['reservation']
        with self.assertRaisesRegex(ValueError, 'release owner mismatch'):
            self.worker_released(owner={**receipt['owner'], 'attempt': 'someone-elses-attempt'})
        # The recovery keeps its own owner check as well, so a ledger that ever
        # admitted one would still not be adopted into a completion.
        with closing(staging.connect(self.db)) as db:
            value = recovery.binding(db, self.db.resolve(), self.token,
                                     staging.digest(self.intent), receipt['token'])
        self.assertEqual(value['resource']['reservation']['owner'], receipt['owner'])

    def test_unit_is_rechecked_after_census(self):
        with closing(staging.connect(self.db)) as db:
            value=recovery.binding(db,self.db.resolve(),self.token,staging.digest(self.intent),self.resource['reservation']['token'])
        with patch.object(recovery,'worker_stopped',return_value={'stopped':True}), \
             patch.object(recovery,'empty_cgroup',return_value={'state':'empty'}), \
             patch.object(systemd,'recovery_identity',side_effect=[{'state':'failed'},{'state':'inactive'}]):
            with self.assertRaisesRegex(ValueError,'changed during'):
                recovery.stopped_proof(value)


class PreStageRecoveryTests(unittest.TestCase):
    git = fixtures.OptimisticResourceTests.git
    job = fixtures.OptimisticResourceTests.job
    active = fixtures.OptimisticResourceTests.active

    def setUp(self):
        fixtures.OptimisticResourceTests.setUp(self)
        self.token = 'c'*32
        self.directory = (self.root/'dispatch'/self.token).resolve()
        self.directory.mkdir(parents=True)
        (self.directory/'worker.lock').write_text('')
        (self.directory/'process-groups.jsonl').write_text(
            json.dumps({'token': self.token, 'kind': 'finished', 'stopped': True})+'\n')
        (self.directory/'worker.log').write_text('sqlite3.OperationalError: database is locked\n')
        self.intent = {
            'token': self.token,
            'job_id': self.identity,
            'digest': staging.digest(self.jobs[0]),
            'database': str(self.db.resolve()),
            'directory': str(self.directory),
            'executor': staging.git(recovery.dispatch.ROOT, 'rev-parse', 'HEAD'),
            'launch_mode': 'systemd-user',
            'unit': 'vizier-optimistic-editor-'+self.token+'.service',
            'argv': ['/usr/bin/python3', '/trusted/worker.py'],
            'approval': 'approved',
            'retry_event': None,
        }
        self.registered = {
            'token': self.token,
            'process': {'pid': 321, 'host': platform.node(), 'boot': 'boot', 'start': '123'},
            'systemd': {
                'unit': self.intent['unit'],
                'invocation_id': 'd'*32,
                'control_group': '/user.slice/'+self.intent['unit'],
                'exec_start': 'original audit',
                'executable': {'path': self.intent['argv'][0], 'argv': self.intent['argv']},
            },
        }
        dispatch.record(self.db, 'intended', self.intent)
        dispatch.record(self.db, 'started', self.registered)
        dispatch.record(self.db, 'failed', {
            'token': self.token,
            'error': 'database is locked',
            'repair_required': True,
        })

    def recover(self, **changes):
        arguments = {
            'expected_intent_digest': staging.digest(self.intent),
            'expect_no_resource': True,
            'reason': 'registered launch failed before resource acquisition',
            **changes,
        }
        return recovery.recover(self.db, self.token, **arguments)

    def prove(self):
        return patch.object(recovery, 'stopped_proof',
                            return_value={'systemd': 'exact', 'cgroup': 'independently empty'})

    def test_registered_pre_stage_failure_completes_without_spending_attempt(self):
        with self.prove() as prove:
            result = self.recover()
            self.assertEqual(self.recover(), result)
        prove.assert_called_once()
        self.assertEqual(result['status'], 'not-started')
        self.assertEqual(result['job_id'], self.identity)
        self.assertEqual(result['recovery']['resource_token'], None)
        self.assertEqual(result['recovery']['mode'], 'pre-stage-no-resource')
        with closing(staging.connect(self.db)) as db:
            row = db.execute('SELECT status,attempt FROM packets WHERE id=?',
                             (self.identity,)).fetchone()
            self.assertEqual(tuple(row), ('queued', None))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind LIKE 'fleet-resource-%'").fetchone()[0], 0)
            self.assertEqual(dispatch.launches(db)[self.token]['completed'],
                             {'token': self.token, 'result': result})
        self.assertEqual(self.active(), [])

    def test_stage_start_or_resource_event_requires_resource_backed_recovery(self):
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, 'editor-started', {
                'job_id': self.identity,
                'attempt': str(self.directory/'attempt'),
                'attempt_id': self.identity,
                'dispatch_token': self.token,
            })
        with self.assertRaisesRegex(ValueError, 'resource-backed'):
            self.recover()

        with closing(staging.connect(self.db)) as db, db:
            db.execute("DELETE FROM history WHERE kind='editor-started'")
        resource = resources.acquire(self.db, 'editor', self.identity)
        self.assertIsNotNone(resource)
        with self.assertRaisesRegex(ValueError, 'resource-backed'):
            self.recover()
        self.assertEqual(len(self.active()), 1)

    def test_attempt_artifacts_and_live_worker_fail_closed(self):
        (self.directory/'attempt').mkdir()
        with self.assertRaisesRegex(ValueError, 'attempt artifacts'):
            self.recover()
        (self.directory/'attempt').rmdir()
        with patch.object(recovery, 'stopped_proof', side_effect=ValueError('worker remains live')):
            with self.assertRaisesRegex(ValueError, 'remains live'):
                self.recover()
        with closing(staging.connect(self.db)) as db:
            self.assertNotIn('completed', dispatch.launches(db)[self.token])

    def test_unrecorded_exact_stage_owner_blocks_no_resource_recovery(self):
        owner = {
            'stage': f'optimistic-editor:{self.db.resolve()}:{self.identity}',
            'attempt': 'optimistic-hidden-owner',
            'host': platform.node(),
            'executor': staging.git(recovery.dispatch.ROOT, 'rev-parse', 'HEAD'),
        }
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            fleet.reserve(db, 'optimistic-hidden-owner', owner, {'model': 1},
                          authority='authority')
        with self.prove(), self.assertRaisesRegex(ValueError, 'ownership remains active'):
            self.recover()
        self.assertEqual(len(self.active()), 1)
        with closing(staging.connect(self.db)) as db:
            self.assertNotIn('completed', dispatch.launches(db)[self.token])

    def test_no_resource_mode_is_explicit_and_mutually_exclusive(self):
        with self.assertRaisesRegex(ValueError, 'cannot name a resource token'):
            self.recover(expected_resource_token='optimistic-foreign')
        with self.assertRaisesRegex(ValueError, 'exact resource token'):
            recovery.recover(self.db, self.token,
                             expected_intent_digest=staging.digest(self.intent),
                             reason='missing mode')


class ReleasedPreStageRecoveryTests(unittest.TestCase):
    """A launch that reserved its stage resource, refused before its stage started and released the reservation
    (an owner pause between the two: corpus-fnd-71d6f122, 2026-10-24)."""
    git = fixtures.OptimisticResourceTests.git
    job = fixtures.OptimisticResourceTests.job
    active = fixtures.OptimisticResourceTests.active
    prove = PreStageRecoveryTests.prove

    def setUp(self, release=True):
        fixtures.OptimisticResourceTests.setUp(self)
        self.token = 'e'*32
        self.directory = (self.root/'dispatch'/self.token).resolve()
        self.directory.mkdir(parents=True)
        (self.directory/'worker.lock').write_text('')
        (self.directory/'worker.log').write_text('ValueError: new packet reviews are paused\n')
        self.intent = {
            'token': self.token, 'job_id': self.identity, 'digest': staging.digest(self.jobs[0]),
            'database': str(self.db.resolve()), 'directory': str(self.directory),
            'executor': staging.git(recovery.dispatch.ROOT, 'rev-parse', 'HEAD'), 'launch_mode': 'systemd-user',
            'unit': 'vizier-optimistic-editor-'+self.token+'.service',
            'argv': ['/usr/bin/python3', '/trusted/worker.py'], 'approval': 'approved', 'retry_event': None,
        }
        self.registered = {
            'token': self.token, 'process': {'pid': 321, 'host': platform.node(), 'boot': 'boot', 'start': '123'},
            'systemd': {'unit': self.intent['unit'], 'invocation_id': 'f'*32,
                        'control_group': '/user.slice/'+self.intent['unit'], 'exec_start': 'original audit',
                        'executable': {'path': self.intent['argv'][0], 'argv': self.intent['argv']}},
        }
        dispatch.record(self.db, 'intended', self.intent)
        dispatch.record(self.db, 'started', self.registered)
        self.resource = resources.acquire(self.db, 'editor', self.identity)
        (self.directory/'attempt').mkdir()   # the stage creates it before its pause check
        if release:
            resources.finish(self.resource, [], ValueError('new packet reviews are paused'))
        dispatch.record(self.db, 'failed', {'token': self.token, 'error': 'new packet reviews are paused',
                                            'repair_required': True})

    def recover(self, token=None):
        return recovery.recover(self.db, self.token, expected_intent_digest=staging.digest(self.intent),
                                expected_resource_token=token or self.resource['reservation']['token'],
                                reason='refused at the pause check after reserving; released its reservation')

    def test_a_released_pre_stage_launch_completes_without_spending_an_attempt(self):
        with self.prove() as prove:
            result = self.recover()
            self.assertEqual(self.recover(), result)
        prove.assert_called_once()
        self.assertEqual((result['status'], result['recovery']['mode'], result['recovery']['resource_token']),
                         ('not-started', 'pre-stage-released-resource', self.resource['reservation']['token']))
        self.assertEqual(self.active(), [])
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(tuple(db.execute('SELECT status,attempt FROM packets WHERE id=?',
                                              (self.identity,)).fetchone()), ('queued', None))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='stage-retry'").fetchone()[0], 0)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='fleet-resource-released'")
                             .fetchone()[0], 1)
            self.assertEqual(dispatch.launches(db)[self.token]['completed'], {'token': self.token, 'result': result})

    def test_an_unreleased_or_retained_reservation_is_not_this_mode(self):
        self.setUp(release=False)   # a fresh fixture whose launch failed holding its reservation
        with self.prove(), self.assertRaisesRegex(ValueError, 'did not release'):
            self.recover()
        self.assertEqual(len(self.active()), 1)
        resources.finish(self.resource, [{'stopped': False}], None)   # uncertain: retained, not released
        with self.prove(), self.assertRaisesRegex(ValueError, 'did not release'):
            self.recover()
        self.assertEqual(len(self.active()), 1)

    def test_attempt_artifacts_a_foreign_token_and_a_live_worker_fail_closed(self):
        (self.directory/'attempt'/'assignment.json').write_text('{}')
        with self.prove(), self.assertRaisesRegex(ValueError, 'attempt artifacts'):
            self.recover()
        (self.directory/'attempt'/'assignment.json').unlink()
        with self.prove(), self.assertRaisesRegex(ValueError, 'exact single stage reservation'):
            self.recover('optimistic-foreign')
        with patch.object(recovery, 'stopped_proof', side_effect=ValueError('worker remains live')):
            with self.assertRaisesRegex(ValueError, 'remains live'):
                self.recover()
        with closing(staging.connect(self.db)) as db:
            self.assertNotIn('completed', dispatch.launches(db)[self.token])

    def test_a_retry_or_changed_packet_after_the_failure_blocks(self):
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='parked' WHERE id=?", (self.identity,))
        with self.prove(), self.assertRaisesRegex(ValueError, 'packet binding changed'):
            self.recover()


class CensusTests(unittest.TestCase):
    def setUp(self):
        self.temp=tempfile.TemporaryDirectory()
        self.addCleanup(self.temp.cleanup)
        self.root=Path(self.temp.name).resolve()

    def test_worker_recycled_pid_and_live_pid_fail_closed(self):
        owner={'pid':321,'host':platform.node(),'boot':'boot','start':'123'}
        for start,state in [('999','Z'),('123','S')]:
            fields=[state]+['0']*18+[start]
            def read(path, *args, **kwargs):
                return 'boot' if str(path).endswith('boot_id') else '321 (worker) '+' '.join(fields)
            with patch.object(Path,'read_text',read), self.assertRaises(ValueError):
                recovery.worker_stopped(owner)

    def test_proc_membership_detects_child_in_nested_cgroup(self):
        task=self.root/'1'/'task'/'1'
        task.mkdir(parents=True)
        (task/'cgroup').write_text('0::/user.slice/unit/child\n')
        with self.assertRaisesRegex(ValueError,'live task'):
            recovery.proc_membership('/user.slice/unit',self.root)
        (task/'cgroup').write_text('0::/unrelated\n')
        self.assertEqual(recovery.proc_membership('/user.slice/unit',self.root)['tasks_checked'],1)

    def test_removed_group_needs_accessible_parent_and_full_census(self):
        (self.root/'user.slice').mkdir()
        with patch.object(recovery,'cgroup_mount',return_value=self.root), \
             patch.object(recovery,'proc_membership',return_value={'tasks_checked':10}) as census:
            self.assertEqual(recovery.empty_cgroup('/user.slice/unit')['state'],'removed')
            census.assert_called_once()
        with patch.object(recovery,'cgroup_mount',return_value=self.root), \
             patch.object(recovery,'proc_membership',side_effect=PermissionError('denied')):
            with self.assertRaises(PermissionError):
                recovery.empty_cgroup('/user.slice/unit')

    def test_missing_parent_and_live_subtree_block(self):
        with patch.object(recovery,'cgroup_mount',return_value=self.root):
            with self.assertRaisesRegex(ValueError,'parent'):
                recovery.empty_cgroup('/missing/unit')
            group=self.root/'user.slice'/'unit'
            group.mkdir(parents=True)
            (group/'cgroup.procs').write_text('42\n')
            with self.assertRaisesRegex(ValueError,'populated'):
                recovery.empty_cgroup('/user.slice/unit')

    def test_existing_empty_group_needs_kernel_and_proc_census(self):
        group=self.root/'user.slice'/'unit'
        group.mkdir(parents=True)
        for name in ('cgroup.procs','cgroup.threads'):
            (group/name).write_text('')
        (group/'cgroup.events').write_text('populated 0\nfrozen 0\n')
        with patch.object(recovery,'cgroup_mount',return_value=self.root), \
             patch.object(recovery,'proc_membership',return_value={'tasks_checked':10}) as census:
            self.assertEqual(recovery.empty_cgroup('/user.slice/unit')['state'],'empty')
            census.assert_called_once()

    def test_unverified_cgroup_mount_and_hidden_proc_are_not_empty(self):
        with patch.object(Path,'read_text',return_value='1 2 0:1 /namespace /sys/fs/cgroup rw - cgroup2 cgroup rw\n'):
            with self.assertRaisesRegex(ValueError,'namespace'):
                recovery.cgroup_mount()
        task=self.root/'2'/'task'/'2'
        task.mkdir(parents=True)
        (task/'cgroup').write_text('0::/unrelated\n')
        with self.assertRaisesRegex(ValueError,'inaccessible'):
            recovery.proc_membership('/user.slice/unit',self.root)
