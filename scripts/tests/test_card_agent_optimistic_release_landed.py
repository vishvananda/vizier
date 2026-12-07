"""An operator who landed reviewed packets on main outside staging retires them, and the open batch holding them."""
from contextlib import closing
import json
from pathlib import Path
import subprocess
import sys
import unittest

import card_agent_fleet_resources as fleet
import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_intake as intake
import card_agent_optimistic_release as release
import card_agent_optimistic_release_landed as landing
import card_agent_store as store
import test_card_agent_optimistic_release as release_tests

SCRIPTS = Path(__file__).resolve().parents[1]


def shard(oracle):
    return f'fixtures/card-support/TST/cards/{oracle[:2]}/{oracle}.json'


class ReleaseLandedTests(unittest.TestCase):
    queued = release_tests.ReleaseQueuedTests
    setUp_plan, plan = queued.setUp_plan, queued.plan
    owner_reservations, staged, cards = queued.owner_reservations, queued.staged, queued.cards

    def setUp(self):
        self.queued.setUp(self)
        self.admitted = self.base
        self.ids = sorted(job['job_id'] for job in (self.foundation, self.consumer))

    def git(self, *arguments):
        return staging.git(self.repo, *arguments)

    def candidate(self, job, files=None):
        """A commit on the admission base, as the packet's reviewed candidate would be."""
        self.git('checkout', '-q', '--detach', self.admitted)
        for name, text in (files or {f'landed/{job["job_id"]}.txt': job['job_id'] + '\n'}).items():
            (self.repo / name).parent.mkdir(parents=True, exist_ok=True)
            (self.repo / name).write_text(text)
        self.git('add', '-A')
        self.git('commit', '-qm', job['job_id'])
        return self.git('rev-parse', 'HEAD')

    def review(self, job, commit, *, completed=True, released=True):
        """An edited packet whose model review ran through dispatch and passed, holding `commit`."""
        packet = job['job_id']
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'editor-started', {'job_id': packet, 'attempt': '/retained/editor'})
            staging.record(db, 'candidate-retained', {'job_id': packet})
            staging.record(db, 'editor-dispatch-intended', {'token': 'd-' + packet, 'job_id': packet, 'role': 'review'})
            reservation = {'identity': packet, 'stage': 'packet-review', 'reservation': {'token': 'r-' + packet}}
            staging.record(db, 'fleet-resource-reserved', reservation)
            staging.record(db, 'packet-reviewed', {'job_id': packet, 'reviewed_digest': 'a' * 64})
            if released:
                staging.record(db, 'fleet-resource-released', {**reservation, 'quiescence': {'stopped': True}})
            if completed:
                staging.record(db, 'editor-dispatch-completed', {'token': 'd-' + packet,
                                                                'result': {'status': 'reviewed'}})
            db.execute("UPDATE packets SET status='reviewed',candidate=?,attempt='/retained/review' WHERE id=?",
                       (json.dumps({'job_id': packet, 'base_commit': self.admitted, 'commit': commit,
                                    'bundle': '/retained/review/reviewed.bundle'}), packet))

    def land(self, *commits, advance=True):
        """The operator's landing: one merge of the candidates onto the admission base, then advance-base."""
        self.git('checkout', '-q', '--detach', self.admitted)
        self.git('merge', '-q', '--no-ff', '-m', 'Land the reviewed backlog', *commits)
        landed = self.git('rev-parse', 'HEAD')
        if advance:
            staging.advance_base(self.database, landed)
            self.base = landed
        return landed

    def freeze(self):
        """Both packets frozen in one batch whose first integration round is open."""
        batch = staging.freeze(self.database, self.ids, self.admitted, self.root / 'batch')
        with closing(staging.connect(self.database)) as db, db:
            db.execute("UPDATE batches SET status='merging' WHERE id=?", (batch,))
            staging.record(db, integrator.REQUESTED, {'batch': batch, 'round': 1, 'head': 'e' * 40, 'cause': 'merge'})
        return batch

    def lease(self, batch, kind='reserved'):
        """The round's integrator turn in the fleet, as card_agent_integrator_resources.acquire reserves it."""
        owner = {'stage': f'optimistic-integrator:{self.database.resolve()}:{batch}:r1', 'attempt': 'integrator-t',
                 'executor': 'f' * 40, 'host': 'alpha'}
        value = ({'token': 'integrator-t', 'owner': owner, 'resources': {'validator': 1, 'integration': 1},
                  'authority': 'test', 'background': False} if kind == 'reserved' else
                 {'token': 'integrator-t', 'owner': owner, 'quiescence': {'stopped': True, 'evidence': 'recovered'}})
        with closing(store.connect(self.legacy)) as db, db:
            store.record_event(db, fleet.ENTITY, 'integrator-t', kind, value)

    def release(self, packets, landed, **overrides):
        return landing.release_landed(self.database, packets, landed, **{
            'approved_by': 'owner', 'reason': 'landed the reviewed backlog', **overrides})

    def state(self):
        """Everything a refused call must leave unchanged, in both coordinators."""
        with closing(intake.readonly(self.database)) as db:
            value = [tuple(row) for table in ('packets', 'reservations', 'batches', 'history')
                     for row in db.execute(f'SELECT * FROM {table} ORDER BY rowid')]
        with closing(intake.readonly(self.legacy)) as db:
            value += [tuple(row) for table in ('owner_reservations', 'events')
                      for row in db.execute(f'SELECT * FROM {table} ORDER BY rowid')]
        return value

    def test_a_reviewed_packet_is_released_and_its_verified_card_is_not_planned_again(self):
        identity = self.consumer['job_id']
        verified, *others = sorted(card['oracle_id'] for card in self.consumer['cards'])
        self.assertTrue(others)
        commit = self.candidate(self.consumer, {shard(verified): json.dumps(
            {'oracle_id': verified, 'verification_status': 'verified'})})
        self.review(self.consumer, commit)
        landed = self.land(commit)
        before = self.owner_reservations()
        result = self.release([identity], landed)
        released, = result['released']
        self.assertEqual((result['status'], released['status'], released['contract']),
                         ('released', 'released', release.LANDED_CONTRACT))
        self.assertEqual(released['landed'], {'commit': landed, 'candidate': commit, 'base': landed, 'batch': None,
                                              'unverified_on_base': others})
        self.assertEqual(result['unverified_on_base'], {identity: others})
        statuses, reserved = self.staged()
        self.assertEqual(statuses[identity], 'released')
        self.assertFalse(self.cards(self.consumer) & reserved)
        self.assertEqual(self.owner_reservations(), before - self.cards(self.consumer))
        with closing(intake.readonly(self.database)) as db:
            self.assertIn(identity, release.retired(db))
            event, = [json.loads(row[0]) for row in db.execute(
                'SELECT payload FROM history WHERE kind=?', (release.LANDED_EVENT,))]
        self.assertEqual((event['job_id'], event['landed'], event['approved_by']),
                         (identity, released['landed'], 'owner'))
        # A rerun completes nothing more; the planner plans the unverified cards again and never the verified one.
        again = self.release([identity], landed)
        self.assertEqual((again['released'], again['already_released']), ([], [identity]))
        replanned = {card['oracle_id'] for job in self.plan('optimistic-canary-intake-after-landing')['inputs']['jobs']
                     for card in job['cards']}
        self.assertNotIn(verified, replanned)
        self.assertEqual(replanned, set(others))

    def test_a_batch_whose_members_all_landed_retires_with_them(self):
        commits = {job['job_id']: self.candidate(job) for job in (self.foundation, self.consumer)}
        for job in (self.foundation, self.consumer):
            self.review(job, commits[job['job_id']])
        batch = self.freeze()
        landed = self.land(*commits.values())
        before = self.owner_reservations()
        result = self.release(self.ids, landed)
        self.assertEqual(result['batches'], [{'batch': batch, 'previous_status': 'merging', 'released': self.ids,
                                              'withdrawn_round': 1}])
        self.assertEqual({item['job_id']: item['landed']['batch'] for item in result['released']},
                         dict.fromkeys(self.ids, batch))
        statuses, reserved = self.staged()
        self.assertEqual((set(statuses.values()), reserved), ({'released'}, set()))
        self.assertEqual(self.owner_reservations(), before - self.cards(self.consumer) - self.cards(self.foundation))
        with closing(staging.connect(self.database)) as db:
            row = db.execute('SELECT status,manifest FROM batches WHERE id=?', (batch,)).fetchone()
            dissolution = json.loads(row['manifest'])['dissolution']
            self.assertEqual((row['status'], dissolution['cause'], dissolution['landed'], dissolution['released'],
                              dissolution['kept']), ('dissolved', 'landed', landed, self.ids, []))
            # Neither the worker nor the integrator's tick offers the round again.
            self.assertIsNone(integrator.open_request(db, batch))
            self.assertIsNone(integrator.active(db))
            withdrawn, = [json.loads(r[0]) for r in db.execute('SELECT payload FROM history WHERE kind=?',
                                                                (integrator.WITHDRAWN,))]
            self.assertEqual((withdrawn['batch'], withdrawn['round'], withdrawn['landed']), (batch, 1, landed))
            self.assertTrue(set(self.ids) <= release.retired(db))

    def test_a_candidate_the_landing_lacks_is_refused(self):
        commits = [self.candidate(job) for job in (self.foundation, self.consumer)]
        self.review(self.consumer, commits[1])
        landed = self.land(commits[0])
        before = self.state()
        with self.assertRaisesRegex(ValueError, 'nothing was released: .*candidate .* is not contained'):
            self.release([self.consumer['job_id']], landed)
        self.assertEqual(self.state(), before)

    def test_a_landed_commit_off_the_staging_base_is_refused(self):
        commit = self.candidate(self.consumer)
        self.review(self.consumer, commit)
        landed = self.land(commit, advance=False)   # merged, but staging never advanced onto it
        before = self.state()
        with self.assertRaisesRegex(ValueError, 'neither the staging base .* nor its ancestor'):
            self.release([self.consumer['job_id']], landed)
        for bad in ('abc', landed.upper(), '0' * 40):
            with self.subTest(landed=bad), self.assertRaisesRegex(ValueError, 'exact 40-hex|not a commit'):
                self.release([self.consumer['job_id']], bad)
        self.assertEqual(self.state(), before)

    def test_a_batch_that_keeps_a_member_not_being_landed_is_refused(self):
        commits = {job['job_id']: self.candidate(job) for job in (self.foundation, self.consumer)}
        for job in (self.foundation, self.consumer):
            self.review(job, commits[job['job_id']])
        batch = self.freeze()
        landed = self.land(*commits.values())
        before = self.state()
        with self.assertRaisesRegex(ValueError, f'{batch} also holds {self.foundation["job_id"]}.*dissolve-batch'):
            self.release([self.consumer['job_id']], landed)
        self.assertEqual(self.state(), before)

    def test_a_packet_or_round_something_still_holds_is_refused(self):
        commits = {job['job_id']: self.candidate(job) for job in (self.foundation, self.consumer)}
        self.review(self.consumer, commits[self.consumer['job_id']], released=False)
        landed = self.land(*commits.values())
        with self.assertRaisesRegex(ValueError, 'fleet reservation that was not released'):
            self.release([self.consumer['job_id']], landed)
        with closing(staging.connect(self.database)) as db, db:
            staging.record(db, 'fleet-resource-released', {'identity': self.consumer['job_id'],
                                                           'reservation': {'token': 'r-' + self.consumer['job_id']}})
        self.review(self.foundation, commits[self.foundation['job_id']])
        batch = self.freeze()
        self.lease(batch)   # the stopped round's turn, until the integrator's recover --apply releases it
        before = self.state()
        with self.assertRaisesRegex(ValueError, f'{batch} is still named by fleet reservation integrator-t .*recover'):
            self.release(self.ids, landed)
        self.assertEqual(self.state(), before)
        self.lease(batch, 'released')
        self.assertEqual(self.release(self.ids, landed)['batches'][0]['batch'], batch)

    def test_nothing_is_written_when_one_packet_fails(self):
        commits = {job['job_id']: self.candidate(job) for job in (self.foundation, self.consumer)}
        self.review(self.consumer, commits[self.consumer['job_id']])
        self.review(self.foundation, commits[self.foundation['job_id']], completed=False)
        landed = self.land(*commits.values())
        before = self.state()
        # Only the rehearsal finds the open dispatch: the consumer would otherwise have been released first.
        with self.assertRaisesRegex(ValueError, f'1 refusal.*{self.foundation["job_id"]}: .*dispatch that has not'):
            self.release(self.ids, landed)
        with self.assertRaisesRegex(ValueError, 'unknown staging packet: corpus-cap-missing'):
            self.release([self.consumer['job_id'], 'corpus-cap-missing'], landed)
        with self.assertRaisesRegex(ValueError, 'distinct'):
            self.release([self.consumer['job_id']] * 2, landed)
        self.assertEqual(self.state(), before)

    def test_the_command_line_releases_packets_named_inline_and_in_a_file(self):
        commits = {job['job_id']: self.candidate(job) for job in (self.foundation, self.consumer)}
        for job in (self.foundation, self.consumer):
            self.review(job, commits[job['job_id']])
        landed = self.land(*commits.values())
        listing = self.root / 'landed.txt'
        listing.write_text(self.foundation['job_id'] + '\n\n')
        output = subprocess.run(
            [sys.executable, str(SCRIPTS / 'card-agent-optimistic.py'), '--database', str(self.database),
             'release-landed', '--landed', landed, '--packet', self.consumer['job_id'], '--packets-file', str(listing),
             '--approved-by', 'owner', '--reason', 'landed the reviewed backlog'],
            check=True, capture_output=True, text=True).stdout
        value = json.loads(output)
        self.assertEqual(sorted(item['job_id'] for item in value['released']), self.ids)
        listing.write_text(json.dumps(self.ids))
        self.assertEqual(landing.packet_ids(['x'], listing), ['x', *self.ids])
        listing.write_text('["corpus-cap-a", 1]')
        with self.assertRaisesRegex(ValueError, 'JSON list'):
            landing.packet_ids((), listing)


if __name__ == '__main__':
    unittest.main()
