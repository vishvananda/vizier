"""An owner retires a queued packet that never started, and its cards are free in both coordinators."""
from contextlib import closing
import json
from pathlib import Path
import subprocess
import sys
import unittest
from unittest.mock import patch

import card_agent_foundation_family as foundation_family
import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_optimistic_intake as intake
import card_agent_optimistic_release as release
import test_card_agent_optimistic_capability as capability_tests

SCRIPTS = Path(__file__).resolve().parents[1]


class ReleaseQueuedTests(unittest.TestCase):
    setUp_plan = capability_tests.CapabilityPlanTests.setUp
    plan = capability_tests.CapabilityPlanTests.plan

    def setUp(self):
        self.setUp_plan()
        value = self.plan()
        self.assertEqual(intake.apply(self.database, value)['status'], 'admitted')
        jobs = value['inputs']['jobs']
        self.foundation = next(job for job in jobs if foundation_family.applies(job))
        self.consumer = next(job for job in jobs if not foundation_family.applies(job))

    def release(self, packet, **overrides):
        return release.release_queued(self.database, packet, **{'approved_by': 'owner', 'reason': 'old design',
                                                               **overrides})

    def owner_reservations(self):
        with closing(intake.readonly(self.legacy)) as db:
            return {row[0] for row in db.execute('SELECT claim_key FROM owner_reservations')}

    def staged(self):
        with closing(intake.readonly(self.database)) as db:
            return ({row[0]: row[1] for row in db.execute('SELECT id,status FROM packets')},
                    {row[0] for row in db.execute('SELECT key FROM reservations')})

    def cards(self, job):
        return {'oracle:' + card['oracle_id'] for card in job['cards']}

    def test_a_queued_packet_releases_its_cards_in_both_coordinators(self):
        before = self.owner_reservations()
        result = self.release(self.consumer['job_id'])
        self.assertEqual((result['status'], result['remaining_cohort_packets']),
                         ('released', [self.foundation['job_id']]))
        statuses, reserved = self.staged()
        self.assertEqual(statuses[self.consumer['job_id']], 'released')
        self.assertFalse(self.cards(self.consumer) & reserved)
        self.assertEqual(self.owner_reservations(), before - self.cards(self.consumer))
        with closing(intake.readonly(self.database)) as db:
            event, = [json.loads(row[0]) for row in db.execute(
                'SELECT payload FROM history WHERE kind=?', (release.EVENT,))]
        self.assertEqual((event['approved_by'], event['reason'], event['job_id']),
                         ('owner', 'old design', self.consumer['job_id']))
        with closing(intake.readonly(self.legacy)) as db:
            legacy = [json.loads(row[0]) for row in db.execute(
                "SELECT payload_json FROM events WHERE event_type=?", (release.LEGACY_EVENT,))]
        self.assertEqual(len(legacy), 1)
        # The cohort's other packet still starts under the fence that no longer names these cards.
        cutover.check_start(self.database, self.foundation['job_id'])
        # An identical assignment keeps its retired identity, so the planner waits for the next base; then it
        # gives the freed cards to a new packet.
        with self.assertRaises(intake.packets.Held):
            self.plan('optimistic-canary-intake-after-release')
        staging.git(self.repo, 'commit', '-q', '--allow-empty', '-m', 'Publish something else')
        self.base = staging.git(self.repo, 'rev-parse', 'HEAD')
        staging.advance_base(self.database, self.base)
        replanned = self.plan('optimistic-canary-intake-after-release')['inputs']['jobs']
        self.assertEqual({c['oracle_id'] for job in replanned for c in job['cards']},
                         {c['oracle_id'] for c in self.consumer['cards']})
        self.assertEqual(intake.apply(self.database, self.plan('optimistic-canary-intake-after-release'))['status'],
                         'admitted')
        with self.assertRaisesRegex(ValueError, 'is released'):
            self.release(self.consumer['job_id'])

    def test_a_correction_after_a_release_keeps_the_fence_chain(self):
        self.release(self.consumer['job_id'])
        successor = {**self.foundation, 'job_id': self.foundation['job_id'][:-4] + 'corr',
                     'contract_spec': self.foundation['contract_spec'] + ' Corrected.'}
        cutover.supersede(self.database, self.foundation['job_id'], successor, 'owner correction')
        cutover.check_start(self.database, successor['job_id'])

    def test_it_refuses_started_reviewed_or_batched_work(self):
        identity = self.consumer['job_id']
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'editor-dispatch-intended', {'token': 't', 'job_id': identity, 'role': 'implement'})
        with self.assertRaisesRegex(ValueError, 'editor-dispatch-intended history'):
            self.release(identity)
        for status, candidate, message in (('running', None, 'is running'), ('queued', '{}', 'holds a candidate'),
                                           ('candidate', '{}', 'is candidate')):
            with closing(staging.connect(self.database)) as db, db:
                db.execute('UPDATE packets SET status=?,candidate=? WHERE id=?',
                           (status, candidate, self.foundation['job_id']))
            with self.subTest(status=status), self.assertRaisesRegex(ValueError, message):
                self.release(self.foundation['job_id'])
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='queued',candidate=NULL WHERE id=?", (self.foundation['job_id'],))
            db.execute("INSERT INTO batches VALUES('b1',?,'frozen','/nonexistent',NULL)",
                       (json.dumps({'packets': [{'job': self.foundation}]}),))
        with self.assertRaisesRegex(ValueError, 'integration batch'):
            self.release(self.foundation['job_id'])
        for bad in ({'approved_by': ' '}, {'reason': ''}):
            with self.subTest(bad=bad), self.assertRaisesRegex(ValueError, 'bounded'):
                self.release(self.foundation['job_id'], **bad)
        with self.assertRaisesRegex(ValueError, 'unknown staging packet|lacks its canary fence'):
            self.release('tst-cap-missing')
        # Nothing was released by any refusal.
        self.assertTrue(self.cards(self.consumer) | self.cards(self.foundation) <= self.owner_reservations())

    def test_a_rerun_completes_a_release_whose_staging_commit_was_lost(self):
        real = staging.record

        def lost(db, kind, payload):
            if kind == release.EVENT:
                raise OSError('killed between the two commits')
            return real(db, kind, payload)
        with patch.object(release.staging, 'record', side_effect=lost), self.assertRaises(OSError):
            self.release(self.consumer['job_id'])
        self.assertFalse(self.cards(self.consumer) & self.owner_reservations())   # the legacy side committed
        self.assertEqual(self.staged()[0][self.consumer['job_id']], 'queued')
        self.assertEqual(self.release(self.consumer['job_id'])['status'], 'released')
        cutover.check_start(self.database, self.foundation['job_id'])

    def test_the_command_line_releases_a_queued_packet(self):
        output = subprocess.run(
            [sys.executable, str(SCRIPTS / 'card-agent-optimistic.py'), '--database', str(self.database),
             'release-queued', self.consumer['job_id'], '--approved-by', 'owner', '--reason', 'old design'],
            check=True, capture_output=True, text=True).stdout
        self.assertEqual(json.loads(output)['status'], 'released')


class ReleaseParkedTests(unittest.TestCase):
    """A parked packet whose assignment can never pass is retired once nothing runs it."""
    setUp_plan, plan, setUp = ReleaseQueuedTests.setUp_plan, ReleaseQueuedTests.plan, ReleaseQueuedTests.setUp
    release, owner_reservations = ReleaseQueuedTests.release, ReleaseQueuedTests.owner_reservations
    staged, cards = ReleaseQueuedTests.staged, ReleaseQueuedTests.cards

    def park(self, packet, *, completed=True, released=True):
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'editor-dispatch-intended', {'token': 'd1', 'job_id': packet, 'role': 'implement'})
            reservation = {'identity': packet, 'stage': 'editor', 'reservation': {'token': 'r1'}}
            staging.record(db, 'fleet-resource-reserved', reservation)
            staging.record(db, 'editor-started', {'job_id': packet, 'attempt': '/retained/attempt'})
            staging.record(db, 'editor-parked', {'job_id': packet, 'attempt': '/retained/attempt'})
            if released:
                staging.record(db, 'fleet-resource-released', {**reservation, 'quiescence': {'stopped': True}})
            if completed:
                staging.record(db, 'editor-dispatch-completed', {'token': 'd1', 'result': {'status': 'parked'}})
            db.execute("UPDATE packets SET status='parked',attempt='/retained/attempt' WHERE id=?", (packet,))

    def release_parked(self, packet, **overrides):
        return release.release_parked(self.database, packet, **{'approved_by': 'owner', 'reason': 'wrong template',
                                                               **overrides})

    def test_a_parked_packet_releases_its_cards_and_the_planner_replans_them(self):
        identity = self.consumer['job_id']
        self.park(identity)
        with self.assertRaisesRegex(ValueError, 'is parked'):
            self.release(identity)   # the queued release still refuses started work
        before = self.owner_reservations()
        result = self.release_parked(identity)
        self.assertEqual((result['status'], result['contract']), ('released', release.PARKED_CONTRACT))
        statuses, reserved = self.staged()
        self.assertEqual(statuses[identity], 'released')
        self.assertFalse(self.cards(self.consumer) & reserved)
        self.assertEqual(self.owner_reservations(), before - self.cards(self.consumer))
        with closing(intake.readonly(self.database)) as db:
            self.assertIn(identity, release.retired(db))
            self.assertEqual(db.execute('SELECT attempt FROM packets WHERE id=?', (identity,)).fetchone()[0],
                             '/retained/attempt')
        cutover.check_start(self.database, self.foundation['job_id'])
        staging.git(self.repo, 'commit', '-q', '--allow-empty', '-m', 'Land the corrected template')
        self.base = staging.git(self.repo, 'rev-parse', 'HEAD')
        staging.advance_base(self.database, self.base)
        replanned = self.plan('optimistic-canary-intake-after-parked-release')['inputs']['jobs']
        self.assertEqual({c['oracle_id'] for job in replanned for c in job['cards']},
                         {c['oracle_id'] for c in self.consumer['cards']})

    def test_it_refuses_a_parked_packet_something_still_runs(self):
        identity = self.consumer['job_id']
        self.park(identity, completed=False)
        with self.assertRaisesRegex(ValueError, 'dispatch that has not completed'):
            self.release_parked(identity)
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'editor-dispatch-completed', {'token': 'd1', 'result': {'status': 'parked'}})
        other = self.foundation['job_id']
        self.park(other, released=False)
        with self.assertRaisesRegex(ValueError, 'fleet reservation that was not released'):
            self.release_parked(other)
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET candidate='{}' WHERE id=?", (identity,))
        with self.assertRaisesRegex(ValueError, 'holds a candidate'):
            self.release_parked(identity)
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='queued',candidate=NULL WHERE id=?", (identity,))
        with self.assertRaisesRegex(ValueError, 'is queued'):
            self.release_parked(identity)
        self.assertTrue(self.cards(self.consumer) | self.cards(self.foundation) <= self.owner_reservations())

    def test_the_command_line_releases_a_parked_packet(self):
        self.park(self.consumer['job_id'])
        output = subprocess.run(
            [sys.executable, str(SCRIPTS / 'card-agent-optimistic.py'), '--database', str(self.database),
             'release-parked', self.consumer['job_id'], '--approved-by', 'owner', '--reason', 'wrong template'],
            check=True, capture_output=True, text=True).stdout
        self.assertEqual(json.loads(output)['status'], 'released')


FOUNDATION_ERROR = ('packet review returned needs_foundation: the engine cannot pay the hybrid cost {G/W} of '
                    "Nature's Chant")


class ReleaseFailedTests(unittest.TestCase):
    """A packet whose review returned needs_foundation is retired, keeping its evidence, and its cards replan."""
    setUp_plan, plan, setUp = ReleaseQueuedTests.setUp_plan, ReleaseQueuedTests.plan, ReleaseQueuedTests.setUp
    release, owner_reservations = ReleaseQueuedTests.release, ReleaseQueuedTests.owner_reservations
    staged, cards = ReleaseQueuedTests.staged, ReleaseQueuedTests.cards
    release_parked = ReleaseParkedTests.release_parked

    def fail_review(self, packet, *, error=FOUNDATION_ERROR, completed=True, released=True, remote=False):
        """An edited packet whose model review ran through dispatch and failed."""
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'editor-started', {'job_id': packet, 'attempt': '/retained/editor'})
            staging.record(db, 'candidate-retained', {'job_id': packet})
            staging.record(db, 'editor-dispatch-intended', {'token': 'd-' + packet, 'job_id': packet, 'role': 'review'})
            reservation = {'identity': packet, 'stage': 'packet-review', 'reservation': {'token': 'r-' + packet}}
            staging.record(db, 'fleet-resource-reserved', reservation)
            staging.record(db, 'packet-review-started', {'job_id': packet, 'attempt': '/retained/review'})
            staging.record(db, 'packet-review-failed', {'job_id': packet, 'attempt': '/retained/review',
                                                        'error': error})
            if released and remote:
                staging.record(db, 'remote-packet-review-resource-released', {'token': 'r-' + packet, 'owner': {}})
            elif released:
                staging.record(db, 'fleet-resource-released', {**reservation, 'quiescence': {'stopped': True}})
            if completed:
                staging.record(db, 'editor-dispatch-completed', {'token': 'd-' + packet,
                                                                'result': {'status': 'review-failed'}})
            db.execute("UPDATE packets SET status='review-failed',candidate=?,attempt='/retained/review' WHERE id=?",
                       (json.dumps({'id': packet, 'bundle': '/retained/editor/candidate.bundle'}), packet))

    def release_failed(self, packet, **overrides):
        return release.release_failed(self.database, packet, **{'approved_by': 'owner', 'reason': 'hybrid-mana',
                                                               **overrides})

    def test_a_needs_foundation_review_releases_its_cards_and_the_planner_replans_them(self):
        identity = self.consumer['job_id']
        self.fail_review(identity)
        with self.assertRaisesRegex(ValueError, 'is review-failed'):
            self.release(identity)
        with self.assertRaisesRegex(ValueError, 'is review-failed'):
            self.release_parked(identity)
        before = self.owner_reservations()
        with closing(intake.readonly(self.database)) as db:
            candidate = db.execute('SELECT candidate FROM packets WHERE id=?', (identity,)).fetchone()[0]
        result = self.release_failed(identity)
        self.assertEqual((result['status'], result['contract'], result['remaining_cohort_packets']),
                         ('released', release.FAILED_CONTRACT, [self.foundation['job_id']]))
        statuses, reserved = self.staged()
        self.assertEqual(statuses[identity], 'released')
        self.assertFalse(self.cards(self.consumer) & reserved)
        self.assertEqual(self.owner_reservations(), before - self.cards(self.consumer))
        with closing(intake.readonly(self.database)) as db:
            self.assertIn(identity, release.retired(db))
            # The attempt and candidate stay as evidence.
            kept = db.execute('SELECT attempt,candidate FROM packets WHERE id=?', (identity,)).fetchone()
            self.assertEqual(tuple(kept), ('/retained/review', candidate))
            self.assertNotIn(self.consumer['cards'][0]['oracle_id'], intake.staged_cards(db))
        cutover.check_start(self.database, self.foundation['job_id'])
        staging.git(self.repo, 'commit', '-q', '--allow-empty', '-m', 'Register the missing family')
        self.base = staging.git(self.repo, 'rev-parse', 'HEAD')
        staging.advance_base(self.database, self.base)
        replanned = self.plan('optimistic-canary-intake-after-failed-release')['inputs']['jobs']
        self.assertEqual({c['oracle_id'] for job in replanned for c in job['cards']},
                         {c['oracle_id'] for c in self.consumer['cards']})
        with self.assertRaisesRegex(ValueError, 'is released'):
            self.release_failed(identity)

    def test_the_record_names_the_approval_the_candidate_and_the_failing_review(self):
        identity = self.consumer['job_id']
        self.fail_review(identity)
        self.release_failed(identity, reason='  retire for hybrid-mana  ')
        with closing(intake.readonly(self.database)) as db:
            (history_id, _), = db.execute("SELECT id,payload FROM history WHERE kind='packet-review-failed'")
            job, candidate = db.execute('SELECT job,candidate FROM packets WHERE id=?', (identity,)).fetchone()
            event, = [json.loads(row[0]) for row in db.execute(
                'SELECT payload FROM history WHERE kind=?', (release.FAILED_EVENT,))]
        fence = event.pop('fence')
        self.assertNotIn(identity, fence['jobs'])
        self.assertEqual(event, {
            'contract': 'card-optimistic-failed-review-release-v1', 'job_id': identity,
            'job_digest': release.digest(json.loads(job)),
            'cards': sorted(c['oracle_id'] for c in self.consumer['cards']),
            'approved_by': 'owner', 'reason': 'retire for hybrid-mana',
            'candidate_digest': release.digest(json.loads(candidate)),
            'review_failure': {'history_id': history_id, 'attempt': '/retained/review', 'error': FOUNDATION_ERROR}})

    def test_a_refused_review_is_final_too(self):
        """On 2026-10-06 a discovery fix's review refused a runner-only fault and no release would retire it."""
        identity = self.consumer['job_id']
        self.fail_review(identity, error='packet review returned refused: the fault is the discovery runner\'s')
        self.release_failed(identity)
        with closing(intake.readonly(self.database)) as db:
            self.assertEqual(db.execute('SELECT status FROM packets WHERE id=?', (identity,)).fetchone()[0], 'released')

    def test_it_refuses_other_failures_and_work_that_is_not_review_failed(self):
        identity, other = self.consumer['job_id'], self.foundation['job_id']
        self.fail_review(identity, error='packet review returned needs_review: the review budget is exhausted')
        with self.assertRaisesRegex(ValueError, 'did not return needs_foundation or refused'):
            self.release_failed(identity)
        with closing(staging.connect(self.database)) as db, db:
            db.execute("DELETE FROM history WHERE kind='packet-review-failed'")
        with self.assertRaisesRegex(ValueError, 'did not return needs_foundation or refused'):
            self.release_failed(identity)
        for status in ('queued', 'parked', 'running', 'candidate', 'reviewing', 'reviewed'):
            with closing(staging.connect(self.database)) as db, db:
                db.execute('UPDATE packets SET status=? WHERE id=?', (status, other))
            with self.subTest(status=status), self.assertRaisesRegex(ValueError, 'only a review-failed packet'):
                self.release_failed(other)
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='queued',candidate=NULL,attempt=NULL WHERE id=?", (other,))
        self.fail_review(other, completed=False)
        with self.assertRaisesRegex(ValueError, 'dispatch that has not completed'):
            self.release_failed(other)
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'editor-dispatch-completed',
                           {'token': 'd-' + other, 'result': {'status': 'review-failed'}})
            db.execute("DELETE FROM history WHERE kind='fleet-resource-released'")
        with self.assertRaisesRegex(ValueError, 'fleet reservation that was not released'):
            self.release_failed(other)
        with closing(staging.connect(self.database)) as db, db:
            db.execute("INSERT INTO batches VALUES('b1',?,'frozen','/nonexistent',NULL)",
                       (json.dumps({'packets': [{'job': self.foundation}]}),))
            staging.record(db, 'remote-packet-review-resource-released', {'token': 'r-' + other, 'owner': {}})
        with self.assertRaisesRegex(ValueError, 'integration batch'):
            self.release_failed(other)
        # Nothing was released by any refusal.
        self.assertTrue(self.cards(self.consumer) | self.cards(self.foundation) <= self.owner_reservations())
        self.assertEqual(set(self.staged()[0].values()), {'review-failed'})

    def test_a_remote_review_releases_its_reservation_under_its_own_kind(self):
        self.fail_review(self.consumer['job_id'], remote=True)
        self.assertEqual(self.release_failed(self.consumer['job_id'])['status'], 'released')

    def test_the_command_line_releases_a_failed_review(self):
        self.fail_review(self.consumer['job_id'])
        output = subprocess.run(
            [sys.executable, str(SCRIPTS / 'card-agent-optimistic.py'), '--database', str(self.database),
             'release-failed', self.consumer['job_id'], '--approved-by', 'owner', '--reason', 'hybrid-mana'],
            check=True, capture_output=True, text=True).stdout
        value = json.loads(output)
        self.assertEqual((value['status'], value['review_failure']['error']), ('released', FOUNDATION_ERROR))


TRIAGE_VERDICT = {'candidate': 'c' * 40, 'classification': 'conflict',
                  'detail': 'crates/vizier-content-magic-compiler/src/compiler_effects.rs conflicts with the candidate'}


class ReleaseReviewedTests(unittest.TestCase):
    """A reviewed packet the pre-cutover triage refused on the PlayerView candidate (2026-10-03) is retired with
    its evidence, so the serial integrator never merges it across the branch delta, and its cards replan."""
    setUp_plan, plan, setUp = ReleaseQueuedTests.setUp_plan, ReleaseQueuedTests.plan, ReleaseQueuedTests.setUp
    release, owner_reservations = ReleaseQueuedTests.release, ReleaseQueuedTests.owner_reservations
    staged, cards = ReleaseQueuedTests.staged, ReleaseQueuedTests.cards

    def pass_review(self, packet, *, completed=True, released=True):
        """An edited packet whose model review ran through dispatch and passed."""
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'editor-started', {'job_id': packet, 'attempt': '/retained/editor'})
            staging.record(db, 'candidate-retained', {'job_id': packet})
            staging.record(db, 'editor-dispatch-intended', {'token': 'd-' + packet, 'job_id': packet, 'role': 'review'})
            reservation = {'identity': packet, 'stage': 'packet-review', 'reservation': {'token': 'r-' + packet}}
            staging.record(db, 'fleet-resource-reserved', reservation)
            staging.record(db, 'packet-review-started', {'job_id': packet, 'attempt': '/retained/review'})
            staging.record(db, 'packet-reviewed', {'job_id': packet, 'reviewed_digest': 'a' * 64})
            if released:
                staging.record(db, 'fleet-resource-released', {**reservation, 'quiescence': {'stopped': True}})
            if completed:
                staging.record(db, 'editor-dispatch-completed', {'token': 'd-' + packet,
                                                                'result': {'status': 'reviewed'}})
            db.execute("UPDATE packets SET status='reviewed',candidate=?,attempt='/retained/review' WHERE id=?",
                       (json.dumps({'id': packet, 'bundle': '/retained/review/reviewed.bundle'}), packet))

    def release_reviewed(self, packet, **overrides):
        return release.release_reviewed(self.database, packet, **{
            'approved_by': 'owner', 'reason': 'PlayerView cutover triage', 'verdict': TRIAGE_VERDICT, **overrides})

    def test_a_refused_reviewed_packet_releases_its_cards_and_keeps_its_evidence(self):
        identity = self.consumer['job_id']
        self.pass_review(identity)
        for refused in (release.release_queued, release.release_parked, release.release_failed):
            with self.assertRaisesRegex(ValueError, 'is reviewed'):
                refused(self.database, identity, approved_by='owner', reason='x')
        before = self.owner_reservations()
        with closing(intake.readonly(self.database)) as db:
            candidate = db.execute('SELECT candidate FROM packets WHERE id=?', (identity,)).fetchone()[0]
        result = self.release_reviewed(identity)
        self.assertEqual((result['status'], result['contract'], result['remaining_cohort_packets']),
                         ('released', release.REVIEWED_CONTRACT, [self.foundation['job_id']]))
        self.assertEqual((result['candidate_digest'], result['triage']),
                         (release.digest(json.loads(candidate)), TRIAGE_VERDICT))
        statuses, reserved = self.staged()
        self.assertEqual(statuses[identity], 'released')
        self.assertFalse(self.cards(self.consumer) & reserved)
        self.assertEqual(self.owner_reservations(), before - self.cards(self.consumer))
        with closing(intake.readonly(self.database)) as db:
            self.assertIn(identity, release.retired(db))
            kept = db.execute('SELECT attempt,candidate FROM packets WHERE id=?', (identity,)).fetchone()
            self.assertEqual(tuple(kept), ('/retained/review', candidate))   # the evidence stays
            self.assertNotIn(self.consumer['cards'][0]['oracle_id'], intake.staged_cards(db))
            event, = [json.loads(row[0]) for row in db.execute(
                'SELECT payload FROM history WHERE kind=?', (release.REVIEWED_EVENT,))]
        self.assertEqual((event['job_id'], event['triage'], event['approved_by']), (identity, TRIAGE_VERDICT, 'owner'))
        with self.assertRaisesRegex(ValueError, 'is released'):
            self.release_reviewed(identity)

    def test_it_needs_a_bounded_verdict_and_refuses_other_work(self):
        identity, other = self.consumer['job_id'], self.foundation['job_id']
        self.pass_review(identity)
        for verdict in (None, {}, {**TRIAGE_VERDICT, 'candidate': 'abc'}, {**TRIAGE_VERDICT, 'classification': 'clean'},
                        {**TRIAGE_VERDICT, 'detail': 'x' * 4001}):
            with self.subTest(verdict=verdict), self.assertRaisesRegex(ValueError, 'triage verdict'):
                self.release_reviewed(identity, verdict=verdict)
        for status in ('queued', 'parked', 'running', 'candidate', 'reviewing', 'review-failed'):
            with closing(staging.connect(self.database)) as db, db:
                db.execute('UPDATE packets SET status=? WHERE id=?', (status, other))
            with self.subTest(status=status), self.assertRaisesRegex(ValueError, 'only a reviewed packet'):
                self.release_reviewed(other)
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='reviewed',candidate=NULL WHERE id=?", (other,))
        with self.assertRaisesRegex(ValueError, 'without a candidate'):
            self.release_reviewed(other)
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE packets SET status='queued',candidate=NULL,attempt=NULL WHERE id=?", (other,))
        self.pass_review(other, completed=False)
        with self.assertRaisesRegex(ValueError, 'dispatch that has not completed'):
            self.release_reviewed(other)
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'editor-dispatch-completed', {'token': 'd-' + other, 'result': {'status': 'reviewed'}})
            db.execute("INSERT INTO batches VALUES('b1',?,'frozen','/nonexistent',NULL)",
                       (json.dumps({'packets': [{'job': self.foundation}]}),))
        with self.assertRaisesRegex(ValueError, 'integration batch'):
            self.release_reviewed(other)
        # Nothing was released by any refusal.
        self.assertTrue(self.cards(self.consumer) | self.cards(self.foundation) <= self.owner_reservations())
        self.assertEqual(set(self.staged()[0].values()), {'reviewed'})

    def test_the_command_line_releases_a_refused_reviewed_packet(self):
        self.pass_review(self.consumer['job_id'])
        verdict = self.root / 'verdict.json'
        verdict.write_text(json.dumps(TRIAGE_VERDICT))
        output = subprocess.run(
            [sys.executable, str(SCRIPTS / 'card-agent-optimistic.py'), '--database', str(self.database),
             'release-reviewed', self.consumer['job_id'], '--approved-by', 'owner',
             '--reason', 'PlayerView cutover triage', '--verdict', str(verdict)],
            check=True, capture_output=True, text=True).stdout
        value = json.loads(output)
        self.assertEqual((value['status'], value['triage']['classification']), ('released', 'conflict'))


class ReleaseRequeuedTests(unittest.TestCase):
    """A queued packet whose every earlier attempt parked is released as queued, keeping its attempts."""
    setUp_plan, plan, setUp = ReleaseQueuedTests.setUp_plan, ReleaseQueuedTests.plan, ReleaseQueuedTests.setUp
    release, owner_reservations = ReleaseQueuedTests.release, ReleaseQueuedTests.owner_reservations
    staged, cards = ReleaseQueuedTests.staged, ReleaseQueuedTests.cards

    def attempt(self, packet, number, *, parked=True, completed=True, released=True):
        """One dispatched editor attempt; parked, it is retried back to queued."""
        attempt, token = f'/retained/{packet}/{number}', f'{packet}-{number}'
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'editor-dispatch-intended',
                           {'token': 'd' + token, 'job_id': packet, 'role': 'implement'})
            reservation = {'identity': packet, 'stage': 'editor', 'reservation': {'token': 'r' + token}}
            staging.record(db, 'fleet-resource-reserved', reservation)
            staging.record(db, 'editor-started', {'job_id': packet, 'attempt': attempt})
            if parked:
                staging.record(db, 'editor-parked', {'job_id': packet, 'attempt': attempt, 'error': 'runner defect'})
            if released:
                staging.record(db, 'fleet-resource-released', {**reservation, 'quiescence': {'stopped': True}})
            if completed:
                staging.record(db, 'editor-dispatch-completed', {'token': 'd' + token, 'result': {'status': 'parked'}})
            if parked:
                staging.record(db, 'stage-retry', {'stage': 'editor', 'identity': packet,
                                                   'attempt_number': number + 1, 'reason': 'runner fixed'})
            db.execute('UPDATE packets SET status=?,attempt=? WHERE id=?',
                       ('queued' if parked else 'running', attempt, packet))
        return attempt

    def test_a_requeued_packet_whose_attempts_parked_releases_its_cards(self):
        identity = self.consumer['job_id']
        attempts = [self.attempt(identity, 1), self.attempt(identity, 2)]
        before = self.owner_reservations()
        result = self.release(identity)
        self.assertEqual((result['status'], result['contract'], result['remaining_cohort_packets']),
                         ('released', release.REQUEUED_CONTRACT, [self.foundation['job_id']]))
        self.assertEqual(result['parked_attempts'],
                         [{'attempt': attempt, 'error': 'runner defect'} for attempt in attempts])
        statuses, reserved = self.staged()
        self.assertEqual(statuses[identity], 'released')
        self.assertFalse(self.cards(self.consumer) & reserved)
        self.assertEqual(self.owner_reservations(), before - self.cards(self.consumer))
        with closing(intake.readonly(self.database)) as db:
            self.assertIn(identity, release.retired(db))
            self.assertEqual(db.execute('SELECT attempt FROM packets WHERE id=?', (identity,)).fetchone()[0],
                             attempts[-1])
            event, = [json.loads(row[0]) for row in db.execute(
                'SELECT payload FROM history WHERE kind=?', (release.REQUEUED_EVENT,))]
            self.assertFalse(db.execute('SELECT 1 FROM history WHERE kind=?', (release.EVENT,)).fetchone())
        self.assertEqual({key: event[key] for key in ('contract', 'job_id', 'approved_by', 'reason')},
                         {'contract': 'card-optimistic-requeued-release-v1', 'job_id': identity,
                          'approved_by': 'owner', 'reason': 'old design'})
        cutover.check_start(self.database, self.foundation['job_id'])
        staging.git(self.repo, 'commit', '-q', '--allow-empty', '-m', 'Build the family once')
        self.base = staging.git(self.repo, 'rev-parse', 'HEAD')
        staging.advance_base(self.database, self.base)
        replanned = self.plan('optimistic-canary-intake-after-requeued-release')['inputs']['jobs']
        self.assertEqual({c['oracle_id'] for job in replanned for c in job['cards']},
                         {c['oracle_id'] for c in self.consumer['cards']})

    def test_it_refuses_a_requeued_packet_that_reached_a_candidate_or_still_runs(self):
        identity, other = self.consumer['job_id'], self.foundation['job_id']
        self.attempt(identity, 1)
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'candidate-retained', {'job_id': identity, 'digest': 'x', 'verification': 'unverified'})
        with self.assertRaisesRegex(ValueError, 'candidate-retained history'):
            self.release(identity)
        self.attempt(other, 1, parked=False, completed=False, released=False)
        with self.assertRaisesRegex(ValueError, 'is running'):
            self.release(other)
        with closing(staging.connect(self.database)) as db, db:   # queued again, its attempt never parked
            db.execute("UPDATE packets SET status='queued' WHERE id=?", (other,))
        with self.assertRaisesRegex(ValueError, 'every attempt parked'):
            self.release(other)
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'editor-parked', {'job_id': other, 'attempt': f'/retained/{other}/1'})
        with self.assertRaisesRegex(ValueError, 'dispatch that has not completed'):
            self.release(other)
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'editor-dispatch-completed', {'token': f'd{other}-1', 'result': {'status': 'parked'}})
        with self.assertRaisesRegex(ValueError, 'fleet reservation that was not released'):
            self.release(other)
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'fleet-resource-released', {'identity': other, 'stage': 'editor',
                                                           'reservation': {'token': f'r{other}-1'}})
            db.execute("INSERT INTO batches VALUES('b1',?,'frozen','/nonexistent',NULL)",
                       (json.dumps({'packets': [{'job': self.foundation}]}),))
        with self.assertRaisesRegex(ValueError, 'integration batch'):
            self.release(other)
        self.assertTrue(self.cards(self.consumer) | self.cards(self.foundation) <= self.owner_reservations())
        self.assertEqual(set(self.staged()[0].values()), {'queued'})

    def test_the_command_line_releases_a_requeued_packet(self):
        self.attempt(self.consumer['job_id'], 1)
        output = subprocess.run(
            [sys.executable, str(SCRIPTS / 'card-agent-optimistic.py'), '--database', str(self.database),
             'release-queued', self.consumer['job_id'], '--approved-by', 'owner', '--reason', 'duplicate foundation'],
            check=True, capture_output=True, text=True).stdout
        self.assertEqual(json.loads(output)['contract'], release.REQUEUED_CONTRACT)


if __name__ == '__main__':
    unittest.main()
