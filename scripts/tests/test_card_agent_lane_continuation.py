"""Trusted publication opens fresh cohorts, never old retries or memberships."""

from concurrent.futures import ThreadPoolExecutor
from contextlib import closing
import importlib
import json
import threading
import unittest
from unittest import mock

from card_agent_fixtures import LANE_PUBLICATION as fixtures
from test_card_agent_epoch_build import job, seed_candidate, ORACLES
from test_card_agent_lane_runner import IdlePump
import card_agent_lane_continuation as continuation
import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_worksets as intake
from card_agent_lane_runner import Parent

deliver = importlib.import_module('card-agent-lane-publish').deliver


class LaneContinuationTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.LanePublicationTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo, self.root = self.fixture.db, self.fixture.repo, self.fixture.root
        self.owner, self.base, self.target = self.fixture.owner, self.fixture.base, self.fixture.target
        with closing(store.connect(self.db)) as db, db:
            config = {'workers': 6, 'validators': 1, 'max_cards': 4,
                      'workflow_versions': {'workflow': 'trusted-fixture'}}
            db.execute('UPDATE canary_runs SET target_epochs=4,config_json=? WHERE id=?', (json.dumps(config), self.owner))
            lanes.pause_lane(db, 'b', 1, 'foundation scope exhausted', self.owner)
        continuation.initialize_budget(self.db, self.owner)

    def publish(self):
        lease = self.fixture.prepare()
        return deliver(self.db, lease['token'], 'publisher', self.base, self.repo, self.fixture.fixture.ledger)

    def source(self, name='fresh', oracle=ORACLES[1]):
        value = job('DRK', name, oracle, f'compliance/cases/sets/DRK/{name}.mtg')
        seed_candidate(self.db, self.root, self.repo, self.base, value)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET status='needs_review',automatic_edit_retries=1 WHERE id=?", (value['job_id'],))
            db.execute("UPDATE candidates SET status='needs_review' WHERE job_id=?", (value['job_id'],))
            for key, kind in store.job_requirement_rows(value):
                db.execute('INSERT INTO claims(claim_key,job_id,claim_kind) VALUES(?,?,?)', (key, value['job_id'], kind))
        return value

    def advance(self, generation=1):
        return continuation.advance(self.db, 'a', generation, self.owner, self.repo)

    def snapshot(self):
        with closing(store.connect(self.db)) as db:
            return {table: [dict(row) for row in db.execute('SELECT * FROM ' + table)] for table in (
                'jobs', 'attempts', 'candidates', 'validations', 'claims', 'lane_jobs', 'lane_epochs', 'card_worksets')}

    def events(self, kind):
        with closing(store.connect(self.db)) as db:
            return [json.loads(row[0]) for row in db.execute('SELECT payload_json FROM events WHERE event_type=? ORDER BY id', (kind,))]

    def test_restart_does_not_advance_or_reserve_a_generation_twice(self):
        self.publish()
        self.source()
        first = self.advance()
        self.assertEqual(first['allocated_epochs'], 3)
        with self.assertRaisesRegex(ValueError, 'stale lane generation'):
            self.advance()
        with self.assertRaisesRegex(ValueError, 'published, fully settled'):
            self.advance(2)
        self.assertEqual(continuation.initialize_budget(self.db, self.owner)['allocated_epochs'], 3)
        self.assertEqual(len(self.events(continuation.RESERVED)), 1)

    def test_queued_blocked_live_and_unselected_verified_work_reject_atomically(self):
        self.publish()
        fresh = self.source()
        with closing(store.connect(self.db)) as db, db:
            lanes.bind_jobs(db, 'a', 1, [fresh['job_id']], self.owner)
        for status in ('queued', 'blocked-base', 'leased', 'candidate-unverified', 'verification-failed', 'verified-candidate'):
            with self.subTest(status=status), closing(store.connect(self.db)) as db, db:
                db.execute('UPDATE jobs SET status=? WHERE id=?', (status, fresh['job_id']))
            before = self.snapshot()
            with self.assertRaisesRegex(ValueError, 'settled|unsettled'):
                self.advance()
            self.assertEqual(self.snapshot(), before)
        self.assertEqual(self.events(continuation.RESERVED), [])

    def test_old_members_and_parked_lineages_are_not_a_new_source_pool(self):
        self.publish()
        old = self.source()
        with closing(store.connect(self.db)) as db, db:
            lanes.bind_jobs(db, 'a', 1, [old['job_id']], self.owner, role='source')
        before = self.snapshot()
        first = self.advance()
        self.assertEqual(first['status'], 'source-pool-exhausted')
        self.assertEqual(self.advance(), first)
        self.assertEqual(self.snapshot(), before)
        self.assertEqual(len(self.events(continuation.EXHAUSTED)), 1)
        self.assertEqual(self.events(continuation.RESERVED), [])
        with closing(store.connect(self.db)) as db:
            self.assertEqual(lanes.lane(db, 'a')['generation'], 1)

    def test_corrupt_publication_receipt_cannot_open_new_work(self):
        self.publish()
        self.source()
        with closing(store.connect(self.db)) as db:
            receipt = db.execute("SELECT receipt_digest FROM lane_publications WHERE status='published'").fetchone()[0]
            path = continuation.artifact(db, receipt)
        path.write_text('{}')
        with self.assertRaisesRegex(ValueError, 'corrupt'):
            self.advance()
        self.assertEqual(self.events(continuation.RESERVED), [])

    def test_older_waiting_review_is_retained_after_published_successor(self):
        # Build 1's original read-only checkpoint remains waiting-review when
        # build 2 becomes the accepted, published successor.
        old_id = self.fixture.build
        new_id = old_id.rsplit(':', 1)[0] + ':build-2'
        with closing(store.connect(self.db)) as db, db:
            db.execute('UPDATE epoch_builds SET id=?,build_number=2 WHERE id=?', (new_id, old_id))
            db.execute("INSERT INTO epoch_builds(id,epoch_id,build_number,status,executor,branch,worktree,"
                       "frozen_base,started_at,updated_at) SELECT ?,epoch_id,1,'waiting-review',executor,"
                       "branch||'-retained-first',worktree,frozen_base,started_at,updated_at FROM epoch_builds WHERE id=?",
                       (old_id, new_id))
        self.fixture.build = self.fixture.fixture.build = new_id
        report = self.fixture.fixture.report()
        report['build_id'] = new_id
        self.fixture.fixture.replace_report(report)
        self.publish()
        self.source()
        with closing(store.connect(self.db)) as db:
            original = dict(db.execute('SELECT * FROM epoch_builds WHERE id=?', (old_id,)).fetchone())
        self.assertEqual(self.advance()['status'], 'next-cohort')
        with closing(store.connect(self.db)) as db:
            self.assertEqual(dict(db.execute('SELECT * FROM epoch_builds WHERE id=?', (old_id,)).fetchone()), original)

    def test_final_target_slot_is_reserved_once_under_racing_cohorts(self):
        # Two actual trusted publications share one final new-cohort allowance.
        with closing(store.connect(self.db)) as db, db:
            db.execute('UPDATE canary_runs SET target_epochs=3 WHERE id=?', (self.owner,))
            db.execute('UPDATE events SET payload_json=json_set(payload_json,\'$.target_epochs\',3) WHERE event_type=?', (continuation.BUDGET,))
        self.publish()
        self.publish_peer()
        self.source(oracle='33333333-3333-4333-8333-333333333333')
        barrier = threading.Barrier(2)
        scan = intake.scan
        def concurrent_scan(*args, **kwargs):
            result = scan(*args, **kwargs)
            barrier.wait(timeout=20)
            return result
        with mock.patch.object(intake, 'scan', side_effect=concurrent_scan), ThreadPoolExecutor(max_workers=2) as pool:
            results = list(pool.map(lambda name: continuation.advance(self.db, name, 1, self.owner, self.repo), ('a', 'b')))
        self.assertEqual(sum(result['status'] == 'next-cohort' for result in results), 1)
        self.assertEqual(len(self.events(continuation.RESERVED)), 1)
        with closing(store.connect(self.db)) as db:
            self.assertEqual(continuation.budget(db, self.owner)['allocated_epochs'], 3)
            loser = next(row['id'] for row in lanes.list_lanes(db, self.owner) if row['generation'] == 1)
        self.assertEqual(continuation.advance(self.db, loser, 1, self.owner, self.repo)['status'], 'target-reserved')

    def publish_peer(self):
        helpers = fixtures.publication.helpers
        with closing(store.connect(self.db)) as db, db:
            lanes.resume_lane(db, 'b', 1, self.owner)
            # The fixture's empty initial peer starts on the now-accepted base.
            db.execute("UPDATE pipeline_lanes SET base_commit=? WHERE id='b'", (self.target,))
            db.execute("INSERT INTO waves(id,set_code,base_commit,green_base,created_at) VALUES('second-wave','DRK',?,1,?)",
                       (self.target, store.now()))
        freeze = helpers.epoch.freeze_epoch
        def scoped_freeze(*args, **kwargs):
            with closing(store.connect(self.db)) as db, db:
                row = db.execute("SELECT j.* FROM jobs j JOIN candidates c ON c.job_id=j.id WHERE c.id=?",
                                 (kwargs['candidate_ids'][0],)).fetchone()
                for key, kind in store.job_requirement_rows(json.loads(row['job_json'])):
                    db.execute('INSERT INTO claims(claim_key,job_id,claim_kind) VALUES(?,?,?)', (key, row['id'], kind))
                lanes.bind_jobs(db, 'b', 1, [row['id']], self.owner)
            return freeze(*args, **kwargs, lane_id='b', generation=1, authority=self.owner)
        with mock.patch.object(helpers.epoch, 'freeze_epoch', side_effect=scoped_freeze):
            build, target, _ = self.fixture.fixture.seed_delivery('second', self.target, 'DRK', ORACLES[1])
        with closing(store.connect(self.db)) as db, db:
            epoch_id = db.execute('SELECT epoch_id FROM epoch_builds WHERE id=?', (build,)).fetchone()[0]
            candidate = db.execute('SELECT candidate_id FROM epoch_candidates WHERE epoch_id=?', (epoch_id,)).fetchone()[0]
            db.execute("UPDATE candidates SET status='verified' WHERE id=?", (candidate,))
            db.execute("UPDATE jobs SET status='verified-candidate' WHERE id=(SELECT job_id FROM candidates WHERE id=?)", (candidate,))
            db.execute("UPDATE epochs SET status='frozen',integration_head=NULL,delivery_commit=NULL WHERE id=?", (epoch_id,))
            db.execute("UPDATE epoch_builds SET status='ready' WHERE id=?", (build,))
            report = json.loads((self.root / 'second-build.json').read_text())
            lanes.bind_jobs(db, 'b', 1, [report['semantic_reviews'][0]['job_id']], self.owner, role='review')
        fixtures.builder.accept_build(self.db, build, self.repo)
        with closing(store.connect(self.db)) as db, db:
            fixtures.lane_publication.mark_ready(db, 'b', 1, build, self.owner)
            lease = fixtures.lane_publication.acquire_publisher(db, 'b', 1, self.owner, 'second-publisher', self.target)
        deliver(self.db, lease['token'], 'second-publisher', self.target, self.repo, self.fixture.fixture.ledger)
        return target

    def test_parent_tick_advances_once_without_starting_a_second_executor(self):
        self.publish()
        self.source()
        start = mock.Mock(side_effect=AssertionError('no child should start at the generation transition'))
        parent = Parent(self.db, self.owner, self.repo, self.root / 'state', self.root / 'slots',
                        self.fixture.fixture.ledger, start, publish=True, dispatcher_factory=IdlePump)
        result = parent.tick()
        self.assertEqual(result['lanes']['a']['status'], 'next-cohort')
        self.assertEqual(result['lanes']['b']['status'], 'paused')
        start.assert_not_called()

    def test_target_stop_preserves_parent_budget_paused_peer_and_old_memberships(self):
        self.publish()
        with closing(store.connect(self.db)) as db, db:
            # Simulate the final already-authorized peer publication count.
            db.execute('UPDATE canary_runs SET target_epochs=2,completed_epochs=2 WHERE id=?', (self.owner,))
            db.execute('UPDATE events SET payload_json=json_set(payload_json,\'$.target_epochs\',2) WHERE event_type=?', (continuation.BUDGET,))
            peer = lanes.lane(db, 'b')
        before = self.snapshot()
        parent = Parent(self.db, self.owner, self.repo, self.root / 'state', self.root / 'slots',
                        self.fixture.fixture.ledger, mock.Mock(), publish=True, dispatcher_factory=IdlePump)
        result = parent.tick()
        self.assertEqual(result['status'], 'target-complete')
        self.assertEqual(self.snapshot(), before)
        with closing(store.connect(self.db)) as db:
            self.assertTrue(store.leasing_paused(db))
            self.assertEqual(lanes.lane(db, 'b'), peer)
            self.assertEqual(db.execute('SELECT lease_authority FROM queue_control').fetchone()[0], self.owner)
        self.assertEqual(len(self.events(continuation.STOPPED)), 1)

    def test_spent_cohort_budget_stops_cleanly_without_recycling_paused_peer(self):
        self.publish()
        with closing(store.connect(self.db)) as db, db:
            db.execute('UPDATE canary_runs SET target_epochs=2 WHERE id=?', (self.owner,))
            db.execute('UPDATE events SET payload_json=json_set(payload_json,\'$.target_epochs\',2) WHERE event_type=?', (continuation.BUDGET,))
            peer = lanes.lane(db, 'b')
        before = self.snapshot()
        parent = Parent(self.db, self.owner, self.repo, self.root / 'state', self.root / 'slots',
                        self.fixture.fixture.ledger, mock.Mock(), publish=True, dispatcher_factory=IdlePump)
        result = parent.tick()
        self.assertEqual(result['status'], 'cohort-budget-exhausted')
        self.assertEqual((result['completed_epochs'], result['allocated_epochs']), (1, 2))
        self.assertEqual(self.snapshot(), before)
        with closing(store.connect(self.db)) as db:
            self.assertTrue(store.leasing_paused(db))
            self.assertEqual(lanes.lane(db, 'b'), peer)
        self.assertEqual(len(self.events(continuation.BUDGET_STOPPED)), 1)

    def test_unrelated_peer_write_does_not_block_continuation(self):
        self.publish()
        self.source()
        scan = intake.scan
        def peer_write(*args, **kwargs):
            found = scan(*args, **kwargs)
            with closing(store.connect(self.db)) as db, db:
                store.record_event(db, 'lane', 'b', 'test-peer-heartbeat', {'generation': 1})
            return found
        with mock.patch.object(intake, 'scan', side_effect=peer_write):
            self.assertEqual(self.advance()['status'], 'next-cohort')

    def test_changed_accepted_parent_base_waits_without_spending_reservation(self):
        self.publish()
        self.source()
        scan = intake.scan
        def parent_write(*args, **kwargs):
            found = scan(*args, **kwargs)
            with closing(store.connect(self.db)) as db, db:
                db.execute('UPDATE canary_runs SET current_base=? WHERE id=?', ('f' * 40, self.owner))
            return found
        with mock.patch.object(intake, 'scan', side_effect=parent_write):
            self.assertEqual(self.advance()['status'], 'waiting-next-cohort')
        self.assertEqual(self.events(continuation.RESERVED), [])


if __name__ == '__main__':
    unittest.main()
