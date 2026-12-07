"""A final report must retain the full preflight of exactly what is submitted."""

import copy
import json
import unittest
from unittest.mock import patch

import card_agent_baseline as baseline
import card_agent_integrator_attestation as attestation
import card_agent_integrator_preflight as preflight
import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator
import card_agent_reports as reports
import test_card_agent_integrator_preflight as fixtures


class AttestationTests(unittest.TestCase):
    def setUp(self):
        self.f = fixtures.PreflightTests()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        self.root, self.request, self.report = self.f.root, self.f.request, self.f.report
        self.config = self.f.f.config
        self.checks = self.f.f.root / 'checks'
        directory = self.checks / 'check-one'
        directory.mkdir(parents=True)
        log = directory / 'check.log'
        log.write_text('trusted normalization and validation output\n')
        self.log = log
        gate = directory / 'gate.json'
        gate.write_text(json.dumps({'schema_version': 1, 'lane': 'required',
            'verification_lane': 'production-integration', 'failures': [], 'failed_stage': None,
            'worktree_changed': False, 'budgets_enforced': True, 'git': {'commit': self.f.commit},
            'stages': [{'name': name, 'result_code': 0} for name in sorted(baseline.STAGES)]}))
        binding = preflight.check_report(self.config, self.request, self.root, self.report)
        step = {'command': ['trusted-check'], 'log': reports.describe(log)}
        # What a full preflight retains: normalization from the proposal it started on (here it committed
        # nothing), then the focused checks and the production gate command with its report.
        normalized = {**step, 'commit': self.f.commit}
        gate_check = {'command': ['scripts/verify.sh', '--report', str(gate.resolve())], 'log': reports.describe(log)}
        self.result = {'contract': preflight.CONTRACT, 'check': 'full', 'status': 'passed',
            'submitted': False, 'failures': [], 'binding': binding, 'report': self.report,
            'logs': [reports.describe(log)], 'receipt': {
                'commit': self.f.commit, 'tree': binding['tree'], 'manifest': self.request['manifest'],
                'proposal_commit': self.f.commit, 'normalization': [normalized] * 3, 'validation': {
                    'commit': self.f.commit, 'tree': binding['tree'],
                    'checks': [step] * (len(self.request['manifest']['packets']) + 2) + [gate_check],
                    'gate': reports.describe(gate), 'gate_proof': baseline.gate_proof(self.root, self.f.commit, gate)}}}
        self.path = directory / 'result.json'
        self.path.write_text(json.dumps(self.result))

    def final(self, report=None):
        return preflight.final(self.config, self.request, self.root, report or self.report, self.checks)

    def test_exact_full_pass_can_be_submitted_under_the_required_policy(self):
        value = self.final()
        self.assertEqual(value['status'], 'passed', value)
        report = {**self.report, 'preflight': value['attestation']}
        strict = {**self.config, 'require_preflight': True, 'workflow_receipt': '/tested-workflow.json'}
        with patch.object(integrator, 'tested_tooling', return_value=self.result['binding']['tooling_input_digest']):
            sealed = integrator.submit(strict, self.request['batch'], self.request['round'], self.f.commit, report)
        self.assertEqual(sealed['status'], 'sealed')

    def test_missing_or_stale_attestation_refuses_before_consuming_a_round(self):
        before = self.f.snapshot()
        strict = {**self.config, 'require_preflight': True, 'workflow_receipt': '/tested-workflow.json'}
        valid = self.final()['attestation']
        for value in (None, {**valid, 'round': 2}, {**valid, 'tooling_input_digest': '0' * 64},
                      {**valid, 'tree': '0' * 40}, {**valid, 'report_digest': '0' * 64}):
            report = {**self.report, **({'preflight': value} if value else {})}
            with self.subTest(value=value), patch.object(integrator, 'tested_tooling',
                    return_value=self.result['binding']['tooling_input_digest']), self.assertRaisesRegex(ValueError, 'exact final preflight'):
                integrator.submit(strict, self.request['batch'], self.request['round'], self.f.commit, report)
        self.assertEqual(self.f.snapshot(), before)

    def test_changed_report_worktree_and_logs_cannot_reuse_a_pass(self):
        changed = copy.deepcopy(self.report)
        changed['resolutions'][next(iter(changed['resolutions']))] += ' Changed explanation.'
        self.assertEqual(self.final(changed)['status'], 'failed')
        stray = self.root / 'uncommitted.txt'
        stray.write_text('later edit')
        self.assertEqual(self.final()['status'], 'failed')
        stray.unlink()
        self.log.write_text('rewritten evidence')
        self.assertEqual(self.final()['status'], 'failed')

    def test_incomplete_gate_and_changed_manifest_are_rejected(self):
        for change in ('gate', 'manifest', 'head'):
            result = copy.deepcopy(self.result)
            if change == 'gate':
                result['receipt']['validation']['checks'].pop()
            elif change == 'head':
                result['binding']['head'] = '0' * 40
            else:
                result['receipt']['manifest']['obligations'] = {}
            self.path.write_text(json.dumps(result))
            self.assertEqual(self.final()['status'], 'failed', change)

    def test_final_applies_the_evidence_contract_adoption_and_the_handoff_apply_after_the_turn(self):
        import card_agent_optimistic_handoff as handoff
        cases = {'normalization': lambda receipt: receipt['normalization'][-1].update(commit=self.request['target']),
                 'gate command': lambda receipt: receipt['validation']['checks'][-1].update(command=['focused'])}
        for name, change in cases.items():
            with self.subTest(name):
                result = copy.deepcopy(self.result)
                change(result['receipt'])
                self.path.write_text(json.dumps(result))
                with self.assertRaises(ValueError) as after:
                    handoff.validation_proof(attestation.adoptable(result['receipt'], self.f.commit), self.root)
                refused = self.final()
                self.assertEqual(refused['status'], 'failed')
                self.assertIn(str(after.exception), refused['failures'][0]['message'])
        self.path.write_text(json.dumps(self.result))
        self.assertEqual(self.final()['status'], 'passed')

    def test_required_policy_and_authority_expose_an_unavailable_workflow_receipt(self):
        with self.assertRaisesRegex(ValueError, 'workflow test receipt'):
            integrator.configuration({**self.config, 'require_preflight': True})
        result = preflight.run({**self.config, 'require_preflight': True,
                                'workflow_receipt': '/missing-workflow-receipt.json'},
                               self.request, self.root, self.report)
        self.assertEqual(result['status'], 'failed')
        self.assertIn('missing-workflow-receipt', result['failures'][0]['message'])

    def bench_board_proposal(self):
        """A proposal holding the bench boards' record and its refresh script, as main's trees have since
        2026-09-23, with the report, binding and gate a full preflight of it retains."""
        import card_agent_optimistic_execution as execution
        for name in execution.BENCH_BOARD_PATHS:
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text('fixture\n')
        staging.git(self.root, 'add', '-A')
        staging.git(self.root, 'commit', '-qm', 'Record the bench boards')
        commit = staging.git(self.root, 'rev-parse', 'HEAD')
        report = {**self.report, 'target': commit, 'tooling_changes': [
            {'path': execution.BENCH_BOARD_PATHS[0], 'reason': 'The bench boards record and its refresh.'}]}
        binding = preflight.check_report(self.config, self.request, self.root, report)
        directory = self.checks / 'check-fallback'
        directory.mkdir()
        gate = directory / 'gate.json'
        value = json.loads((self.path.parent / 'gate.json').read_text())
        value['git']['commit'] = commit
        gate.write_text(json.dumps(value))
        step = {'command': ['trusted-check'], 'log': reports.describe(self.log)}
        gate_check = {'command': ['scripts/verify.sh', '--report', str(gate.resolve())], 'log': reports.describe(self.log)}
        result = {**copy.deepcopy(self.result), 'binding': binding, 'report': report}
        result['receipt'].update(commit=commit, tree=binding['tree'], proposal_commit=commit, validation={
            'commit': commit, 'tree': binding['tree'],
            'checks': [step] * (len(self.request['manifest']['packets']) + 2) + [gate_check],
            'gate': reports.describe(gate), 'gate_proof': baseline.gate_proof(self.root, commit, gate)})
        return result, report, directory

    def normalized_by_the_executor(self, result, directory):
        """The executor's own normalization of the proposal, its commands recorded and not run."""
        import card_agent_optimistic_execution as execution
        import card_agent_validation_scope as scope
        receipt = {key: result['receipt'][key] for key in ('commit', 'tree', 'manifest')}
        with patch.object(execution, 'bounded_run') as ran:
            execution.normalize_publication(receipt, self.root, directory)
        self.assertEqual([call.args[0] for call in ran.call_args_list],
                         [tuple(step['command']) for step in receipt['normalization']])
        self.assertFalse(scope.supported(self.root))   # the tree's validation tooling is not the runtime's
        result['receipt']['normalization'] = receipt['normalization']
        return receipt['normalization']

    def test_the_fallback_paths_bench_board_refresh_is_the_fourth_stage_final_accepts(self):
        """Batch f880427655 (2026-10-19): a tree whose tooling differs from the runtime normalizes in four stages,
        the full publication command, the tree's bench board refresh, the test inventory and the characterization
        refresh. Final counted three, so the round passed narrow and full and was refused at final."""
        import card_agent_optimistic_execution as execution
        result, report, directory = self.bench_board_proposal()
        steps = self.normalized_by_the_executor(result, directory)
        target = self.request['manifest']['target']
        self.assertEqual([step['command'][1:] for step in steps[:2]],
                         [[], ['scripts/bench_board_keys.py', '--base', target]])
        self.assertEqual(steps[0]['command'], ['scripts/update-publication-artifacts.sh'])
        (directory / 'result.json').write_text(json.dumps(result))
        value = preflight.final(self.config, self.request, self.root, report, self.checks)
        self.assertEqual(value['status'], 'passed', value)
        self.assertEqual(execution.require_normalization(steps, self.request['manifest'], self.root,
                                                         result['receipt']['proposal_commit']),
                         (execution.PUBLICATION, execution.BENCH_BOARD_KEYS, execution.TEST_INVENTORY,
                          execution.CHARACTERIZATION))

    def inspect(self, result, report, commit):
        """Final's check of a retained result, without recomputing the tooling binding it already holds."""
        tools = {'input_digest': result['binding']['tooling_input_digest'], 'clean_inputs': True}
        return attestation.inspect_result(result, self.request, self.root, report, commit=commit, tools=tools,
                                          preflight_sha256='e' * 64)

    def test_a_fourth_stage_that_is_not_the_exact_bench_board_refresh_is_refused(self):
        result, report, directory = self.bench_board_proposal()
        steps = self.normalized_by_the_executor(result, directory)
        commit = result['receipt']['commit']
        self.assertEqual(self.inspect(result, report, commit)['commit'], commit)
        python = steps[1]['command'][0]
        changes = {
            'another command': ([steps[0], {**steps[1], 'command': [python, 'scripts/other.py']}, *steps[2:]],
                                'bench board refresh must be exactly'),
            'another base': ([steps[0], {**steps[1], 'command': [*steps[1]['command'][:-1], '0' * 40]}, *steps[2:]],
                             'bench board refresh must be exactly'),
            'after the test inventory': ([steps[0], steps[2], steps[1], steps[3]], 'bench board refresh must be exactly'),
            'a repeated stage': ([steps[0], steps[2], steps[2], steps[3]], 'bench board refresh must be exactly'),
            'missing on a tree with the record': ([steps[0], *steps[2:]], '3 stages where this tree takes 4'),
            'a fifth stage': ([*steps[:3], steps[2], steps[3]], '5 stages where this tree takes 4'),
        }
        for name, (normalization, message) in changes.items():
            with self.subTest(name):
                changed = copy.deepcopy(result)
                changed['receipt']['normalization'] = normalization
                with self.assertRaisesRegex(ValueError, 'final preflight requires complete normalization.*' + message):
                    self.inspect(changed, report, commit)

    def test_three_stages_pass_without_the_fallback_and_four_are_refused_there(self):
        """Publication preparation refreshes the bench boards itself, so its normalization stays three stages
        on a tree with the record; and a tree without the record takes three on either path."""
        result, report, directory = self.bench_board_proposal()
        steps = self.normalized_by_the_executor(result, directory)
        commit, target = result['receipt']['commit'], self.request['manifest']['target']
        prepared = {**steps[0], 'command': [steps[1]['command'][0], 'scripts/card_agent_publication_prepare.py',
                                            '--base', target, '--report', str(directory / 'publication-preparation.json')]}
        changed = copy.deepcopy(result)
        changed['receipt']['normalization'] = [prepared, *steps[2:]]
        self.assertEqual(self.inspect(changed, report, commit)['commit'], commit)
        changed['receipt']['normalization'] = [prepared, *steps[1:]]
        with self.assertRaisesRegex(ValueError, '4 stages where this tree takes 3'):
            self.inspect(changed, report, commit)
        # setUp's tree holds no record: its three stages pass (test_exact_full_pass...) and a fourth is refused.
        changed = copy.deepcopy(self.result)
        self.assertEqual(self.inspect(changed, self.report, self.f.commit)['commit'], self.f.commit)
        changed['receipt']['normalization'].insert(1, steps[1])
        with self.assertRaisesRegex(ValueError, '4 stages where this tree takes 3'):
            self.inspect(changed, self.report, self.f.commit)

    def test_matching_executor_requires_and_checks_the_packet_union_report(self):
        import card_agent_packet_union as union
        import card_agent_validation_scope as scope
        packets, groups = [], []
        for wrapped in self.request['manifest']['packets']:
            job = wrapped['job']
            evidence = job.get('evidence', {})
            cases = sorted(set(evidence.get('foundation_cases', []) + evidence.get('set_cases', [])
                               + [card['case_id'] for card in job['cards']]))
            rust = sorted(set(evidence.get('compiler_tests', []) + evidence.get('roundtrip_tests', [])
                              + evidence.get('runtime_tests', []))) if job.get('contract') else []
            mode = 'implementation' if job.get('contract') and job['job_kind'] in ('compiler-cluster', 'typed-foundation') else 'parsed'
            packets.append({'job_id': job['job_id'], 'set_code': job['set_code'], 'mode': mode,
                'cards': [{'oracle_id': card['oracle_id'], 'case_id': card['case_id']} for card in job['cards']],
                'required_cases': cases, 'rust_tests': rust})
            groups.append({'set_code': job['set_code'], 'mode': mode, 'jobs': [job['job_id']],
                'cases': cases, 'rust_tests': rust,
                'promotions': [[card['oracle_id'], [card['case_id']]] for card in job['cards']]})
        path = self.path.parent / 'packet-union-report.json'
        path.write_text(json.dumps({'contract': union.CONTRACT, 'passed': True,
            'manifest_digest': staging.digest(self.request['manifest']), 'packets': packets, 'groups': groups,
            'source': {'commit': self.f.commit, 'tree': self.result['binding']['tree']}}))
        validation = self.result['receipt']['validation']
        validation['checks'] = [validation['checks'][0]] * 3 + [validation['checks'][-1]]
        validation['packet_union'] = reports.describe(path)
        self.path.write_text(json.dumps(self.result))
        with patch.object(scope, 'supported_commit', return_value=True):
            value = self.final()
            self.assertEqual(value['status'], 'passed', value)
            del validation['packet_union']
            self.path.write_text(json.dumps(self.result))
            refused = self.final()
            self.assertEqual(refused['status'], 'failed')
            self.assertIn('packet union report', str(refused))


if __name__ == '__main__':
    unittest.main()
