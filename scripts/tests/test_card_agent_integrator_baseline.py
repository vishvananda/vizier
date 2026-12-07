"""Repair a stale target anchor without granting an engine or assertion waiver."""

import copy
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

import card_agent_baseline as gate
import card_agent_characterization as legacy
import card_agent_integrator_baseline as repair
import card_agent_optimistic as staging
import card_agent_review as review
from card_agent_profiles import lane_receipt
from test_card_agent_characterization import example_baseline, example_probe


class TargetBaselineTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.root = self.directory / 'repo'
        self.root.mkdir()
        staging.git(self.root, 'init', '-q')
        staging.git(self.root, 'config', 'user.name', 'Test')
        staging.git(self.root, 'config', 'user.email', 'test@example.invalid')
        self.original = example_baseline()
        self.write(legacy.BASELINE, json.dumps(self.original, indent=2) + '\n')
        for path in (legacy.CHARACTERIZATION, *legacy.baseline_case_paths(self.original)):
            self.write(path, 'retained assertion or instrumentation\n')
        self.write('engine.rs', 'unchanged engine\n')
        self.target = self.commit('Target with stale expectations')
        self.probe = example_probe(self.original, changed=True)
        self.probe['cases'][0]['event_chain_hash'] = 'f' * 64
        self.calls = []

    def write(self, name, content, root=None):
        path = (root or self.root) / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(content)

    def commit(self, message, root=None):
        root = root or self.root
        staging.git(root, 'add', '.')
        staging.git(root, 'commit', '-qm', message)
        return staging.git(root, 'rev-parse', 'HEAD')

    def prepare(self):
        def probe(root, commit, directory, label):
            self.calls.append((commit, label))
            value = copy.deepcopy(self.probe)
            (directory / (label + '-probe.json')).write_text(json.dumps(value))
            return value
        with patch.object(repair.probes, 'probe', side_effect=probe):
            self.proof = repair.prepare(self.root, self.target, self.directory / 'repair')
        self.child = self.directory / 'repair/source'
        return self.proof

    def full_gate(self):
        path = self.directory / 'gate.json'
        path.write_text(json.dumps({'schema_version': 1, 'lane': 'required',
            'verification_lane': 'production-integration', 'failures': [], 'failed_stage': None,
            'worktree_changed': False, 'budgets_enforced': True, 'git': {'commit': self.proof['commit']},
            'stages': [{'name': name, 'result_code': 0} for name in sorted(gate.STAGES)]}))
        return path

    def test_one_file_child_repairs_the_anchor_and_preserves_all_retained_inputs(self):
        proof = self.prepare()
        self.assertEqual(self.calls, [(self.target, 'target'), (proof['commit'], 'repair')])
        self.assertEqual(staging.git(self.root, 'rev-parse', 'HEAD'), self.target)
        self.assertEqual(json.loads((self.root / legacy.BASELINE).read_text()), self.original)
        self.assertEqual(staging.git(self.child, 'diff', '--name-only', self.target).splitlines(), [legacy.BASELINE])
        self.assertEqual(repair.require_proposal(self.root, proof), proof)
        self.assertFalse(proof['publishable'])
        self.assertEqual(proof['status'], repair.STATUS)
        changed = json.loads((self.child / legacy.BASELINE).read_text())
        self.assertEqual([row['command_trace_hash'] for row in changed['cases']],
                         [row['command_trace_hash'] for row in self.original['cases']])
        # The old anchor still fails; only the isolated child has new expectations.
        with self.assertRaisesRegex(ValueError, 'accepted base does not reproduce'):
            legacy.prove(self.original, self.probe, self.probe)
        self.assertEqual(legacy.prove(changed, self.probe, self.probe), changed)

    def test_target_command_changes_or_a_fresh_baseline_cannot_be_repaired_this_way(self):
        changed = copy.deepcopy(self.probe)
        changed['cases'][0]['command_trace_hash'] = '0' * 64
        with self.assertRaisesRegex(ValueError, 'command traces'):
            repair.refresh(self.original, changed)
        with self.assertRaisesRegex(ValueError, 'no baseline repair is needed'):
            repair.refresh(self.original, example_probe(self.original))
        for field, value in (('cases', self.probe['cases'][:-1]), ('hash_domains', {}),
                             ('normalization', 'normalize-other-fields')):
            with self.subTest(field=field), self.assertRaises(ValueError):
                repair.refresh(self.original, {**self.probe, field: value})

    def test_production_code_assertion_and_instrumentation_changes_are_not_baseline_repairs(self):
        proof = self.prepare()
        for path in ('engine.rs', legacy.CHARACTERIZATION, legacy.baseline_case_paths(self.original)[1]):
            with self.subTest(path=path):
                staging.git(self.child, 'checkout', '--detach', proof['commit'])
                self.write(path, 'different behavior\n', self.child)
                changed = self.commit('Change more than the baseline', self.child)
                with self.assertRaisesRegex(ValueError, 'one direct child'):
                    repair.require_proposal(self.root, {**proof, 'commit': changed})
                # Even an amended direct child cannot add production changes.
                staging.git(self.child, 'reset', '--soft', self.target)
                changed = self.commit('Amend the proposed repair', self.child)
                with self.assertRaisesRegex(ValueError, 'only its existing recorded hash file'):
                    repair.require_proposal(self.root, {**proof, 'commit': changed})

    def test_changed_diagnostic_tree_tooling_or_paired_behavior_is_refused(self):
        proof = self.prepare()
        for field, value in (('tree', '0' * 40), ('baseline_sha256', '0' * 64), ('changes', []),
                             ('tooling', {**proof['tooling'], 'input_digest': '0' * 64})):
            with self.subTest(field=field), self.assertRaises(ValueError):
                repair.require_proposal(self.root, {**proof, field: value})
        changed = copy.deepcopy(proof)
        changed['repair_probe']['cases'][0]['normalized_state_hash'] = '1' * 64
        with self.assertRaisesRegex(ValueError, 'changed the target diagnostic behavior'):
            repair.require_proposal(self.root, changed)

    def test_review_needs_the_complete_child_gate_and_binds_all_probe_evidence(self):
        proof = self.prepare()
        path = self.full_gate()
        job = repair.review_job(self.root, proof, path)
        self.assertEqual({item['label'] for item in job['evidence']},
                         {'baseline-repair', 'exact-child-full-gate', 'target-probe', 'repair-probe'})
        receipt = {'policy': review.POLICY, 'job_digest': review.digest(job), 'commit': proof['commit'],
            'tree': proof['tree'], 'execution': lane_receipt('astra-review'),
            'result': {'decision': 'approve', 'summary': 'Exact baseline-only repair; all traces retained.',
                       'findings': [], 'evidence': [item['label'] for item in job['evidence']]}}
        accepted = repair.reviewed(self.root, proof, path, receipt)
        self.assertFalse(accepted['card_acceptance'])
        for change in ({'commit': self.target}, {'job_digest': '0' * 64},
                       {'result': {**receipt['result'], 'decision': 'repair'}}):
            with self.subTest(change=change), self.assertRaises(ValueError):
                repair.reviewed(self.root, proof, path, {**receipt, **change})
        failed = json.loads(path.read_text())
        failed['stages'].pop()
        path.write_text(json.dumps(failed))
        with self.assertRaisesRegex(ValueError, 'complete passing'):
            repair.review_job(self.root, proof, path)


if __name__ == '__main__':
    unittest.main()
