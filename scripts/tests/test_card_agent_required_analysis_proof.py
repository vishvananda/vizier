"""Production publication proof includes every declared required engine lane."""

import json
import unittest

import card_agent_baseline as baseline
import rust_test_lanes as lanes
import test_rust_test_lanes as fixtures


class RequiredAnalysisProofTests(unittest.TestCase):
    def setUp(self):
        self.f = fixtures.AnalysisLaneTests()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)

    def test_proof_requires_the_adjacent_receipt_when_the_source_declares_it(self):
        root = self.f.root
        commit = lanes.source(root)['commit']
        path = self.f.target / 'gate.json'
        report = {'schema_version': 1, 'lane': 'required', 'verification_lane': 'production-integration',
                  'failures': [], 'failed_stage': None, 'worktree_changed': False, 'budgets_enforced': True,
                  'git': {'commit': commit}, 'stages': [{'name': name, 'result_code': 0} for name in sorted(baseline.STAGES)]}
        path.write_text(json.dumps(report))
        with self.assertRaisesRegex(ValueError, 'required analysis proof'):
            baseline.gate_proof(root, commit, path)
        report['analysis_report'] = self.f.value()
        path.write_text(json.dumps(report))
        self.assertEqual(baseline.gate_proof(root, commit, path)['tested_commit'], commit)
        report['analysis_report']['source']['commit'] = '0' * 40
        path.write_text(json.dumps(report))
        with self.assertRaisesRegex(ValueError, 'required analysis proof'):
            baseline.gate_proof(root, commit, path)
        report['analysis_report'] = self.f.value()
        report['stages'] = [row for row in report['stages'] if row['name'] != lanes.STAGE]
        path.write_text(json.dumps(report))
        with self.assertRaisesRegex(ValueError, 'complete passing'):
            baseline.gate_proof(root, commit, path)


if __name__ == '__main__':
    unittest.main()
