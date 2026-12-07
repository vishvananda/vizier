"""Lost producer uploads resume transport without another model or gate."""

import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest.mock import patch

import card_agent_integrator_preflight as preflight
import card_agent_optimistic_integrator_worker as worker


class TransportTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        self.config = {'state_dir': str(self.root), 'adopt_preflight': True,
                       'execution_mode': 'trusted-integrator'}
        self.request = {'batch': 'fixture', 'round': 1, 'preflight_adoption': True}
        self.rounds = self.root / 'batches/fixture/round-1'
        self.rounds.mkdir(parents=True)
        self.report = {'target': 'a' * 40, 'preflight': {'preflight_sha256': 'b' * 64}}

    def test_lost_upload_reply_replays_same_proposal_without_starting_work(self):
        with patch.object(worker, 'run_agent', side_effect=AssertionError('restarted model')), \
                patch.object(worker, 'git') as git, patch.object(worker, 'remote_url', return_value='fixture'), \
                patch.object(worker, 'signed_evidence', return_value={'archive': 'retained'}), \
                patch.object(worker, 'local_check', return_value=None), \
                patch.object(worker, 'submission_report', return_value=self.report), \
                patch.object(worker, 'upload_preflight', side_effect=[
                    subprocess.TimeoutExpired(['upload'], 10), {'status': 'retained'}]) as upload, \
                patch.object(worker, 'submit', return_value={'status': 'sealed'}) as submit:
            with self.assertRaises(subprocess.TimeoutExpired):
                worker.publish_and_submit(self.config, self.rounds, 'fixture', 1,
                                          self.report['target'], self.report, self.root / 'repo')
            self.assertTrue((self.rounds / 'proposed.json').is_file())
            self.assertFalse((self.rounds / 'ready.json').exists())
            self.assertEqual(worker.integrate(self.config, self.request)['status'], 'sealed')
            self.assertEqual(upload.call_count, 2)
            self.assertEqual(git.call_count, 2)
            self.assertEqual(submit.call_args.args[4:6], (self.report['target'], self.report))
            self.assertTrue((self.rounds / 'ready.json').is_file())

    def test_transport_recovery_resolves_current_vocabulary_without_an_endpoint(self):
        proof = {**self.report['preflight'], 'vocabulary': {'validation_commit': 'c' * 40}}
        with patch.object(preflight, 'full', side_effect=AssertionError('reran full validation')), \
                patch.object(preflight, 'final', return_value={'status': 'passed', 'attestation': proof}) as final, \
                patch.object(worker, 'signed_evidence') as retained:
            result = worker.submission_report(self.config, self.rounds, self.request, self.root, self.report)
        self.assertEqual(result['preflight'], proof)
        self.assertEqual(final.call_args.kwargs, {'remote_authority': True})
        retained.assert_called_once_with(self.rounds, proof)

    def test_prepared_vocabulary_commit_is_transported_with_its_proposal(self):
        report = {**self.report, 'preflight': {**self.report['preflight'],
                  'vocabulary': {'validation_commit': 'c' * 40}}}
        with patch.object(worker, 'git') as git, patch.object(worker, 'remote_url', return_value='fixture'), \
                patch.object(worker, 'signed_evidence', return_value={'archive': 'retained'}), \
                patch.object(worker, 'upload_preflight'), patch.object(worker, 'submit'):
            worker.publish_and_submit(self.config, self.rounds, 'fixture', 1,
                                      report['target'], report, self.root / 'repo')
        self.assertEqual(git.call_args.args[-2:], (
            '+' + 'a' * 40 + ':refs/vizier/integration/fixture/r1',
            '+' + 'c' * 40 + ':refs/vizier/integration/fixture/preflight-r1'))


if __name__ == '__main__':
    unittest.main()
