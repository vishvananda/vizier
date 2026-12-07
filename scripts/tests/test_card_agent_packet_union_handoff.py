"""The publication proof consumes the same packet union as preflight admission."""

import copy
import json
from pathlib import Path
import shutil
import unittest
from unittest.mock import patch

import card_agent_optimistic_handoff as handoff
import card_agent_packet_union as union
import card_agent_reports as reports
import card_agent_validation_scope as scope
import test_card_agent_packet_union as fixtures


class UnionHandoffTests(unittest.TestCase):
    def setUp(self):
        fixture = fixtures.PacketUnionTests()
        fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        self.root = fixture.root
        for name in scope.TRUSTED_INPUTS:
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(scope.ROOT / name, path)
        jobs = fixture.jobs(4)
        with patch.object(fixtures.card_tools, 'check_implementation_obligations'):
            value = union.execute(self.root, jobs, tools=fixtures.card_tools)
        commit, tree = value['source']['commit'], value['source']['tree']
        manifest = {'target': commit, 'packets': [{'job': job} for job in jobs]}
        value.update(contract=union.CONTRACT, manifest_digest=union.staging.digest(manifest))
        self.union = self.root.parent / 'packet-union.json'
        self.union.write_text(json.dumps(value))
        log = self.root.parent / 'complete.log'
        log.write_text('fixture-owned successful command\n')
        gate = self.root.parent / 'gate.json'
        gate.write_text(json.dumps({'schema_version': 1, 'verification_lane': scope.LANE, 'failures': []}))
        checks = [
            {'command': ['packet-union'], 'log': reports.describe(log)},
            {'command': ['inventory'], 'log': reports.describe(log)},
            {'command': ['consolidation'], 'log': reports.describe(log)},
            {'command': ['scripts/verify.sh', '--scope', 'card', '--base', commit,
                         '--report', str(gate)], 'log': reports.describe(log)},
        ]
        self.receipt = {'proposal_commit': commit, 'commit': commit, 'tree': tree, 'manifest': manifest,
            'normalization': [{'command': ['normalization'], 'log': reports.describe(log), 'commit': commit}] * 3,
            'validation': {'commit': commit, 'tree': tree, 'checks': checks, 'gate': reports.describe(gate),
                           'gate_proof': {'tested_commit': commit}, 'packet_union': reports.describe(self.union)}}
        self.assertTrue(scope.supported_commit(self.root, commit))

    def prove(self, receipt=None):
        receipt = self.receipt if receipt is None else receipt
        # This fixture tests the publication composition. The existing gate suite
        # owns executable/result acceptance; no fabricated gate is used outside it.
        with patch.object(handoff.baseline, 'gate_proof', return_value=receipt['validation']['gate_proof']):
            return handoff.validation_proof(receipt, self.root)

    def test_four_packet_union_is_accepted_without_repeating_per_packet_commands(self):
        self.assertEqual(self.prove(), self.receipt['validation']['gate_proof'])

    def test_matching_tooling_requires_the_union_report_and_exact_original_obligations(self):
        missing = copy.deepcopy(self.receipt)
        del missing['validation']['packet_union']
        with self.assertRaisesRegex(ValueError, 'packet union report'):
            self.prove(missing)
        value = json.loads(self.union.read_text())
        value['packets'].pop()
        self.union.write_text(json.dumps(value))
        self.receipt['validation']['packet_union'] = reports.describe(self.union)
        with self.assertRaisesRegex(ValueError, 'frozen manifest'):
            self.prove()

    def test_legacy_command_count_cannot_stand_in_for_required_union_evidence(self):
        value = copy.deepcopy(self.receipt)
        value['validation']['checks'] = value['validation']['checks'][:1] * 3 + value['validation']['checks']
        with self.assertRaisesRegex(ValueError, 'checks are incomplete'):
            self.prove(value)


if __name__ == '__main__':
    unittest.main()
