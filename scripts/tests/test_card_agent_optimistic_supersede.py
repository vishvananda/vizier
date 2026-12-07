from contextlib import closing
import copy
import hashlib
import json
import sqlite3
import unittest
from unittest.mock import patch

import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_store as store
from card_agent_fixtures import OPTIMISTIC as fixtures
import test_card_agent_optimistic_cutover as legacy_fixtures


class SupersedeTests(unittest.TestCase):
    setUp = fixtures.OptimisticTests.setUp
    git = fixtures.OptimisticTests.git
    job = fixtures.OptimisticTests.job

    def successor(self, old):
        new = copy.deepcopy(old)
        new['job_id'] += '-corrected'
        oracle = old['cards'][0]['oracle_id']
        shards = [f'fixtures/card-support/{old["set_code"]}/cards/{oracle[:2]}/{oracle}.json',
                  f'fixtures/cardpacks/sets/{old["set_code"]}-playtest.evidence']
        new['path_grant']['exact'] += shards
        new['path_grant']['required'] += shards
        new['path_grant']['max_changed_files'] += 2
        new['contract_spec'] = 'Correct generated shard ownership and retain all card behavior.'
        new['evidence']['foundation_cases'] = ['foundation.effects.target_player_draws_cards']
        return new

    def seed(self, live=False):
        self.old, self.peer = self.job(), self.job('beta', 2)
        self.old['evidence']['compiler_tests'] = ['vizier-content-magic-compiler::original_fixture_compiles']
        if live:
            fixture = legacy_fixtures.CutoverTests()
            fixture.setUp()
            self.addCleanup(fixture.doCleanups)
            self.legacy, self.owner = fixture.db, fixture.owner
            self.fence = cutover.reserve(self.legacy, [self.old, self.peer], self.owner)
            for job in (self.old, self.peer):
                cutover.admit(self.db, self.legacy, self.owner, job)
        else:
            for job in (self.old, self.peer):
                staging.admit(self.db, job)
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='parked',attempt='/retained/original-attempt' WHERE id=?",
                       (self.old['job_id'],))
            staging.record(db, 'editor-parked', {'job_id': self.old['job_id'], 'usage': {'cost': 17}})

    def test_successor_retains_original_assignment_spend_and_transfers_only_its_reservations(self):
        self.seed()
        new = self.successor(self.old)
        result = staging.supersede(self.db, self.old['job_id'], new, 'The original omitted card-owned shards.')
        with closing(staging.connect(self.db)) as db:
            old = db.execute('SELECT * FROM packets WHERE id=?', (self.old['job_id'],)).fetchone()
            successor = db.execute('SELECT * FROM packets WHERE id=?', (new['job_id'],)).fetchone()
            self.assertEqual((old['status'], old['attempt']), ('released', '/retained/original-attempt'))
            self.assertEqual(json.loads(old['job']), self.old)
            self.assertEqual(old['digest'], staging.digest(self.old))
            self.assertEqual((successor['status'], successor['attempt'], successor['candidate']), ('queued', None, None))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM packets WHERE status!='released'").fetchone()[0], 2)
            owners = {r[0] for r in db.execute('SELECT packet FROM reservations')}
            self.assertEqual(owners, {new['job_id'], self.peer['job_id']})
            self.assertIn('"cost": 17', db.execute("SELECT payload FROM history WHERE kind='editor-parked'").fetchone()[0])
        self.assertEqual(result['previous']['attempt'], '/retained/original-attempt')

    def test_lineage_cannot_launder_retry_budget_through_repeated_successions(self):
        self.seed()
        new = self.successor(self.old)
        staging.supersede(self.db, self.old['job_id'], new, 'One correction.')
        again = copy.deepcopy(new)
        again['job_id'] += '-again'
        with self.assertRaisesRegex(ValueError, 'one assignment correction'):
            staging.supersede(self.db, new['job_id'], again, 'Reset retries again.')

    def test_running_and_candidate_packets_cannot_be_superseded(self):
        self.seed()
        for status, candidate in [('running', None), ('candidate', '{}'), ('parked', '{}')]:
            with closing(staging.connect(self.db)) as db, db:
                db.execute('UPDATE packets SET status=?,candidate=? WHERE id=?', (status, candidate, self.old['job_id']))
            with self.assertRaisesRegex(ValueError, 'without a candidate'):
                staging.supersede(self.db, self.old['job_id'], self.successor(self.old), 'Correct.')

    def test_failed_review_checkpoint_can_move_to_one_additive_serialization_grant(self):
        self.supersede_failed_review(lambda: {'review_base': self.base})

    def test_a_failed_remote_review_is_superseded_on_its_review_jobs_base(self):
        """A remote start records the review job, not a review_base; supersession reads the job's base.

        Ichor Slick's alpha review (2026-10-01) prepared its draft once the dispatcher read that base, then the
        transaction refused it: "review successor base differs from retained review history".
        """
        self.supersede_failed_review(lambda: {'mode': 'remote', 'job': {**self.old, 'base_ref': self.base}})

    def supersede_failed_review(self, start):
        self.old = self.job()
        staging.admit(self.db, self.old)
        self.git('checkout', '--detach', self.base)
        (self.repo / self.path).write_text('retained reviewer repair\n')
        self.git('add', '.')
        self.git('commit', '-qm', 'retained reviewer repair')
        commit = self.git('rev-parse', 'HEAD')
        bundle = self.root / 'review-draft.bundle'
        self.git('bundle', 'create', str(bundle), 'HEAD', '^' + self.base)
        implementation = {
            'job_id': self.old['job_id'], 'base_commit': self.base,
            'commit': commit, 'tree': self.git('rev-parse', 'HEAD^{tree}'),
            'bundle': str(bundle),
            'bundle_sha256': hashlib.sha256(bundle.read_bytes()).hexdigest(),
        }
        staging.candidate(self.db, self.old['job_id'], implementation)
        with closing(staging.connect(self.db)) as db, db:
            db.execute("UPDATE packets SET status='review-failed',attempt='/retained/review' WHERE id=?",
                       (self.old['job_id'],))
            staging.record(db, 'packet-review-started', {
                'job_id': self.old['job_id'], **start(),
                'attempt': '/retained/review', 'attempt_id': self.old['job_id'] + '-review'})

        successor = copy.deepcopy(self.old)
        successor['job_id'] += '-codec'
        successor['base_ref'] = self.base
        successor['claims']['serialized_boundaries'] = ['snapshot-codec']
        successor['path_grant']['exact'].append('proto/vizier/mtg/v2/private.proto')
        successor['path_grant']['exact'].sort()
        successor['contract_spec'] = 'Finish the retained packet and its exact checkpoint codec.'
        rebound = {**implementation, 'job_id': successor['job_id'],
                   'claims': successor['claims']}

        result = staging.supersede(
            self.db, self.old['job_id'], successor,
            'The stopped reviewer proved the exact checkpoint schema owner was omitted.',
            candidate=rebound, review_base=self.base)

        with closing(staging.connect(self.db)) as db:
            old = db.execute('SELECT * FROM packets WHERE id=?', (self.old['job_id'],)).fetchone()
            new = db.execute('SELECT * FROM packets WHERE id=?', (successor['job_id'],)).fetchone()
            self.assertEqual(old['status'], 'released')
            self.assertEqual((new['status'], json.loads(new['candidate'])), ('candidate', rebound))
            self.assertEqual({row[0] for row in db.execute('SELECT packet FROM reservations')},
                             {successor['job_id']})
        self.assertEqual(result['review_base'], self.base)
        self.assertEqual(result['candidate_digest'], staging.digest(rebound))

    def test_review_supersession_rejects_removed_claims_and_directory_authority(self):
        old = self.job()
        successor = copy.deepcopy(old)
        successor['job_id'] += '-codec'
        successor['claims']['serialized_boundaries'] = ['snapshot-codec']
        successor['path_grant']['roots'] = ['crates/']
        with self.assertRaisesRegex(ValueError, 'explicit paths'):
            staging.successor_job(old, successor, review_base=self.base)
        successor['path_grant'].pop('roots')
        successor['claims']['source_domains'] = ['compiler.changed-authority']
        with self.assertRaisesRegex(ValueError, 'serialization authority'):
            staging.successor_job(old, successor, review_base=self.base)

    def test_broader_paths_changed_source_and_removed_requirements_rejected(self):
        self.seed()
        for change in ('broad-path', 'source', 'required', 'base', 'budget', 'evidence'):
            new = self.successor(self.old)
            if change == 'broad-path':
                new['path_grant']['exact'].append('policy/card-scale-behavior.json')
            elif change == 'source':
                new['cards'][0]['source']['oracle_text'] = 'Different card behavior.'
            elif change == 'required':
                new['path_grant']['required'] = new['path_grant']['required'][1:]
            elif change == 'base':
                new['base_ref'] = 'a' * 40
            elif change == 'budget':
                new['path_grant']['max_changed_files'] += 1
            else:
                new['evidence']['compiler_tests'] = ['vizier-content-magic-compiler::different_test']
            with self.subTest(change=change), self.assertRaises(ValueError):
                staging.supersede(self.db, self.old['job_id'], new, 'Invalid correction.')
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute('SELECT COUNT(*) FROM packets').fetchone()[0], 2)

    def test_live_successor_keeps_original_fence_rows_and_allows_unchanged_peer(self):
        self.seed(live=True)
        with closing(sqlite3.connect(self.legacy)) as db:
            before = db.execute('SELECT * FROM owner_reservations ORDER BY claim_key').fetchall()
        new = self.successor(self.old)
        with self.assertRaisesRegex(ValueError, 'checked cutover'):
            staging.supersede(self.db, self.old['job_id'], new, 'Must use live adapter.')
        cutover.supersede(self.db, self.old['job_id'], new, 'Correct explicit shard ownership.')
        cutover.check_start(self.db, new['job_id'])
        cutover.check_start(self.db, self.peer['job_id'])
        with self.assertRaisesRegex(ValueError, 'superseded'):
            cutover.check_start(self.db, self.old['job_id'])
        with closing(sqlite3.connect(self.legacy)) as db:
            self.assertEqual(before, db.execute('SELECT * FROM owner_reservations ORDER BY claim_key').fetchall())
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='canary-superseded'").fetchone()[0], 1)

    def test_failed_live_event_rolls_back_staging_and_changed_chain_fails_closed(self):
        self.seed(live=True)
        new = self.successor(self.old)
        with patch.object(store, 'record_event', side_effect=RuntimeError('event unavailable')):
            with self.assertRaisesRegex(RuntimeError, 'event unavailable'):
                cutover.supersede(self.db, self.old['job_id'], new, 'Correct.')
        with closing(staging.connect(self.db)) as db:
            self.assertIsNone(db.execute('SELECT 1 FROM packets WHERE id=?', (new['job_id'],)).fetchone())
        cutover.supersede(self.db, self.old['job_id'], new, 'Correct.')
        with closing(sqlite3.connect(self.legacy)) as db, db:
            db.execute("DELETE FROM events WHERE event_type='canary-superseded'")
        with self.assertRaisesRegex(ValueError, 'superseded'):
            cutover.check_start(self.db, new['job_id'])


if __name__ == '__main__':
    unittest.main()
