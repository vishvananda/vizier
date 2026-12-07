"""Fresh capacity after retirement never revives its failed card or allowance."""

from contextlib import closing
import json
import unittest
from unittest import mock

import card_agent_lane_continuation as continuation
import card_agent_lane_retirement as retirement
import card_agent_lane_retirement_cohort as cohort
import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_worksets as intake
import card_agent_workset_refill as refill
from card_agent_semantic_gate import git
from test_card_agent_epoch_build import job, seed_candidate
import test_card_agent_lane_retirement as fixtures


class RetirementCohortTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.LaneRetirementTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo, self.root = self.fixture.db, self.fixture.repo, self.fixture.root
        self.owner, self.base = self.fixture.owner, self.fixture.fixture.base
        self.pin = git(self.repo, 'rev-parse', 'HEAD')
        with closing(store.connect(self.db)) as db, db:
            db.execute('UPDATE canary_runs SET target_epochs=4,config_json=? WHERE id=?',
                (json.dumps({'workflow_commit': self.pin, 'workers': 6, 'max_cards': 4}), self.owner))
        continuation.initialize_budget(self.db, self.owner)
        plan = self.fixture.enqueue()
        self.fixture.finish(plan)
        self.retired = self.fixture.apply(plan)

    def fresh(self, number=1):
        value = job('FEM', 'fresh' + str(number), f'{number + 10:08d}-3333-4333-8333-333333333333',
                    f'cards/fresh{number}.txt')
        seed_candidate(self.db, self.root, self.repo, self.base, value)
        git(self.repo, 'checkout', '--quiet', '--detach', self.pin)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='needs_review',automatic_edit_retries=1 WHERE id=?", (value['job_id'],))
            db.execute("UPDATE candidates SET status='needs_review' WHERE job_id=?", (value['job_id'],))
            for key, kind in store.job_requirement_rows(value):
                db.execute('INSERT INTO claims(claim_key,job_id,claim_kind) VALUES(?,?,?)', (key, value['job_id'], kind))
        return value

    def open(self, generation=2):
        return cohort.open_fresh(self.db, 'a', generation, self.owner, self.repo)

    def immutable(self):
        with closing(store.connect(self.db)) as db:
            return {table: [dict(row) for row in db.execute('SELECT * FROM ' + table + ' ORDER BY rowid')]
                    for table in ('jobs', 'attempts', 'candidates', 'validations', 'claims', 'lane_jobs',
                                  'lane_epochs', 'epoch_candidates', 'epochs', 'canary_runs', 'candidate_lifecycle')}

    def test_open_once_preserves_retirement_and_peer_then_uses_ordinary_intake(self):
        fresh = self.fresh()
        peer = self.fixture.fixture.peer_lease(self.fixture.fixture.b_job['job_id'])
        before = self.immutable()
        result = self.open()
        self.assertEqual((result['status'], result['lane']['generation'], result['allocated_epochs']), ('next-cohort', 3, 3))
        self.assertEqual(before, self.immutable())
        self.assertEqual(self.open()['status'], 'already-opened')
        with closing(store.connect(self.db)) as db:
            self.assertEqual(continuation.budget(db, self.owner)['allocated_epochs'], 3)
            self.assertEqual(dict(db.execute('SELECT * FROM jobs WHERE id=?', (peer['id'],)).fetchone()), peer)
            self.assertEqual(lanes.lane(db, 'b')['generation'], 1)
            self.assertEqual(lanes.require_lane(db, 'a', 3, self.owner)['phase'], 'planning')
            retired_job = db.execute('SELECT * FROM jobs WHERE id=?', (self.fixture.blocked,)).fetchone()
            self.assertEqual(retired_job['status'], 'retired')
            with self.assertRaises(ValueError):
                intake.source(db, self.fixture.blocked, self.base, self.repo)
        refill.refill_lane(self.db, self.base, self.repo, owner=self.owner, lane_id='a', generation=3)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.job_membership(db, fresh['job_id'])['generation'], 3)
            self.assertEqual(lanes.job_membership(db, self.fixture.blocked)['generation'], 1)
            self.assertEqual(db.execute('SELECT COUNT(*) FROM attempts WHERE job_id=?', (fresh['job_id'],)).fetchone()[0], 0)

    def test_empty_pool_and_conflict_wait_without_spending(self):
        self.assertEqual(self.open()['status'], 'source-pool-exhausted')
        self.assertEqual(self.open()['status'], 'source-pool-exhausted')
        fresh = self.fresh()
        with closing(store.connect(self.db)) as db, db:
            db.execute('UPDATE claims SET job_id=? WHERE claim_key=?',
                       (self.fixture.fixture.b_job['job_id'], 'path:' + fresh['path_grant']['exact'][0]))
        self.assertEqual(self.open()['status'], 'waiting-fresh-capacity')
        with closing(store.connect(self.db)) as db:
            self.assertEqual(continuation.budget(db, self.owner)['allocated_epochs'], 2)
            self.assertEqual(lanes.lane(db, 'a')['generation'], 2)

    def test_wrong_authority_generation_live_work_and_nonempty_fence_reject(self):
        fresh = self.fresh()
        with self.assertRaises(ValueError):
            cohort.open_fresh(self.db, 'a', 2, 'wrong', self.repo)
        with self.assertRaises(ValueError):
            self.open(3)
        with closing(store.connect(self.db)) as db, db:
            db.execute("INSERT INTO lane_jobs(job_id,lane_id,generation,role,created_at) VALUES(?,'a',2,'source',?)",
                       (fresh['job_id'], store.now()))
        with self.assertRaisesRegex(ValueError, 'not empty'):
            self.open()
        with closing(store.connect(self.db)) as db, db:
            db.execute('DELETE FROM lane_jobs WHERE job_id=?', (fresh['job_id'],))
            db.execute("UPDATE jobs SET status='queued' WHERE id=?", (self.fixture.blocked,))
        with self.assertRaisesRegex(ValueError, 'queued or unsettled'):
            self.open()
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='leased' WHERE id=?", (self.fixture.blocked,))
        with self.assertRaisesRegex(ValueError, 'live process'):
            self.open()

    def test_scoped_cas_accepts_peer_heartbeat_but_waits_on_changed_source(self):
        fresh = self.fresh()
        scan = intake.scan
        def change(*args, **kwargs):
            found = scan(*args, **kwargs)
            with closing(store.connect(self.db)) as db, db:
                db.execute('UPDATE jobs SET automatic_edit_retries=0 WHERE id=?', (fresh['job_id'],))
            return found
        with mock.patch.object(intake, 'scan', side_effect=change):
            self.assertEqual(self.open()['status'], 'waiting-fresh-boundary')
        def heartbeat(*args, **kwargs):
            found = scan(*args, **kwargs)
            with closing(store.connect(self.db)) as db, db:
                store.record_event(db, 'lane', 'b', 'test-peer-heartbeat', {'generation': 1})
            return found
        with mock.patch.object(intake, 'scan', side_effect=heartbeat):
            self.assertEqual(self.open()['status'], 'next-cohort')

    def test_parent_base_change_and_final_target_race_do_not_overspend(self):
        self.fresh()
        scan = intake.scan
        def moved(*args, **kwargs):
            found = scan(*args, **kwargs)
            with closing(store.connect(self.db)) as db, db:
                db.execute('UPDATE canary_runs SET current_base=? WHERE id=?', ('f' * 40, self.owner))
            return found
        with mock.patch.object(intake, 'scan', side_effect=moved):
            self.assertEqual(self.open()['status'], 'waiting-fresh-boundary')
        with closing(store.connect(self.db)) as db, db:
            db.execute('UPDATE canary_runs SET current_base=?,target_epochs=3 WHERE id=?', (self.base, self.owner))
            db.execute("UPDATE events SET payload_json=json_set(payload_json,'$.target_epochs',3) WHERE event_type=?",
                       (continuation.BUDGET,))
        def reserved(*args, **kwargs):
            found = scan(*args, **kwargs)
            with closing(store.connect(self.db)) as db, db:
                db.execute('BEGIN IMMEDIATE')
                budget = continuation.budget(db, self.owner)
                store.record_event(db, 'lane', 'b', continuation.RESERVED, {'authority': self.owner, 'lane_id': 'b',
                    'generation': 2, 'budget_event_id': budget['budget_event_id']})
            return found
        with mock.patch.object(intake, 'scan', side_effect=reserved):
            self.assertEqual(self.open()['status'], 'target-reserved')
        with closing(store.connect(self.db)) as db:
            self.assertEqual(continuation.budget(db, self.owner)['allocated_epochs'], 3)
            self.assertEqual(lanes.lane(db, 'a')['generation'], 2)

    def test_ordinary_fence_cannot_unlock_current_or_future_generation(self):
        self.fresh()
        self.open()
        with closing(store.connect(self.db)) as db, db:
            lanes.pause_lane(db, 'a', 3, 'test maintenance fence', self.owner)
            lanes.fence_lane(db, 'a', 3, 'not a fresh reservation', self.owner)
            with self.assertRaisesRegex(ValueError, 'own cohort reservation'):
                lanes.resume_lane(db, 'a', 4, self.owner)
            with self.assertRaises(ValueError):
                lanes.require_lane(db, 'a', 4, self.owner)
        with self.assertRaises(ValueError):
            self.open()

    def test_corrupt_retirement_receipt_tombstone_and_executor_pin_fail_closed(self):
        self.fresh()
        with closing(store.connect(self.db)) as db:
            path = retirement.artifact(db, self.retired['retirement_digest'])
        original = path.read_bytes()
        path.write_text('{}')
        with self.assertRaisesRegex(ValueError, 'corrupt'):
            self.open()
        path.write_bytes(original)
        git(self.repo, 'checkout', '--quiet', '--detach', self.base)
        with self.assertRaisesRegex(ValueError, 'executor pin'):
            self.open()
        git(self.repo, 'checkout', '--quiet', '--detach', self.pin)
        with closing(store.connect(self.db)) as db, db:
            db.execute('UPDATE claims SET job_id=? WHERE job_id=?',
                       (self.fixture.fixture.b_job['job_id'], self.fixture.blocked))
        with self.assertRaisesRegex(ValueError, 'tombstones'):
            self.open()

    def test_retired_card_no_longer_occupies_shared_horizon_but_keeps_oracle(self):
        with closing(store.connect(self.db)) as db:
            # B occupies one card; retired A is history, not another in-flight card.
            with mock.patch.object(lanes, 'MAX_INFLIGHT_CARDS', 1):
                lanes._card_horizon(db, [])
            self.assertEqual(db.execute("SELECT COUNT(*) FROM claims WHERE job_id=? AND claim_kind='oracle'",
                                        (self.fixture.blocked,)).fetchone()[0], 1)

    def test_earlier_oracle_tombstones_survive_later_retirement_opening(self):
        members = [{'job_id': 'earlier', 'generation': 1}, {'job_id': 'current', 'generation': 3}]
        claims = [{'claim_key': 'oracle:a', 'job_id': 'earlier', 'claim_kind': 'oracle'},
                  {'claim_key': 'oracle:b', 'job_id': 'current', 'claim_kind': 'oracle'}]
        audit = {'generation': 3, 'claims': [{'claim_key': 'oracle:b', 'owner': 'current', 'disposition': 'retain-oracle'}]}
        self.assertTrue(cohort._retained_claims(claims, members, audit))
        self.assertFalse(cohort._retained_claims(claims + [
            {'claim_key': 'path:old', 'job_id': 'earlier', 'claim_kind': 'path'}], members, audit))
        self.assertFalse(cohort._retained_claims(claims[:1], members, audit))

    def test_shared_capacity_and_global_pause_cannot_be_bypassed(self):
        self.fresh()
        with closing(store.connect(self.db)) as db, db:
            db.execute('UPDATE planner_policy SET horizon_epochs=1,epoch_candidate_limit=1')
        self.assertEqual(self.open()['status'], 'waiting-fresh-capacity')
        with closing(store.connect(self.db)) as db, db:
            db.execute('UPDATE queue_control SET leasing_paused=1')
        with self.assertRaisesRegex(ValueError, 'global emergency pause'):
            self.open()

    def test_terminal_source_with_live_attempt_is_not_fresh_capacity(self):
        fresh = self.fresh()
        with closing(store.connect(self.db)) as db, db:
            stamp = store.now()
            db.execute("INSERT INTO attempts(id,job_id,attempt_number,kind,stage,worker,base_commit,state_json,started_at,updated_at) "
                       "VALUES('still-live',?,1,'edit','editing','old-owner',?,'{}',?,?)",
                       (fresh['job_id'], self.base, stamp, stamp))
        self.assertEqual(self.open()['status'], 'waiting-fresh-capacity')
        with closing(store.connect(self.db)) as db:
            self.assertEqual(continuation.budget(db, self.owner)['allocated_epochs'], 2)
            self.assertEqual(db.execute("SELECT stage FROM attempts WHERE id='still-live'").fetchone()[0], 'editing')

    def test_published_successor_requires_its_exact_own_reservation(self):
        self.fresh()
        self.open()
        with closing(store.connect(self.db)) as db, db:
            # Unit fixture for the DB publication proof emitted by the separately
            # integration-tested ordinary publication/continuation path.
            epoch = dict(db.execute('SELECT * FROM epochs WHERE id=?', (self.fixture.epoch,)).fetchone())
            epoch.update(id='fresh-published', epoch_number=99, status='completed', delivery_commit=self.base)
            db.execute('INSERT INTO epochs(' + ','.join(epoch) + ') VALUES(' + ','.join('?' for _ in epoch) + ')', tuple(epoch.values()))
            build = dict(db.execute('SELECT * FROM epoch_builds WHERE epoch_id=? LIMIT 1', (self.fixture.epoch,)).fetchone())
            build.update(id='fresh-published:build-1', epoch_id=epoch['id'], branch='fresh-published-fixture',
                         status='accepted', delivery_commit=self.base)
            db.execute('INSERT INTO epoch_builds(' + ','.join(build) + ') VALUES(' + ','.join('?' for _ in build) + ')', tuple(build.values()))
            db.execute("INSERT INTO lane_publications(token,lane_id,generation,build_id,owner,expected_main,status,"
                "lease_expires_at,receipt_digest,created_at,updated_at) VALUES('fresh-publisher','a',3,?,'test',?,'published',?,?,?,?)",
                (build['id'], self.base, store.now(), self.retired['retirement_digest'], store.now(), store.now()))
            event = store.record_event(db, 'lane', 'a', 'lane-published', {'token': 'fresh-publisher', 'generation': 3,
                'delivery_commit': self.base, 'receipt_digest': self.retired['retirement_digest']})
            budget = continuation.budget(db, self.owner)
            pins = lanes.lane(db, 'a')['source_digests']
            store.record_event(db, 'lane', 'a', continuation.RESERVED, {'authority': self.owner, 'lane_id': 'a',
                'generation': 4, 'previous_generation': 3, 'base_commit': self.base, 'previous_base': self.base,
                'source_digests': pins, 'budget_event_id': budget['budget_event_id'], 'publication_token': 'fresh-publisher',
                'publication_event_id': event, 'receipt_digest': self.retired['retirement_digest'],
                'build_id': build['id'], 'epoch_id': epoch['id'], 'delivery_commit': self.base})
            db.execute("UPDATE pipeline_lanes SET generation=4 WHERE id='a'")
            self.assertEqual(lanes.require_lane(db, 'a', 4, self.owner)['generation'], 4)
            db.execute("UPDATE lane_publications SET status='released' WHERE token='fresh-publisher'")
            with self.assertRaisesRegex(ValueError, 'own completed publication'):
                lanes.require_lane(db, 'a', 4, self.owner)


if __name__ == '__main__':
    unittest.main()
