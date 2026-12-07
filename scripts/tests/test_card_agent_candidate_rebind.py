import json
import unittest
from contextlib import closing

import test_card_agent_candidate_continuation as continuation
from test_card_agent_draft_queue import coordinator, store
import card_agent_candidate_rebind as rebinding
import card_agent_draft_queue as queue
from card_agent_candidate_upgrade import PIN_FAILURE
from test_card_agent_candidate_upgrade import stopped_canary, commit_upgrade
import card_agent_workflow_upgrade as workflow_upgrade


REASON = continuation.REASON


class CandidateRebindTests(unittest.TestCase):
    setUp = continuation.CandidateContinuationTests.setUp
    git = continuation.CandidateContinuationTests.git
    lease = continuation.CandidateContinuationTests.lease
    events = continuation.CandidateContinuationTests.events
    authorize = continuation.CandidateContinuationTests.authorize
    claim = continuation.CandidateContinuationTests.claim
    history = continuation.CandidateContinuationTests.history
    mutate_required_claim = continuation.CandidateContinuationTests.mutate_required_claim

    def failed_preparation(self, *, issued=False, reason='operational:claim-prepare: executor pin changed'):
        self.authorize()
        store.set_leasing_paused(self.database, False, 'claim')
        self.lease('worker-retry', 'attempt-preparation')
        if issued:
            queue.retained_draft_continuation(self.database, self.job['job_id'], 'worker-retry',
                                             'attempt-preparation', repo=self.repo)
        coordinator.fail_job(self.database, self.job['job_id'], 'worker-retry',
                             reason, 'attempt-preparation')
        store.set_leasing_paused(self.database, True, 'rebind unused continuation')

    def upgrade(self, *, registered=True):
        stopped_canary(self)
        head = commit_upgrade(self)
        if registered:
            workflow_upgrade.approve(self.database, 'stopped', head, self.repo, self.root / 'upgrade.json',
                                     'owner', 'Fix the stopped executor')

    def test_rebind_preserves_history_and_issues_candidate_once(self):
        self.failed_preparation()
        self.upgrade()
        before = self.history()
        rebinding.rebind(self.database, self.job['job_id'], self.repo, REASON)
        self.assertEqual(before, self.history())
        envelope = self.claim('attempt-rebound')
        self.assertEqual(envelope['authorization']['parent_attempt_id'], 'attempt-parent')
        self.assertEqual(envelope['authorization']['attempt_id'], 'attempt-rebound')
        with self.assertRaisesRegex(ValueError, 'paused, quiescent'):
            rebinding.rebind(self.database, self.job['job_id'], self.repo, REASON)

    def test_issued_candidate_cannot_be_rebound(self):
        self.failed_preparation(issued=True)
        self.upgrade()
        with self.assertRaisesRegex(ValueError, 'issued or already rebound'):
            rebinding.rebind(self.database, self.job['job_id'], self.repo, REASON)

    def test_unapproved_executor_cannot_be_rebound(self):
        self.failed_preparation()
        self.upgrade(registered=False)
        with self.assertRaisesRegex(ValueError, 'recorded executor upgrade'):
            rebinding.rebind(self.database, self.job['job_id'], self.repo, REASON)

    def test_changed_claims_cannot_be_rebound(self):
        self.failed_preparation()
        self.upgrade()
        self.mutate_required_claim('missing')
        with self.assertRaisesRegex(ValueError, 'every declared claim'):
            rebinding.rebind(self.database, self.job['job_id'], self.repo, REASON)

    def test_raw_luna_preparation_failure_rebinds_once_without_model_or_budget_credit(self):
        self.failed_preparation(reason=PIN_FAILURE)
        self.upgrade()
        before = self.history()
        rebinding.rebind(self.database, self.job['job_id'], self.repo, REASON)
        self.assertEqual(self.history(), before)
        approval = self.events('candidate-retry-authorized')[-1]
        self.assertEqual(approval['next_attempt_number'], 3)
        self.assertEqual(approval['preparation_failure']['id'], 'attempt-preparation')
        self.assertEqual(approval['preparation_failure_event']['event_type'], 'job-failed')
        # A later approved workflow upgrade changes only the pin, retaining the
        # spent preparation allowance and the exact third attempt authorization.
        old = self.git('rev-parse', 'HEAD').strip()
        new = commit_upgrade(self, 'second')
        workflow_upgrade.approve(self.database, 'stopped', new, self.repo, self.root / 'second.json',
                                 'owner', 'Second fix', supersedes=old)
        latest = self.events('candidate-retry-authorized')[-1]
        self.assertEqual(latest['preparation_failure'], approval['preparation_failure'])
        self.assertEqual(latest['next_attempt_number'], 3)
        self.assertEqual(self.history(), before)
        store.set_leasing_paused(self.database, False, 'try again')
        self.lease('worker-retry', 'attempt-second-preparation')
        coordinator.fail_job(self.database, self.job['job_id'], 'worker-retry', PIN_FAILURE, 'attempt-second-preparation')
        store.set_leasing_paused(self.database, True, 'stop')
        with self.assertRaisesRegex(ValueError, 'already rebound'):
            rebinding.rebind(self.database, self.job['job_id'], self.repo, REASON)

    def test_raw_error_with_any_model_state_cannot_rebind(self):
        self.failed_preparation(reason=PIN_FAILURE)
        self.upgrade()
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE attempts SET state_json=json_set(state_json,'$.model','gpt-5.6-luna') "
                       "WHERE id='attempt-preparation'")
        before = self.history()
        with self.assertRaisesRegex(ValueError, 'without model or draft activity'):
            rebinding.rebind(self.database, self.job['job_id'], self.repo, REASON)
        self.assertEqual(self.history(), before)

    def test_raw_error_with_prior_execution_stage_cannot_rebind(self):
        self.failed_preparation(reason=PIN_FAILURE)
        self.upgrade()
        with closing(store.connect(self.database)) as db, db:
            store.record_event(db, 'attempt', 'attempt-preparation', 'attempt-stage', {'from': 'leased', 'to': 'editing'})
        with self.assertRaisesRegex(ValueError, 'without model or draft activity'):
            rebinding.rebind(self.database, self.job['job_id'], self.repo, REASON)

    def test_similar_raw_failure_is_not_preparation_authority(self):
        self.failed_preparation(reason=PIN_FAILURE + ' after model started')
        self.upgrade()
        with self.assertRaisesRegex(ValueError, 'pre-executor preparation'):
            rebinding.rebind(self.database, self.job['job_id'], self.repo, REASON)

    def test_rebind_requires_exact_upgrade_receipt(self):
        self.failed_preparation(reason=PIN_FAILURE)
        self.upgrade()
        with closing(store.connect(self.database)) as db, db:
            db.execute("UPDATE canary_runs SET config_json='{}' WHERE id='stopped'")
        with self.assertRaisesRegex(ValueError, 'recorded executor upgrade'):
            rebinding.rebind(self.database, self.job['job_id'], self.repo, REASON)

    def test_raw_failure_does_not_bypass_checkpoint_validation(self):
        from pathlib import Path
        self.failed_preparation(reason=PIN_FAILURE)
        self.upgrade()
        path = Path(self.events('candidate-retry-authorized')[0]['checkpoint_path'])
        path.write_bytes(path.read_bytes() + b' ')
        before = self.history()
        with self.assertRaisesRegex(ValueError, 'corrupt'):
            rebinding.rebind(self.database, self.job['job_id'], self.repo, REASON)
        self.assertEqual(self.history(), before)
