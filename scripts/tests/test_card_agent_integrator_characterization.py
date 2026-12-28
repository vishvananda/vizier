"""Production repairs have a distinct proof contract; Luna's issued proofs stay unchanged."""

import copy
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_characterization as legacy
import card_agent_characterization_dispatch as dispatch
import card_agent_integrator_characterization as integration
import card_agent_integrator_proof_sources as sources
import lowering_reset
from test_card_agent_characterization import example_baseline, example_probe


class IntegrationCharacterizationTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.directory = Path(temporary.name)
        self.root = self.directory / 'repo'
        self.root.mkdir()
        legacy.git(self.root, 'init', '-q')
        legacy.git(self.root, 'config', 'user.name', 'Test')
        legacy.git(self.root, 'config', 'user.email', 'test@example.invalid')
        self.baseline = example_baseline()
        self.write(legacy.BASELINE, json.dumps(self.baseline, indent=2) + '\n')
        self.write(legacy.CHARACTERIZATION, '// retained instrumentation\n')
        for name in legacy.baseline_case_paths(self.baseline):
            self.write(name, 'retained case or assertion\n')
        self.state = 'crates/vizier-magic-state/src/state/serialization.rs'
        self.write(self.state, 'pub const MTG_STATE_CODEC_VERSION: u32 = 1;\n')
        self.boundaries = [{'id': 'state', 'path': self.state, 'constant': 'MTG_STATE_CODEC_VERSION',
                            'baseline': 1, 'owner': 'engine', 'decision': 'Stored state meaning'}]
        self.write(sources.BOUNDARIES, json.dumps({'schema': 1, 'boundaries': self.boundaries}))
        self.write(sources.MIGRATIONS, '[]\n')
        self.base = self.commit('Accepted target')
        self.write(self.state, 'pub const MTG_STATE_CODEC_VERSION: u32 = 2;\n// repaired production state\n')
        self.migrations = [{'boundary': 'state', 'from': 1, 'to': 2, 'reason': 'Repair stored state',
                            'compatibility_test': 'state_round_trip', 'migration': 'Regenerate unpublished fixtures'}]
        self.write(sources.MIGRATIONS, json.dumps(self.migrations))
        self.source = self.commit('Repair engine and codec')
        self.manifest = {'target': self.base, 'packets': [{'candidate': {'commit': self.base}}],
                         'obligations': ['retain every original case']}
        self.probes = {'base': example_probe(self.baseline), 'source': example_probe(self.baseline, changed=True)}
        self.probes['source']['cases'][2]['event_chain_hash'] = 'f' * 64
        self.calls = []

    def write(self, path, data):
        target = self.root / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(data)

    def commit(self, message):
        legacy.git(self.root, 'add', '.')
        legacy.git(self.root, 'commit', '-qm', message)
        return legacy.git(self.root, 'rev-parse', 'HEAD')

    def probe(self, root, commit, output, label):
        self.calls.append((commit, label))
        return copy.deepcopy(self.probes[label])

    def refresh(self, label='proof'):
        with patch.object(integration.probes, 'probe', side_effect=self.probe):
            return integration.refresh(self.root, self.directory / label, base_commit=self.base,
                                       manifest=self.manifest, cache_root=self.directory / 'cache')

    def test_state_and_codec_repairs_pass_with_migrations_but_legacy_scope_stays_bounded(self):
        with self.assertRaisesRegex(ValueError, 'serialization'):
            legacy.require_proof_sources(self.root, self.base, self.source, [])
        record = self.refresh()
        integration.require_refresh(self.root, record, self.manifest)
        self.assertEqual(record['contract'], integration.CONTRACT)
        self.assertEqual(record['versions']['declarations'][0]['value'], 2)
        self.assertEqual(json.loads((self.root / legacy.BASELINE).read_text())['cases'][2]['event_chain_hash'], 'f' * 64)
        with self.assertRaisesRegex(ValueError, 'unknown characterization'):
            dispatch.require_refresh(self.root, record)

    def test_protected_instrumentation_and_assertions_fail_before_any_probe(self):
        for path in (legacy.CHARACTERIZATION, legacy.baseline_case_paths(self.baseline)[1], 'scripts/verify.py'):
            with self.subTest(path=path):
                legacy.git(self.root, 'reset', '--hard', self.source)
                self.write(path, 'weakened proof\n')
                self.commit('Change proof input')
                with self.assertRaisesRegex(ValueError, 'protected proof instrumentation'):
                    self.refresh()
        self.assertEqual(self.calls, [])

    def test_the_gate_is_protected_and_the_rest_of_scripts_is_the_integrators_to_repair(self):
        self.write('policy/required-tests.json', json.dumps({'schema_version': 1, 'canonical_stage': 'workspace-tests',
                                                             'required': ['a'], 'selected_tests': ['a']}))
        self.write('scripts/verify.py', 'gate\n')
        self.write('scripts/check-card-increment.sh', 'increment\n')
        self.write('scripts/tests/test_card_class_shapes.py', 'import unittest\n')
        base = self.commit('Target with tooling')
        legacy.git(self.root, 'checkout', '-q', '--detach', base)
        # Tooling, tests and the accepted Rust selection are the integrator's to repair.
        self.write('scripts/check-card-increment.sh', 'increment, repaired\n')
        self.write('scripts/tests/test_card_class_shapes.py', 'import unittest  # repaired\n')
        self.write('policy/required-tests.json', json.dumps({'schema_version': 1, 'canonical_stage': 'workspace-tests',
                                                             'required': ['a'], 'selected_tests': ['a', 'b']}))
        repaired = self.commit('Repair tooling in the batch')
        sources.require_sources(self.root, base, repaired, self.baseline)
        for path, data, changed in (
                ('scripts/verify.py', 'weakened gate\n', 'scripts/verify.py'),
                ('policy/required-tests.json', json.dumps({'schema_version': 1, 'canonical_stage': 'workspace-tests',
                                                           'required': [], 'selected_tests': ['a', 'b']}),
                 'policy/required-tests.json required')):
            with self.subTest(path=path):
                legacy.git(self.root, 'checkout', '-q', '--detach', repaired)
                self.write(path, data)
                source = self.commit('Change the gate')
                with self.assertRaises(ValueError) as caught:
                    sources.require_sources(self.root, base, source, self.baseline)
                message = str(caught.exception)
                self.assertIn('files that judge a batch: ' + changed, message)
                self.assertIn('Restore them to TASK.target', message)
                self.assertIn('scripts/{verify.sh,verify.py,', message)   # the whole gate is named
                self.assertIn('workflow repair', message)
        self.assertFalse(sources.gate_path('scripts/check-card-increment.sh'))
        self.assertFalse(sources.gate_path('scripts/tests/test_card_class_shapes.py'))
        self.assertTrue(sources.gate_path('compliance/runner/mtg_compliance/check_format.py'))
        # The owner let the integrator name a card that is also a rules term (2026-10-23): the list is
        # policy the checker reads, not checker code.
        self.assertFalse(sources.gate_path('policy/generic-rule-term-card-names.json'))

    def test_the_gate_covers_the_card_lane_inputs_and_the_characterization_tools(self):
        import card_agent_validation_scope as scope
        self.assertLessEqual(set(scope.TRUSTED_INPUTS), set(sources.PROTECTED))
        self.assertLessEqual({'scripts/' + name for name in integration.TOOLS}, set(sources.PROTECTED))
        root = Path(__file__).resolve().parents[2]
        self.assertEqual([path for path in sources.PROTECTED if not (root / path).exists()], [])
        self.assertEqual(len(set(sources.PROTECTED)), len(sources.PROTECTED))
        self.assertNotIn('scripts', sources.PROTECTED)

    def test_missing_migration_or_erased_registry_history_fails_before_probes(self):
        self.write(sources.MIGRATIONS, '[]\n')
        self.commit('Forget migration')
        with self.assertRaisesRegex(ValueError, 'migration chain ends at 1'):
            self.refresh()
        self.write(sources.BOUNDARIES, json.dumps({'schema': 1, 'boundaries': [
            {**self.boundaries[0], 'baseline': 2}]}))
        self.commit('Try to reset the registered baseline')
        with self.assertRaisesRegex(ValueError, 'retain the registered version baseline'):
            self.refresh()
        self.assertEqual(self.calls, [])

    def test_command_trace_and_stale_target_failures_never_rewrite_the_baseline(self):
        original = (self.root / legacy.BASELINE).read_bytes()
        self.probes['source']['cases'][0]['command_trace_hash'] = '9' * 64
        with self.assertRaisesRegex(ValueError, 'changed retained command traces'):
            self.refresh()
        self.assertEqual((self.root / legacy.BASELINE).read_bytes(), original)
        self.probes['source']['cases'][0]['command_trace_hash'] = 'a' * 64
        self.probes['base']['cases'][0]['event_chain_hash'] = '8' * 64
        # The first run cached its passing base probe; probe this base afresh.
        for entry in (self.directory / 'cache').glob('base-*.json'):
            entry.unlink()
        with self.assertRaisesRegex(ValueError, 'accepted base does not reproduce'):
            self.refresh('stale-target')
        self.assertEqual((self.root / legacy.BASELINE).read_bytes(), original)

    def test_the_lowering_reset_rerecords_a_moved_command_trace(self):
        self.assertFalse(lowering_reset.open_at(self.root, self.base))
        self.probes['source']['cases'][0]['command_trace_hash'] = '9' * 64
        with self.assertRaisesRegex(ValueError, 'changed retained command traces'):
            integration.prove(self.baseline, self.probes['base'], self.probes['source'])
        refreshed = integration.prove(self.baseline, self.probes['base'], self.probes['source'], reset=True)
        self.assertEqual(refreshed['cases'][0]['command_trace_hash'], '9' * 64)

    def test_retained_proof_requires_its_manifest_and_exact_tree(self):
        record = self.refresh()
        with self.assertRaisesRegex(ValueError, 'source, manifest or pinned tools'):
            integration.require_refresh(self.root, record, {**self.manifest, 'obligations': []})
        self.write(self.state, 'pub const MTG_STATE_CODEC_VERSION: u32 = 2;\n// changed after proof\n')
        with self.assertRaisesRegex(ValueError, 'stale for the current source tree'):
            integration.require_refresh(self.root, record, self.manifest)

    def test_cached_pair_is_rechecked_and_reused_without_recompiling(self):
        first = self.refresh()
        self.assertFalse(first['cache_hit'])
        self.write(legacy.BASELINE, json.dumps(self.baseline, indent=2) + '\n')
        second = self.refresh('cached')
        self.assertTrue(second['cache_hit'])
        self.assertEqual(len(self.calls), 2)
        integration.require_refresh(self.root, second, self.manifest)

    def test_a_repaired_source_reuses_the_checked_base_probe(self):
        first = self.refresh()
        self.assertFalse(first['base_probe_reused'])
        self.write(legacy.BASELINE, json.dumps(self.baseline, indent=2) + '\n')
        self.write('crates/vizier-magic/src/repair.rs', '// another repair\n')
        self.source = self.commit('Repair again')
        second = self.refresh('repaired')
        self.assertFalse(second['cache_hit'])
        self.assertTrue(second['base_probe_reused'])
        self.assertEqual(sorted(self.calls), sorted([(self.base, 'base'), (first['source_commit'], 'source'),
                                                     (self.source, 'source')]))
        integration.require_refresh(self.root, second, self.manifest)
        self.assertEqual(json.loads((self.directory / 'repaired/base-probe.json').read_text()),
                         self.probes['base'])

    def test_a_base_probe_that_no_longer_anchors_the_baseline_is_rejected(self):
        self.refresh()
        entry = next((self.directory / 'cache').glob('base-*.json'))
        value = json.loads(entry.read_text())
        value['probe']['cases'][0]['event_chain_hash'] = '8' * 64
        entry.write_text(json.dumps(value))
        self.write(legacy.BASELINE, json.dumps(self.baseline, indent=2) + '\n')
        self.write('crates/vizier-magic/src/repair.rs', '// another repair\n')
        self.commit('Repair again')
        with self.assertRaisesRegex(ValueError, 'accepted base does not reproduce'):
            self.refresh('tampered')
        value['key']['base_tree'] = '0' * 40
        entry.write_text(json.dumps(value))
        with self.assertRaisesRegex(ValueError, 'binding changed'):
            self.refresh('rebound')


if __name__ == '__main__':
    unittest.main()
