"""A conservative plan accounts for every executable stage before it can run."""

import copy
from dataclasses import replace
import json
from pathlib import Path
import subprocess
import tempfile
import unittest

import card_agent_validation_plan as planner
import verify


class PlanTests(unittest.TestCase):
    def test_native_test_preparation_needs_no_other_stage(self):
        stages = verify.stages()
        dependencies = planner.graph(stages, planner.policy())
        self.assertEqual(dependencies['workspace-test-build'], [])
        engine = {stage.name: stage for stage in stages}
        planned = planner.ordered((engine['workspace-test-build'], engine['workspace-tests']))
        self.assertEqual([stage.name for stage in planned], ['workspace-test-build', 'workspace-tests'])

    def test_every_existing_stage_has_an_owner_and_preserves_prerequisites(self):
        inventory = set()
        for options in ({}, {'fast': True}, {'reference_budgets': True}):
            stages = verify.stages(**options)
            names = [stage.name for stage in stages]
            inventory.update(names)
            self.assertEqual(len(names), len(set(names)))
            self.assertLess(names.index('format'), names.index('unlimited-tracker'))
            self.assertLess(names.index('clippy-all-features'), names.index('workspace-test-build'))
            for name, dependencies in planner.graph(stages, planner.policy()).items():
                for dependency in dependencies:
                    self.assertLess(names.index(dependency), names.index(name))
        self.assertEqual(inventory, set(planner.policy()['stages']))

    def test_unknown_stage_missing_prerequisite_and_cycle_refuse_to_narrow(self):
        stages = verify.stages()
        with self.assertRaisesRegex(ValueError, 'no declared owner'):
            planner.ordered((*stages, replace(stages[0], name='new-unowned-stage')))
        with self.assertRaisesRegex(ValueError, 'lacks prerequisite client-wasm-build'):
            planner.ordered(tuple(stage for stage in stages if stage.name != 'client-wasm-build'))
        config = copy.deepcopy(planner.policy())
        config['stages']['client-wasm-build']['requires'] = ['wasm-abi']
        with self.assertRaisesRegex(ValueError, 'cycle'):
            planner.ordered(stages, configuration=config)

    def test_plan_includes_deleted_renamed_and_untracked_inputs_without_running_commands(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            def git(*args):
                return subprocess.check_output(('git', *args), cwd=root, stderr=subprocess.DEVNULL).decode().strip()
            git('init', '-q')
            git('config', 'user.email', 'test@example.com')
            git('config', 'user.name', 'Test')
            (root / 'old-fixture').write_text('old')
            git('add', '.')
            git('commit', '-qm', 'Fixture')
            base = git('rev-parse', 'HEAD')
            (root / 'old-fixture').rename(root / 'new-fixture')
            value = planner.describe(verify.stages(), root=root, base=base,
                                     environment={'CARGO_BUILD_JOBS': '4', 'VIZIER_RUST_TEST_JOBS': '2'})
            self.assertEqual(value['status'], 'planned')
            self.assertFalse(value['validated'])
            self.assertEqual(value['source']['changed_paths'], ['new-fixture', 'old-fixture'])
            self.assertTrue(value['source']['dirty'])
            self.assertEqual(value['job_limits']['CARGO_BUILD_JOBS'], '4')
            self.assertEqual(value['job_limits']['VIZIER_RUST_TEST_JOBS'], '2')
            self.assertTrue(all(node['required'] and node['reusable_receipt'] is None for node in value['nodes']))
            self.assertTrue(all(node['cwd'] == str(root) for node in value['nodes']))
            self.assertTrue(all(str(planner.ROOT) not in json.dumps(node['command']) for node in value['nodes']))
            git('add', '.')
            git('commit', '-qm', 'Moved fixture')
            self.assertEqual(planner.source(root, base)['changed_paths'], ['new-fixture', 'old-fixture'])

    def test_in_turn_plan_needs_no_final_report_and_does_not_consume_a_round(self):
        import card_agent_integrator_preflight as preflight
        import test_card_agent_integrator_preflight as fixtures
        fixture = fixtures.PreflightTests()
        fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        before = fixture.snapshot()
        result = preflight.plan(fixture.f.config, fixture.request, fixture.root)
        self.assertEqual(result['status'], 'planned', result)
        self.assertFalse(result['validated'])
        self.assertFalse(result['submitted'])
        self.assertFalse(result['candidate_verifier_matches_executor'])
        self.assertEqual(result['packet_obligations'], fixture.request['manifest']['obligations'])
        self.assertEqual(result['characterization_baseline']['status'], 'current')
        self.assertIn('--checks narrow --report PATH', result['next_action'])
        self.assertEqual(fixture.snapshot(), before)


if __name__ == '__main__':
    unittest.main()
