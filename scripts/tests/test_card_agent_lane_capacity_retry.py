"""A provider interruption preserves candidate history and resumes retained edits."""
from contextlib import closing
import unittest

import test_card_agent_lane_operator_retry as fixtures
from test_card_agent_store import coordinator
import card_agent_draft as draft
import card_agent_draft_queue as drafts
import card_agent_lane_terminal_retry as retry
import card_agent_lanes as lanes
import card_agent_store as store


class CapacityRetryTests(unittest.TestCase):
    def prepare(self, message):
        outer = fixtures.OperatorRetryTests()
        outer.setUp()
        self.addCleanup(outer.doCleanups)
        outer.authorize()
        f = self.f = outer.f
        coordinator.claim_job(f.db, 'capacity-editor', None, 300, job_ids=[f.job_id], base_commit=f.base,
                              execution_profile='astra-implement', **f.scope)
        store.start_attempt(f.db, f.job_id, 'capacity-editor', 'interrupted', kind=f.job['job_kind'], base_commit=f.base)
        envelope = drafts.retained_draft_continuation(f.db, f.job_id, 'capacity-editor', 'interrupted', repo=f.repo)
        _, checkpoint = draft.validate_continuation(envelope, f.job, 'interrupted')
        checkpoint['attempt_id'] = 'interrupted'
        log = f.root / 'capacity.log'
        log.write_text(message)
        checkpoint['notes']['log'] = draft.note(log)
        path = f.root / 'interrupted.json'
        draft.write_json(path, checkpoint)
        drafts.retain_failed_draft(f.db, f.job_id, 'capacity-editor', 'interrupted', path)
        coordinator.fail_job(f.db, f.job_id, 'capacity-editor', 'executor exited 2', 'interrupted')
        with closing(store.connect(f.db)) as db, db:
            lanes.pause_lane(db, 'b', 1, retry.STOP, f.owner)
        self.before = f.history()

    def authorize(self):
        f = self.f
        return retry.authorize(f.db, f.job_id, 'interrupted', epoch_id=f.epoch, lane_id='b', generation=1,
                               authority=f.owner, approved_by='operator', reason='One retry after model capacity outage')

    def test_capacity_retry_restores_new_draft_without_erasing_candidates(self):
        self.prepare('ERROR: Selected model is at capacity. Please try a different model.\n')
        f = self.f
        self.authorize()
        self.assertEqual(f.history(), self.before)
        coordinator.claim_job(f.db, 'recovered', None, 300, job_ids=[f.job_id], base_commit=f.base,
                              execution_profile='astra-implement', **f.scope)
        store.start_attempt(f.db, f.job_id, 'recovered', 'recovered', kind=f.job['job_kind'], base_commit=f.base)
        envelope = drafts.retained_draft_continuation(f.db, f.job_id, 'recovered', 'recovered', repo=f.repo)
        auth, checkpoint = draft.validate_continuation(envelope, f.job, 'recovered')
        self.assertEqual(auth['parent_attempt_id'], 'interrupted')
        self.assertEqual(checkpoint['verification'], 'unverified')
        with closing(store.connect(f.db)) as db:
            row = db.execute('SELECT automatic_edit_retries,automatic_validation_retries FROM jobs WHERE id=?', (f.job_id,)).fetchone()
            self.assertEqual(tuple(row), (1, 2))

    def test_semantic_failure_is_not_capacity_authority(self):
        self.prepare('Rust witness failed\n')
        with self.assertRaisesRegex(ValueError, 'model-capacity evidence'):
            self.authorize()
        self.assertEqual(self.f.history(), self.before)
        with closing(store.connect(self.f.db)) as db:
            self.assertEqual(lanes.lane(db, 'b')['pause_reason'], retry.STOP)
