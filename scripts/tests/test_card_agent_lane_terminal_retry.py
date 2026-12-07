"""A bounded lane continuation preserves spend and restores unverified edits."""
from contextlib import closing
import json
import subprocess
import unittest

import test_card_agent_lane_candidate_retry as fixtures
from test_card_agent_store import coordinator
import card_agent_draft as draft
import card_agent_draft_queue as drafts
import card_agent_lane_terminal_retry as retry
import card_agent_lanes as lanes
import card_agent_store as store


class LaneTerminalRetryTests(unittest.TestCase):
    def setUp(self):
        # Reuse the real admitted lane-repair fixture, substituting a refused draft.
        self.fixture = fixtures.LaneCandidateRetryTests()
        self.fixture.complete_candidate = self.finish_draft
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        f = self.fixture
        with closing(store.connect(f.db)) as db, db:
            lanes.pause_lane(db, 'b', 1, retry.STOP, f.owner)
        self.before = f.history()

    def finish_draft(self, attempt):
        f = self.fixture
        coordinator.claim_job(f.db, 'editor', None, 300, job_ids=[f.job_id], base_commit=f.base,
                              execution_profile='astra-implement', **f.scope)
        store.start_attempt(f.db, f.job_id, 'editor', attempt, kind=f.job['job_kind'], base_commit=f.base)
        subprocess.run(['git', 'checkout', '--quiet', '--detach', f.base], cwd=f.repo, check=True)
        path = f.repo / f.job['path_grant']['exact'][0]
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text('incomplete retained witness\n')
        checkpoint = {'contract': draft.CONTRACT, 'schema_version': 1, 'verification': 'unverified',
                      **draft.snapshot(f.repo, f.job), 'attempt_id': attempt, 'parent': None,
                      'executor_provenance': {'workflow_commit': f.base},
                      'notes': {key: None for key in ('result', 'state', 'tool_state', 'log')}}
        self.path = f.root / 'draft.json'
        sha = draft.write_json(self.path, checkpoint)
        result = {'contract': 'card-edit-result-v1', 'schema_version': 1, 'job_id': f.job_id,
                  'decision': 'refused', 'summary': 'Incomplete', 'reason': 'Eight passes exhausted',
                  'case_ids': [], 'test_filters': [], 'changed_semantics': [], 'changed_serialization': [],
                  'remaining_clauses': [], 'commit_message': ''}
        rp = f.root / 'result.json'
        rp.write_text(json.dumps(result))
        coordinator.finish_job(f.db, f.job_id, 'editor', rp, attempt_id=attempt,
            attempt_state={'stage': 'refused', 'draft_checkpoint': {'path': str(self.path), 'sha256': sha}})

    def authorize(self, **overrides):
        f = self.fixture
        args = dict(epoch_id=f.epoch, lane_id='b', generation=1, authority=f.owner,
                    approved_by='test operator', reason='One new attempt; preserve required witnesses')
        return retry.authorize(f.db, f.job_id, 'original', **(args | overrides))

    def test_continuation_preserves_history_and_requires_fresh_validation(self):
        f = self.fixture
        result = self.authorize()
        self.assertEqual(result['new_allowance']['attempts'], 1)
        self.assertEqual(f.history(), self.before)
        with closing(store.connect(f.db)) as db:
            row = db.execute('SELECT * FROM jobs WHERE id=?', (f.job_id,)).fetchone()
            self.assertEqual((row['status'], row['automatic_validation_retries']), ('queued', 2))
            self.assertEqual(lanes.lane(db, 'b')['pause_reason'], '')
        coordinator.claim_job(f.db, 'next', None, 300, job_ids=[f.job_id], base_commit=f.base,
                              execution_profile='astra-implement', **f.scope)
        store.start_attempt(f.db, f.job_id, 'next', 'continued', kind=f.job['job_kind'], base_commit=f.base)
        envelope = drafts.retained_draft_continuation(f.db, f.job_id, 'next', 'continued')
        auth, checkpoint = draft.validate_continuation(envelope, f.job, 'continued')
        self.assertEqual(auth['parent_attempt_id'], 'original')
        self.assertEqual(checkpoint['verification'], 'unverified')

    def test_wrong_generation_and_owner_pause_leave_history_untouched(self):
        f = self.fixture
        with self.assertRaises(ValueError):
            self.authorize(generation=2)
        with closing(store.connect(f.db)) as db, db:
            lanes.pause_lane(db, 'b', 1, 'Owner requested pause', f.owner)
        with self.assertRaisesRegex(ValueError, 'preserve owner pauses'):
            self.authorize()
        self.assertEqual(f.history(), self.before)

    def test_recorded_budget_boundary_uses_same_draft_and_single_allowance(self):
        from unittest.mock import patch
        import card_agent_repair_replan as replan
        f=self.fixture
        with closing(store.connect(f.db)) as db, db:
            lanes.pause_lane(db,'b',1,retry.BUDGET_STOP,f.owner)
        prior={'job_id':'old-plan','job_digest':'retained'}
        with patch.object(replan,'packet',return_value=({'job_id':'new-plan'},'wave')), patch.object(replan.contract,'context',return_value=({'review_id':'review'},None)), patch.object(replan,'review_events',return_value=[{'payload_json':json.dumps(prior)}]):
            result=self.authorize()
        self.assertEqual(result['new_allowance']['attempts'],1)
        self.assertEqual(f.history(),self.before)
        with closing(store.connect(f.db)) as db:
            event=json.loads(db.execute("SELECT payload_json FROM events WHERE event_type='terminal-retry-authorized'").fetchone()[0])
            self.assertEqual(event['terminal_boundary']['retained_replan'],prior)
            self.assertEqual(lanes.lane(db,'b')['pause_reason'],'')

    def test_corrupt_draft_rolls_back_resume(self):
        self.path.write_text('{}')
        with self.assertRaisesRegex(ValueError, 'digest|corrupt'):
            self.authorize()
        with closing(store.connect(self.fixture.db)) as db:
            self.assertEqual(lanes.lane(db, 'b')['pause_reason'], retry.STOP)
            self.assertFalse(db.execute("SELECT 1 FROM events WHERE event_type='terminal-retry-authorized'").fetchone())

    def test_duplicate_allowance_is_rejected(self):
        f = self.fixture
        self.authorize()
        with closing(store.connect(f.db)) as db, db:
            db.execute("UPDATE jobs SET status='refused' WHERE id=?", (f.job_id,))
            lanes.pause_lane(db, 'b', 1, retry.STOP, f.owner)
        with self.assertRaisesRegex(ValueError, 'already consumed'):
            self.authorize()

class ReplanBudgetBoundaryTests(unittest.TestCase):
    def check(self, events, *, plan_id='new-plan', pause=None):
        from unittest.mock import patch
        import card_agent_repair_replan as replan
        plan={'job_id':plan_id}
        saved={'phase':'repairing','pause_reason':pause or retry.BUDGET_STOP}
        with patch.object(replan,'packet',return_value=(plan,'wave')), patch.object(replan.contract,'context',return_value=({'review_id':'review'},None)), patch.object(replan,'review_events',return_value=events):
            return retry.terminal_pause_proof(None,saved,'epoch')

    def test_exact_exhausted_replan_retains_original_and_new_input(self):
        old={'job_id':'old-plan','job_digest':'retained-digest'}
        result=self.check([{'payload_json':json.dumps(old)}])
        self.assertEqual(result['retained_replan'],old)
        self.assertEqual(result['review_id'],'review')
        self.assertEqual(result['reason'],retry.BUDGET_STOP)
        self.assertTrue(result['blocked_input_digest'])

    def test_missing_replan_or_unchanged_input_does_not_gain_allowance(self):
        with self.assertRaisesRegex(ValueError,'retained replan'):self.check([])
        with self.assertRaisesRegex(ValueError,'has not exhausted'):
            self.check([{'payload_json':json.dumps({'job_id':'new-plan'})}])

    def test_owner_pause_is_not_a_budget_boundary(self):
        with self.assertRaisesRegex(ValueError,'preserve owner pauses'):
            self.check([],pause='Owner requested pause')
