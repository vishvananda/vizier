from contextlib import closing
import unittest

import test_card_agent_draft_queue as fixtures
from test_card_agent_draft_queue import store, draft
from card_agent_policy_retry import authorize


class PolicyRetryTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.DraftQueueTests()
        self.addCleanup(self.fixture.doCleanups)
        self.fixture.setUp()

    def test_authorized_policy_reuses_draft_without_erasing_a_spent_retry(self):
        f = self.fixture
        f.finish()
        f.authorize_and_lease()
        f.continuation()
        f.checkpoint = {**f.checkpoint, "attempt_id": "attempt-retry"}
        f.checkpoint_path = f.root / "second-draft.json"
        f.checkpoint_digest = draft.write_json(f.checkpoint_path, f.checkpoint)
        f.metadata = {"path": str(f.checkpoint_path), "sha256": f.checkpoint_digest}
        f.finish(worker="worker-retry", attempt="attempt-retry")
        store.set_leasing_paused(f.database, True, "owner approved policy change")
        result = authorize(f.database, f.job["job_id"], "attempt-retry", "owner")
        self.assertEqual(result["draft_digest"], f.checkpoint_digest)
        with self.assertRaisesRegex(ValueError, "already consumed"):
            authorize(f.database, f.job["job_id"], "attempt-retry", "owner")
        store.set_leasing_paused(f.database, False, "resume")
        f.lease("policy-worker", "policy-attempt")
        envelope = f.continuation("policy-worker", "policy-attempt")
        approval, checkpoint = draft.validate_continuation(envelope, f.job, "policy-attempt")
        self.assertIn("10s", approval["authorization"]["reason"])
        self.assertEqual(checkpoint, f.checkpoint)
        with closing(store.connect(f.database)) as db:
            self.assertEqual(db.execute("SELECT automatic_edit_retries FROM jobs").fetchone()[0], 0)
            self.assertEqual(db.execute("SELECT COUNT(*) FROM validations").fetchone()[0], 0)
        self.assertEqual(len(f.events("terminal-retry-authorized")), 2)
        self.assertEqual(len(f.events("draft-continuation-issued")), 2)

    def test_running_or_wrong_attempt_is_rejected(self):
        f = self.fixture
        with self.assertRaisesRegex(ValueError, "quiescent"):
            authorize(f.database, f.job["job_id"], "attempt-parent", "owner")
        f.finish()
        store.set_leasing_paused(f.database, True, "pause")
        with self.assertRaisesRegex(ValueError, "latest"):
            authorize(f.database, f.job["job_id"], "wrong-attempt", "owner")
