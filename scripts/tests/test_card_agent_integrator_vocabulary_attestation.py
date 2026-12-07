"""An admitted prepared tree keeps its proposal and live authority bindings."""

import copy
import json
import unittest
from unittest.mock import patch

import card_agent_baseline as baseline
import card_agent_characterization as characterization
import card_agent_integrator_attestation as attestation
import card_agent_integrator_preflight as preflight
import card_agent_optimistic as staging
import card_agent_optimistic_integrator as integrator
import card_agent_optimistic_vocabulary_admission as admission
import card_agent_optimistic_vocabulary_refresh as refresh
import card_agent_reports as reports
import test_card_agent_integrator_attestation as fixtures


class VocabularyAttestationTests(unittest.TestCase):
    def setUp(self):
        self.f = fixtures.AttestationTests()
        self.f.setUp()
        self.addCleanup(self.f.doCleanups)
        self.root, self.request, self.report = self.f.root, self.f.request, self.f.report
        self.config = self.f.config
        self.live = preflight.context(self.config, self.request)
        self.prepared = self.f.checks / 'prepared-source'
        staging.git(self.root, 'worktree', 'add', '--detach', str(self.prepared), self.f.f.commit)
        self.before = {'schema': 1, 'hash_domains': {}, 'cases': [
            {'cluster': 'test', 'card': f'Card {i}', 'case': f'compliance/cases/test-{i}.mtg',
             'command_trace_hash': 'a' * 64, 'event_chain_hash': 'c' * 64}
            for i in range(24)]}
        path = self.prepared / characterization.BASELINE
        path.parent.mkdir(parents=True, exist_ok=True)
        original = (json.dumps(self.before, indent=2) + '\n').encode()
        path.write_bytes(original)
        staging.git(self.prepared, 'add', characterization.BASELINE)
        staging.git(self.prepared, 'commit', '-qm', 'Prepare admitted vocabulary source')
        source = staging.git(self.prepared, 'rev-parse', 'HEAD')
        remote_log = {'path': '/authority-host/preparation.log', 'sha256': 'c' * 64,
                      'media_type': 'text/plain', 'bytes': 12}
        preparation = {'command': ['host-preparation'], 'log': remote_log, 'commit': source}
        self.authority = {'plan': {'evidence': {'source': {
            'proposal_commit': self.f.f.commit, 'base_commit': self.request['target'],
            'source_commit': source, 'normalization': self.preparation_steps(preparation)}}}}
        after = copy.deepcopy(self.before)
        for row in after['cases']:
            row.update(event_chain_hash='e' * 64)
        self.encoded = (json.dumps(after, indent=2) + '\n').encode()
        self.record = {'contract': refresh.CONTRACT, 'authority_digest': staging.digest(self.authority),
                       'base_commit': self.request['target'], 'source_commit': source,
                       'before_sha256': characterization.digest(original),
                       'after_sha256': characterization.digest(self.encoded), 'case_count': 24}
        self.result = copy.deepcopy(self.f.result)
        receipt = self.result['receipt']
        refresh.apply_refresh(receipt, self.prepared, self.f.path.parent,
                              self.authority, self.encoded, self.record)
        self.checked = receipt['commit']
        gate_path = self.f.path.parent / 'prepared-gate.json'
        gate = json.loads((self.f.path.parent / 'gate.json').read_text())
        gate['git']['commit'] = self.checked
        gate_path.write_text(json.dumps(gate))
        receipt['validation'].update(commit=self.checked, tree=receipt['tree'],
                                     gate=reports.describe(gate_path),
                                     gate_proof=baseline.gate_proof(self.root, self.checked, gate_path))
        self.result['binding']['vocabulary_refresh'] = self.record
        self.f.path.write_text(json.dumps(self.result))
        self.live['vocabulary'] = {'authority': self.authority, 'baseline': self.encoded.decode(),
                                   'record': self.record}

    def preparation_steps(self, preparation):
        """The authority host's artifact stages: publication and the test inventory."""
        return [preparation, preparation]

    def final(self, live=None):
        with patch.object(preflight, 'context', return_value=live or self.live):
            return self.f.final()

    def test_prepared_gate_can_seal_its_original_proposal(self):
        value = self.final()
        self.assertEqual(value['status'], 'passed', value)
        proof = value['attestation']
        self.assertEqual(proof['commit'], self.f.f.commit)
        self.assertEqual(proof['vocabulary']['validation_commit'], self.checked)
        self.assertNotEqual(self.checked, self.f.f.commit)
        self.assertEqual(staging.git(self.root, 'rev-parse', 'HEAD'), self.f.f.commit)
        strict = {**self.config, 'require_preflight': True, 'workflow_receipt': '/tested-workflow.json'}
        report = {**self.report, 'preflight': proof}
        with (patch.object(integrator, 'tested_tooling', return_value=proof['tooling_input_digest']),
              patch.object(admission, 'resolve', return_value=self.authority),
              patch.object(refresh, 'expected', return_value=(self.encoded, self.record))):
            sealed = integrator.submit(strict, self.request['batch'], self.request['round'], self.f.f.commit, report)
        self.assertEqual(sealed['status'], 'sealed')

    def test_lost_or_changed_authority_refuses_before_submitting(self):
        proof = self.final()['attestation']
        before = self.f.f.snapshot()
        missing = {**self.live, 'vocabulary': None}
        changed_record = {**self.record, 'authority_digest': '0' * 64}
        changed = {**self.live, 'vocabulary': {**self.live['vocabulary'], 'record': changed_record}}
        for live in (missing, changed):
            self.assertEqual(self.final(live)['status'], 'failed')
        strict = {**self.config, 'require_preflight': True, 'workflow_receipt': '/tested-workflow.json'}
        with (patch.object(integrator, 'tested_tooling', return_value=proof['tooling_input_digest']),
              patch.object(admission, 'resolve', return_value=self.authority),
              patch.object(refresh, 'expected', return_value=(self.encoded, changed_record)),
              self.assertRaisesRegex(ValueError, 'current vocabulary authority')):
            integrator.submit(strict, self.request['batch'], self.request['round'], self.f.f.commit,
                              {**self.report, 'preflight': proof})
        self.assertEqual(self.f.f.snapshot(), before)

    def test_proposal_gate_and_foreign_prepared_source_cannot_be_substituted(self):
        for field in ('gate', 'proposal', 'tree', 'authority'):
            result = copy.deepcopy(self.result)
            if field == 'gate':
                result['receipt']['validation'] = copy.deepcopy(self.f.result['receipt']['validation'])
            elif field == 'proposal':
                result['receipt']['proposal_commit'] = self.checked
            elif field == 'tree':
                result['receipt']['tree'] = self.result['binding']['tree']
            else:
                result['receipt']['vocabulary']['authority']['plan']['evidence']['source']['source_commit'] = self.checked
            self.f.path.write_text(json.dumps(result))
            self.assertEqual(self.final()['status'], 'failed', field)

    def test_a_fallback_preparations_three_stages_all_stay_on_the_authority_host(self):
        """A preparation on the fallback path runs three artifact stages, its bench board refresh second. Final
        read the first two as the authority host's and checked the third here, where its log does not exist."""
        import card_agent_optimistic_execution as execution

        class Fallback(VocabularyAttestationTests):
            def preparation_steps(self, preparation):
                bench = {**preparation, 'command': list(execution.bench_board_keys_command(self.request['manifest']))}
                return [preparation, bench, preparation]

        fallback = Fallback('test_prepared_gate_can_seal_its_original_proposal')
        # The fixture's proposal holds the bench boards' record, as main's trees do.
        with patch.object(execution, 'committed_bench_board_record', return_value=True):
            fallback.setUp()
            self.addCleanup(fallback.doCleanups)
            value = fallback.final()
            self.assertEqual(value['status'], 'passed', value)
            self.assertEqual(len(fallback.result['receipt']['normalization']), 4)
        # Without the record the tree takes two artifact stages, so a third is refused.
        refused = fallback.final()
        self.assertEqual(refused['status'], 'failed')
        self.assertIn('4 stages where this tree takes 3', refused['failures'][0]['message'])

    def test_ordinary_attestation_cannot_claim_an_unresolved_prepared_tree(self):
        value = self.final()['attestation']
        with self.assertRaisesRegex(ValueError, 'exact final preflight'):
            attestation.require(value, self.request, self.root, self.f.f.commit, self.report,
                                tooling_digest=value['tooling_input_digest'])


if __name__ == '__main__':
    unittest.main()
