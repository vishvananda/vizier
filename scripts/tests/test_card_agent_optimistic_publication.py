from contextlib import closing
import json
from pathlib import Path
import sqlite3
import unittest
from unittest.mock import patch

import card_agent_optimistic as staging
import card_agent_optimistic_cutover as cutover
import card_agent_optimistic_publication as publication
import card_agent_publish as publisher
import card_agent_store as store
import test_card_agent_optimistic_handoff as fixtures


class PublicationTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.HandoffTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        f = self.fixture
        self.root, self.repo, self.db, self.base = f.fixture.root, f.repo, f.db, f.base
        self.batch, self.target = f.batch, f.receipt['commit']
        self.legacy, self.ledger = self.root / 'legacy.sqlite', self.root / 'publisher-ledger'
        self.remote = self.root / 'remote.git'
        publisher.git(self.repo, 'init', '--bare', str(self.remote))
        publisher.git(self.repo, 'remote', 'add', 'origin', str(self.remote))
        publisher.git(self.repo, 'push', 'origin', self.base + ':refs/heads/main')
        job = f.receipt['manifest']['packets'][0]['job']
        peer = f.fixture.job('peer', 2)
        with closing(store.connect(self.legacy)) as db, db:
            store.create_schema(db)
            for packet in (job, peer):
                card = packet['cards'][0]
                db.execute('INSERT INTO card_identities(oracle_id,name,implementation_status,created_at,updated_at) '
                           "VALUES(?,?,'unsupported','old','old')", (card['oracle_id'], card['name']))
        fence = cutover.reserve(self.legacy, [job, peer], 'optimistic-canary-publisher-test')
        with closing(staging.connect(self.db)) as db, db:
            staging.record(db, 'legacy-canary-fence', fence)

    def publish(self, ledger=None):
        return publication.publish(self.db, self.batch, self.legacy, self.repo,
                                   ledger or self.ledger, expected_main=self.base)

    def test_real_handoff_publishes_once_and_retains_lineage_without_legacy_claim_changes(self):
        with closing(store.connect(self.legacy)) as db:
            original = [tuple(r) for r in db.execute('SELECT * FROM owner_reservations')]
        receipt = self.publish()
        self.assertEqual(receipt['outcome'], 'published')
        self.assertEqual(publisher.remote_head(self.repo), self.target)
        proof = receipt['binding']['proof']
        self.assertEqual(proof['handoff']['candidate_lineage'][0]['job_id'],
                         self.fixture.receipt['manifest']['packets'][0]['job']['job_id'])
        self.assertEqual(self.publish(), receipt)
        self.assertEqual(len(list(self.ledger.glob('*.push-*.log'))), 1)
        self.assertEqual(publication.verify_receipt(self.db, self.batch, self.legacy, self.repo,
            self.ledger, expected_main=self.base), receipt)
        with closing(store.connect(self.legacy)) as db:
            self.assertEqual(original, [tuple(r) for r in db.execute('SELECT * FROM owner_reservations')])
            self.assertEqual(db.execute('SELECT COUNT(*) FROM claims').fetchone()[0], 0)
            self.assertEqual(db.execute('SELECT COUNT(*) FROM lane_publications').fetchone()[0], 0)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM events WHERE event_type='publication-completed'").fetchone()[0], 1)

    def test_tampered_handoff_cannot_reach_transport(self):
        with closing(staging.connect(self.db)) as db, db:
            row = db.execute("SELECT id,payload FROM history WHERE kind='packet-reviewed'").fetchone()
            value = json.loads(row['payload'])
            value['review']['execution']['profile'] = 'luna-edit'
            db.execute('UPDATE history SET payload=? WHERE id=?', (json.dumps(value), row['id']))
        with patch.object(publisher, 'push') as push:
            with self.assertRaisesRegex(ValueError, 'wrong role'):
                self.publish()
        push.assert_not_called()
        self.assertEqual(publisher.remote_head(self.repo), self.base)

    def test_retained_legacy_lease_blocks_even_if_expired(self):
        with closing(sqlite3.connect(self.legacy)) as db, db:
            db.execute('INSERT INTO lane_publications(token,lane_id,generation,build_id,owner,expected_main,status,'
                       "lease_expires_at,created_at,updated_at) VALUES('legacy-token','A',1,'build','owner',?,'leased','old','old','old')",
                       (self.base,))
        with self.assertRaisesRegex(publication.PublicationHeld, 'retained legacy lane lease'):
            self.publish()   # the coordinator holds on it rather than spending the batch's step failures
        self.assertEqual(publisher.remote_head(self.repo), self.base)

    def test_publication_turn_and_shared_lock_are_not_bypassed(self):
        with patch.object(publication.turns, 'require_owner', side_effect=ValueError('retained publication turn')):
            with self.assertRaisesRegex(ValueError, 'publication turn'):
                self.publish()
        with publisher.locked(self.ledger, self.repo):
            with self.assertRaisesRegex(ValueError, 'publication lock'):
                self.publish()

    def test_legacy_writer_excludes_new_lane_acquisition_during_push(self):
        push = publisher.push
        def checked(*args):
            with closing(sqlite3.connect(self.legacy, timeout=0)) as db:
                with self.assertRaisesRegex(sqlite3.OperationalError, 'locked'):
                    db.execute('BEGIN IMMEDIATE')
            return push(*args)
        with patch.object(publisher, 'push', side_effect=checked):
            self.publish()

    def test_post_push_crash_recovers_existing_intent_without_second_push(self):
        push = publisher.push
        def crash(*args):
            push(*args)
            raise RuntimeError('lost transport acknowledgement')
        with patch.object(publisher, 'push', side_effect=crash):
            with self.assertRaisesRegex(RuntimeError, 'acknowledgement'):
                self.publish()
        self.assertEqual(publisher.remote_head(self.repo), self.target)
        with patch.object(publisher, 'push') as second:
            receipt = self.publish()
        second.assert_not_called()
        self.assertEqual(receipt['outcome'], 'recovered')

    def settle(self):
        return publication.settle(self.db, self.batch, self.legacy, self.repo, self.ledger, expected_main=self.base)

    def test_settlement_follows_a_main_that_moved_on_after_the_delivery(self):
        self.publish()
        publisher.git(self.repo, 'checkout', '--detach', self.target)
        publisher.git(self.repo, 'commit', '--allow-empty', '-m', 'Landed after the delivery')
        later = publisher.git(self.repo, 'rev-parse', 'HEAD')
        publisher.git(self.repo, 'push', 'origin', later + ':refs/heads/main')
        settled = self.settle()
        self.assertEqual(settled['next_base'], self.target)
        with closing(staging.connect(self.db)) as db:
            self.assertEqual(db.execute('SELECT base FROM staging_config').fetchone()[0], self.target)

    def test_settlement_refuses_a_main_that_no_longer_holds_the_delivery(self):
        self.publish()
        publisher.git(self.repo, 'checkout', '--detach', self.base)
        publisher.git(self.repo, 'commit', '--allow-empty', '-m', 'Rewritten main')
        other = publisher.git(self.repo, 'rev-parse', 'HEAD')
        publisher.git(self.repo, 'push', '--force', 'origin', other + ':refs/heads/main')
        with self.assertRaisesRegex(ValueError, 'delivered commit on the observed main'):
            self.settle()

    def test_stale_main_and_missing_cohort_fence_fail_closed(self):
        publisher.git(self.repo, 'checkout', '--detach', self.base)
        publisher.git(self.repo, 'commit', '--allow-empty', '-m', 'Another main owner')
        other = publisher.git(self.repo, 'rev-parse', 'HEAD')
        publisher.git(self.repo, 'push', 'origin', other + ':refs/heads/main')
        with self.assertRaisesRegex(ValueError, 'moved unexpectedly'):
            self.publish()
        with closing(staging.connect(self.db)) as db, db:
            db.execute("DELETE FROM history WHERE kind='legacy-canary-fence'")
        with self.assertRaisesRegex(ValueError, 'exact legacy cohort fence'):
            self.publish()

    def test_existing_legacy_ledger_cannot_be_replaced_with_empty_directory(self):
        self.publish()
        with self.assertRaisesRegex(ValueError, 'shared legacy publisher ledger'):
            self.publish(self.root / 'other-ledger')


if __name__ == '__main__':
    unittest.main()
