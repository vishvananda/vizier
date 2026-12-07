"""Operator continuation is separate from the spent automatic allowance."""
from contextlib import closing
import json
import unittest
import tempfile
from pathlib import Path

import test_card_agent_lane_candidate_retry as fixtures
from test_card_agent_store import coordinator
import card_agent_draft as draft
import card_agent_draft_queue as drafts
import card_agent_lane_operator_retry as retry
import card_agent_lanes as lanes
import card_agent_store as store


class OperatorRetryTests(unittest.TestCase):
    def setUp(self):
        f = self.f = fixtures.LaneCandidateRetryTests()
        f.setUp()
        self.addCleanup(f.doCleanups)
        f.retry()
        f.complete_candidate('second')
        with closing(store.connect(f.db)) as db, db:
            self.candidate = store.latest_candidate(db, f.job_id)['id']
            lanes.pause_lane(db, 'b', 1, retry.STOP, f.owner)
        self.before = f.history()

    def authorize(self, **overrides):
        f = self.f
        options = dict(epoch_id=f.epoch, lane_id='b', generation=1, authority=f.owner,
                       approved_by='operator', reason='Repair the retained failure; preserve all proofs',
                       repo=f.repo, directory=f.root/'operator-retry')
        return retry.authorize(f.db, f.job_id, self.candidate, f.validation_id, **(options | overrides))

    def test_preserves_history_counters_and_restores_candidate(self):
        f = self.f
        self.authorize()
        self.assertEqual(f.history(), self.before)
        with closing(store.connect(f.db)) as db:
            row = db.execute('SELECT * FROM jobs WHERE id=?', (f.job_id,)).fetchone()
            self.assertEqual((row['automatic_edit_retries'], row['automatic_validation_retries']), (1, 2))
            approvals = db.execute("SELECT payload_json FROM events WHERE event_type='candidate-retry-authorized' ORDER BY id").fetchall()
            self.assertEqual(len(approvals), 2)
            self.assertEqual(json.loads(approvals[-1][0])['operator_allowance']['attempts'], 1)
        coordinator.claim_job(f.db, 'operator-editor', None, 300, job_ids=[f.job_id], base_commit=f.base,
                              execution_profile='astra-implement', **f.scope)
        store.start_attempt(f.db, f.job_id, 'operator-editor', 'third', kind=f.job['job_kind'], base_commit=f.base)
        envelope = drafts.retained_draft_continuation(f.db, f.job_id, 'operator-editor', 'third', repo=f.repo)
        auth, checkpoint = draft.validate_continuation(envelope, f.job, 'third')
        self.assertEqual(auth['parent_attempt_id'], 'second')
        self.assertEqual(checkpoint['verification'], 'unverified')
        self.assertEqual(envelope, drafts.retained_draft_continuation(f.db, f.job_id, 'operator-editor', 'third', repo=f.repo))

    def test_wrong_generation_owner_pause_and_stale_validation_fail(self):
        f = self.f
        with self.assertRaises(ValueError):
            self.authorize(generation=2)
        self.f.validation_id = 'stale-validation'
        with self.assertRaises(ValueError):
            self.authorize()
        with closing(store.connect(f.db)) as db, db:
            self.assertEqual(lanes.lane(db, 'b')['pause_reason'], retry.STOP)
            lanes.pause_lane(db, 'b', 1, 'Owner pause', f.owner)
        with self.assertRaisesRegex(ValueError, 'preserve owner pauses'):
            self.authorize()
        self.assertEqual(f.history(), self.before)

    def test_second_operator_allowance_fails_without_reset(self):
        f = self.f
        self.authorize()
        f.complete_candidate('third')
        with closing(store.connect(f.db)) as db, db:
            self.candidate = store.latest_candidate(db, f.job_id)['id']
            lanes.pause_lane(db, 'b', 1, retry.STOP, f.owner)
        before = f.history()
        with self.assertRaisesRegex(ValueError, 'already consumed'):
            self.authorize()
        self.assertEqual(f.history(), before)

    def next_failure(self):
        self.authorize()
        with closing(store.connect(self.f.db)) as db:
            previous = db.execute("SELECT * FROM events WHERE event_type='candidate-retry-authorized' ORDER BY id DESC LIMIT 1").fetchone()
            previous = dict(previous)
        self.f.complete_candidate('third')
        with closing(store.connect(self.f.db)) as db, db:
            self.candidate = store.latest_candidate(db, self.f.job_id)['id']
            lanes.pause_lane(db, 'b', 1, retry.STOP, self.f.owner)
        return previous

    def test_explicit_extension_retains_predecessor_spend_and_continuation(self):
        previous = self.next_failure()
        before = self.f.history()
        self.authorize(prior_approval_event_id=previous['id'])
        self.assertEqual(self.f.history(), before)
        f = self.f
        with closing(store.connect(f.db)) as db:
            payload = json.loads(db.execute("SELECT payload_json FROM events WHERE event_type='candidate-retry-authorized' ORDER BY id DESC LIMIT 1").fetchone()[0])
            self.assertEqual(payload['operator_retry']['prior_operator_approval'], previous)
            self.assertEqual(payload['operator_allowance']['attempts'], 1)
            row = db.execute('SELECT automatic_edit_retries,automatic_validation_retries FROM jobs WHERE id=?', (f.job_id,)).fetchone()
            self.assertEqual(tuple(row), (1, 2))
            self.assertEqual(payload['operator_allowance']['prior_approval_event_id'], previous['id'])
        coordinator.claim_job(f.db, 'fourth-editor', None, 300, job_ids=[f.job_id], base_commit=f.base,
                              execution_profile='astra-implement', **f.scope)
        store.start_attempt(f.db, f.job_id, 'fourth-editor', 'fourth', kind=f.job['job_kind'], base_commit=f.base)
        envelope = drafts.retained_draft_continuation(f.db, f.job_id, 'fourth-editor', 'fourth', repo=f.repo)
        auth, _ = draft.validate_continuation(envelope, f.job, 'fourth')
        self.assertEqual(auth['parent_attempt_id'], 'third')

    def test_extension_rejects_stale_predecessor_candidate_and_repeat(self):
        previous = self.next_failure()
        with self.assertRaisesRegex(ValueError, 'exact latest'):
            self.authorize(prior_approval_event_id=previous['id'] - 1)
        candidate = self.candidate
        self.candidate = json.loads(previous['payload_json'])['candidate']['id']
        with self.assertRaisesRegex(ValueError, 'current failed candidate'):
            self.authorize(prior_approval_event_id=previous['id'])
        self.candidate = candidate
        self.authorize(prior_approval_event_id=previous['id'])
        with self.assertRaises(ValueError):
            self.authorize(prior_approval_event_id=previous['id'])

    def test_extension_requires_preexisting_approval(self):
        with self.assertRaisesRegex(ValueError, 'no prior approval'):
            self.authorize(prior_approval_event_id=1)


class FailureNotesTests(unittest.TestCase):
    def test_large_success_log_cannot_hide_executor_proof_failure(self):
        with tempfile.TemporaryDirectory() as root:
            root = Path(root)
            verification, executor = root / 'verification.log', root / 'executor.log'
            verification.write_text('passing Rust tests\n' * 4000)
            executor.write_text('codec transition changed old-state semantics in event_chain_hash: animate-dead\n')
            for logs in ([executor, verification], [verification, executor]):
                result = drafts.failure_notes(logs)
                self.assertIn('event_chain_hash: animate-dead', result['text'])
                self.assertIn('passing Rust tests', result['text'])
                self.assertLessEqual(len(result['text'].encode()), draft.MAX_NOTE_BYTES)
