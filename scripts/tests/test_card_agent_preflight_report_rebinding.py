"""Report wording gets a fresh signature without another deterministic run."""

import copy
import json
import os
from pathlib import Path
import sys
import unittest
from unittest.mock import patch

import card_agent_integrator_attestation as attestation
import card_agent_integrator_preflight as preflight
import card_agent_preflight_bundle as bundle
import card_agent_preflight_executor as executor
import card_agent_preflight_report_rebinding as rebinding
import card_agent_preflight_signing as signing
from card_agent_process import bounded_run
import test_card_agent_integrator_attestation as fixtures


class ReportRebindingTests(unittest.TestCase):
    def setUp(self):
        f = fixtures.AttestationTests()
        f.setUp()
        self.addCleanup(f.doCleanups)
        self.fixture = f
        self.private, self.public = signing.generate()
        self.runner = executor.Executor(f.config, f.request, f.root, f.checks,
                                        'integrator-' + 'a' * 32, self.private)
        self.value = copy.deepcopy(f.result)
        self.value['directory'] = str(f.path.parent.resolve())
        self.value['receipt']['review'] = copy.deepcopy(f.report)
        # Every retained step runs a real short process. The production gate keeps its command, so the
        # evidence contract finds its report, and runs a stand-in scripts/verify.sh outside the repository.
        for step in self.value['receipt']['normalization'] + self.value['receipt']['validation']['checks'][:-1]:
            step['command'] = [sys.executable, '-c', 'pass']
        self.stand_in = f.f.f.root / 'gate-stand-in'
        verify = self.stand_in / 'scripts/verify.sh'
        verify.parent.mkdir(parents=True)
        verify.write_text('#!/bin/sh\nexit 0\n')
        verify.chmod(0o755)
        tools = {**attestation.tooling_binding(), 'clean_inputs': True}
        self.enterContext(patch.object(attestation, 'tooling_binding', return_value=tools))
        local_authority = preflight.authority
        self.enterContext(patch.object(preflight, 'authority', side_effect=lambda config, request, remote:
                                      local_authority(config, request, False)))
        self.full = self.enterContext(patch.object(preflight, 'full', side_effect=self.execute_fixture))

    def execute_fixture(self, config, request, root, report, output_parent, **options):
        """Real owned short processes; the native gate result is a fixture."""
        value = copy.deepcopy(self.value)
        for step in value['receipt']['normalization'] + value['receipt']['validation']['checks']:
            bounded_run(step['command'], cwd=self.stand_in, check=True, timeout=10)
        self.fixture.path.write_text(json.dumps(value))
        return value

    def wording(self):
        report = copy.deepcopy(self.fixture.report)
        report['summary'] = 'The merged tree retains the shared owner and every assigned case.'
        report['resolutions'][next(iter(report['resolutions']))] += ' Both callers use the same production owner.'
        return report

    def test_same_executor_rebinds_wording_and_roundtrips_the_complete_signed_result(self):
        first = self.runner.run(self.fixture.report)
        original_result = self.fixture.path.read_bytes()
        original_archive = Path(first['producer_evidence']['archive']['path']).read_bytes()
        report = self.wording()
        second = self.runner.run(report)
        self.assertEqual(self.full.call_count, 1)
        self.assertTrue(second['reused_completed_preflight'])
        self.assertNotEqual(second['directory'], first['directory'])
        self.assertEqual(self.fixture.path.read_bytes(), original_result)
        self.assertEqual(Path(first['producer_evidence']['archive']['path']).read_bytes(), original_archive)
        self.assertEqual(second['receipt']['validation'], first['receipt']['validation'])
        self.assertEqual(second['receipt']['normalization'], first['receipt']['normalization'])
        self.assertEqual(second['receipt']['review']['resolutions'], report['resolutions'])
        self.assertEqual(second['report_rebinding']['changed_fields'], ['resolutions', 'summary'])
        self.assertNotEqual(second['producer_evidence']['attestation']['report_digest'],
                            first['producer_evidence']['attestation']['report_digest'])
        imported = bundle.read(second['producer_evidence']['archive']['path'], self.public,
                               self.fixture.checks.resolve() / 'imported-rebinding')
        result = imported['result']
        proof = attestation.inspect_result(result, self.fixture.request, self.fixture.root, report,
            commit=self.fixture.f.commit, tools=attestation.tooling_binding(),
            preflight_sha256=second['producer_evidence']['attestation']['preflight_sha256'])
        self.assertEqual(proof, second['producer_evidence']['attestation'])
        self.assertEqual(self.runner.final(report)['producer_evidence'], second['producer_evidence'])
        self.assertEqual(self.runner.run(report)['producer_evidence'], second['producer_evidence'])
        self.assertEqual(self.full.call_count, 1)

    def test_export_failure_retains_the_rebound_result_for_transport_only_retry(self):
        self.runner.run(self.fixture.report)
        create = bundle.create
        report = self.wording()
        with patch.object(bundle, 'create', side_effect=OSError('fixture export unavailable')):
            with self.assertRaisesRegex(OSError, 'export unavailable'):
                self.runner.run(report)
        directory = self.runner.prepared[-1][0]['directory']
        with patch.object(bundle, 'create', side_effect=create):
            result = self.runner.run(report)
        self.assertEqual(self.full.call_count, 1)
        self.assertEqual(result['directory'], directory)
        self.assertEqual(result['report'], report)

    def test_semantic_fields_and_overlap_keys_cannot_use_wording_rebinding(self):
        original = self.fixture.report
        changes = (
            lambda value: value.update(target='0' * 40),
            lambda value: value.update(obligations={}),
            lambda value: value.update(remaining_duplication=['owner remains']),
            lambda value: value.update(scope_obligations=[]),
            lambda value: value['resolutions'].update(unassigned='New owner'),
            lambda value: value.update(summary={'not': 'text'}),
            lambda value: value['resolutions'].update({next(iter(value['resolutions'])): ''}),
        )
        for change in changes:
            with self.subTest(change=change):
                report = self.wording()
                change(report)
                with self.assertRaises(ValueError):
                    rebinding.changed_fields(original, report)
        for value in (True, 1.0):
            with self.subTest(typed_field=value), self.assertRaises(ValueError):
                rebinding.changed_fields({**original, 'metadata': {'count': 1}},
                                         {**self.wording(), 'metadata': {'count': value}})

    def test_changed_environment_authority_or_result_cannot_be_rebound(self):
        self.runner.run(self.fixture.report)
        original = self.fixture.path.read_bytes()
        for changed in ('environment', 'authority', 'result', 'log', 'groups'):
            with self.subTest(changed=changed), patch.object(preflight, 'full', return_value={'status': 'held'}) as full:
                if changed == 'environment':
                    with patch.dict(os.environ, {'RUSTFLAGS': '--cfg changed_context'}):
                        value = self.runner.run(self.wording())
                elif changed == 'authority':
                    with patch.object(preflight, 'check_report', return_value={**self.value['binding'], 'head': '0' * 40}):
                        value = self.runner.run(self.wording())
                elif changed == 'result':
                    saved = json.loads(original)
                    saved['receipt']['normalization'][0]['command'] = ['forged']
                    self.fixture.path.write_text(json.dumps(saved))
                    value = self.runner.run(self.wording())
                    self.fixture.path.write_bytes(original)
                elif changed == 'log':
                    saved = self.fixture.log.read_bytes()
                    self.fixture.log.write_text('rewritten output')
                    value = self.runner.run(self.wording())
                    self.fixture.log.write_bytes(saved)
                else:
                    self.runner.prepared[0][1][0]['stopped'] = False
                    value = self.runner.run(self.wording())
                    self.runner.prepared[0][1][0]['stopped'] = True
                self.assertEqual(value['status'], 'held')
                full.assert_called_once()

    def test_hidden_source_edit_refuses_rebinding_and_does_not_create_an_envelope(self):
        self.runner.run(self.fixture.report)
        name = self.fixture.f.f.path
        root = self.fixture.root
        path = root / name
        saved = path.read_bytes()
        preflight.staging.git(root, 'update-index', '--assume-unchanged', name)
        try:
            path.write_bytes(saved + b'\nhidden replacement\n')
            with patch.object(preflight, 'full', return_value={'status': 'held'}) as full:
                for report in (self.wording(), self.fixture.report):
                    result = self.runner.run(report)
                    self.assertEqual(result['status'], 'held')
            self.assertEqual(full.call_count, 2)
            self.assertEqual(len(self.runner.completed), 1)
            self.assertEqual(self.runner.final(self.fixture.report)['status'], 'failed')
        finally:
            path.write_bytes(saved)
            preflight.staging.git(root, 'update-index', '--no-assume-unchanged', name)

    def test_same_report_checks_environment_and_repairs_damaged_transport_without_reexecution(self):
        first = self.runner.run(self.fixture.report)
        with patch.dict(os.environ, {'RUSTFLAGS': '--cfg changed_context'}), \
                patch.object(preflight, 'full', return_value={'status': 'held'}) as full:
            self.assertEqual(self.runner.run(self.fixture.report)['status'], 'held')
            full.assert_called_once()
            self.assertEqual(self.runner.final(self.fixture.report)['status'], 'failed')
        path = Path(first['producer_evidence']['archive']['path'])
        path.write_text('damaged transport')
        repaired = self.runner.run(self.fixture.report)
        self.assertNotEqual(repaired['producer_evidence']['archive']['path'], str(path))
        self.assertEqual(repaired['receipt']['validation'], first['receipt']['validation'])
        self.assertEqual(self.full.call_count, 1)


if __name__ == '__main__':
    unittest.main()
