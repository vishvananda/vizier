"""Published cohorts free capacity without changing historical acceptance."""
from contextlib import closing
import copy
import json
import unittest
from unittest.mock import patch

import card_agent_optimistic as staging
import card_agent_optimistic_handoff as handoff
import card_agent_optimistic_publication as publication
import card_agent_publish as publisher
import test_card_agent_optimistic_publication as fixtures


class SettlementTests(unittest.TestCase):
    def setUp(self):
        self.f = fixtures.PublicationTests()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)

    def settle(self):
        f = self.f
        return publication.settle(f.db, f.batch, f.legacy, f.repo, f.ledger, expected_main=f.base)

    def test_delivery_releases_capacity_and_preserves_exact_historical_proof(self):
        f = self.f
        before = handoff.proof(f.db, f.batch, f.repo, f.base)
        with closing(staging.connect(f.db)) as db:
            original = tuple(db.execute('SELECT manifest,receipt FROM batches WHERE id=?', (f.batch,)).fetchone())
            packet = tuple(db.execute('SELECT job,digest,candidate,attempt FROM packets').fetchone())
        receipt = f.publish()
        with patch.object(publisher, 'push') as push:
            settled = self.settle()
            self.assertEqual(self.settle(), settled)
        push.assert_not_called()
        self.assertNotIn('tooling_changes', settled)   # this integrator changed no tooling
        self.assertEqual(handoff.proof(f.db, f.batch, f.repo, f.base), before)
        self.assertEqual(publication.verify_receipt(f.db, f.batch, f.legacy, f.repo, f.ledger,
                                                   expected_main=f.base), receipt)
        with closing(staging.connect(f.db)) as db:
            self.assertEqual(staging.config(db)['base'], f.target)
            self.assertEqual(tuple(db.execute('SELECT manifest,receipt FROM batches WHERE id=?', (f.batch,)).fetchone()), original)
            self.assertEqual(tuple(db.execute('SELECT job,digest,candidate,attempt FROM packets').fetchone()), packet)
            self.assertEqual(db.execute('SELECT status FROM packets').fetchone()[0], 'released')
            self.assertFalse(db.execute('SELECT 1 FROM reservations').fetchone())
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='batch-settled'").fetchone()[0], 1)
        # A new assignment can reuse the released physical identity at the new
        # base; doing so cannot invalidate the earlier historical proof.
        job = copy.deepcopy(f.fixture.receipt['manifest']['packets'][0]['job'])
        job.update(job_id='next-cohort', base_ref=f.target)
        staging.admit(f.db, job)
        self.assertEqual(handoff.proof(f.db, f.batch, f.repo, f.base), before)

    def test_the_settlement_record_carries_the_integrators_tooling_changes(self):
        changes = [{'path': 'scripts/check-card-increment.sh', 'reason': 'The gate read the wrong set index.'},
                   {'path': 'scripts/tests/test_card_class_shapes.py', 'reason': 'State the families in a fixture.',
                    'removed_tests': ['RegistryTests.test_pinned']}]
        sealed = staging.seal

        def seal(path, identity, proposal, **options):
            return sealed(path, identity, {**proposal, 'tooling_changes': changes}, **options)
        # The fixture's tree changes no tooling; the report is what the settlement copies.
        with patch.object(staging, 'seal', seal), patch('card_agent_integrator_authority.require_report'):
            self.f = f = fixtures.PublicationTests()
            f.setUp()
        self.addCleanup(f.doCleanups)
        f.publish()
        with patch.object(publisher, 'push'):
            settled = self.settle()
        self.assertEqual(settled['tooling_changes'], changes)
        with closing(staging.connect(f.db)) as db:
            recorded = json.loads(db.execute("SELECT payload FROM history WHERE kind='batch-settled'").fetchone()[0])
        self.assertEqual(recorded['tooling_changes'], changes)

    def test_missing_receipt_and_moved_remote_do_not_settle(self):
        f = self.f
        with self.assertRaisesRegex(ValueError, 'durable verified'):
            self.settle()
        f.publish()
        # A later owner on top of the delivery leaves it on main (PublicationTests settles past it); a main
        # rewritten without it cannot settle.
        publisher.git(f.repo, 'checkout', '--detach', f.base)
        publisher.git(f.repo, 'commit', '--allow-empty', '-m', 'Rewritten main')
        publisher.git(f.repo, 'push', '--force', 'origin', 'HEAD:refs/heads/main')
        with self.assertRaisesRegex(ValueError, 'delivered commit on the observed main'):
            self.settle()
        with closing(staging.connect(f.db)) as db:
            self.assertEqual(staging.config(db)['base'], f.base)
            self.assertEqual(db.execute('SELECT status FROM packets').fetchone()[0], 'consolidating')

    def test_pending_assignment_keeps_original_base_and_candidate_scope(self):
        f = self.f
        pending = f.fixture.fixture.job('pending', 2)
        staging.admit(f.db, pending)
        f.publish()
        self.settle()
        with closing(staging.connect(f.db)) as db:
            row = db.execute('SELECT * FROM packets WHERE id=?', (pending['job_id'],)).fetchone()
            self.assertEqual(json.loads(row['job']), pending)
            self.assertEqual(row['digest'], staging.digest(pending))
        # Validate and freeze an old-base candidate after admission base moves.
        f.fixture.fixture.candidate(pending, 'old base retained work\n')
        batch = staging.freeze(f.db, [pending['job_id']], f.target, f.root / 'pending-consolidation')
        with closing(staging.connect(f.db)) as db:
            manifest = json.loads(db.execute('SELECT manifest FROM batches WHERE id=?', (batch,)).fetchone()[0])
        self.assertEqual(manifest['base'], f.base)
        self.assertEqual(manifest['target'], f.target)

    def test_released_state_without_settlement_receipt_is_not_acceptance(self):
        f = self.f
        with closing(staging.connect(f.db)) as db, db:
            db.execute("UPDATE packets SET status='released'")
            db.execute("UPDATE batches SET status='settled'")
            db.execute('DELETE FROM reservations')
        with self.assertRaisesRegex(ValueError, 'settlement history'):
            handoff.proof(f.db, f.batch, f.repo, f.base)

    def test_missing_staging_completion_cannot_release_capacity(self):
        f = self.f
        f.publish()
        with closing(staging.connect(f.db)) as db, db:
            db.execute("DELETE FROM history WHERE kind='publication-completed'")
        with self.assertRaisesRegex(ValueError, 'staging publication completion'):
            self.settle()
        with closing(staging.connect(f.db)) as db:
            self.assertEqual(staging.config(db)['base'], f.base)
            self.assertEqual(db.execute('SELECT status FROM packets').fetchone()[0], 'consolidating')
            self.assertTrue(db.execute('SELECT 1 FROM reservations').fetchone())

    def test_corrupt_settlement_and_missing_legacy_completion_fail_closed(self):
        f = self.f
        f.publish()
        self.settle()
        with closing(staging.connect(f.db)) as db, db:
            saved = json.loads(db.execute("SELECT payload FROM history WHERE kind='batch-settled'").fetchone()[0])
            saved['next_base'] = f.base
            db.execute("UPDATE history SET payload=? WHERE kind='batch-settled'", (json.dumps(saved),))
        with self.assertRaisesRegex(ValueError, 'exact handoff'):
            handoff.proof(f.db, f.batch, f.repo, f.base)
        saved['next_base'] = f.target
        with closing(staging.connect(f.db)) as db, db:
            db.execute("UPDATE history SET payload=? WHERE kind='batch-settled'", (json.dumps(saved),))
        with closing(publication.store.connect(f.legacy)) as db, db:
            db.execute("UPDATE events SET event_type='missing-completion' WHERE event_type='publication-completed'")
        with self.assertRaisesRegex(ValueError, 'durable publication'):
            handoff.proof(f.db, f.batch, f.repo, f.base)


if __name__ == '__main__':
    unittest.main()
