"""Paused lanes admit one retained disposal review, never another editor."""

import base64
from contextlib import closing
import hashlib
import json
import subprocess
import unittest
from unittest import mock

import card_agent_lane_claims as claims
import card_agent_lane_retirement as retirement
import card_agent_lane_retirement_contract as contract
import card_agent_reconciliation_dispatch as dispatch
import card_agent_store as store
from card_agent_review import digest
from card_agent_profiles import invocation, lane_receipt
from test_card_agent_astra import bridge, review
import test_card_agent_lane_retirement as fixtures


class RetirementDispatchTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.LaneRetirementTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.db, self.repo, self.root = self.fixture.db, self.fixture.repo, self.fixture.root
        self.owner, self.scope = self.fixture.owner, self.fixture.scope
        self.plan = self.fixture.enqueue()
        self.enterContext(mock.patch.object(dispatch, 'ROOT', self.repo))

    def claim(self):
        return bridge.dispatch(self.db, self.root / 'artifacts', {
            'operation': 'claim', 'worker': 'disposition-reviewer', 'authority': self.owner})

    def ready(self, **scope):
        with closing(store.connect(self.db)) as db:
            row = db.execute('SELECT * FROM jobs WHERE id=?', (self.plan['job_id'],)).fetchone()
            return claims.ready(db, row, self.owner, **scope)

    def test_shared_bridge_claim_heartbeat_and_retained_finish(self):
        self.assertIs(review.contract_for(self.plan), contract)
        self.assertTrue(self.ready())
        envelope = self.claim()
        self.assertEqual(envelope['job'], self.plan)
        lease = dict(job_id=self.plan['job_id'], worker='disposition-reviewer',
                     attempt_id=envelope['attempt_id'], authority=self.owner)
        bridge.dispatch(self.db, self.root / 'artifacts', dict(operation='heartbeat', **lease))
        header, saved = contract.context(self.plan)
        result = dict(decision='park', summary='Retain the failed unpublished lineage without another implementation.',
            snapshot_digest=header['snapshot_digest'], evidence=[e['label'] for e in self.plan['evidence']],
            claims=[dict(row, reason='Retain the Oracle tombstone; release only non-executable ownership.')
                    for row in contract.claim_dispositions(saved)])
        receipt = dict(policy=contract.POLICY, job_digest=digest(self.plan), commit=self.plan['base_ref'],
            tree=header['tree_binding']['target_tree'], workflow_commit=header['workflow_commit'],
            execution=lane_receipt(self.plan['execution_profile']), wall_seconds=1, result=result)
        attempt = self.root / 'artifacts' / envelope['attempt_id']
        attempt.mkdir(parents=True, exist_ok=True)
        (attempt / 'state.json').write_text(json.dumps(invocation(self.plan['execution_profile'])))
        data = store.canonical_json(receipt).encode()
        bridge.dispatch(self.db, self.root / 'artifacts', dict(operation='put', **lease, name='review.json',
            data=base64.b64encode(data).decode(), sha256=hashlib.sha256(data).hexdigest()))
        bridge.dispatch(self.db, self.root / 'artifacts', dict(operation='finish', **lease))
        self.assertEqual(retirement.collect(self.db, self.plan['job_id'], self.repo, **self.scope)['status'], 'ready')
        self.assertFalse(self.ready())
        with closing(store.connect(self.db)) as db:
            self.assertTrue(db.execute("SELECT pause_reason FROM pipeline_lanes WHERE id='a'").fetchone()[0])
            original = db.execute('SELECT * FROM jobs WHERE id=?', (self.fixture.blocked,)).fetchone()
            self.assertFalse(claims.ready(db, original, self.owner))

    def test_global_pause_and_wrong_selection_do_not_dispatch(self):
        self.assertFalse(self.ready(lane_id='b', generation=1))
        self.assertFalse(self.ready(lane_id='a', generation=2))
        with closing(store.connect(self.db)) as db, db:
            db.execute('UPDATE queue_control SET leasing_paused=1 WHERE singleton=1')
        self.assertFalse(self.ready())
        self.assertIsNone(self.claim())

    def test_stale_snapshot_and_forged_membership_fail_closed(self):
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE lane_jobs SET role='work' WHERE job_id=?", (self.plan['job_id'],))
        self.assertFalse(self.ready())
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE lane_jobs SET role='review' WHERE job_id=?", (self.plan['job_id'],))
            db.execute('UPDATE jobs SET automatic_edit_retries=1 WHERE id=?', (self.fixture.blocked,))
        self.assertFalse(self.ready())

    def test_expired_attempt_cannot_start_another_model(self):
        envelope = self.claim()
        self.assertIsNotNone(envelope)
        with closing(store.connect(self.db)) as db, db:
            db.execute("UPDATE jobs SET lease_expires_at='2000-01-01T00:00:00+00:00' WHERE id=?", (self.plan['job_id'],))
            store.reclaim_expired_leases(db)
        self.assertFalse(self.ready())

    def test_missing_retained_tree_does_not_abort_peer_selection(self):
        for error in (OSError('retained tree unavailable'), subprocess.CalledProcessError(128, ['git'])):
            with self.subTest(error=error), mock.patch.object(retirement, 'packet', side_effect=error):
                self.assertFalse(self.ready())
                with closing(store.connect(self.db)) as db:
                    with self.assertRaises(type(error)):
                        dispatch.context(db, self.plan['job_id'], self.owner)


if __name__ == '__main__':
    unittest.main()
