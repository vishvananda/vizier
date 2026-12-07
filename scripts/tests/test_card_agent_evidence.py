from __future__ import annotations

from contextlib import redirect_stderr, redirect_stdout
import io
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock


sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_evidence as evidence


class ExactRustEvidenceCliTests(unittest.TestCase):
    def test_main_uses_exact_parser_and_bounded_disposable_environment(self):
        specifications = ["vizier-magic::game::tests::present", "vizier-magic@inventory_tests::expanded"]
        with tempfile.TemporaryDirectory() as temporary, mock.patch.dict(os.environ, {
                "VIZIER_CARD_BUILD_JOBS": "2", "CARGO_BUILD_JOBS": "99", "CARGO_INCREMENTAL": "1",
                "CARGO_TARGET_DIR": "/untrusted/shared"}, clear=True), \
                mock.patch.object(evidence, "check_exact_rust_tests") as check, \
                mock.patch.object(evidence, "parse", wraps=evidence.parse) as parse:
            self.assertEqual(evidence.main(["--repo", temporary, *specifications]), 0)
        self.assertEqual(parse.call_args_list, [mock.call(value) for value in specifications])
        root, selected, environment = check.call_args.args
        self.assertEqual((root, selected), (Path(temporary).resolve(), specifications))
        self.assertEqual(environment["CARGO_BUILD_JOBS"], "2")
        self.assertEqual(environment["CARGO_INCREMENTAL"], "0")
        self.assertEqual(environment["CARGO_TARGET_DIR"], str(root / "target"))

    def test_cli_accepts_eight_and_retains_trusted_executor_cache(self):
        specs = [f"vizier-magic::proof_{index}" for index in range(8)]
        with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_EXECUTOR": "1", "CARGO_TARGET_DIR": "/trusted/cache"}), \
                mock.patch.object(evidence, "check_exact_rust_tests") as check:
            self.assertEqual(evidence.main(["--repo", ".", *specs]), 0)
        self.assertEqual(check.call_args.args[1], specs)
        self.assertEqual(check.call_args.args[2]["CARGO_TARGET_DIR"], "/trusted/cache")

    def test_cli_rejects_empty_oversized_and_inexact_input_before_running(self):
        with mock.patch.object(evidence, "check_exact_rust_tests") as check:
            for specs in ([], ["vizier-magic::present"] * 9):
                with self.subTest(specs=specs), redirect_stderr(io.StringIO()), self.assertRaises(SystemExit) as error:
                    evidence.main(["--repo", ".", *specs])
                self.assertEqual(error.exception.code, 2)
            for spec in ("present", "vizier-magic::game::", "vizier-magic::*", "vizier-magic@bad-target::present"):
                with self.subTest(spec=spec), self.assertRaisesRegex(ValueError, "invalid declared"):
                    evidence.main(["--repo", ".", "vizier-magic::present", spec])
        check.assert_not_called()

    def test_cli_does_not_convert_evidence_or_operational_failure_to_success(self):
        failures = [ValueError("required Rust tests do not exist"), ValueError("ignored Rust test"),
                    ValueError("zero matched Rust tests"), evidence.OperationalFailure("timeout", ["cargo"], "deadline")]
        for failure in failures:
            with self.subTest(failure=str(failure)), mock.patch.object(evidence, "check_exact_rust_tests", side_effect=failure), \
                    self.assertRaises(type(failure)) as error:
                evidence.main(["--repo", ".", "vizier-magic::present"])
            self.assertIs(error.exception, failure)

    def test_real_cli_rejects_inexact_input_without_cargo(self):
        result = subprocess.run([sys.executable, str(Path(evidence.__file__)), "--repo", ".", "not-an-exact-test"],
                                capture_output=True, text=True)
        self.assertEqual(result.returncode, 2)
        self.assertIn("invalid declared Rust test filter", result.stderr)


class ExactRustEvidenceTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls.temporary = tempfile.TemporaryDirectory()
        cls.root = Path(cls.temporary.name)
        source = cls.root / "evidence.rs"
        source.write_text(
            "#[test] fn present() {}\n"
            "#[test] fn second() {}\n"
            "#[test] #[ignore] fn ignored() {}\n"
            "#[test] #[should_panic] fn expected_panic() { panic!(\"expected\"); }\n"
        )
        cls.binary = cls.root / "rust-evidence"
        subprocess.run(("rustc", "--test", str(source), "-o", str(cls.binary)), check=True)

    @classmethod
    def tearDownClass(cls) -> None:
        cls.temporary.cleanup()

    def test_real_rust_binary_requires_named_test_to_run(self) -> None:
        with redirect_stdout(io.StringIO()):
            evidence.run_exact_tests(
                self.binary, ["present", "expected_panic"], self.root, os.environ.copy()
            )
        for name, error in (("renamed_module::present", "do not exist"),
                            ("ignored", "did not run and pass")):
            with self.subTest(name=name), redirect_stdout(io.StringIO()):
                with self.assertRaisesRegex(ValueError, error):
                    evidence.run_exact_tests(self.binary, [name], self.root, os.environ.copy())

    def test_successful_zero_test_exit_does_not_count_as_evidence(self) -> None:
        result = subprocess.run(
            (str(self.binary), "missing", "--exact"), check=True, text=True,
            stdout=subprocess.PIPE,
        )
        with self.assertRaisesRegex(ValueError, "did not run and pass"):
            evidence.require_test_pass(result.stdout, "missing")

    def test_each_package_builds_once_and_tests_are_deduplicated(self) -> None:
        artifact = json.dumps({
            "reason": "compiler-artifact", "target": {"name": "test_package", "kind": ["lib"]},
            "profile": {"test": True}, "executable": str(self.binary),
        })
        real_run = evidence.bounded_run
        builds = []

        def run(command, **kwargs):
            if command[0] == "cargo":
                builds.append(command)
                return subprocess.CompletedProcess(command, 0, artifact)
            return real_run(command, **kwargs)

        with mock.patch.object(evidence, "bounded_run", side_effect=run), redirect_stdout(io.StringIO()):
            evidence.check_exact_rust_tests(
                self.root, ["test-package::present", "test-package::second", "test-package::present"],
                os.environ.copy(),
            )
        self.assertEqual(len(builds), 1)
        self.assertIn("--no-run", builds[0])

    def test_absent_or_ambiguous_cargo_test_binary_is_rejected(self) -> None:
        with self.assertRaisesRegex(ValueError, "expected one"):
            evidence.test_binary('{}\n', "test-package")
        with self.assertRaisesRegex(ValueError, "invalid declared"):
            evidence.check_exact_rust_tests(self.root, ["test-package::wrong::"], {})

    def test_library_and_integration_evidence_use_distinct_exact_targets(self):
        builds = []
        real_run = evidence.bounded_run

        def run(command, **kwargs):
            if command[0] != "cargo":
                return real_run(command, **kwargs)
            builds.append(command)
            target = command[command.index("--test") + 1] if "--test" in command else None
            artifact = {"reason": "compiler-artifact", "target": {
                "name": target or "test_package", "kind": ["test" if target else "lib"]},
                "profile": {"test": True}, "executable": str(self.binary)}
            return subprocess.CompletedProcess(command, 0, json.dumps(artifact))

        with mock.patch.object(evidence, "bounded_run", side_effect=run), redirect_stdout(io.StringIO()):
            evidence.check_exact_rust_tests(self.root, ["test-package::present",
                "test-package@pronoun_tests::second", "test-package@pronoun_tests::second"], os.environ.copy())
        self.assertEqual(len(builds), 2)
        self.assertIn("--lib", builds[0])
        self.assertEqual(builds[1][builds[1].index("--test") + 1], "pronoun_tests")

    def test_integration_target_cannot_use_library_binary(self):
        artifact = json.dumps({"reason": "compiler-artifact", "target": {
            "name": "test_package", "kind": ["lib"]}, "profile": {"test": True},
            "executable": str(self.binary)})
        with self.assertRaisesRegex(ValueError, "expected one"):
            evidence.test_binary(artifact, "test-package", "test_package")

    def test_library_crate_types_preserve_exact_artifact_checks(self):
        artifact = {"reason": "compiler-artifact", "target": {
            "name": "test_package", "kind": ["cdylib", "rlib"]},
            "profile": {"test": True}, "executable": str(self.binary)}
        for kinds in (["lib"], ["cdylib", "rlib"], ["rlib"], ["dylib"], ["staticlib"], ["proc-macro"]):
            selected = {**artifact, "target": {**artifact["target"], "kind": kinds}}
            with self.subTest(kinds=kinds):
                self.assertEqual(evidence.test_binary(json.dumps(selected), "test-package"), self.binary)
        rejected = [
            {"target": {**artifact["target"], "name": "another_package"}},
            {"target": {**artifact["target"], "kind": ["bin"]}},
            {"target": {**artifact["target"], "kind": ["test"]}},
            {"profile": {"test": False}}, {"profile": {}}, {"executable": None},
        ]
        for change in rejected:
            with self.subTest(change=change), self.assertRaisesRegex(ValueError, "expected one"):
                evidence.test_binary(json.dumps({**artifact, **change}), "test-package")
        with self.assertRaisesRegex(ValueError, "expected one"):
            evidence.test_binary(json.dumps(artifact), "test-package", "test_package")
        ambiguous = "\n".join(json.dumps(value) for value in
                              (artifact, {**artifact, "executable": str(self.binary) + "-other"}))
        with self.assertRaisesRegex(ValueError, "got 2"):
            evidence.test_binary(ambiguous, "test-package")

    def test_real_cargo_auto_discovers_independent_proofs(self):
        with tempfile.TemporaryDirectory() as temporary, redirect_stdout(io.StringIO()):
            root = Path(temporary)
            (root / "Cargo.toml").write_text('[package]\nname = "proof"\nversion = "0.1.0"\nedition = "2024"\n'
                                             '[lib]\ncrate-type = ["cdylib", "rlib"]\n')
            (root / "src").mkdir()
            (root / "src/lib.rs").write_text("pub fn answer() -> u8 { 42 }\n"
                                              "#[test] fn library_contract() { assert_eq!(answer(), 42); }\n")
            (root / "tests").mkdir()
            for target in ("proof_first_tests", "proof_second_tests"):
                (root / f"tests/{target}.rs").write_text(
                    "#[test] fn public_contract() { assert_eq!(proof::answer(), 42); }\n")
            environment = {key: value for key, value in os.environ.items() if key != "CARGO_TARGET_DIR"}
            subprocess.run(["cargo", "generate-lockfile"], cwd=root, env=environment, check=True, capture_output=True)
            evidence.check_exact_rust_tests(root, ["proof::library_contract", "proof@proof_first_tests::public_contract",
                "proof@proof_second_tests::public_contract"], environment)
            with self.assertRaisesRegex(ValueError, "do not exist"):
                evidence.check_exact_rust_tests(root, ["proof@proof_first_tests::not_registered"], environment)

    def test_failures_do_not_hide_later_declared_tests(self) -> None:
        output = io.StringIO()
        with redirect_stdout(output), self.assertRaisesRegex(ValueError, "do not exist.*missing"):
            evidence.run_exact_tests(self.binary, ["missing", "ignored", "present"], self.root, os.environ.copy())
        self.assertIn("test present ... ok", output.getvalue())
        self.assertIn("test ignored ... ignored", output.getvalue())

    def test_compile_failure_does_not_hide_another_packages_tests(self) -> None:
        artifact = json.dumps({"reason": "compiler-artifact", "target": {"name": "good", "kind": ["lib"]},
                               "profile": {"test": True}, "executable": str(self.binary)})
        results = [subprocess.CompletedProcess([], 101, "bad package compile error"),
                   subprocess.CompletedProcess([], 0, artifact)]
        with mock.patch.object(evidence, "bounded_run", side_effect=results), \
                mock.patch.object(evidence, "run_exact_tests") as run, redirect_stdout(io.StringIO()):
            with self.assertRaisesRegex(ValueError, "bad: compilation failed"):
                evidence.check_exact_rust_tests(self.root, ["bad::one", "good::present"], {})
        run.assert_called_once_with(self.binary, ["present"], self.root, {})

    def test_declared_evidence_builds_with_the_gate_feature_superset(self) -> None:
        builds = []

        def run(command, **kwargs):
            builds.append(command)
            return subprocess.CompletedProcess(command, 101, "")

        with mock.patch.object(evidence, "bounded_run", side_effect=run), redirect_stdout(io.StringIO()), \
                self.assertRaises(ValueError):
            evidence.check_exact_rust_tests(self.root, ["test-package::present"], {})
        self.assertIn("--all-features", builds[0])

    def test_a_declared_test_over_the_gate_limit_fails_while_editing(self) -> None:
        output = io.StringIO()
        with redirect_stdout(output):
            evidence.run_exact_tests(self.binary, ["present"], self.root, os.environ.copy())
        self.assertIn("timing present:", output.getvalue())
        with redirect_stdout(io.StringIO()), self.assertRaisesRegex(ValueError, r"present took [0-9.]+s; limit is 0\.000s"):
            evidence.run_exact_tests(self.binary, ["present"], self.root, os.environ.copy(), limit=0.0)


SCRIPTS = Path(__file__).resolve().parents[1]


def gate_module(name):
    import importlib.util
    spec = importlib.util.spec_from_file_location(f"evidence_gate_{name.replace('-', '_').replace('.', '_')}", SCRIPTS / name)
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


class GateTimingLimitTests(unittest.TestCase):
    def test_editor_limit_is_the_per_test_limit_the_gate_enforces_today(self):
        # If verify.py starts applying the owner's 3x local allowance, or the
        # runner records a new limit, this fails until editors follow it.
        runner = gate_module("run-rust-tests.py")
        verify = gate_module("verify.py")
        binary = runner.TestBinary(Path("/bin/fixture-0123456789abcdef"), "fixture", ("lib",), Path("lib.rs"))
        case = runner.TestCase(binary, "slow")
        with tempfile.TemporaryDirectory() as directory:
            timing = Path(directory) / "timing.jsonl"
            with mock.patch.dict(os.environ, {"VIZIER_TIMING_FILE": str(timing)}):
                runner.record_measurements([runner.TestResult(case, 0, 1.0, "")])
            recorded = json.loads(timing.read_text())
        self.assertEqual(float(recorded["limit_seconds"]), evidence.RUST_TEST_LIMIT_SECONDS)
        at_limit = {**recorded, "elapsed_seconds": evidence.RUST_TEST_LIMIT_SECONDS}
        over = {**recorded, "elapsed_seconds": evidence.RUST_TEST_LIMIT_SECONDS + 0.001}
        self.assertEqual(verify.local_budget_failures([at_limit], 0.0, float("inf")), [])
        self.assertEqual(len(verify.local_budget_failures([over], 0.0, float("inf"))), 1)


class PackageTestGateTests(unittest.TestCase):
    """The gate's workspace-tests rules, restricted to the touched packages."""

    def cases(self, runner, names):
        binaries = {}
        cases = []
        for name in names:
            binary_name, test = name.split("::", 1)
            binary = binaries.setdefault(binary_name, runner.TestBinary(
                Path(f"/target/{binary_name}-0123456789abcdef"), binary_name, ("lib",), Path("lib.rs")))
            cases.append(runner.TestCase(binary, test))
        return list(binaries.values()), cases

    def inventory(self, root, names):
        policy = root / "policy/required-tests.json"
        policy.parent.mkdir(parents=True, exist_ok=True)
        policy.write_text(json.dumps({"selected_tests": sorted(names)}))

    def test_inventory_accepts_only_inventoried_and_declared_tests(self):
        runner = gate_module("run-rust-tests.py")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.inventory(root, ["proof::kept", "proof::renamed_away", "other::untouched"])
            binaries, cases = self.cases(runner, ["proof::kept", "proof::declared_new", "proof::undeclared"])
            problems = evidence.inventory_problems(root, binaries, cases, ["proof::declared_new"])
        self.assertEqual(problems, [
            "workspace-tests added unaccepted test proof::undeclared",
            "the gate accepts the retained inventory plus this job's 1 declared test(s), and an "
            "attempt cannot change its own job, so move the assertions into an accepted test or "
            "drop them",
            "workspace-tests removed accepted test proof::renamed_away"])

    def test_the_added_test_refusal_names_a_remedy_the_attempt_has(self):
        """An attempt cannot declare a test; only its assignment can.

        `declare it in the job or remove it` offered a choice of two, one of
        which no editor can take. ice-cap-2905b3a0 is a capability packet
        admitted with zero declared tests, so every test it wrote for the
        support it built hit this, and nothing told it that moving the
        assertions was the only way through.
        """
        runner = gate_module("run-rust-tests.py")
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            self.inventory(root, ["proof::kept"])
            binaries, cases = self.cases(runner, ["proof::kept", "proof::written_here"])
            problems = evidence.inventory_problems(root, binaries, cases, [])

        self.assertEqual(problems[0], "workspace-tests added unaccepted test proof::written_here")
        self.assertIn("this job's 0 declared test(s)", problems[1])
        self.assertIn("cannot change its own job", problems[1])
        self.assertIn("move the assertions into an accepted test or drop them", problems[1])
        self.assertNotIn("declare it in the job", " ".join(problems))

    def test_real_package_tests_run_through_the_gate_runner_and_inventory(self):
        with tempfile.TemporaryDirectory() as temporary, redirect_stdout(io.StringIO()) as output:
            root = Path(temporary)
            (root / "Cargo.toml").write_text('[package]\nname = "proof"\nversion = "0.1.0"\nedition = "2024"\n')
            (root / "src").mkdir()
            (root / "src/lib.rs").write_text("#[test] fn fast_contract() {}\n#[test] fn second_contract() {}\n")
            environment = {key: value for key, value in os.environ.items() if key != "CARGO_TARGET_DIR"}
            subprocess.run(["cargo", "generate-lockfile"], cwd=root, env=environment, check=True, capture_output=True)
            self.inventory(root, ["proof::fast_contract", "proof::second_contract"])
            evidence.run_package_tests(root, ["proof"], environment, [])
            self.assertIn("2 Rust tests passed", output.getvalue())
            self.assertNotIn("VIZIER_TEST", output.getvalue())
            # A focused package run uses only its part of the required analysis
            # policy. The workspace gate still requires both declared tests.
            (root / "policy/required-analysis-tests.json").write_text(json.dumps({
                "schema": 1, "tests": [
                    {"name": "other::unselected_analysis", "reason": "another package"},
                    {"name": "proof::second_contract", "reason": "selected package"}]}))
            evidence.run_package_tests(root, ["proof"], environment, [])
            self.inventory(root, ["proof::fast_contract"])
            with self.assertRaisesRegex(ValueError, "added unaccepted test proof::second_contract"):
                evidence.run_package_tests(root, ["proof"], environment, [])
            evidence.run_package_tests(root, ["proof"], environment, ["proof::second_contract"])
            (root / "src/lib.rs").write_text("#[test] fn fast_contract() { panic!(\"broken\") }\n"
                                             "#[test] fn second_contract() {}\n")
            with self.assertRaisesRegex(ValueError, r"test proof::fast_contract \.\.\. FAILED"):
                evidence.run_package_tests(root, ["proof"], environment, ["proof::second_contract"])
            (root / "src/lib.rs").write_text("#[test] fn fast_contract() { let _: u8 = \"text\"; }\n")
            with self.assertRaisesRegex(ValueError, "package tests failed to compile"):
                evidence.run_package_tests(root, ["proof"], environment, [])
            self.assertIn("mismatched types", output.getvalue())
            self.assertNotIn("Compiling proof", output.getvalue())

    def test_a_package_test_over_its_recorded_limit_fails(self):
        runner = gate_module("run-rust-tests.py")

        def slow(binaries, registry, mode, **kwargs):
            print("1 Rust tests passed; 0 ignored; 0 failed; jobs=1; mode=batched")
            with open(os.environ["VIZIER_TIMING_FILE"], "a") as stream:
                stream.write(json.dumps({"name": "rust-test:proof::slow", "elapsed_seconds": 10.5,
                                         "limit_seconds": 10}) + "\n")
            return 0

        runner.run_tests = slow
        runner.list_cases = lambda binaries: []
        artifact = json.dumps({"reason": "compiler-artifact", "executable": "/target/proof-0123456789abcdef",
                               "target": {"kind": ["lib"], "src_path": "lib.rs"}, "profile": {"test": True}})
        with mock.patch.object(evidence, "rust_test_runner", return_value=runner), \
                mock.patch.object(evidence, "bounded_run", return_value=subprocess.CompletedProcess([], 0, artifact)), \
                tempfile.TemporaryDirectory() as directory, redirect_stdout(io.StringIO()):
            with self.assertRaisesRegex(ValueError, r"rust-test:proof::slow took 10\.500s; limit is 10\.000s"):
                evidence.run_package_tests(Path(directory), ["proof"], {}, [])
        self.assertNotIn("VIZIER_TIMING_FILE", os.environ)


class ReportedFailureOrderTests(unittest.TestCase):
    """ice-cap-2bf5f9de reported 12 cancelled names for two whole attempts."""

    def report(self, real: int = 1, collateral: int = 14) -> list[str]:
        lines = []
        for index in range(collateral):
            lines.append(f"test collateral::case_{index:02d} ... FAILED (0.000s)")
            lines.append("canceled after another test failure")
        for index in range(real):
            lines.append(f"test real::assertion_{index:02d} ... FAILED (12.500s)")
            lines.append("thread 'real' panicked at src/lib.rs:93:5:")
            lines.append("assertion `left == right` failed")
        return lines

    def test_a_test_that_ran_outranks_a_cancelled_batch(self):
        ran, canceled = evidence.reported_failures(self.report())
        self.assertEqual(ran, ["test real::assertion_00 ... FAILED (12.500s)"])
        self.assertEqual(len(canceled), 14)
        # The truncated message must still name the assertion that failed.
        message = "\n".join((ran + canceled)[:12])
        self.assertIn("real::assertion_00", message)

    def test_the_analysis_deadline_counts_as_cancelled_too(self):
        lines = ["test lane::slow_case ... FAILED (0.000s)",
                 "canceled after the required analysis execution deadline"]
        ran, canceled = evidence.reported_failures(lines)
        self.assertEqual((ran, canceled), ([], lines[:1]))

    def test_a_fast_genuine_failure_is_not_mistaken_for_collateral(self):
        # 0.000s alone never means cancelled; only the runner's own marker does.
        lines = ["test quick::assertion ... FAILED (0.000s)",
                 "thread 'quick' panicked at src/lib.rs:7:5:"]
        ran, canceled = evidence.reported_failures(lines)
        self.assertEqual((ran, canceled), (lines[:1], []))

    def test_a_trailing_failure_without_output_is_still_reported(self):
        lines = ["test tail::assertion ... FAILED (1.000s)"]
        self.assertEqual(evidence.reported_failures(lines), (lines, []))


if __name__ == "__main__":
    unittest.main()
