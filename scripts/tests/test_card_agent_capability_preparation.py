"""Fresh proof routing over immutable catalogs and live coordinator fences."""
from contextlib import closing
import copy
import json
import os
import sqlite3
import unittest
from unittest.mock import patch

import card_agent_capability_preparation as preparation
import card_agent_optimistic as staging
import card_agent_optimistic_capability as capability
import card_agent_optimistic_intake as intake
import card_agent_store as store
import test_card_agent_optimistic_capability as fixtures


class PreparedRoutingTests(unittest.TestCase):
    setUp = fixtures.CapabilityPlanTests.setUp
    plan = fixtures.CapabilityPlanTests.plan
    packets = fixtures.CapabilityPlanTests.packets

    def no_reservation(self):
        self.assertEqual(self.packets(), {})
        with closing(intake.readonly(self.legacy)) as db:
            self.assertEqual(db.execute('SELECT COUNT(*) FROM owner_reservations').fetchone()[0], 0)

    def test_cached_catalog_does_not_cache_proof_or_completed_receipts_require_it(self):
        with patch.dict(intake._POOLS, clear=True), patch.object(
                intake.packets.sources, 'catalog_sources', wraps=intake.packets.sources.catalog_sources) as read:
            first = self.plan()
            self.assertEqual(self.plan(), first)
            self.assertEqual(intake.apply(self.database, first)['status'], 'admitted')
            self.assertEqual(read.call_count, 1)
            self.assertEqual(self.proof.call_count, 3)
            self.proof.side_effect = AssertionError('completed admission must use retained receipts')
            self.assertEqual(intake.apply(self.database, first)['status'], 'already-admitted')
            cached = next(iter(intake._POOLS.values()))
            self.assertEqual(len(cached), 4)
            self.assertNotIn('class_candidates', cached[0])
            self.assertIn('sources', cached[1]['TST'])

    def test_staging_completion_recovers_without_new_proof(self):
        planned = self.plan()
        original = store.record_event

        def record(db, entity, owner, kind, payload):
            if kind == intake.COMPLETED:
                raise RuntimeError('crash after staging commit')
            return original(db, entity, owner, kind, payload)

        with patch.object(store, 'record_event', side_effect=record):
            with self.assertRaisesRegex(RuntimeError, 'after staging commit'):
                intake.apply(self.database, planned)
        self.assertEqual(len(self.packets()), 2)
        self.proof.side_effect = AssertionError('staging completion retains the accepted decision')
        self.assertEqual(intake.apply(self.database, planned)['status'], 'already-admitted')

    def test_changed_proof_rejects_plan_before_spending_approval(self):
        self.proof.side_effect = lambda repo, base, rows: {c['oracle_id']: c['name'] == 'Card 1' for c in rows}
        planned = self.plan()
        self.assertEqual(len(planned['inputs']['class_candidates']['TST']), 1)
        self.proof.side_effect = fixtures.no_class_proof
        with self.assertRaisesRegex(ValueError, 'source snapshot/catalog/base changed'):
            intake.apply(self.database, planned)
        self.no_reservation()

    def test_proof_runs_with_both_coordinators_writable_in_plan_and_apply(self):
        commits = []

        def proof(repo, base, rows):
            self.assertEqual(base, self.base)
            for path in (self.database, self.legacy):
                with closing(sqlite3.connect(path, timeout=0)) as db:
                    db.execute('BEGIN IMMEDIATE')
                    db.execute('CREATE TABLE IF NOT EXISTS proof_writer_probe (value TEXT)')
                    db.commit()
                commits.append(path)
            return fixtures.no_class_proof(repo, base, rows)

        self.proof.side_effect = proof
        self.assertEqual(intake.apply(self.database, self.plan())['status'], 'admitted')
        self.assertEqual(commits, [self.database, self.legacy] * 2)

    def test_snapshot_same_size_and_mtime_mutation_during_proof_rejects(self):
        def proof(repo, base, rows):
            stat = self.snapshot.stat()
            content = self.snapshot.read_bytes()
            self.snapshot.write_bytes(bytes([content[0] ^ 1]) + content[1:])
            os.utime(self.snapshot, ns=(stat.st_atime_ns, stat.st_mtime_ns))
            return fixtures.no_class_proof(repo, base, rows)

        self.proof.side_effect = proof
        with self.assertRaisesRegex(ValueError, 'source or exclusions changed'):
            self.plan()
        self.no_reservation()

    def test_new_operation_rejects_replaced_snapshot_despite_warm_cache(self):
        self.plan()
        stat = self.snapshot.stat()
        content = self.snapshot.read_bytes()
        self.snapshot.write_bytes(bytes([content[0] ^ 1]) + content[1:])
        os.utime(self.snapshot, ns=(stat.st_atime_ns, stat.st_mtime_ns))
        with self.assertRaisesRegex(ValueError, 'exact pin'):
            self.plan()
        self.assertEqual(self.proof.call_count, 1)

    def test_staging_change_during_proof_rejects_without_replanning_under_lock(self):
        planned = self.plan()
        other = copy.deepcopy(planned['inputs']['jobs'][0])
        other['job_id'] = 'another-cohort'

        def proof(repo, base, rows):
            with closing(staging.connect(self.database)) as db, db:
                db.execute("INSERT INTO packets VALUES(?,?,'digest','queued',NULL,NULL)",
                           (other['job_id'], json.dumps(other)))
            return fixtures.no_class_proof(repo, base, rows)

        self.proof.side_effect = proof
        with self.assertRaisesRegex(ValueError, 'source or exclusions changed'):
            self.plan()
        self.assertEqual(self.proof.call_count, 2)
        self.assertEqual(set(self.packets()), {'another-cohort'})

    def test_legacy_exclusion_change_during_proof_rejects(self):
        def proof(repo, base, rows):
            with closing(store.connect(self.legacy)) as db, db:
                db.execute("UPDATE card_identities SET implementation_status='verified' WHERE oracle_id=?",
                           (rows[0]['oracle_id'],))
            return fixtures.no_class_proof(repo, base, rows)

        self.proof.side_effect = proof
        with self.assertRaisesRegex(ValueError, 'source or exclusions changed'):
            self.plan()
        self.no_reservation()

    def test_base_change_during_proof_rejects(self):
        def proof(repo, base, rows):
            with closing(staging.connect(self.database)) as db, db:
                db.execute('UPDATE staging_config SET base=?', ('a' * 40,))
            return fixtures.no_class_proof(repo, base, rows)

        self.proof.side_effect = proof
        with self.assertRaisesRegex(ValueError, 'base changed'):
            self.plan()
        self.no_reservation()

    def test_paused_boundary_rejects_before_expensive_proof(self):
        planned = self.plan()
        self.proof.reset_mock()
        self.proof.side_effect = AssertionError('paused intake must not run proof')
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE staging_config SET paused=1')
        for operation in (self.plan, lambda: intake.apply(self.database, planned)):
            with self.assertRaisesRegex(ValueError, 'paused'):
                operation()
        self.proof.assert_not_called()
        self.no_reservation()

    def test_capacity_change_during_proof_rejects_before_reservation(self):
        planned = self.plan()

        def proof(repo, base, rows):
            with closing(staging.connect(self.database)) as db, db:
                db.execute('UPDATE staging_config SET capacity=1')
            return fixtures.no_class_proof(repo, base, rows)

        self.proof.side_effect = proof
        with self.assertRaisesRegex(ValueError, 'boundary changed'):
            intake.apply(self.database, planned)
        self.no_reservation()

    def test_exclusions_are_rechecked_after_fence_commit_and_lock_reacquisition(self):
        planned = self.plan()
        actual, calls = intake.require_room, []
        other = {'job_id': 'concurrent-cohort', 'cards': [
            {'oracle_id': '30000000-0000-4000-8000-000000000006'}]}

        def room(db, jobs):
            calls.append(True)
            if len(calls) == 3:  # first check, selection check, then reacquired transaction
                db.execute("INSERT INTO packets VALUES(?,?,'digest','queued',NULL,NULL)",
                           (other['job_id'], json.dumps(other)))
            return actual(db, jobs)

        with patch.object(intake, 'require_room', side_effect=room):
            with self.assertRaisesRegex(ValueError, 'source or exclusions changed'):
                intake.apply(self.database, planned)
        self.assertEqual(len(calls), 3)
        self.assertEqual(self.packets(), {})  # The rejected staging transaction rolled back.
        with closing(intake.readonly(self.legacy)) as db:
            self.assertIsNotNone(intake.prior(db, self.owner, intake.INTENDED))
            self.assertIsNone(intake.prior(db, self.owner, intake.COMPLETED))
        self.assertEqual(intake.apply(self.database, planned)['status'], 'admitted')

    def test_all_class_consumers_use_normal_bounded_reservations(self):
        with closing(store.connect(self.legacy)) as db, db:
            db.execute("UPDATE card_identities SET implementation_status='verified' WHERE name IN ('Card 7','Card 8')")
        self.proof.side_effect = lambda repo, base, rows: {card['oracle_id']: True for card in rows}
        plan = self.plan()
        self.assertEqual(len(plan['inputs']['class_candidates']['TST']), 6)
        # One class packet holds all six: the old four-card cap is gone (card_agent_class_assignment.fits).
        self.assertEqual([len(job['cards']) for job in plan['inputs']['jobs']], [6])
        self.assertTrue(all('template_generation' in job for job in plan['inputs']['jobs']))
        self.no_reservation()
        self.assertEqual(intake.apply(self.database, plan)['status'], 'admitted')
        with closing(intake.readonly(self.legacy)) as db:
            self.assertEqual(db.execute('SELECT COUNT(*) FROM owner_reservations').fetchone()[0], 6)
        with closing(intake.readonly(self.database)) as db:
            self.assertEqual(db.execute('SELECT COUNT(*) FROM reservations').fetchone()[0], 6)
        self.proof.side_effect = AssertionError('completed admission retains its receipt')
        self.assertEqual(intake.apply(self.database, plan)['status'], 'already-admitted')

    def test_a_campaign_tail_admits_a_class_packet_its_budget_can_hold(self):
        """With four cards left of a campaign's budget, six class cards must not wait for a six-card slot."""
        with closing(store.connect(self.legacy)) as db, db:
            db.execute("UPDATE card_identities SET implementation_status='verified' WHERE name IN ('Card 7','Card 8')")
        self.proof.side_effect = lambda repo, base, rows: {card['oracle_id']: True for card in rows}
        self.approval = {**self.approval, 'max_cards': 4}
        plan = self.plan()
        self.assertEqual([len(job['cards']) for job in plan['inputs']['jobs']], [4])
        self.assertEqual(intake.apply(self.database, plan)['status'], 'admitted')
        with closing(intake.readonly(self.database)) as db:
            self.assertEqual(db.execute('SELECT COUNT(*) FROM reservations').fetchone()[0], 4)

    def test_accepted_policy_supplies_groups_without_running_checkout_policy(self):
        path = self.repo / 'policy/proven-features.json'
        path.write_text(json.dumps({'schema': 2, 'features': [{
            'name': 'accepted-trigger', 'description': 'the accepted triggered behavior',
            'text_patterns': ['Whenever this creature'], 'proof': ['some.reference']}]}))
        staging.git(self.repo, 'add', 'policy/proven-features.json')
        staging.git(self.repo, 'commit', '-qm', 'Accepted discovery policy')
        self.base = staging.git(self.repo, 'rev-parse', 'HEAD')
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE staging_config SET base=?', (self.base,))
        accepted_hash = store.sha256(path)
        path.write_text('dirty coordinator policy must not supply accepted groups')
        with patch.object(capability.proven_features, 'features', side_effect=AssertionError('ambient policy')):
            planned = self.plan()
            trigger = next(job for job in planned['inputs']['jobs'] if 'Card 7' in {c['name'] for c in job['cards']})
            self.assertIn('the accepted triggered behavior', trigger['contract_spec'])
            self.assertEqual(planned['inputs']['class_candidates'], {})
            self.assertEqual(planned['inputs']['feature_policy_sha256'], accepted_hash)

    def test_audited_consumer_without_a_candidate_row_stays_in_review(self):
        path = self.repo / 'fixtures/cards/sets/TST/candidates.jsonl'
        rows = [json.loads(line) for line in path.read_text().splitlines()]
        path.write_text(''.join(json.dumps(card) + '\n' for card in rows if card['name'] != 'Card 7'))
        staging.git(self.repo, 'add', str(path.relative_to(self.repo)))
        staging.git(self.repo, 'commit', '-qm', 'Retain audited membership outside candidate sources')
        self.base = staging.git(self.repo, 'rev-parse', 'HEAD')
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE staging_config SET base=?', (self.base,))
        planned = self.plan()
        self.assertIn('Card 7', {card['name'] for job in planned['inputs']['jobs'] for card in job['cards']})
        requested = self.proof.call_args.args[2]
        self.assertNotIn('Card 7', {card['name'] for card in requested})
        self.assertEqual(intake.apply(self.database, planned)['status'], 'admitted')


class RetainedDenialTests(unittest.TestCase):
    """The driver's campaign plans every tick; a denial it retains must never become an admission."""

    setUp = fixtures.CapabilityPlanTests.setUp
    plan = fixtures.CapabilityPlanTests.plan

    def retaining_plan(self):
        return intake.plan(self.database, self.legacy, self.repo, self.snapshot, base=self.base,
                           owner=self.owner, approval=self.approval, planner='capability', retain_denials=True)

    def test_a_retained_denial_skips_proof_until_it_expires(self):
        clock = [1000.0]
        with patch.object(preparation, '_now', side_effect=lambda: clock[0]):
            self.assertEqual(self.retaining_plan()['inputs']['class_candidates'], {})
            self.assertEqual(self.proof.call_count, 1)
            self.proof.side_effect = lambda repo, base, rows: {c['oracle_id']: c['name'] == 'Card 1' for c in rows}
            # Proof at one base is deterministic; only an expiring denial is retried.
            self.assertEqual(self.retaining_plan()['inputs']['class_candidates'], {})
            self.assertEqual(self.proof.call_count, 1)
            # An operation that does not ask for retention still proves every candidate.
            self.assertEqual(len(self.plan()['inputs']['class_candidates']['TST']), 1)
            self.assertEqual(self.proof.call_count, 2)
            clock[0] += preparation.DENIAL_SECONDS
            self.assertEqual(len(self.retaining_plan()['inputs']['class_candidates']['TST']), 1)
            self.assertEqual(self.proof.call_count, 3)

    def test_an_admission_is_proved_by_every_retaining_operation(self):
        self.proof.side_effect = lambda repo, base, rows: {c['oracle_id']: c['name'] == 'Card 1' for c in rows}
        planned = self.retaining_plan()
        self.assertEqual(len(planned['inputs']['class_candidates']['TST']), 1)
        self.assertEqual(intake.apply(self.database, planned, retain_denials=True)['status'], 'admitted')
        proved = [sorted(card['name'] for card in call.args[2]) for call in self.proof.call_args_list]
        self.assertGreater(len(proved[0]), 1)
        self.assertEqual(proved[1:], [['Card 1']])   # apply proves the admission again, not the denials

    def test_a_plan_without_class_admission_runs_no_proof_and_keeps_candidates_in_model_packets(self):
        self.proof.side_effect = AssertionError('class admission is off')
        planned = intake.plan(self.database, self.legacy, self.repo, self.snapshot, base=self.base,
                              owner=self.owner, approval=self.approval, planner='capability',
                              retain_denials=True, class_admission=False)
        self.assertIs(planned['class_admission'], False)
        self.assertEqual(planned['inputs']['class_candidates'], {})
        self.assertFalse(any('template_generation' in job for job in planned['inputs']['jobs']))
        # Apply proves exactly as the plan did, so it runs no proof either.
        self.assertEqual(intake.apply(self.database, planned, retain_denials=True)['status'], 'admitted')
        self.proof.assert_not_called()

    def test_a_manifest_records_class_admission_only_as_skipped(self):
        planned = self.plan()
        self.assertNotIn('class_admission', planned)
        for invalid in (True, 'no'):
            with self.subTest(invalid=invalid), self.assertRaisesRegex(ValueError, 'class admission'):
                intake.apply(self.database, {**planned, 'class_admission': invalid})
        self.assertEqual(fixtures.CapabilityPlanTests.packets(self), {})

    def test_a_denial_is_keyed_by_base_policy_and_exact_card_row(self):
        card = {'oracle_id': 'x', 'set': 'TST', 'name': 'A'}
        key = preparation._denial(self.repo, 'a' * 40, b'{}', card)
        self.assertNotEqual(key, preparation._denial(self.repo, 'b' * 40, b'{}', card))
        self.assertNotEqual(key, preparation._denial(self.repo, 'a' * 40, b'{"schema":2}', card))
        self.assertNotEqual(key, preparation._denial(self.repo, 'a' * 40, b'{}', {**card, 'name': 'B'}))
        self.assertEqual(key, preparation._denial(self.repo, 'a' * 40, b'{}', dict(reversed(card.items()))))

    def test_retained_denials_stay_bounded(self):
        with patch.object(preparation, 'DENIAL_ENTRIES', 3):
            for number in range(5):
                preparation._deny(('card', number), float(number))
            self.assertEqual(sorted(preparation._DENIED), [('card', 2), ('card', 3), ('card', 4)])
            preparation._deny(('card', 5), float(10 + preparation.DENIAL_SECONDS))   # every older entry expired
            self.assertEqual(sorted(preparation._DENIED), [('card', 5)])


class BatchingTests(unittest.TestCase):
    def frame(self, code, ids):
        return {'candidate_ids': ids, 'excluded': [],
                'audited': {oid: {'status': 'parsed'} for oid in ids},
                'sources': {oid: {'set': code, 'oracle_id': oid} for oid in ids}}

    def test_every_printing_of_every_set_shares_one_request(self):
        frames = {'LEG': self.frame('LEG', ['a', 'b']), 'ICE': self.frame('ICE', ['b', 'c'])}
        batches = preparation.batches(frames)
        self.assertEqual([[(c['set'], c['oracle_id']) for c in rows] for rows in batches],
                         [[('LEG', 'a'), ('LEG', 'b'), ('ICE', 'b'), ('ICE', 'c')]])
        with patch.object(preparation.admission, 'MAX_CARDS', 3):
            self.assertEqual([len(rows) for rows in preparation.batches(frames)], [3, 1])

    def test_excluded_unsupported_and_non_candidate_rows_do_not_request_proof(self):
        frame = self.frame('LEG', ['a', 'b', 'c'])
        frame['excluded'] = ['a']
        frame['audited']['b']['status'] = 'unsupported'
        frame['sources']['d'] = {'set': 'LEG', 'oracle_id': 'd'}
        self.assertEqual(preparation.batches({'LEG': frame}), [[frame['sources']['c']]])
        frame['sources']['c']['set'] = 'ICE'
        with self.assertRaisesRegex(ValueError, 'another set'):
            preparation.batches({'LEG': frame})


if __name__ == '__main__':
    unittest.main()
