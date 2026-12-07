from __future__ import annotations

import importlib.util
import hashlib
import json
from pathlib import Path
import sys
import tempfile
import unittest


SCRIPT = Path(__file__).resolve().parents[1] / "verify.py"
sys.path.insert(0, str(SCRIPT.parent))
SPEC = importlib.util.spec_from_file_location("vizier_verify", SCRIPT)
assert SPEC is not None and SPEC.loader is not None
verify = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = verify
SPEC.loader.exec_module(verify)


class ReusedStageTests(unittest.TestCase):
    """A verified narrow pass stands in for a gate stage; the gate checks the claim itself."""

    def setUp(self) -> None:
        import subprocess
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name) / 'tree'
        self.record = Path(temporary.name) / 'narrow-reuse.json'
        for path, text in {'crates/a/src/lib.rs': 'fn a() {}\n', 'policy/card-scale-behavior.json': '{}\n',
                           'scripts/run-rust-tests.py': '\n', 'fixtures/card-support/a.json': '{}\n'}.items():
            (self.root / path).parent.mkdir(parents=True, exist_ok=True)
            (self.root / path).write_text(text)

        def git(*arguments: str) -> str:
            return subprocess.run(('git', '-C', str(self.root), '-c', 'user.name=T', '-c', 'user.email=t@x', *arguments),
                                  check=True, capture_output=True, text=True).stdout.strip()
        self.git = git
        git('init', '-q')
        git('add', '-A')
        git('commit', '-qm', 'narrow passed here')
        self.passed = git('rev-parse', 'HEAD')
        self.write_record({name: self.passed for name in ('clippy-all-features', 'rust-test-build', 'conformance')})
        self.selected = verify.stages()

    def write_record(self, passes: dict[str, str]) -> None:
        import card_agent_integrator_narrow_reuse as narrow_reuse
        self.record.write_text(json.dumps({'contract': narrow_reuse.CONTRACT, 'passes': {
            name: {'commit': commit, 'base': 'b', 'executor': 'e'} for name, commit in passes.items()}}))

    def commit(self, path: str) -> None:
        (self.root / path).parent.mkdir(parents=True, exist_ok=True)
        (self.root / path).write_text('changed\n')
        self.git('add', '-A')
        self.git('commit', '-qm', path)

    def claims(self, *stages: str, evidence: bool = True) -> dict:
        arguments = [argument for stage in stages for argument in ('--reuse-stage', f'{stage}={self.passed}')]
        if evidence:
            arguments += ['--reuse-evidence', str(self.record)]
        return verify.reused_stages(verify.parse_args(arguments), self.selected, self.root)

    def test_a_pass_on_a_tree_that_differs_only_in_unread_paths_is_reused(self) -> None:
        self.assertEqual(verify.reused_stages(verify.parse_args([]), self.selected, self.root), {})
        self.commit('policy/card-scale-behavior.json')       # what normalization re-records
        found = self.claims('clippy-all-features', 'workspace-test-build', 'conformance')
        self.assertEqual(set(found), {'clippy-all-features', 'workspace-test-build', 'conformance'})
        self.assertEqual(found['workspace-test-build'], {'reused_from_commit': self.passed, 'narrow_stage': 'rust-test-build',
                                                          'reuse_evidence': str(self.record.resolve())})
        self.commit('fixtures/card-support/a.json')          # the corpus view reads the support records
        self.assertEqual(set(self.claims('clippy-all-features')), {'clippy-all-features'})
        with self.assertRaisesRegex(ValueError, 'conformance: fixtures/card-support/a.json changed'):
            self.claims('conformance')

    def test_claims_the_record_or_the_tree_do_not_support_are_refused(self) -> None:
        with self.assertRaisesRegex(ValueError, 'needs --reuse-evidence'):
            self.claims('clippy-all-features', evidence=False)
        for stage in ('required-analysis-tests', 'unknown'):
            with self.subTest(stage=stage), self.assertRaisesRegex(ValueError, 'cannot reuse'):
                self.claims(stage)
        with self.assertRaisesRegex(ValueError, 'no narrow workspace-tests pass'):
            self.claims('workspace-tests')
        # card-sets takes only narrow's check on the normalized tree (`card-sets-gate`), never the scratch preview.
        with self.assertRaisesRegex(ValueError, 'no narrow card-sets-gate pass'):
            self.claims('card-sets')
        self.write_record({'card-sets': self.passed})
        with self.assertRaisesRegex(ValueError, 'no narrow card-sets-gate pass'):
            self.claims('card-sets')
        self.write_record({'card-sets-gate': self.passed})
        self.assertEqual(self.claims('card-sets')['card-sets']['narrow_stage'], 'card-sets-gate')
        self.commit('fixtures/card-support/a.json')
        with self.assertRaisesRegex(ValueError, 'card-sets: fixtures/card-support/a.json changed'):
            self.claims('card-sets')
        self.write_record({name: self.passed for name in ('clippy-all-features', 'rust-test-build', 'conformance')})
        with self.assertRaisesRegex(ValueError, 'cannot reuse'):
            self.claims('clippy-all-features', 'clippy-all-features')
        with self.assertRaisesRegex(ValueError, 'no narrow format pass'):
            self.claims('format')
        self.commit('crates/a/src/lib.rs')
        with self.assertRaisesRegex(ValueError, 'crates/a/src/lib.rs changed since the narrow pass'):
            self.claims('clippy-all-features')
        self.git('checkout', '-q', '-b', 'elsewhere', self.passed)
        self.commit('policy/card-scale-behavior.json')
        elsewhere = self.git('rev-parse', 'HEAD')
        self.git('checkout', '-q', '-')
        self.write_record({'clippy-all-features': elsewhere})
        with self.assertRaisesRegex(ValueError, 'no narrow clippy-all-features pass'):
            self.claims('clippy-all-features')
        self.passed = elsewhere                                # a pass on a tree this one does not descend from
        with self.assertRaisesRegex(ValueError, 'not an ancestor'):
            self.claims('clippy-all-features')

    def test_a_workspace_tests_pass_stands_in_only_with_its_execution_evidence(self) -> None:
        """Batch 8c81724f's gate (2026-10-27) ran the primary tests again at the commit narrow had passed them at."""
        import card_agent_integrator_narrow_reuse as narrow_reuse
        execution = {'selected_tests': ['a::t1', 'a::t2'], 'wall_seconds': 12.5,
                     'measurements': [{'name': 'rust-test:a::t1', 'elapsed_seconds': 0.4, 'limit_seconds': 30}]}
        passes = narrow_reuse.Passes(self.record.parent, self.root, 'b', 'e')
        passes.passed('workspace-tests', execution=execution)
        found = self.claims('workspace-tests')['workspace-tests']
        self.assertEqual((found['narrow_stage'], found['execution']['selected_tests'], found['execution']['wall_seconds']),
                         ('workspace-tests', ['a::t1', 'a::t2'], 12.5))
        stage = next(stage for stage in self.selected if stage.name == 'workspace-tests')
        claim = {key: value for key, value in found.items() if key != 'execution'}
        result = verify.reused_result(stage, claim, found['execution'])
        self.assertEqual((result.selected_tests, result.wall_seconds, result.test_execution),
                         (('a::t1', 'a::t2'), 12.5, True))
        self.assertNotIn('execution', result.configuration)
        # Evidence that no longer matches the digest its pass recorded is no evidence.
        evidence = self.record.parent / 'narrow-workspace-tests.pass.json'
        evidence.write_text(evidence.read_text().replace('a::t2', 'a::t3'))
        with self.assertRaisesRegex(ValueError, 'carries no execution evidence'):
            self.claims('workspace-tests')
        # A pass recorded without evidence (a characterization-accepted run) never stands in for the gate's.
        passes.passed('workspace-tests')
        with self.assertRaisesRegex(ValueError, 'carries no execution evidence'):
            self.claims('workspace-tests')
        # The tests read everything but CI configuration: a support record changed since then reruns them.
        passes.passed('workspace-tests', execution=execution)
        self.assertIn('workspace-tests', self.claims('workspace-tests'))
        self.commit('fixtures/card-support/a.json')
        with self.assertRaisesRegex(ValueError, 'workspace-tests: fixtures/card-support/a.json changed'):
            self.claims('workspace-tests')

    def test_the_selected_tests_come_from_explicit_lines_else_libtest_results(self) -> None:
        self.assertEqual(verify.selected_tests('VIZIER_TEST a::t1\nnoise\nVIZIER_TEST a::t2\n'), ('a::t1', 'a::t2'))
        self.assertEqual(verify.selected_tests('     Running unittests src/lib.rs (target/debug/deps/a-0123456789abcdef)\n'
                                               'test t1 ... ok\ntest t2 ... ignored\n'), ('a::t1', 'a::t2'))
        self.assertEqual(verify.selected_tests('nothing\n'), ())

    def test_a_reused_stage_is_a_passing_record_without_time_or_selection(self) -> None:
        stage = next(stage for stage in self.selected if stage.name == 'conformance')
        result = verify.reused_result(stage, {'reused_from_commit': self.passed, 'narrow_stage': 'conformance',
                                              'reuse_evidence': 'r'})
        self.assertEqual((result.name, result.result_code, result.wall_seconds, result.selected_tests,
                          result.configuration['reused_from_commit']), ('conformance', 0, 0.0, (), self.passed))


class VerifyRunnerTests(unittest.TestCase):
    def test_native_tools_share_test_profile_and_feature_topology(self) -> None:
        stages = {stage.name: stage for stage in verify.stages()}
        for name in ('client-transcript-build',):
            stage = stages[name]
            self.assertEqual(stage.configuration['profile'], 'test')
            self.assertEqual(stage.configuration['features'], 'all')
            self.assertIn('--all-features', stage.command)
            self.assertIn('--workspace', stage.command)
            self.assertEqual(stage.command[stage.command.index('--profile') + 1], 'test')
        # Optimized production execution retains its distinct configuration.
        self.assertIn('--release', stages['compliance-release-adapter'].command)

    def test_card_and_product_conformance_include_positive_player_view(self) -> None:
        for options in ({}, {'fast': True}, {'card': True}):
            stage = next(stage for stage in verify.stages(**options) if stage.name == 'conformance')
            self.assertIn('--player-view', stage.command)
            self.assertTrue(stage.test_execution)

    def test_native_execution_removes_release_inputs_but_retains_unknown_inputs(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            target = Path(directory).resolve() / 'target'
            program = (
                "import os; "
                "assert 'CLOUDFLARE_API_TOKEN' not in os.environ; "
                "assert 'VIZIER_RELEASE_CLOUDFLARE_TOKEN_FILE' not in os.environ; "
                "assert 'VIZIER_GAME_COHORT_BOOTSTRAP_SAME_ENGINE' not in os.environ; "
                "assert 'VIZIER_GAME_COHORT_REGISTRY' not in os.environ; "
                "assert 'VITE_VIZIER_BUILD_ID' not in os.environ; "
                "assert os.environ['VIZIER_UNKNOWN_NATIVE_INPUT'] == 'must-stay'; "
                "assert os.environ['TMPDIR'] == os.environ['CARGO_TARGET_DIR'] + '/.native-tmp'"
            )
            stage = verify.Stage('native-environment', 'rust-tests',
                (sys.executable, '-c', program), 'Native environment boundary',
                {'target': 'native'})
            environment = {**verify.os.environ, 'CARGO_TARGET_DIR': str(target),
                'CLOUDFLARE_API_TOKEN': 'fixture-only',
                'VIZIER_RELEASE_CLOUDFLARE_TOKEN_FILE': '/fixture-only/release-token',
                'VIZIER_GAME_COHORT_BOOTSTRAP_SAME_ENGINE': '1',
                'VIZIER_GAME_COHORT_REGISTRY': 'fixture-registry',
                'VITE_VIZIER_BUILD_ID': 'fixture-build',
                'VIZIER_UNKNOWN_NATIVE_INPUT': 'must-stay'}
            self.assertEqual(verify.run_stage(stage, environment).result_code, 0)
            self.assertEqual(environment['CLOUDFLARE_API_TOKEN'], 'fixture-only')
            self.assertEqual(environment['VIZIER_RELEASE_CLOUDFLARE_TOKEN_FILE'],
                             '/fixture-only/release-token')
            self.assertEqual(environment['VIZIER_GAME_COHORT_BOOTSTRAP_SAME_ENGINE'], '1')

    def test_engine_gate_explicitly_excludes_workflow_tests(self) -> None:
        stage = next(stage for stage in verify.stages() if stage.name == "verify-runner-self-test")
        self.assertEqual(stage.command[-2:], ("--lane", "engine"))
        self.assertTrue(stage.test_execution)

    def test_format_stage_uses_complete_bounded_cargo_inventory(self) -> None:
        stage = next(stage for stage in verify.stages() if stage.name == "format")
        self.assertEqual(stage.command, ("python3", str(verify.ROOT / "scripts/check-rust-format.py")))
        self.assertEqual(stage.group, "repository")
        self.assertFalse(stage.test_execution)

    def test_native_tools_do_not_require_a_browser(self) -> None:
        native = {stage.name: stage for stage in verify.stages(card=True)}
        self.assertEqual(native['toolchain'].command[-1], 'verify-native')

    def test_stage_records_command_time_cpu_and_result(self) -> None:
        stage = verify.Stage(
            "synthetic",
            "repository",
            (sys.executable, "-c", "pass"),
            "runner self-test",
            {"profile": "test"},
        )

        result = verify.run_stage(stage, dict(verify.os.environ))

        self.assertEqual(result.name, "synthetic")
        self.assertEqual(result.result_code, 0)
        self.assertGreaterEqual(result.wall_seconds, 0)
        self.assertGreaterEqual(result.user_cpu_seconds, 0)
        self.assertGreaterEqual(result.system_cpu_seconds, 0)

    def test_explicit_test_identity_wins_over_nested_libtest_output(self) -> None:
        stage = verify.Stage(
            "synthetic",
            "rust-tests",
            (
                sys.executable,
                "-c",
                (
                    "print('VIZIER_TEST package::module::case'); "
                    "print('test module::case ... FAILED'); raise SystemExit(1)"
                ),
            ),
            "runner self-test",
        )

        result = verify.run_stage(stage, dict(verify.os.environ))

        self.assertEqual(result.result_code, 1)
        self.assertEqual(result.selected_tests, ("package::module::case",))

    def test_stage_timeout_stops_its_owned_process_group(self) -> None:
        stage = verify.Stage(
            "timeout",
            "repository",
            (sys.executable, "-c", "import time; time.sleep(60)"),
            "runner timeout self-test",
        )

        result = verify.run_stage(stage, dict(verify.os.environ), 0.05)

        self.assertEqual(result.result_code, 124)
        self.assertLess(result.wall_seconds, 2)

    def test_measurements_are_typed_and_malformed_lines_fail(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "measurements.jsonl"
            path.write_text(
                json.dumps({"name": "fast", "elapsed_seconds": 0.25})
                + "\nnot-json\n",
                encoding="utf-8",
            )

            measurements, failures = verify.load_measurements(path)

        self.assertEqual(measurements[0]["name"], "fast")
        self.assertEqual(len(failures), 1)

    def test_budget_failures_cover_total_group_and_test_limits(self) -> None:
        result = verify.StageResult(
            "slow-stage",
            "repository",
            ("true",),
            "test",
            {},
            {},
            (),
            verify.utc_now(),
            9.0,
            0.0,
            0.0,
            0,
        )

        failures = verify.budget_failures(
            [result],
            [{"name": "slow-test", "elapsed_seconds": 3.0, "limit_seconds": 2.0}],
            121.0,
            120.0,
        )

        self.assertEqual(len(failures), 3)
        self.assertTrue(any("test execution took" in failure for failure in failures))
        self.assertTrue(any("repository took" in failure for failure in failures))
        self.assertTrue(any("slow-test took" in failure for failure in failures))

    def test_rust_test_output_has_stable_selection_names(self) -> None:
        self.assertEqual(
            verify.test_binary(
                "     Running unittests src/lib.rs "
                "(target/debug/deps/vizier_core-65a24bdf5784bbe3)\n"
            ),
            "vizier_core",
        )
        self.assertEqual(
            verify.test_name("test rng::tests::zero_domain_does_not_advance ... ok\n"),
            "rng::tests::zero_domain_does_not_advance",
        )
        self.assertEqual(
            verify.explicit_test_name("VIZIER_TEST vizier_core::rng::restores\n"),
            "vizier_core::rng::restores",
        )

    def test_required_lane_has_one_canonical_workspace_test_stage(self) -> None:
        workspace_tests = [stage for stage in verify.stages() if stage.name == "workspace-tests"]
        workspace_builds = [
            stage for stage in verify.stages() if stage.name == "workspace-test-build"
        ]

        self.assertEqual(len(workspace_tests), 1)
        self.assertEqual(len(workspace_builds), 1)
        self.assertIn("--compile-only", workspace_builds[0].command)
        self.assertFalse(workspace_builds[0].test_execution)
        self.assertIn("--run-only", workspace_tests[0].command)
        self.assertTrue(workspace_tests[0].test_execution)
        self.assertEqual(workspace_tests[0].configuration["features"], "all")
        self.assertNotIn(
            "core-tests-release",
            {stage.name for stage in verify.stages()},
        )
        names = [stage.name for stage in verify.stages()]
        self.assertLess(names.index("build-cache"), names.index("clippy-all-features"))
        self.assertLess(names.index("workspace-test-build"), names.index("workspace-tests"))

    def test_fast_lane_changes_only_the_native_adapter_boundary(self) -> None:
        production = {stage.name: stage for stage in verify.stages()}
        fast = {stage.name: stage for stage in verify.stages(fast=True)}

        self.assertEqual(
            set(production).difference(fast),
            {"compliance-release-adapter"},
        )
        self.assertEqual(
            set(fast).difference(production),
            {"compliance-fast-adapter"},
        )
        self.assertEqual(
            fast["workspace-test-build"].command,
            production["workspace-test-build"].command,
        )
        self.assertEqual(
            fast["workspace-tests"].command,
            production["workspace-tests"].command,
        )
        self.assertEqual(fast["conformance"].command[1], "fast-optimized-prebuilt")
        self.assertEqual(production["conformance"].command[1], "fast-prebuilt")
        self.assertEqual(fast["conformance"].command[2:], production["conformance"].command[2:])
        self.assertIn("vizier-compliance", fast["compliance-fast-adapter"].command)

    def test_transcript_build_preserves_the_workspace_feature_graph(self) -> None:
        stage = next(stage for stage in verify.stages() if stage.name == "client-transcript-build")
        self.assertIn("--workspace", stage.command)
        self.assertIn("--all-features", stage.command)
        self.assertNotIn("-p", stage.command)
        self.assertEqual(stage.command[-2:], ("--example", "generate_client_transcript"))
        self.assertFalse(stage.test_execution)
        script = (SCRIPT.parent / "check-client-transcript.sh").read_text()
        self.assertIn("--workspace --all-features --example generate_client_transcript", script)

    def test_fast_lane_cannot_be_a_reference_lane(self) -> None:
        with self.assertRaisesRegex(ValueError, "reference budgets"):
            verify.stages(reference_budgets=True, fast=True)

    def test_pending_set_cases_reach_every_corpus_loading_stage(self) -> None:
        selected = {
            stage.name: stage
            for stage in verify.stages(
                fast=True,
                pending_set_cases=("set.ARN.pending_card",),
            )
        }

        for name in ("unlimited-tracker", "card-sets", "conformance"):
            self.assertIn("--pending-set-case", selected[name].command)
            self.assertIn("set.ARN.pending_card", selected[name].command)

    def test_only_execution_stages_consume_the_hard_limit(self) -> None:
        preparation = verify.StageResult(
            "slow-build",
            "rust-tests",
            ("cargo", "build"),
            "test",
            {},
            {},
            (),
            verify.utc_now(),
            300.0,
            0.0,
            0.0,
            0,
            False,
        )
        execution = verify.StageResult(
            "fast-tests",
            "rust-tests",
            ("test",),
            "test",
            {},
            {},
            (),
            verify.utc_now(),
            1.5,
            0.0,
            0.0,
            0,
            True,
        )

        self.assertEqual(
            verify.test_execution_seconds([preparation, execution]),
            1.5,
        )

    def test_budgets_are_enforced_unless_report_only_is_requested(self) -> None:
        self.assertFalse(verify.parse_args([]).report_only)
        self.assertTrue(verify.parse_args(["--fast"]).fast)
        self.assertTrue(verify.parse_args(["--report-only"]).report_only)
        self.assertTrue(
            verify.parse_args(["--reference-budgets"]).reference_budgets
        )

    def test_limit_profiles_separate_cold_warm_and_reference_runs(self) -> None:
        cold = verify.parse_args([])
        warm = verify.parse_args(["--warm"])
        reference = verify.parse_args(["--reference-budgets"])

        self.assertFalse(verify.reference_budgets_enabled(cold, {}))
        self.assertTrue(verify.reference_budgets_enabled(cold, {"CI": "true"}))
        hosted = verify.parse_args(["--hosted-ci"])
        self.assertFalse(verify.reference_budgets_enabled(hosted, {"CI": "true"}))
        hosted_reference = verify.parse_args(["--hosted-ci", "--reference-budgets"])
        self.assertTrue(verify.reference_budgets_enabled(hosted_reference, {"CI": "true"}))
        self.assertEqual(verify.verification_limit_seconds(cold, False), 3600.0)
        self.assertEqual(verify.verification_limit_seconds(warm, False), 60.0)
        self.assertEqual(verify.verification_limit_seconds(reference, True), 120.0)
        self.assertEqual(verify.verification_limit_seconds(cold, True), 120.0)
        self.assertEqual(verify.verification_limit_seconds(warm, True), 60.0)

    def test_local_aggregate_headroom_keeps_a_hard_ceiling(self) -> None:
        limit = verify.verification_limit_seconds(verify.parse_args([]), False)

        self.assertEqual(verify.local_budget_failures([], 141.0, limit), [])
        self.assertEqual(verify.local_budget_failures([], 180.0, limit), [])
        self.assertEqual(verify.local_budget_failures([], 180.01, limit), [])
        self.assertEqual(verify.local_budget_failures([], 600.0, limit), [])
        self.assertEqual(verify.local_budget_failures([], 600.01, limit), [])
        self.assertEqual(verify.local_budget_failures([], 3600.0, limit), [])
        failures = verify.local_budget_failures([], 3600.01, limit)

        self.assertEqual(len(failures), 1)
        self.assertIn("test execution took 3600.01s; limit is 3600.00s", failures[0])

    def test_local_headroom_does_not_relax_individual_limits(self) -> None:
        limit = verify.verification_limit_seconds(verify.parse_args([]), False)
        measurements = [
            {"name": "unit", "elapsed_seconds": 300.01},
            {"name": "native-e2e", "elapsed_seconds": 1.01, "limit_seconds": 1.0},
            {"name": "browser-e2e", "elapsed_seconds": 5.01, "limit_seconds": 5.0},
        ]

        failures = verify.local_budget_failures(measurements, 141.0, limit)

        self.assertEqual(len(failures), 3)
        self.assertIn("unit took 300.010s wall; limit is 300.000s", failures)
        self.assertIn("native-e2e took 1.010s wall; limit is 1.000s", failures)
        self.assertIn("browser-e2e took 5.010s wall; limit is 5.000s", failures)

    def test_budgets_read_the_cpu_clock_a_measurement_names(self) -> None:
        """A loaded host stretches wall time, not the cost of the work.

        On 2026-09-26 the integrator's gate failed three compliance cases at
        2.05 to 2.27 s of wall time under a load average of 13; the same tree
        had passed minutes earlier. Budgets are CPU time (2026-09-12), and a
        measurement's `elapsed_seconds` is the clock its `clock` field names,
        with the wall seconds kept beside it for telemetry.
        """
        limit = verify.verification_limit_seconds(verify.parse_args([]), False)
        loaded_host = [
            {"name": "compliance-case:foundation.life.compound_damage_targets_controller",
             "kind": "compliance-case", "clock": "process-cpu",
             "elapsed_seconds": 0.411, "wall_seconds": 2.269, "limit_seconds": 2},
            {"name": "native-lobby-to-terminal", "kind": "native-end-to-end",
             "clock": "thread-cpu", "elapsed_seconds": 0.41, "wall_seconds": 2.03,
             "limit_seconds": 1.0},
        ]
        self.assertEqual(verify.local_budget_failures(loaded_host, 20, limit), [])
        self.assertEqual(verify.budget_failures([], loaded_host, 20, limit), [])

        slow_work = [
            {"name": "compliance-case:foundation.life.compound_damage",
             "kind": "compliance-case", "clock": "process-cpu",
             "elapsed_seconds": 2.045, "wall_seconds": 2.05, "limit_seconds": 2},
            {"name": "rust-test:legacy", "kind": "rust-test", "clock": "wall",
             "elapsed_seconds": 300.5, "limit_seconds": 300},
        ]
        self.assertEqual(verify.budget_failures([], slow_work, 20, limit), [
            "compliance-case:foundation.life.compound_damage took 2.045s CPU; limit is 2.000s",
            "rust-test:legacy took 300.500s wall; limit is 300.000s",
        ])

    def test_slow_correct_rust_tests_are_advisory_below_the_hard_ceiling(self) -> None:
        measurements = [
            {"name": "departure-matrix", "kind": "rust-test", "elapsed_seconds": 3.44,
             "limit_seconds": 10, "target_seconds": 2},
            {"name": "at-target", "elapsed_seconds": 2, "target_seconds": 2},
            {"name": "at-ceiling", "elapsed_seconds": 10, "limit_seconds": 10},
        ]
        self.assertEqual(verify.local_budget_failures(measurements, 20, 180), [])
        self.assertEqual(verify.budget_failures([], measurements, 20, 120), [])
        self.assertEqual(verify.test_budget_advisories(measurements), [
            "departure-matrix took 3.440s; optimization target is 2.000s",
        ])

    def test_advisories_come_worst_first_so_the_printed_few_are_the_ones_worth_reading(self) -> None:
        """A gate log was 204 advisory lines of 333; only the worst are printed, and the report keeps them all."""
        measurements = [
            {"name": "slightly-slow", "elapsed_seconds": 2.1, "target_seconds": 2},
            {"name": "worst", "elapsed_seconds": 32.0, "target_seconds": 2},
            {"name": "middling", "elapsed_seconds": 9.2, "target_seconds": 2},
        ]
        self.assertEqual([advisory.split(" took ")[0]
                          for advisory in verify.test_budget_advisories(measurements)],
                         ["worst", "middling", "slightly-slow"])
        self.assertGreater(verify.ADVISORY_LINES, 0)

    def test_a_case_is_refused_only_when_every_measurement_is_over_and_a_re_measured_pass_is_a_follow_up(self) -> None:
        """Batch 16c32c0137 (2026-10-18): a 2 s case measured 8.295 s at load 85 on alpha's 88 cores.

        The conformance stage re-measures it (`compliance_budget_remeasure`) and its record keeps the lowest
        measurement; the gate reads that record as it reads any other and names every measurement it refuses.
        """
        def case(name, elapsed, *rows, **detail):
            return {"name": f"compliance-case:{name}", "kind": "compliance-case", "boundary": "native",
                    "clock": "process-cpu", "elapsed_seconds": elapsed, "limit_seconds": 6.0, "target_seconds": 2.0,
                    "remeasure": {"measurements": [{"elapsed_seconds": value, "load_average": load}
                                                   for value, load in rows], **detail}}

        limit = verify.verification_limit_seconds(verify.parse_args([]), False)
        passed = case("set.PLC.heroes_remembered", 2.21, (8.295, 85.3), (2.21, 30.1))
        refused = case("set.PLC.slow", 7.1, (8.2, 85.0), (7.4, 60.0), (7.1, 40.0))
        unrun = case("set.PLC.unrun", 8.0, (8.0, 85.0), note="re-measure 1 of 2 could not run: timed out")
        broad = {**case("set.PLC.broad", 9.0), "remeasure": {"skipped": "41 cases were over their CPU budget"}}
        self.assertEqual(verify.local_budget_failures([passed], 20, limit), [])
        self.assertEqual(verify.local_budget_failures([refused, unrun, broad], 20, limit), [
            "compliance-case:set.PLC.slow took 7.100s CPU; limit is 6.000s; over it in each of 3 measurement(s) "
            "(8.200s at load 85.0, 7.400s at load 60.0, 7.100s at load 40.0)",
            "compliance-case:set.PLC.unrun took 8.000s CPU; limit is 6.000s; over it in each of 1 measurement(s) "
            "(8.000s at load 85.0); re-measure 1 of 2 could not run: timed out",
            "compliance-case:set.PLC.broad took 9.000s CPU; limit is 6.000s; not re-measured: 41 cases were over "
            "their CPU budget",
        ])
        quick = case("set.PLC.quick", 1.9, (6.5, 85.0), (1.9, 20.0))
        rust = {"name": "rust-test:slow", "elapsed_seconds": 3.0, "target_seconds": 2.0, "limit_seconds": 10.0}
        self.assertEqual(verify.test_budget_advisories([rust, quick, passed]), [
            "compliance-case:set.PLC.heroes_remembered passed its 6.000s limit only on re-measure "
            "(8.295s at load 85.3, 2.210s at load 30.1); optimization target is 2.000s",
            "compliance-case:set.PLC.quick passed its 6.000s limit only on re-measure "
            "(6.500s at load 85.0, 1.900s at load 20.0); optimization target is 2.000s",
            "rust-test:slow took 3.000s; optimization target is 2.000s",
        ])

    def test_reference_profile_runs_only_on_the_pinned_budget_lane(self) -> None:
        local_names = {stage.name for stage in verify.stages()}
        reference = {stage.name: stage for stage in verify.stages(True)}

        self.assertNotIn("reference-transition-profile", local_names)
        self.assertIn("reference-transition-profile-build", reference)
        self.assertEqual(
            reference["reference-transition-profile-build"].group,
            "reference-performance",
        )
        self.assertFalse(
            reference["reference-transition-profile-build"].test_execution
        )
        self.assertEqual(
            reference["reference-transition-profile"].group,
            "reference-performance",
        )
        self.assertEqual(reference["reference-transition-profile"].environment, {})
        self.assertIn(
            "runtime_performance.py",
            " ".join(reference["reference-transition-profile"].command),
        )
        self.assertIn("--quick", reference["reference-transition-profile"].command)
        self.assertIn("o2", reference["reference-transition-profile"].command)
        self.assertEqual(
            reference["reference-transition-profile-build"].configuration["features"],
            "performance-harness",
        )
        self.assertTrue(reference["reference-transition-profile"].test_execution)

    def test_local_budgets_exclude_reference_group_limits(self) -> None:
        failures = verify.local_budget_failures([], 59.0, 60.0)

        self.assertEqual(failures, [])

    def test_selection_guard_checks_digest_count_and_named_tests(self) -> None:
        selected = ("binary::one", "binary::two")
        result = verify.StageResult(
            "workspace-tests",
            "rust-tests",
            ("cargo", "test"),
            "test",
            {},
            {},
            selected,
            verify.utc_now(),
            0,
            0,
            0,
            0,
        )
        canonical = "\n".join(sorted(selected)) + "\n"
        expected = {
            "canonical_stage": "workspace-tests",
            "selected_test_count": 2,
            "selected_tests_sha256": hashlib.sha256(canonical.encode()).hexdigest(),
            "required": ["binary::one"],
        }
        original = verify.TEST_SELECTION
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "selection.json"
            path.write_text(json.dumps(expected), encoding="utf-8")
            verify.TEST_SELECTION = path
            try:
                actual, failures = verify.test_selection_failures([result])
            finally:
                verify.TEST_SELECTION = original

        self.assertEqual(actual["selected_test_count"], 2)
        self.assertEqual(failures, [])

    def test_selection_guard_does_not_mask_an_earlier_stage_failure(self) -> None:
        actual, failures = verify.test_selection_failures([])

        self.assertFalse(actual["stage_ran"])
        self.assertEqual(failures, [])


if __name__ == "__main__":
    unittest.main()
