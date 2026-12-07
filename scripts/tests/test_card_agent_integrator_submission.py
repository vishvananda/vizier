"""Submission transport replay preserves the same sealed proposal and round."""

from contextlib import closing
import copy
import unittest
from unittest.mock import patch

import card_agent_integrator_submission as submission
import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator
import test_card_agent_integrator_preflight as fixtures


class SubmissionTests(unittest.TestCase):
    def setUp(self):
        self.f = fixtures.PreflightTests()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        self.config, self.request = self.f.f.config, self.f.request

    def submit(self, report=None):
        return integrator.submit(self.config, self.request['batch'], self.request['round'],
                                 self.f.commit, report or self.f.report)

    def test_a_lost_success_response_replays_without_sealing_or_charging_again(self):
        result = self.submit()
        before = self.f.snapshot()
        with patch.object(staging, 'seal', side_effect=AssertionError('replay resealed')):
            self.assertEqual(self.submit(), result)
        changed = copy.deepcopy(self.f.report)
        changed['resolutions'][next(iter(changed['resolutions']))] += ' Different.'
        with self.assertRaisesRegex(ValueError, 'another exact commit or report'):
            self.submit(changed)
        self.assertEqual(self.f.snapshot(), before)

    def test_failed_result_journal_rolls_back_the_seal_and_keeps_the_request(self):
        with patch.object(submission, 'save', side_effect=OSError('journal interrupted')):
            with self.assertRaisesRegex(OSError, 'journal interrupted'):
                self.submit()
        self.assertEqual(self.f.f.events(integrator.SUBMITTED), [])
        with closing(staging.connect(self.f.f.db)) as db:
            self.assertIsNotNone(integrator.open_request(db, self.request['batch']))
            self.assertEqual(db.execute("SELECT COUNT(*) FROM history WHERE kind='consolidation-sealed'").fetchone()[0], 0)
        self.assertEqual(self.submit()['status'], 'sealed')
        self.assertEqual(len(self.f.f.events(integrator.REQUESTED)), 1)

    def test_rejection_feedback_recovers_once_after_interruption(self):
        bad = {**self.f.report, 'target': '0' * 40}
        with patch.object(integrator, 'request', side_effect=OSError('feedback response interrupted')):
            with self.assertRaisesRegex(OSError, 'feedback response interrupted'):
                self.submit(bad)
        result = self.submit(bad)
        self.assertEqual(result['status'], 'rejected')
        self.assertEqual(result['next']['round'], 2)
        before = self.f.snapshot()
        self.assertEqual(self.submit(bad), result)
        self.assertEqual(self.f.snapshot(), before)
        self.assertEqual(len(self.f.f.events(integrator.REQUESTED)), 2)

    def test_existing_feedback_after_a_lost_response_is_not_requested_again(self):
        bad = {**self.f.report, 'target': '0' * 40}
        original = integrator.request
        def lost(*args, **kwargs):
            original(*args, **kwargs)
            raise OSError('lost feedback response')
        with patch.object(integrator, 'request', side_effect=lost):
            with self.assertRaisesRegex(OSError, 'lost feedback response'):
                self.submit(bad)
        with patch.object(integrator, 'request', side_effect=AssertionError('new round')):
            result = self.submit(bad)
        self.assertEqual(result['next']['round'], 2)
        self.assertEqual(len(self.f.f.events(integrator.REQUESTED)), 2)

    def test_unrelated_successor_feedback_is_not_claimed_as_a_rejection_result(self):
        bad = {**self.f.report, 'target': '0' * 40}
        with patch.object(integrator, 'request', side_effect=OSError('feedback interrupted')):
            with self.assertRaises(OSError):
                self.submit(bad)
        integrator.request(integrator.configuration(self.config), self.request['batch'], 'review', 'Unrelated review')
        before = self.f.snapshot()
        with self.assertRaisesRegex(ValueError, 'unrelated successor feedback'):
            self.submit(bad)
        self.assertEqual(self.f.snapshot(), before)


if __name__ == '__main__':
    unittest.main()
