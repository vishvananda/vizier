"""A preparation-only rebind must not strand its original admitted workset."""

from contextlib import closing
import importlib
import json
import unittest
from unittest import mock

import test_card_agent_workset_retry as fixtures
from test_card_agent_workset_retry import coordinator, store, claims, refill, retry
import card_agent_candidate_rebind as rebind
import card_agent_draft_queue as drafts
import card_agent_lane_claims as lane_claims
import card_agent_lanes as lanes
import card_agent_workflow_upgrade as upgrade
import card_agent_workset_retry_recovery as recovery
from card_agent_candidate_upgrade import PIN_FAILURE


class WorksetRetryRecoveryTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.WorksetCandidateRetryTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.database, self.root, self.repo = self.fixture.database, self.fixture.root, self.fixture.repo
        self.job_id, self.job = self.fixture.job_id, self.fixture.job
        self.owner, self.base = self.fixture.fixture.owner, self.fixture.fixture.base
        self.fixture.authorize()
        self.old_pin = self.fixture.git('rev-parse', 'HEAD')
        path = self.repo / 'scripts' / 'workflow-fix.py'
        path.parent.mkdir(exist_ok=True)
        path.write_text('# repair preparation handling\n')
        self.fixture.git('add', '.')
        self.fixture.git('commit', '-qm', 'Fix preparation handling')
        self.pin = self.fixture.git('rev-parse', 'HEAD')
        self.fixture.restart()
        self.assertEqual(self.fixture.fixture.claim('preparation')['job_id'], self.job_id)
        store.start_attempt(self.database, self.job_id, 'preparation', 'preparation-attempt',
                            kind=self.job['job_kind'], base_commit=self.base)
        with self.assertRaisesRegex(ValueError, 'executor pin'):
            drafts.retained_draft_continuation(self.database, self.job_id, 'preparation',
                                               'preparation-attempt', repo=self.repo)
        coordinator.fail_job(self.database, self.job_id, 'preparation', PIN_FAILURE, 'preparation-attempt')
        self.fixture.cycle()  # Production refill parks the failed implementation.
        self.assertEqual(self.entry()['status'], 'parked')
        store.set_leasing_paused(self.database, True, 'quiescent maintenance')
        report = self.root / 'stopped-report.json'
        report.write_text('{"status":"failed"}')
        with closing(store.connect(self.database)) as db, db:
            config = json.loads(db.execute('SELECT config_json FROM canary_runs WHERE id=?', (self.owner,)).fetchone()[0])
            config['workflow_commit'] = self.old_pin
            checksum = store.register_artifact(db, report, 'application/json')
            db.execute("UPDATE canary_runs SET status='failed',finished_at=?,completed_epochs=1,report_digest=?,config_json=? WHERE id=?",
                       (store.now(), checksum, json.dumps(config), self.owner))
            store.release_lease_authority(db, self.owner)
        upgrade.approve(self.database, self.owner, self.pin, self.repo, self.root / 'upgrade.json', 'owner', 'Fix preparation')

    def entry(self):
        with closing(store.connect(self.database)) as db:
            return dict(claims.workset(db, self.job_id))

    def events(self):
        with closing(store.connect(self.database)) as db:
            return [dict(row) for row in db.execute('SELECT * FROM events WHERE event_type=?', (recovery.EVENT,))]

    def rebind(self, *, old_tooling=False):
        if old_tooling:
            with mock.patch.object(recovery, 'restore_in_transaction', return_value=None):
                return rebind.rebind(self.database, self.job_id, self.repo, 'Resume exact candidate after executor upgrade')
        return rebind.rebind(self.database, self.job_id, self.repo, 'Resume exact candidate after executor upgrade')

    def adopt(self):
        self.fixture.restart()
        with closing(store.connect(self.database)) as db, db:
            config = json.loads(db.execute('SELECT config_json FROM canary_runs WHERE id=?', (self.owner,)).fetchone()[0])
            config['workflow_commit'] = self.pin
            db.execute('UPDATE canary_runs SET config_json=? WHERE id=?', (json.dumps(config), self.owner))
            stamp = store.now()
            source = db.execute("INSERT INTO sources(kind,name,digest,uri,created_at) VALUES('test','FEM',?,'test',?)",
                                ('a' * 64, stamp)).lastrowid
            db.execute("INSERT OR REPLACE INTO set_inventory(set_code,source_id,total_cards,implemented_cards,updated_at) "
                       "VALUES('FEM',?,100,0,?)", (source, stamp))
            for name in ('a', 'b'):
                lanes.create_lane(db, name, self.owner, self.base, {'FEM': 'a' * 64})
            entry = claims.workset(db, self.job_id)
            lanes.bind_jobs(db, 'b', 1, [entry['source_id']], self.owner, role='source')
            lanes.bind_jobs(db, 'b', 1, [entry['review_job_id']], self.owner, role='review')
            lanes.bind_jobs(db, 'b', 1, [self.job_id], self.owner)
            lanes.set_phase(db, 'b', 1, 'editing', self.owner)
            lanes.pause_lane(db, 'a', 1, 'foundation scope exhausted', self.owner)
            store.record_event(db, 'lane', 'b', 'workset-dispatch-started', {
                'lane_id': 'b', 'generation': 1, 'base_commit': self.base, 'workers': 6, 'epoch_id': None})

    def restore(self, **kwargs):
        with closing(store.connect(self.database)) as db, db:
            db.execute('BEGIN IMMEDIATE')
            return recovery.restore_in_transaction(db, self.job_id, owner=self.owner,
                                                    lane_id=kwargs.pop('lane_id', 'b'),
                                                    generation=kwargs.pop('generation', 1), **kwargs)

    def maintenance(self, **kwargs):
        with mock.patch.object(recovery, '_tooling', return_value={'commit': 'tooling-only', 'executor_commit_unchanged': self.pin}):
            return recovery.recover(self.database, self.job_id, authority=self.owner, lane_id='b', generation=1,
                                     reason='Materialize the already-granted preparation rebind', **kwargs)

    def test_rebind_atomically_restores_admission_without_spending_history(self):
        before = self.fixture.history()
        self.rebind()
        self.assertEqual(self.entry()['status'], 'admitted')
        self.assertEqual(self.fixture.history(), before)
        self.assertEqual(len(self.events()), 1)
        self.fixture.restart()
        with closing(store.connect(self.database)) as db:
            row = db.execute('SELECT * FROM jobs WHERE id=?', (self.job_id,)).fetchone()
            self.assertTrue(retry.retry_ready(db, self.job_id))
            self.assertTrue(claims.ready(db, row, self.owner))

    def test_old_rebind_recovers_in_lane_cycle_and_can_lease_exact_candidate(self):
        self.rebind(old_tooling=True)
        self.adopt()
        before = self.fixture.history()
        with closing(store.connect(self.database)) as db:
            row = db.execute('SELECT * FROM jobs WHERE id=?', (self.job_id,)).fetchone()
            self.assertTrue(lane_claims.ready(db, row, self.owner, lane_id='b', generation=1))
            self.assertTrue(retry.retry_ready(db, self.job_id))
            self.assertTrue(claims.proof(db, claims.workset(db, self.job_id), row))
            self.assertFalse(claims.ready(db, row, self.owner))
        for _ in range(2):
            refill.cycle(self.database, self.base, self.repo, self.root / 'receipts',
                         owner=self.owner, lane_id='b', generation=1)
        self.assertEqual(self.entry()['status'], 'admitted')
        self.assertEqual(self.fixture.history(), before)
        self.assertEqual(len(self.events()), 1)
        claimed = coordinator.claim_job(self.database, 'retry-editor', None, 300, authority=self.owner, lane_id='b', generation=1)
        self.assertEqual(claimed['job_id'], self.job_id)
        store.start_attempt(self.database, self.job_id, 'retry-editor', 'resumed-attempt',
                            kind=self.job['job_kind'], base_commit=self.base)
        envelope = drafts.retained_draft_continuation(self.database, self.job_id, 'retry-editor', 'resumed-attempt', repo=self.repo)
        self.assertEqual(envelope['authorization']['parent_attempt_id'], 'original-attempt')
        with closing(store.connect(self.database)) as db:
            self.assertEqual(lanes.lane(db, 'a')['pause_reason'], 'foundation scope exhausted')

    def test_maintenance_check_and_apply_preserve_authority_pin_and_every_job(self):
        self.rebind(old_tooling=True)
        self.adopt()
        store.set_leasing_paused(self.database, True, 'stop parent for maintenance')
        with closing(store.connect(self.database)) as db:
            before = {table: [dict(row) for row in db.execute('SELECT * FROM ' + table)]
                      for table in ('jobs', 'attempts', 'canary_runs', 'pipeline_lanes', 'lane_jobs', 'queue_control')}
        self.assertEqual(self.maintenance(check_only=True)['status'], 'checked')
        self.assertEqual(self.entry()['status'], 'parked')
        self.assertEqual(self.events(), [])
        self.assertEqual(self.maintenance()['status'], 'restored')
        self.assertEqual(len(self.events()), 1)
        with closing(store.connect(self.database)) as db:
            for table, rows in before.items():
                self.assertEqual([dict(row) for row in db.execute('SELECT * FROM ' + table)], rows)
        with self.assertRaisesRegex(ValueError, 'not an exact parked'):
            self.maintenance()

    def test_wrong_lane_and_stale_generation_reject_atomically(self):
        self.rebind(old_tooling=True)
        self.adopt()
        before = self.entry()
        for options in ({'lane_id': 'a'}, {'generation': 2}):
            with self.subTest(options=options), self.assertRaises(ValueError):
                self.restore(**options)
        self.assertEqual(self.entry(), before)
        self.assertEqual(self.events(), [])

    def test_semantic_park_or_changed_admission_or_begun_retry_stays_parked(self):
        self.rebind(old_tooling=True)
        self.adopt()
        changes = [
            ("UPDATE card_worksets SET reason='scope amendment budget exhausted'", ()),
            ("UPDATE jobs SET automatic_edit_retries=automatic_edit_retries+1 WHERE id=?", (self.job_id,)),
            ("UPDATE events SET event_type='changed' WHERE event_type='workset-admitted'", ()),
            ("UPDATE attempts SET state_json=json_set(state_json,'$.model','gpt-5.6-luna') WHERE id='preparation-attempt'", ()),
            ("UPDATE jobs SET status='leased',worker='begun' WHERE id=?", (self.job_id,)),
        ]
        for statement, args in changes:
            with self.subTest(statement=statement), closing(store.connect(self.database)) as db:
                db.execute('BEGIN IMMEDIATE')
                db.execute(statement, args)
                with self.assertRaises(ValueError):
                    recovery.restore_in_transaction(db, self.job_id, owner=self.owner, lane_id='b', generation=1)
                db.rollback()
        self.assertEqual(self.events(), [])

    def test_maintenance_rejects_live_queue_and_coordinator_lock(self):
        self.rebind(old_tooling=True)
        self.adopt()
        with self.assertRaisesRegex(ValueError, 'paused, quiescent'):
            self.maintenance()
        store.set_leasing_paused(self.database, True, 'paused')
        canary = importlib.import_module('card_agent_canary')
        with canary.canary_lock(self.database), self.assertRaisesRegex(ValueError, 'coordinator process is active'):
            self.maintenance()
        self.assertEqual(self.events(), [])


if __name__ == '__main__':
    unittest.main()
