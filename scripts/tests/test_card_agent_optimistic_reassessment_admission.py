from contextlib import closing
from functools import lru_cache
import copy
import json
import unittest
from unittest.mock import patch

import card_agent_fleet_resources as fleet
import card_agent_optimistic as staging
import card_agent_optimistic_reassessment_admission as admission
import card_agent_optimistic_transfer as transfer
import card_agent_store as store
import test_card_agent_optimistic_reassessment_transport as fixtures


class AdmissionTests(unittest.TestCase):
    refresh = fixtures.TransportTests.refresh
    register = fixtures.TransportTests.register
    payload = fixtures.TransportTests.payload
    proof = fixtures.TransportTests.proof
    finish = fixtures.TransportTests.finish

    def result(self, plan):
        value = fixtures.TransportTests.result(self, plan)
        if 'foundation' not in self._testMethodName:
            return value
        entry = value['proposals'][0]
        job = entry['assignment']
        job.update(job_kind='typed-foundation', route='B', delivery_scope='engine-local')
        job['claims']['semantic'] = ['compiler.example']
        job['claims']['serialized_boundaries'] = ['semantic-hash']
        job['path_grant']['exact'].append('crates/vizier-content-magic-compiler/src/example.rs')
        job['evidence'].update(compiler_tests=['vizier-content-magic-compiler::tests::example'],
            roundtrip_tests=['vizier-content-magic-compiler::tests::roundtrip'],
            foundation_cases=['foundation.reassessment.example'], runtime_tests=['vizier-core::tests::example'])
        entry['risk'].update(kind='shared-foundation', hazards=['shared-foundation'],
                             owners=['crates/vizier-content-magic-compiler/src/example.rs'])
        entry['compatibility'] = {'strategy': 'unchanged', 'boundaries': ['semantic-hash'],
            'reason': 'Preserve pinned hashes', 'tests': {k: ['vizier-core::tests::example']
                for k in ('hash', 'checkpoint', 'replay', 'compatibility')}}
        return value

    def setUp(self):
        # Immutable fixture git objects can share read results within one test.
        import card_agent_semantic_gate as gate
        cached = patch.object(gate, 'git', lru_cache(maxsize=None)(gate.git))
        cached.start()
        self.addCleanup(cached.stop)
        fixtures.TransportTests.setUp(self)
        self.start = fixtures.TransportTests.prepare(self)
        self.register(self.start)
        self.finish(self.start)
        self.decision = {'plan_digest': self.original['plan_digest'], 'decision': 'handoff-investigation',
            'authority': 'authority', 'approved_by': 'operator', 'reason': 'fresh exact grants, retained old spend',
            'max_editor_attempts': 2}

    def prepare(self):
        return admission.prepare(self.legacy, self.database, self.owner, self.start['attempt'], self.decision)

    def test_admit_exact_authenticated_single_packet_and_preserve_history(self):
        with closing(admission.intake.readonly(self.legacy)) as db:
            old = transfer.lineage(db, self.original['selection']['lineage_jobs'], self.original['selection']['oracle_ids'])
            events = admission.transport.events(db, self.owner)
        value = self.prepare()
        self.assertEqual(len(value['jobs']), 1)
        self.assertEqual(transfer.apply(self.database, value)['status'], 'admitted')
        self.assertEqual(transfer.apply(self.database, value)['status'], 'already-admitted')
        with closing(admission.intake.readonly(self.legacy)) as db:
            self.assertEqual(old, transfer.lineage(db, self.original['selection']['lineage_jobs'], self.original['selection']['oracle_ids']))
            self.assertEqual(events, admission.transport.events(db, self.owner))
            admission.cutover.require(db, transfer.reservation(value))
        with closing(staging.connect(self.database)) as db:
            job = value['jobs'][0]
            self.assertEqual(transfer.editor_limit(db, job['job_id'], 3), 2)
        changed = copy.deepcopy(value)
        changed['disposition']['max_editor_attempts'] = 3
        changed['manifest_digest'] = transfer.manifest_digest(changed)
        with self.assertRaisesRegex(ValueError, 'different exact intent'):
            transfer.apply(self.database, changed)

    def test_content_only_forged_or_unreleased_receipt_rejected(self):
        for kind in ('registered', 'finished', 'resource-released'):
            with self.subTest(kind=kind), closing(store.connect(self.legacy)) as db:
                db.execute('BEGIN IMMEDIATE')
                row = db.execute('SELECT * FROM events WHERE entity_type=? AND entity_id=? AND event_type=?',
                    (admission.transport.ENTITY, self.owner, kind)).fetchone()
                db.execute("UPDATE events SET event_type='hidden-for-test' WHERE id=?", (row['id'],))
                db.commit()
                try:
                    with self.assertRaisesRegex(ValueError, 'authenticated accepted and released'):
                        self.prepare()
                finally:
                    db.execute('UPDATE events SET event_type=? WHERE id=?', (kind, row['id']))
                    db.commit()
        with closing(store.connect(self.legacy)) as db, db:
            db.execute("UPDATE events SET event_type='hidden-for-test' WHERE entity_type=? AND event_type='released'", (fleet.ENTITY,))
        with self.assertRaisesRegex(ValueError, 'release lost'):
            self.prepare()

    def test_changed_target_or_new_grants_cannot_relabel_accepted_receipt(self):
        value = self.prepare()
        changed = copy.deepcopy(value)
        changed['jobs'][0]['path_grant']['exact'].append('forbidden.rs')
        changed['manifest_digest'] = transfer.manifest_digest(changed)
        with self.assertRaisesRegex(ValueError, 'generation or retained history changed'):
            transfer.apply(self.database, changed)
        with closing(staging.connect(self.database)) as db, db:
            db.execute('UPDATE staging_config SET base=?', ('f' * 40,))
        with self.assertRaises(ValueError):
            transfer.apply(self.database, value)

    def test_crash_after_intent_replays_without_reset_or_regeneration(self):
        value = self.prepare()
        with patch.object(staging, 'admit_in_transaction', side_effect=RuntimeError('crash')):
            with self.assertRaises(RuntimeError):
                transfer.apply(self.database, value)
        with patch.object(admission, 'regenerate', side_effect=AssertionError('spent intent is immutable')):
            self.assertEqual(transfer.apply(self.database, value)['status'], 'admitted')
        with closing(admission.intake.readonly(self.legacy)) as db:
            self.assertEqual(len([r for r in admission.transport.events(db, self.owner) if r['kind'] == 'started']), 1)

    def test_crash_after_staging_commit_repairs_legacy_completion_only(self):
        value = self.prepare()
        original = store.record_event
        def record(db, entity, identity, kind, payload):
            if kind == transfer.COMPLETED:
                raise RuntimeError('lost legacy completion')
            return original(db, entity, identity, kind, payload)
        with patch.object(store, 'record_event', side_effect=record):
            with self.assertRaises(RuntimeError):
                transfer.apply(self.database, value)
        with patch.object(staging, 'admit_in_transaction', side_effect=AssertionError('no duplicate packet')):
            self.assertEqual(transfer.apply(self.database, value)['status'], 'already-admitted')

    def test_serialized_ownership_checks_both_ledgers_without_inherited_grant(self):
        jobs = copy.deepcopy(self.prepare()['jobs'])
        jobs[0]['claims']['serialized_boundaries'] = ['content-schema']
        with closing(store.connect(self.legacy)) as db, closing(staging.connect(self.database)) as target:
            admission.require_available(db, target, jobs, self.original['selection']['lineage_jobs'])
            db.execute("INSERT INTO owner_reservations VALUES('serialization:content-schema','foreign','retained',NULL,'old','old')")
            with self.assertRaisesRegex(ValueError, 'legacy reservation'):
                admission.require_available(db, target, jobs, self.original['selection']['lineage_jobs'])
            db.rollback()
            target.execute('INSERT INTO packets VALUES(?,?,?,\'queued\',NULL,NULL)', ('foreign', '{}', 'digest'))
            target.execute("INSERT INTO reservations VALUES('serialization:content-schema','foreign')")
            with self.assertRaisesRegex(ValueError, 'staging owner'):
                admission.require_available(db, target, jobs, self.original['selection']['lineage_jobs'])
            target.rollback()

    def test_invalid_budget_and_changed_receipt_fail_closed(self):
        for budget in (0, 4, True):
            self.decision['max_editor_attempts'] = budget
            with self.assertRaises(ValueError):
                self.prepare()
        self.decision['max_editor_attempts'] = 1
        with closing(store.connect(self.legacy)) as db, db:
            row = db.execute("SELECT id,payload_json FROM events WHERE entity_type=? AND event_type='finished'", (admission.transport.ENTITY,)).fetchone()
            value = json.loads(row['payload_json'])
            value['payload']['receipt']['tree'] = 'f' * 40
            db.execute('UPDATE events SET payload_json=? WHERE id=?', (json.dumps(value), row['id']))
        with self.assertRaises(ValueError):
            self.prepare()

    def test_foundation_exact_fence_is_retained_in_both_ledgers(self):
        value = self.prepare()
        self.assertEqual(value['jobs'][0]['execution_profile'], 'astra-implement')
        self.assertEqual(transfer.apply(self.database, value)['status'], 'admitted')
        key = 'serialization:semantic-hash'
        with closing(admission.intake.readonly(self.legacy)) as db:
            self.assertEqual(db.execute('SELECT owner FROM owner_reservations WHERE claim_key=?', (key,)).fetchone()[0], self.owner)
            admission.cutover.require(db, transfer.reservation(value))
        # Staging keeps only card ownership; the legacy fence still guards lanes.
        with closing(staging.connect(self.database)) as target:
            self.assertIsNone(target.execute('SELECT packet FROM reservations WHERE key=?', (key,)).fetchone())
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('UPDATE owner_reservations SET owner=? WHERE claim_key=?', ('foreign', key))
        with closing(admission.intake.readonly(self.legacy)) as db:
            with self.assertRaisesRegex(ValueError, 'exclusive reservation changed'):
                admission.cutover.require(db, transfer.reservation(value))

    def test_foundation_foreign_legacy_claim_before_intent_is_not_transferred(self):
        value = self.prepare()
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('INSERT INTO claims VALUES(?,?,?)', ('serialization:semantic-hash', self.jobs[1]['job_id'], 'old'))
        with self.assertRaisesRegex(ValueError, 'foreign legacy claim'):
            transfer.apply(self.database, value)
        with closing(admission.intake.readonly(self.legacy)) as db:
            self.assertIsNone(transfer.pending(db, self.owner))

    def test_foundation_staging_race_before_intent_is_rejected(self):
        value = self.prepare()
        with closing(staging.connect(self.database)) as db, db:
            db.execute("INSERT INTO packets VALUES('foreign','{}','digest','queued',NULL,NULL)")
            db.execute("INSERT INTO reservations VALUES('serialization:semantic-hash','foreign')")
        with self.assertRaisesRegex(ValueError, 'staging owner'):
            transfer.apply(self.database, value)
        with closing(admission.intake.readonly(self.legacy)) as db:
            self.assertIsNone(transfer.pending(db, self.owner))

    def test_foundation_shared_key_split_batch_cannot_admit_or_release(self):
        value = self.prepare()
        peer = copy.deepcopy(value['jobs'][0])
        peer['job_id'] += '-peer'
        value['jobs'].append(peer)
        value['manifest_digest'] = transfer.manifest_digest(value)
        with self.assertRaisesRegex(ValueError, 'one packet owner'):
            transfer.reservation(value)
        with closing(staging.connect(self.database)) as target:
            with self.assertRaisesRegex(ValueError, 'one packet owner'):
                admission.release_record(target, value, {'packets': [peer['job_id']]})

    def settled_fixture(self, value):
        import card_agent_optimistic_publication as publication
        binding = {'database': str(self.database.resolve()), 'proof': {'batch_id': 'delivered',
            'delivery_commit': self.base, 'handoff': {'candidate_lineage': [{'job_id': j['job_id']} for j in value['jobs']]}}}
        descriptor = {'sha256': 'a' * 64}
        settled = {'batch': 'delivered', 'packets': [j['job_id'] for j in value['jobs']],
                   'binding': binding, 'publication': descriptor, 'next_base': self.base, 'ledger': str(self.root)}
        # The existing publication verifier is independently covered by real local Git
        # transport tests; these tests inject only its exact successful output.
        proof = patch.object(publication, 'verify_bound_receipt',
            side_effect=lambda b, l: {'binding': binding} if b == binding and l == str(self.root) else None)
        paths = patch.object(publication.publisher, 'paths', return_value=(None, self.root/'receipt.json'))
        describe = patch.object(publication.reports, 'describe', return_value=descriptor)
        for mocked in (proof, paths, describe):
            mocked.start()
            self.addCleanup(mocked.stop)
        return settled

    def test_foundation_release_only_after_exact_settlement_and_replay(self):
        value = self.prepare()
        transfer.apply(self.database, value)
        settled = self.settled_fixture(value)
        with closing(store.connect(self.legacy)) as db, closing(staging.connect(self.database)) as target:
            db.execute('BEGIN IMMEDIATE')
            target.execute('BEGIN IMMEDIATE')
            with self.assertRaisesRegex(ValueError, 'exact settled batch'):
                admission.release_settled(db, target, settled)
            target.execute("INSERT INTO batches(id,status,manifest,worktree) VALUES('delivered','settled',?,'retained')",
                           (json.dumps({'packets': [{'job': j} for j in value['jobs']]}),))
            staging.record(target, 'batch-settled', settled)
            key = 'serialization:semantic-hash'
            db.execute('UPDATE owner_reservations SET owner=? WHERE claim_key=?', ('foreign', key))
            with self.assertRaisesRegex(ValueError, 'exclusive reservation changed'):
                admission.release_settled(db, target, settled)
            db.execute('UPDATE owner_reservations SET owner=? WHERE claim_key=?', (self.owner, key))
            admission.release_settled(db, target, settled)
            self.assertIsNone(db.execute('SELECT * FROM owner_reservations WHERE claim_key=?', (key,)).fetchone())
            self.assertEqual(db.execute('SELECT COUNT(*) FROM owner_reservations').fetchone()[0], len(value['jobs'][0]['cards']))
            target.commit()
            db.commit()
            db.execute('BEGIN IMMEDIATE')
            target.execute('BEGIN IMMEDIATE')
            admission.release_settled(db, target, settled)
            admission.cutover.require(db, transfer.reservation(value))
            self.assertEqual(db.execute('SELECT COUNT(*) FROM events WHERE event_type=?', (admission.RELEASED,)).fetchone()[0], 1)
            db.rollback()
            target.rollback()

    def test_foundation_release_gap_retains_owner_until_replayed(self):
        value = self.prepare()
        transfer.apply(self.database, value)
        settled = self.settled_fixture(value)
        with closing(store.connect(self.legacy)) as db, closing(staging.connect(self.database)) as target:
            db.execute('BEGIN IMMEDIATE')
            target.execute('BEGIN IMMEDIATE')
            target.execute("INSERT INTO batches(id,status,manifest,worktree) VALUES('delivered','settled',?,'retained')",
                           (json.dumps({'packets': [{'job': j} for j in value['jobs']]}),))
            staging.record(target, 'batch-settled', settled)
            admission.release_settled(db, target, settled)
            target.commit()
            db.rollback()  # Lost final legacy commit: exact reservation remains.
            self.assertIsNotNone(db.execute("SELECT * FROM owner_reservations WHERE claim_key='serialization:semantic-hash'").fetchone())
            db.execute('BEGIN IMMEDIATE')
            target.execute('BEGIN IMMEDIATE')
            admission.release_settled(db, target, settled)
            db.commit()
            target.commit()


if __name__ == '__main__':
    unittest.main()
