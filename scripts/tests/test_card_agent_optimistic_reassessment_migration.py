from contextlib import closing
import copy
import json
import unittest
from unittest.mock import patch

import card_agent_claim_ready as claim_ready
import card_agent_lane_claims as lane_claims
import card_agent_optimistic as staging
import card_agent_optimistic_reassessment_migration as migration
import card_agent_optimistic_transfer as transfer
import card_agent_store as store
import card_agent_workset_claim as workset_claim
import test_card_agent_optimistic_reassessment_admission as fixtures


class MigrationTests(unittest.TestCase):
    refresh = fixtures.AdmissionTests.refresh
    register = fixtures.AdmissionTests.register
    payload = fixtures.AdmissionTests.payload
    proof = fixtures.AdmissionTests.proof
    finish = fixtures.AdmissionTests.finish

    def result(self, plan):
        value = fixtures.AdmissionTests.result(self, plan)
        entry = value['proposals'][0]
        job = entry['assignment']
        job.update(job_kind='compiler-cluster', delivery_scope='engine-local')
        job['claims']['semantic'] = ['compiler.example']
        path = 'crates/vizier-content-magic-compiler/src/example.rs'
        job['path_grant']['exact'].append(path)
        job['evidence'].update(compiler_tests=['vizier-content-magic-compiler::tests::example'],
                               roundtrip_tests=['vizier-content-magic-compiler::tests::roundtrip'])
        entry['risk'].update(kind='bounded-compiler', owners=[path])
        return value

    def setUp(self):
        fixtures.AdmissionTests.setUp(self)
        self.foreign = self.jobs[1]['job_id']
        with closing(store.connect(self.legacy)) as db, db:
            db.execute("INSERT INTO pipeline_lanes(id,authority,base_commit,source_digests_json,generation,phase,created_at,updated_at) "
                       "VALUES('B','authority',?,'{}',4,'repairing','old','old')", (self.base,))
            db.execute("INSERT INTO lane_jobs VALUES(?,'B',1,'history','old')", (self.foreign,))
        self.key = self.add_overlap()
        self.next_pin = 'e' * 40

    def cross_executor(self):
        original = migration.reassessment.plan
        def current(*args, **kwargs):
            value = original(*args, **kwargs)
            value['workflow_commit'] = self.next_pin
            value['plan_digest'] = migration.reassessment.contract.checksum(value)
            return value
        return patch.object(migration.reassessment, 'plan', side_effect=current)

    def migration_plan(self):
        return migration.plan(self.legacy, self.database, self.owner, self.start['attempt'], self.decision)

    def manifest(self):
        value = self.migration_plan()
        return migration.prepare(value, {'plan_digest': value['plan_digest'], 'authority': 'authority',
            'approved_by': 'cutover operator', 'reason': 'retain provenance and approve exact historical path overlap'})

    def add_overlap(self):
        # A reusable compiler path not in the selected old job history can be
        # owned by a historical peer without changing the selected source scope.
        key = 'path:crates/vizier-content-magic-compiler/src/example.rs'
        with closing(store.connect(self.legacy)) as db, db:
            db.execute('INSERT OR IGNORE INTO claims VALUES(?,?,?)', (key, self.foreign, 'path'))
            row = json.loads(db.execute('SELECT job_json FROM jobs WHERE id=?', (self.foreign,)).fetchone()[0])
            if key.removeprefix('path:') not in row['path_grant']['exact']:
                row['path_grant']['exact'].append(key.removeprefix('path:'))
            db.execute('UPDATE jobs SET job_json=? WHERE id=?', (json.dumps(row), self.foreign))
        return key

    def test_cross_executor_preserves_receipt_and_exact_jobs(self):
        with closing(migration.intake.readonly(self.legacy)) as db:
            before = migration.admission.transport.events(db, self.owner)
        with self.cross_executor():
            with self.assertRaisesRegex(ValueError, 'plan changed'):
                fixtures.AdmissionTests.prepare(self)
            value = self.manifest()
            self.assertNotEqual(value['migration']['plan']['revalidation']['executor'], self.plan['workflow_commit'])
            self.assertEqual(value['jobs'], migration.admission.transport.status(self.legacy, self.owner)['attempts'][0]['terminal']['outcome']['jobs'])
            self.assertEqual(transfer.apply(self.database, value)['status'], 'admitted')
        with closing(migration.intake.readonly(self.legacy)) as db:
            self.assertEqual(before, migration.admission.transport.events(db, self.owner))

    def test_history_shape_and_reservations_fail_closed(self):
        key = self.add_overlap()
        with closing(store.connect(self.legacy)) as db, db:
            expected = migration.historical(db, key, self.foreign, 'authority')
            for query in ("UPDATE lane_jobs SET role='work'", "UPDATE lane_jobs SET generation=4",
                          "UPDATE jobs SET status='leased',worker='alive' WHERE id='" + self.foreign + "'"):
                db.execute('SAVEPOINT invalid')
                db.execute(query)
                with self.assertRaises(ValueError):
                    migration.historical(db, key, self.foreign, 'authority')
                db.execute('ROLLBACK TO invalid')
                db.execute('RELEASE invalid')
            self.assertEqual(migration.historical(db, key, self.foreign, 'authority'), expected)
            with self.assertRaises(ValueError):
                migration.historical(db, 'serialization:semantic-hash', self.foreign, 'authority')
            with self.assertRaises(ValueError):
                migration.historical(db, 'oracle:' + self.jobs[1]['cards'][0]['oracle_id'], self.foreign, 'authority')

    def test_changed_base_grants_and_profile_are_not_migration(self):
        with self.cross_executor():
            value = self.manifest()
            with closing(staging.connect(self.database)) as db, db:
                db.execute('UPDATE staging_config SET base=?', ('f' * 40,))
            with self.assertRaises(ValueError):
                transfer.apply(self.database, value)
            with closing(staging.connect(self.database)) as db, db:
                db.execute('UPDATE staging_config SET base=?', (self.base,))
            real = migration.reassessment.contract.proposals
            for field, changed in [('execution_profile', 'astra-implement'), ('contract_spec', 'changed grant rationale')]:
                def altered(*args, **kwargs):
                    jobs = copy.deepcopy(real(*args, **kwargs))
                    jobs[0][field] = changed
                    return jobs
                with patch.object(migration.reassessment.contract, 'proposals', side_effect=altered):
                    with self.assertRaisesRegex(ValueError, 'grants or execution profile'):
                        self.migration_plan()

    def test_both_commit_gaps_replay_without_new_receipt_or_budget(self):
        with self.cross_executor():
            value = self.manifest()
            with patch.object(staging, 'admit_in_transaction', side_effect=RuntimeError('first gap')):
                with self.assertRaises(RuntimeError):
                    transfer.apply(self.database, value)
            record = store.record_event
            def fail(db, entity, identity, kind, payload):
                if kind == transfer.COMPLETED:
                    raise RuntimeError('second gap')
                return record(db, entity, identity, kind, payload)
            with patch.object(store, 'record_event', side_effect=fail):
                with self.assertRaises(RuntimeError):
                    transfer.apply(self.database, value)
            self.assertEqual(transfer.apply(self.database, value)['status'], 'already-admitted')
        self.assertEqual(migration.admission.transport.status(self.legacy, self.owner)['consumed_attempts'], 1)

    def test_spent_overlap_blocks_every_claim_entry_and_owner_changes(self):
        with self.cross_executor():
            value = self.manifest()
            self.assertEqual(len(value['migration']['plan']['overlaps']), 1)
            transfer.apply(self.database, value)
        with closing(store.connect(self.legacy)) as db, db:
            self.assertEqual(db.execute('SELECT job_id FROM claims WHERE claim_key=?', (self.key,)).fetchone()[0], self.foreign)
            row = db.execute('SELECT * FROM jobs WHERE id=?', (self.foreign,)).fetchone()
            self.assertFalse(lane_claims.ready(db, row, 'authority'))
            self.assertFalse(claim_ready.ready(db, row, 'authority', scope_proposal=self.foreign))
            self.assertFalse(claim_ready.scoped(db, row, self.base))
            self.assertFalse(workset_claim.ready(db, row, 'authority'))
            db.execute("UPDATE lane_jobs SET role='work',generation=4 WHERE job_id=?", (self.foreign,))
            self.assertFalse(claim_ready.ready(db, row, 'authority', scope_proposal=self.foreign))
            with self.assertRaises(ValueError):
                migration.admission.require_retained(db, value)

    def test_competing_reservation_or_claim_change_after_plan_blocks_apply(self):
        with self.cross_executor():
            value = self.manifest()
            with closing(store.connect(self.legacy)) as db, db:
                db.execute('INSERT INTO owner_reservations VALUES(?,?,?,NULL,?,?)',
                           (self.key, 'foreign-reservation', 'held', 'old', 'old'))
            with self.assertRaisesRegex(ValueError, 'retained reservation'):
                transfer.apply(self.database, value)
            with closing(store.connect(self.legacy)) as db, db:
                db.execute('DELETE FROM owner_reservations WHERE claim_key=?', (self.key,))
                db.execute('UPDATE claims SET job_id=? WHERE claim_key=?', (self.jobs[0]['job_id'], self.key))
            with self.assertRaises(ValueError):
                transfer.apply(self.database, value)


if __name__ == '__main__':
    unittest.main()
