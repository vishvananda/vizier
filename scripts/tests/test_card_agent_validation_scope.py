"""Conditional execution needs a complete native suite and an independent base."""

import copy
from dataclasses import asdict
import io
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from unittest.mock import patch

import card_agent_baseline as baseline
import card_agent_reports as reports
import card_agent_validation_scope as scope
import rust_test_lanes as analysis
import rust_bot_test_lane as bots
import supported_pack
import verify


class ScopeTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name) / 'repo'
        self.root.mkdir()
        self.git('init', '-q')
        self.git('config', 'user.email', 'test@example.com')
        self.git('config', 'user.name', 'Test')
        for name in (*scope.TRUSTED_INPUTS, 'policy/required-tests.json', analysis.POLICY):
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(scope.ROOT / name, path)
        # The stages name the pack by its form; git does not see an empty directory.
        if supported_pack.is_release():
            (self.root / supported_pack.DIRECTORY).mkdir(parents=True)
        self.base = self.commit('Initial selector and fixture')

    def git(self, *args):
        return scope.git(self.root, *args)

    def commit(self, message, name=None, contents='card change\n'):
        if name:
            path = self.root / name
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(contents)
        self.git('add', '.')
        self.git('commit', '-qm', message)
        return self.git('rev-parse', 'HEAD')

    def selection(self, *, reference=False):
        selection = scope.describe(self.root, self.base)
        stages = verify.stages(reference_budgets=reference, card=selection['mode'] == 'native')
        selection = scope.decision(stages, selection, verify.validation_plan.policy())
        return selection, scope.select(stages, selection, verify.validation_plan.policy())

    def passing_report(self, *, reference=False):
        """Synthetic outcomes exercise proof validation, never supply execution credit."""
        selection, stages = self.selection(reference=reference)
        canonical = set(json.loads((self.root / 'policy/required-tests.json').read_text())['selected_tests']) - bots.policy(self.root)
        adjacent = analysis.policy(self.root)
        rows = []
        for stage in stages:
            row = asdict(stage)
            row.update(command=list(stage.command), result_code=0, selected_tests=[])
            if stage.name == 'workspace-tests':
                row['selected_tests'] = sorted(set(canonical) - adjacent)
            elif stage.name == analysis.STAGE:
                row['selected_tests'] = sorted(adjacent)
            rows.append(row)
        source = analysis.source(self.root)
        return {'schema_version': 1, 'lane': 'required', 'verification_lane': scope.LANE,
                'git': {'commit': selection['commit']}, 'failures': [], 'failed_stage': None,
                'worktree_changed': False, 'budgets_enforced': True,
                'reference_budgets_enforced': reference, 'validation_selection': selection,
                'validation_root': str(verify.ROOT), 'committed_source_checked': True, 'stages': rows,
                'analysis_report': {'contract': analysis.CONTRACT, 'lane': 'required-analysis',
                    'source': source, 'limit_seconds': analysis.LIMIT_SECONDS,
                    'test_limit_seconds': analysis.TEST_LIMIT_SECONDS, 'elapsed_seconds': 1,
                    'passed': True, 'complete': True, 'budgets_enforced': True, 'failures': [],
                    'tests': [{'name': name, 'result_code': 0, 'ignored': False, 'elapsed_seconds': .001}
                              for name in sorted(adjacent)]}}

    def proof(self, report, *, base=None):
        path = self.root.parent / 'gate.json'
        path.write_text(json.dumps(report))
        return baseline.gate_proof(self.root, self.git('rev-parse', 'HEAD'), path, base=base or self.base)

    def execute_report_fixture(self, arguments, *, conformance=None, code=0):
        """Run the real CLI/report assembly with synthetic stage outcomes only; `conformance(environment)` stands
        in for what that stage writes to the measurement file."""
        output = self.root.parent / 'execution'
        output.mkdir(exist_ok=True)
        report_path = output / 'report.json'
        (self.root / '.git/info/exclude').write_text('/target/\n')
        analysis_path = self.root / 'target/verify/analysis-report.json'
        analysis_path.parent.mkdir(parents=True, exist_ok=True)
        canonical = set(json.loads((self.root / 'policy/required-tests.json').read_text())['selected_tests']) - bots.policy(self.root)
        adjacent = analysis.policy(self.root)
        analysis_value = self.passing_report()['analysis_report']

        def stage_result(stage, environment, timeout):
            names = ()
            if stage.name == 'workspace-tests':
                names = tuple(sorted(set(canonical) - adjacent))
            elif stage.name == analysis.STAGE:
                names = tuple(sorted(adjacent))
                analysis_path.write_text(json.dumps(analysis_value))
            elif stage.name == 'conformance' and conformance is not None:
                conformance(environment)
            return verify.StageResult(stage.name, stage.group, stage.command, stage.owner,
                stage.configuration, stage.environment, names, verify.utc_now(), .001, 0, 0, 0,
                stage.test_execution)

        # These CLI fixtures exercise local lanes, even when the test itself runs under CI.
        with patch.dict(os.environ, {"CI": ""}), \
                patch.multiple(verify, ROOT=self.root, MANIFEST=self.root / 'Cargo.toml',
                            RUST_TEST_BINARIES=self.root / 'target/verify/rust-test-binaries.json',
                            ANALYSIS_REPORT=analysis_path), \
                patch.object(verify, 'run_stage', side_effect=stage_result), \
                patch.object(verify, 'environment_metadata', return_value={'fixture': True}), \
                redirect_stdout(io.StringIO()) as printed, redirect_stderr(io.StringIO()) as errors:
            status = verify.main([*arguments, '--report', str(report_path),
                                  '--measurements', str(output / 'measurements.jsonl')])
        self.assertEqual(status, code, errors.getvalue())
        self.printed = printed.getvalue()
        return report_path, json.loads(report_path.read_text())

    def test_cli_retains_card_decision_separately_from_test_inventory(self):
        self.commit('Card addition', 'fixtures/card-support/DRK/new.json')
        for native in (True, False):
            with self.subTest(native=native):
                if not native:
                    self.commit('Wire interface change', 'crates/vizier-magic-wire/src/runtime.rs')
                arguments = ['--scope', 'card', '--base', self.base]
                path, value = self.execute_report_fixture(arguments)
                self.assertEqual(value['verification_lane'], scope.LANE)
                self.assertEqual(value['validation_selection'], self.selection()[0])
                self.assertEqual(value['test_selection']['selected_test_count'],
                                 len(json.loads((self.root / 'policy/required-tests.json').read_text())['selected_tests'])
                                 - len(bots.policy(self.root)))
                self.assertNotEqual(value['validation_selection'], value['test_selection'])
                self.assertTrue(value['committed_source_checked'])
                reports.gate_report(('scripts/verify.sh', *arguments, '--report', str(path)), required=True)
                self.assertEqual(self.proof(value)['base_commit'], self.base)

    def test_cli_full_and_fast_reports_keep_their_original_lanes(self):
        for arguments, lane in (([], 'production-integration'), (['--fast'], 'fast-correctness')):
            with self.subTest(lane=lane):
                path, value = self.execute_report_fixture(arguments)
                self.assertEqual(value['verification_lane'], lane)
                self.assertNotIn('validation_selection', value)
                self.assertNotIn('committed_source_checked', value)
                self.assertTrue(value['test_selection']['stage_ran'])
                reports.gate_report(('scripts/verify.sh', *arguments, '--report', str(path)), required=True)

    def test_card_compiler_and_runtime_changes_keep_their_required_owners(self):
        for name in ('fixtures/card-support/DRK/cards/a.json', 'crates/vizier-content-magic-compiler/src/oracle/new.rs',
                     'crates/vizier-content-magic-compiler/tests/vizier_content_compiler_paid_colorless_mana_tests.rs',
                     'crates/vizier-content-magic/src/ir.rs', 'crates/vizier-rules/src/effects.rs',
                     'crates/vizier-magic/src/game/evaluator.rs',
                     'crates/vizier-magic/tests/full_game.rs',
                     'crates/vizier-compliance/src/content.rs', 'fixtures/analysis/fixture.vzc',
                     'fixtures/cardpacks/vertical-slice.vzc', 'policy/version-migrations.json',
                     'compliance/cases/sets/DRK/new.check'):
            self.commit('Card changes', name)
        selection, stages = self.selection()
        self.assertEqual(selection['mode'], 'native')
        self.assertEqual(set(selection['selected_stages']), set(scope.configuration()['core_stages']))
        self.assertEqual(selection['triggered_stages'], [])
        self.assertIn(analysis.STAGE, selection['selected_stages'])
        self.assertNotIn('client-wasm-build', selection['selected_stages'])
        self.assertIn('client-wasm-build', selection['deferred_stages'])
        self.assertFalse(selection['computation_reuse'])
        verify.validation_plan.graph(stages, verify.validation_plan.policy())
        value = self.passing_report()
        self.assertEqual(self.proof(value)['base_commit'], self.base)
        self.assertEqual(self.proof(self.passing_report(reference=True))['base_commit'], self.base)

    def test_unknown_host_wire_foundation_manifest_and_other_fixture_expand(self):
        for name in ('crates/vizier-magic-wire/src/runtime.rs', 'crates/vizier-core/src/arena.rs',
                     'crates/vizier-game-core/src/kernel.rs', 'crates/vizier-magic-state/src/state/profile.rs',
                     'Cargo.toml', 'crates/vizier-content-magic-compiler/build.rs',
                     'crates/vizier-content-magic-compiler/tests/fixture.wasm',
                     'crates/vizier-core/tests/deterministic_properties.rs',
                     'crates/vizier-client-core/tests/retained_transcript.rs',
                     'crates/vizier-content-magic-compiler/Cargo.toml', 'proto/state.proto',
                     'web/src/engine.ts', 'fixtures/other/unknown.json', 'mystery'):
            with self.subTest(name=name):
                result = scope.classify([name], scope.configuration())
                self.assertEqual(result['mode'], 'full')
                self.assertIsNone(result['inputs'][0]['group'])
        self.commit('Wire interface change', 'crates/vizier-magic-wire/src/runtime.rs')
        report = self.passing_report(reference=True)
        self.assertEqual(report['validation_selection']['mode'], 'full')
        self.assertEqual(report['validation_selection']['deferred_stages'], {})
        self.assertIn('reference-transition-profile', report['validation_selection']['selected_stages'])
        self.assertEqual(self.proof(report)['base_commit'], self.base)

    def test_renames_include_both_paths_and_untracked_unknown_is_visible(self):
        self.commit('Add old interface', 'crates/vizier-magic-wire/src/old.rs')
        self.base = self.git('rev-parse', 'HEAD')
        (self.root / 'design').mkdir()
        self.git('mv', 'crates/vizier-magic-wire/src/old.rs', 'design/ordinary.md')
        self.commit('Move source across boundary')
        value = scope.describe(self.root, self.base)
        self.assertEqual(value['mode'], 'full')
        self.assertEqual(len(value['inputs']), 2)
        (self.root / 'unknown').write_text('untracked')
        self.assertIn('unknown', [row['path'] for row in scope.describe(self.root, self.base, working=True)['inputs']])

    def test_ambiguous_ownership_broadens_and_missing_stage_owner_is_rejected(self):
        policy = verify.validation_plan.policy()
        rules = copy.deepcopy(scope.configuration(policy))
        rules['core_input_groups']['duplicate'] = copy.deepcopy(rules['core_input_groups']['card-content'])
        self.assertEqual(scope.classify(['compliance/cases/a.mtg'], rules)['mode'], 'full')
        policy['stages']['unowned'] = {}
        with self.assertRaisesRegex(ValueError, 'stage ownership'):
            scope.configuration(policy)

    def test_runtime_change_selects_the_core_stages_and_input_groups_name_real_stages(self):
        self.commit('Engine repair', 'crates/vizier-magic/src/game/evaluator.rs', 'pub fn repair() {}\n')
        selection, stages = self.selection()
        self.assertEqual(set(selection['selected_stages']), set(scope.configuration()['core_stages']))
        self.assertEqual(selection['triggered_stages'], [])
        policy = verify.validation_plan.policy()
        policy['card_integration']['core_input_groups']['runtime-engine']['stages'] = ['missing']
        with self.assertRaisesRegex(ValueError, 'input group'):
            scope.configuration(policy)

    def test_platform_code_checks_both_committed_sides_and_untracked_sources(self):
        name = 'crates/vizier-magic/src/game/platform.rs'
        self.commit('Portable code', name, 'pub fn portable() {}\n')
        self.base = self.git('rev-parse', 'HEAD')
        path = self.root / name
        path.write_text('#[cfg(target_arch = "wasm32")] pub fn platform() {}\n')
        self.assertEqual(scope.describe(self.root, self.base, working=True)['mode'], 'full')
        changed = self.commit('Platform code')
        self.assertEqual(scope.describe(self.root, self.base)['mode'], 'full')
        self.base = changed
        self.commit('Remove platform condition', name, 'pub fn portable() {}\n')
        self.assertEqual(scope.describe(self.root, self.base)['mode'], 'full')
        self.base = self.git('rev-parse', 'HEAD')
        path = self.root / 'crates/vizier-magic/src/game/new_platform.rs'
        path.write_text('fn probe() { core::arch::wasm32::unreachable(); }\n')
        self.assertEqual(scope.describe(self.root, self.base, working=True)['mode'], 'full')

    def test_integration_test_platform_changes_keep_product_checks(self):
        for package in ('vizier-content-magic-compiler', 'vizier-magic'):
            with self.subTest(package=package):
                name = f'crates/{package}/tests/platform.rs'
                self.commit('Portable test', name, '#[test] fn portable() {}\n')
                self.assertEqual(scope.describe(self.root, self.base)['mode'], 'native')
                self.base = self.git('rev-parse', 'HEAD')
                (self.root / name).write_text('#[cfg(target_arch = "wasm32")] fn platform() {}\n')
                self.assertEqual(scope.describe(self.root, self.base, working=True)['mode'], 'full')
                changed = self.commit('Platform test')
                self.assertEqual(scope.describe(self.root, self.base)['mode'], 'full')
                self.base = changed
                self.commit('Remove platform condition', name, '#[test] fn portable() {}\n')
                self.assertEqual(scope.describe(self.root, self.base)['mode'], 'full')
                self.base = self.git('rev-parse', 'HEAD')

    def test_missing_or_changed_cache_guard_cannot_use_conditional_tooling(self):
        self.assertTrue(scope.supported(self.root))
        helper = self.root / 'scripts/card_agent_cache_guard.py'
        helper.unlink()
        self.assertFalse(scope.supported(self.root))
        helper.write_text('changed cache ownership implementation\n')
        self.assertFalse(scope.supported(self.root))
        self.commit('Change cache guard')
        with self.assertRaisesRegex(ValueError, 'matching tested selector'):
            scope.require_tooling(self.root, 'HEAD')

    def test_publication_rejects_fake_base_or_retargeted_receipt(self):
        changed = self.commit('Runtime edit', 'crates/vizier-magic/src/runtime.rs')
        self.base = changed
        self.commit('Card addition', 'fixtures/card-support/DRK/new.json')
        report = self.passing_report()
        self.assertEqual(report['validation_selection']['mode'], 'native')
        original = self.git('rev-parse', changed + '^')
        with self.assertRaisesRegex(ValueError, 'recomputed target'):
            self.proof(report, base=original)
        with self.assertRaisesRegex(ValueError, 'independently known'):
            scope.require_report(self.root, report['git']['commit'], report, base=None)
        self.git('checkout', '-qb', 'unrelated', original)
        fork = self.commit('Fork target', 'design/other.md')
        with self.assertRaisesRegex(ValueError, 'ancestor'):
            scope.describe(self.root, fork, commit=report['git']['commit'])

    def test_publication_rejects_changed_commands_omissions_and_altered_evidence(self):
        self.commit('Card addition', 'fixtures/card-support/DRK/new.json')
        report = self.passing_report()
        def omit_native(value):
            next(row for row in value['stages'] if row['name'] == 'workspace-tests')['selected_tests'].pop()
        def duplicate_native(value):
            row = next(row for row in value['stages'] if row['name'] == 'workspace-tests')
            row['selected_tests'].append(row['selected_tests'][0])
        for change in (
            lambda value: value['stages'].pop(),
            lambda value: value['stages'][0]['command'].append('--skip'),
            lambda value: value['stages'][0].update(environment={'SKIP_CHECKS': 'true'}),
            lambda value: value.update(committed_source_checked=False),
            lambda value: value.update(budgets_enforced=False),
            lambda value: value.update(failed_stage='workspace-tests'),
            lambda value: value['stages'].__setitem__(0, 'invalid'),
            lambda value: value['analysis_report']['tests'][0].update(ignored=True),
            omit_native, duplicate_native,
        ):
            with self.subTest(change=change):
                changed = copy.deepcopy(report)
                change(changed)
                with self.assertRaises(ValueError):
                    self.proof(changed)

    def test_publication_accepts_recomputable_narrow_reuse_and_rejects_the_rest(self):
        """A stage the gate took from a narrow pass counts when publication recomputes the same decision."""
        import card_agent_integrator_narrow_reuse as narrow_reuse
        narrow = self.commit('Card addition', 'fixtures/card-support/DRK/new.json')
        self.commit('Another card', 'fixtures/card-support/DRK/other.json')
        report = self.passing_report()
        names = [row['name'] for row in report['stages']]
        self.assertIn('format', names)
        self.assertIn('conformance', names)

        def reused(value, name, commit, keep_tests=False, **changes):
            row = next(row for row in value['stages'] if row['name'] == name)
            claim = {'reused_from_commit': commit, 'narrow_stage': narrow_reuse.GATE_STAGES.get(name, name),
                     'reuse_evidence': str(self.root.parent / 'narrow-reuse.json'), **changes}
            row['configuration'] = {**row['configuration'], **claim}
            if not keep_tests:
                row['selected_tests'] = []
            return value

        # `format` reads crates/ and the formatter configuration: a pass before the second card stands.
        self.proof(reused(copy.deepcopy(report), 'format', narrow))
        self.proof(reused(copy.deepcopy(report), 'format', report['git']['commit']))
        # The corpus stages read fixtures/card-support, so the same pass cannot stand in for `conformance`.
        with self.assertRaisesRegex(ValueError, 'changed since the reused narrow pass'):
            self.proof(reused(copy.deepcopy(report), 'conformance', narrow))
        # card-sets takes narrow's check on the normalized tree (`card-sets-gate`), never the scratch preview's pass.
        self.assertIn('card-sets', names)
        self.proof(reused(copy.deepcopy(report), 'card-sets', report['git']['commit']))
        with self.assertRaisesRegex(ValueError, 'may not take'):
            self.proof(reused(copy.deepcopy(report), 'card-sets', narrow, narrow_stage='card-sets'))
        # The primary tests stand in at the tested commit with the inventory narrow ran (batch 8c81724f ran them
        # twice, 2026-10-27); they read the corpus, so the earlier pass does not, and a reuse that ran nothing
        # is not the canonical inventory.
        self.assertIn('workspace-tests', narrow_reuse.GATE_STAGES)
        self.proof(reused(copy.deepcopy(report), 'workspace-tests', report['git']['commit'], keep_tests=True))
        with self.assertRaisesRegex(ValueError, 'changed since the reused narrow pass'):
            self.proof(reused(copy.deepcopy(report), 'workspace-tests', narrow, keep_tests=True))
        with self.assertRaisesRegex(ValueError, 'complete canonical'):
            self.proof(reused(copy.deepcopy(report), 'workspace-tests', report['git']['commit']))
        # A stage outside the reusable set, a mismatched narrow stage and a malformed claim are refused.
        with self.assertRaisesRegex(ValueError, 'may not take'):
            self.proof(reused(copy.deepcopy(report), 'required-analysis-tests', narrow))
        with self.assertRaisesRegex(ValueError, 'may not take'):
            self.proof(reused(copy.deepcopy(report), 'format', narrow, narrow_stage='structure'))
        with self.assertRaisesRegex(ValueError, 'may not take'):
            self.proof(reused(copy.deepcopy(report), 'format', narrow[:12]))
        # A pass on another line of history is not an ancestor of the tested commit.
        head = self.git('rev-parse', 'HEAD')
        self.git('checkout', '-qb', 'elsewhere', self.base)
        fork = self.commit('Fork', 'design/other.md')
        self.git('checkout', '-q', head)
        with self.assertRaisesRegex(ValueError, 'not an ancestor'):
            self.proof(reused(copy.deepcopy(report), 'format', fork))
        # Once the Rust sources move, the earlier `format` pass no longer stands.
        self.commit('Runtime edit', 'crates/vizier-magic/src/runtime.rs')
        self.base = self.git('rev-parse', 'HEAD')
        self.commit('Third card', 'fixtures/card-support/DRK/third.json')
        later = self.passing_report()
        with self.assertRaisesRegex(ValueError, 'crates/vizier-magic/src/runtime.rs changed since'):
            self.proof(reused(copy.deepcopy(later), 'format', narrow))

    def test_publication_accepts_a_case_that_passed_only_on_re_measure_and_the_gate_refuses_one_over_in_all(self):
        """Batch 16c32c0137 (2026-10-18) was refused for a 2 s case measured at 8.295 s under load 85.

        The conformance stage re-measures such a case and rewrites its record (`compliance_budget_remeasure`); the
        gate report carries that record, and publication (`gate_report`, `gate_proof`, `require_report`) must accept
        the report, as a report-shape change on 2026-10-10 showed it may not. A case over its limit in every
        measurement still fails the gate, and publication refuses that report.
        """
        import compliance_budget_remeasure as budget
        self.commit('Card addition', 'fixtures/card-support/DRK/new.json')
        runner = self.root.parent / 'remeasure-runner.py'
        runner.write_text(
            'import json, os, sys\n'
            'with open(os.environ["VIZIER_TIMING_FILE"], "a") as out:\n'
            '    for case in [sys.argv[i + 1] for i, a in enumerate(sys.argv) if a == "--case"]:\n'
            '        out.write(json.dumps({"name": "compliance-case:" + case, "kind": "compliance-case",\n'
            '            "boundary": "native", "passed": True, "clock": "process-cpu",\n'
            '            "elapsed_seconds": float(os.environ["REMEASURED"]), "limit_seconds": 6.0,\n'
            '            "target_seconds": 2.0}) + "\\n")\n')

        def conformance(seconds):
            def stage(environment):
                path = Path(environment['VIZIER_TIMING_FILE'])
                start = len(path.read_text().splitlines()) if path.exists() else 0
                with path.open('a') as out:
                    out.write(json.dumps({'name': 'compliance-case:set.PLC.heroes_remembered', 'kind': 'compliance-case',
                                          'boundary': 'native', 'passed': True, 'clock': 'process-cpu',
                                          'elapsed_seconds': 8.295, 'limit_seconds': 6.0, 'target_seconds': 2.0}) + '\n')
                budget.remeasure(path, start, (sys.executable, str(runner)), {**environment, 'REMEASURED': seconds},
                                 io.StringIO(), load=lambda: 1.0, cpus=4)
            return stage

        arguments = ['--scope', 'card', '--base', self.base]
        path, value = self.execute_report_fixture(arguments, conformance=conformance('2.2'))
        record, = [row for row in value['measurements'] if row['name'] == 'compliance-case:set.PLC.heroes_remembered']
        self.assertEqual((record['elapsed_seconds'], record['limit_seconds']), (2.2, 6.0))
        self.assertEqual([row['elapsed_seconds'] for row in record['remeasure']['measurements']], [8.295, 2.2])
        self.assertEqual(value['failures'], [])
        self.assertIn('compliance-case:set.PLC.heroes_remembered passed its 6.000s limit only on re-measure '
                      '(8.295s at load 1.0, 2.200s at load 1.0); optimization target is 2.000s',
                      value['test_budget_advisories'])
        self.assertIn('Re-measured over its CPU budget: compliance-case:set.PLC.heroes_remembered (native): 8.295s at '
                      'load 1.0, 2.200s at load 1.0; limit 6.000s', self.printed)
        reports.gate_report(('scripts/verify.sh', *arguments, '--report', str(path)), required=True)
        self.assertEqual(self.proof(value)['base_commit'], self.base)

        path, value = self.execute_report_fixture(arguments, conformance=conformance('7.0'), code=1)
        self.assertEqual(value['failures'], [
            'compliance-case:set.PLC.heroes_remembered took 7.000s CPU; limit is 6.000s; over it in each of 3 '
            'measurement(s) (8.295s at load 1.0, 7.000s at load 1.0, 7.000s at load 1.0)'])
        with self.assertRaisesRegex(ValueError, 'did not retain a passing card-integration report'):
            reports.gate_report(('scripts/verify.sh', *arguments, '--report', str(path)), required=True)
        with self.assertRaisesRegex(ValueError, 'complete passing production-integration gate'):
            self.proof(value)

    def test_backend_publication_requires_its_subset_without_consuming_bot_results(self):
        self.commit('Card addition', 'fixtures/card-support/DRK/new.json')
        report = self.passing_report()
        self.assertEqual(self.proof(report)['base_commit'], self.base)
        bot_names = bots.policy(self.root)
        self.assertTrue(bot_names)
        native = next(row for row in report['stages'] if row['name'] == 'workspace-tests')
        self.assertFalse(set(native['selected_tests']) & bot_names)
        native['selected_tests'].append(sorted(bot_names)[0])
        with self.assertRaisesRegex(ValueError, 'complete canonical native and analysis inventory'):
            self.proof(report)

    def test_changed_selector_falls_back_and_cannot_publish_old_selection(self):
        self.assertTrue(scope.supported(self.root))
        self.commit('Card addition', 'fixtures/card-support/DRK/new.json')
        report = self.passing_report()
        self.commit('Change selector', scope.POLICY, '{}')
        self.assertFalse(scope.supported(self.root))
        report['git']['commit'] = self.git('rev-parse', 'HEAD')
        with self.assertRaisesRegex(ValueError, 'matching tested selector'):
            self.proof(report)

    def test_card_command_requires_base_and_report_lane(self):
        with self.assertRaises(ValueError):
            reports.gate_command(self.root.parent / 'results', scope='card')
        command = reports.gate_command(self.root.parent / 'results', scope='card', base=self.base)
        self.assertEqual(command[1:5], ('--scope', 'card', '--base', self.base))
        path = Path(command[-1])
        value = {'schema_version': 1, 'verification_lane': scope.LANE, 'failures': []}
        path.write_text(json.dumps(value))
        self.assertEqual(reports.gate_report(command, required=True)['path'], str(path))
        value['verification_lane'] = 'production-integration'
        path.write_text(json.dumps(value))
        with self.assertRaisesRegex(ValueError, 'card-integration'):
            reports.gate_report(command, required=True)

    def test_cli_rejects_dirty_and_hidden_changes_before_any_stage_runs(self):
        for hidden in (False, True):
            with self.subTest(hidden=hidden):
                path = self.root / 'policy/required-tests.json'
                original = path.read_bytes()
                if hidden:
                    self.git('update-index', '--assume-unchanged', 'policy/required-tests.json')
                path.write_text('different bytes')
                try:
                    with patch.object(verify, 'ROOT', self.root), patch.object(verify, 'run_stage') as run:
                        with redirect_stdout(io.StringIO()), redirect_stderr(io.StringIO()) as errors:
                            result = verify.main(['--scope', 'card', '--base', self.base])
                        self.assertEqual(result, 1, errors.getvalue())
                        self.assertIn('cannot validate source', errors.getvalue())
                        run.assert_not_called()
                finally:
                    path.write_bytes(original)
                    self.git('update-index', '--no-assume-unchanged', 'policy/required-tests.json')


if __name__ == '__main__':
    unittest.main()
