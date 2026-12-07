from __future__ import annotations

import importlib.util
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import threading
import unittest
from unittest.mock import Mock, patch


SCRIPT = Path(__file__).resolve().parents[1] / "run-rust-tests.py"
sys.path.insert(0, str(SCRIPT.parent))
SPEC = importlib.util.spec_from_file_location("vizier_rust_tests", SCRIPT)
assert SPEC is not None and SPEC.loader is not None
runner = importlib.util.module_from_spec(SPEC)
sys.modules[SPEC.name] = runner
SPEC.loader.exec_module(runner)


class RustTestRunnerTests(unittest.TestCase):
    def test_measurements_keep_the_optimization_target_below_the_acceptance_limit(self) -> None:
        binary = runner.TestBinary(Path("crate-0123456789abcdef"), "crate", ("lib",), Path("lib.rs"))
        case = runner.TestCase(binary, "departure_matrix")
        with tempfile.TemporaryDirectory() as directory:
            timing = Path(directory) / "measurements.jsonl"
            with patch.dict(os.environ, {"VIZIER_TIMING_FILE": str(timing)}):
                runner.record_measurements([
                    runner.TestResult(case, 0, 3.44, ""),
                    runner.TestResult(case, 0, 0, "", ignored=True),
                ])
            values = [json.loads(line) for line in timing.read_text().splitlines()]
        self.assertEqual(len(values), 1)
        self.assertEqual(values[0]["limit_seconds"], 300)
        self.assertEqual(values[0]["target_seconds"], 2)
        self.assertEqual(values[0]["elapsed_seconds"], 3.44)
        self.assertEqual(values[0]["clock"], "wall")

    def test_worker_default_scales_with_cpu_headroom_and_keeps_override(self) -> None:
        with patch.dict(os.environ, {}, clear=True):
            for cpus, expected in [(None, 2), (1, 1), (2, 2), (4, 4), (8, 4), (10, 5), (12, 6), (16, 8), (64, 12)]:
                with self.subTest(cpus=cpus), patch.object(runner.os, "cpu_count", return_value=cpus):
                    self.assertEqual(runner.worker_count(), expected)
            for configured, expected in [("1", 1), ("4", 4), ("8", 8), ("0", 1)]:
                with self.subTest(configured=configured), patch.dict(os.environ, {"VIZIER_RUST_TEST_JOBS": configured}):
                    self.assertEqual(runner.worker_count(), expected)

    def test_test_profile_artifact_selects_executable(self) -> None:
        message = json.dumps(
            {
                "reason": "compiler-artifact",
                "package_id": "path+file:///repo#crate@0.1.0",
                "profile": {"test": True},
                "executable": "/repo/target/debug/deps/crate-1234",
                "target": {"kind": ["lib"], "src_path": "/repo/src/lib.rs"},
            }
        )

        selected = runner.artifact(message)

        self.assertEqual(selected.path.name, "crate-1234")

    def test_non_test_and_malformed_messages_are_ignored(self) -> None:
        self.assertIsNone(runner.artifact("not-json"))
        self.assertIsNone(
            runner.artifact(
                json.dumps(
                    {
                        "reason": "compiler-artifact",
                        "profile": {"test": False},
                        "executable": "/tmp/program",
                        "target": {"kind": ["lib"], "src_path": "/tmp/lib.rs"},
                    }
                )
            )
        )

    def test_all_test_profile_targets_are_enumerated(self) -> None:
        for kind in ("bin", "example", "bench"):
            with self.subTest(kind=kind):
                self.assertIsNotNone(
                    runner.artifact(
                        json.dumps(
                            {
                                "reason": "compiler-artifact",
                                "profile": {"test": True},
                                "executable": "/tmp/program",
                                "target": {"kind": [kind], "src_path": "/tmp/main.rs"},
                            }
                        )
                    )
                )

    def test_process_registry_terminates_and_reaps_children(self) -> None:
        registry = runner.ProcessRegistry()
        process = subprocess.Popen(
            (sys.executable, "-c", "import time; time.sleep(60)"),
            **runner.popen_options(),
        )
        self.assertTrue(registry.add(process))

        registry.stop()

        self.assertIsNotNone(process.poll())

    @unittest.skipUnless(os.name == "posix", "requires a process group")
    def test_signal_permission_error_waits_for_concurrent_reap(self) -> None:
        process = Mock(pid=123, returncode=None)
        process.poll.return_value = None
        process.wait.return_value = -15
        with patch.object(runner.os, "killpg", side_effect=PermissionError):
            runner.signal_process(process, runner.signal.SIGTERM)
        process.wait.assert_called_once_with(timeout=0.1)
        process.poll.assert_not_called()

    @unittest.skipUnless(os.name == "posix", "requires a process group")
    def test_live_process_permission_error_is_not_suppressed(self) -> None:
        process = Mock(pid=123, returncode=None)
        process.wait.side_effect = subprocess.TimeoutExpired("test", 0.1)
        with patch.object(runner.os, "killpg", side_effect=PermissionError):
            with self.assertRaises(PermissionError):
                runner.signal_process(process, runner.signal.SIGTERM)

    def test_libtest_listing_selects_tests_without_benchmarks(self) -> None:
        self.assertEqual(runner.listed_test("state::replays: test"), "state::replays")
        self.assertIsNone(runner.listed_test("transition: benchmark"))

    def test_selection_name_removes_only_the_cargo_hash(self) -> None:
        binary = runner.TestBinary(
            Path("/repo/target/debug/deps/vizier_core-a0123456789bcdef"),
            "vizier-core@0.1.0",
            ("lib",),
            Path("/repo/crates/vizier-core/src/lib.rs"),
        )

        self.assertEqual(
            runner.TestCase(binary, "rng::restores").selection_name,
            "vizier_core::rng::restores",
        )

    def test_ignored_result_is_not_treated_as_executed(self) -> None:
        binary = runner.TestBinary(Path("crate"), "crate", ("lib",), Path("lib.rs"))
        case = runner.TestCase(binary, "slow::sweep")

        self.assertTrue(runner.test_was_ignored(case, "test slow::sweep ... ignored\n"))
        self.assertFalse(runner.test_was_ignored(case, "test slow::sweep ... ok\n"))

    def test_binary_manifest_round_trips_compilation_output(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            executable = root / "crate-0123456789abcdef"
            executable.touch()
            executable.chmod(0o755)
            manifest = root / "binaries.json"
            expected = [
                runner.TestBinary(
                    executable,
                    "path+file:///repo#crate@0.1.0",
                    ("lib",),
                    Path("/repo/crate/src/lib.rs"),
                )
            ]

            build = {'root': str(root), 'fixture': 'compile context'}
            copied = runner.write_binary_manifest(manifest, expected, build=build)

            self.assertEqual(runner.read_binary_manifest(manifest, build=build), copied)
            self.assertNotEqual(copied[0].path, expected[0].path)
            self.assertEqual(copied[0].path.read_bytes(), expected[0].path.read_bytes())
            self.assertEqual(copied[0].source_path, expected[0].source_path)

    def test_binary_manifest_rejects_missing_executable(self) -> None:
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory).resolve()
            manifest = root / "binaries.json"
            with self.assertRaisesRegex(ValueError, "binary is missing"):
                runner.write_binary_manifest(manifest, [runner.TestBinary(
                    root / 'missing', 'crate', ('lib',), root / 'lib.rs')], build={})


def summary(passed: int, failed: int = 0, ignored: int = 0) -> str:
    status = "FAILED" if failed else "ok"
    return (
        f"\ntest result: {status}. {passed} passed; {failed} failed; {ignored} ignored; "
        "0 measured; 900 filtered out; finished in 0.01s\n\n"
    )


class HarnessOutputTests(unittest.TestCase):
    def test_batched_default_keeps_isolated_diagnostic_mode(self) -> None:
        self.assertEqual(runner.parse_args([]).process_mode, "batched")
        self.assertEqual(runner.parse_args(["--process-mode", "isolated"]).process_mode, "isolated")

    def test_split_markers_measure_only_the_named_test(self) -> None:
        parsed = runner.HarnessOutput(["a", "b"], 10.0)
        parsed.feed("\nrunning 2 tests\ntest a ..", 11.0)
        self.assertIsNone(parsed.active_since)
        parsed.feed(". ", 12.0)
        parsed.feed("ok\ntest b - should panic ... ", 14.5)
        parsed.feed("ok\n" + summary(2), 14.7)
        parsed.finish(0)
        self.assertEqual(parsed.results["a"], ("ok", 2.5))
        self.assertAlmostEqual(parsed.results["b"][1], 0.2)

    def test_coalesced_unicode_and_ignored_output(self) -> None:
        parsed = runner.HarnessOutput(["a", "测试"], 0.0)
        parsed.feed("\nrunning 2 tests\ntest a ... ignored, scheduled sweep\ntest 测试 ... ok\n" + summary(1, ignored=1), 1.0)
        parsed.finish(0)
        self.assertEqual(parsed.results, {"a": ("ignored", 0.0), "测试": ("ok", 0.0)})

    def test_failure_diagnostics_and_exit_are_required(self) -> None:
        parsed = runner.HarnessOutput(["a"], 0.0)
        parsed.feed("\nrunning 1 test\ntest a ... FAILED\n\nfailures:\n\n---- a stdout ----\nPANIC DETAILS\n\nfailures:\n    a\n" + summary(0, failed=1), 1.0)
        parsed.finish(101)
        with self.assertRaisesRegex(ValueError, "exit disagrees"):
            parsed.finish(0)

    def test_rejects_wrong_header_order_duplicate_and_status(self) -> None:
        for output in (
            "\nrunning 3 tests\n",
            "\nrunning 2 tests\ntest b ... ",
            "\nrunning 2 tests\ntest a ... ok\ntest a ... ",
            "\nrunning 2 tests\ntest unexpected ... ",
            "\nrunning 2 tests\ntest a ... unknown\n",
            "\nrunning 2 tests\ntest a ... ignoredX\n",
            "extra output\n",
        ):
            with self.subTest(output=output), self.assertRaises(ValueError):
                runner.HarnessOutput(["a", "b"], 0).feed(output, 1)

    def test_missing_results_summary_mismatch_trailing_output_and_exit_fail_closed(self) -> None:
        for suffix, exit_code in (
            ("", 0),
            ("ok\n", 0),
            ("ok\n" + summary(2), 0),
            ("ok\n" + summary(1) + "unexpected\n", 0),
            ("ok\n\nextra output\n" + summary(1), 0),
            ("ok\n" + summary(1), 7),
        ):
            with self.subTest(suffix=suffix, exit_code=exit_code):
                parsed = runner.HarnessOutput(["a"], 0)
                parsed.feed("\nrunning 1 test\ntest a ... " + suffix, 1)
                with self.assertRaises(ValueError):
                    parsed.finish(exit_code)

    def test_partition_preserves_selection_and_bounds_processes_and_arguments(self) -> None:
        binaries = [runner.TestBinary(Path(name), name, ("lib",), Path("lib.rs")) for name in ("first", "second")]
        cases = [runner.TestCase(binary, f"test_{number:03}") for binary in binaries for number in range(65)]
        batches = runner.partition_cases(list(reversed(cases)))
        self.assertEqual([case for batch in batches for case in batch], cases)
        self.assertEqual([len(batch) for batch in batches], [32, 32, 1, 32, 32, 1])
        for name in ("vizier_card_authoring", "vizier_compliance"):
            binary = runner.TestBinary(Path(f"{name}-0123456789abcdef"), name, ("lib",), Path("lib.rs"))
            expected = [runner.TestCase(binary, f"test_{number:03}") for number in range(19)]
            with self.subTest(binary=name):
                batches = runner.partition_cases(list(reversed(expected)))
                self.assertEqual([len(batch) for batch in batches], [8, 8, 3])
                self.assertEqual([case for batch in batches for case in batch], expected)
        with patch.object(runner, "MAX_BATCH_NAME_BYTES", 20):
            self.assertEqual([len(batch) for batch in runner.partition_cases(cases[:5])], [2, 2, 1])
        for name in ("", "-option", "new\nline", "a" * runner.MAX_BATCH_NAME_BYTES):
            with self.subTest(name=name[:20]), self.assertRaises(ValueError):
                runner.partition_cases([runner.TestCase(binaries[0], name)])


class BatchProcessTests(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary.cleanup)
        self.executable = Path(self.temporary.name) / "fixture"
        self.binary = runner.TestBinary(self.executable, "fixture", ("lib",), Path("lib.rs"))

    def run_fixture(self, program: str, names: tuple[str, ...] = ("a",), timeout: float = 10.0):
        self.executable.write_text(f"#!{sys.executable}\nimport os, sys, time\n" + program)
        self.executable.chmod(0o700)
        # Execute the synthetic Python fixture through its interpreter. A fresh
        # shebang script can incur macOS launch delays before Python starts; that
        # latency is unrelated to libtest output boundaries. The same process
        # startup, test, noise and exit deadlines remain exercised below.
        popen = subprocess.Popen

        def launch_fixture(argv, **kwargs):
            command = (sys.executable, *argv) if argv[0] == str(self.executable) else argv
            return popen(command, **kwargs)

        with patch.object(runner.subprocess, "Popen", side_effect=launch_fixture):
            return runner.run_batch([runner.TestCase(self.binary, name) for name in names], timeout, runner.ProcessRegistry())

    def test_actual_pipe_timing_and_arguments(self) -> None:
        results = self.run_fixture(
            "assert sys.argv[1:] == ['--exact', '--test-threads=1', '--format=pretty', '--color=never', 'a', 'b']\n"
            "print('\\nrunning 2 tests\\ntest a ... ', end='', flush=True)\n"
            "time.sleep(0.08)\n"
            "print('ok\\ntest b - should panic ... ', end='', flush=True)\n"
            "time.sleep(0.03)\n"
            f"print({'ok' + chr(10) + summary(2)!r}, end='', flush=True)\n",
            ("a", "b"),
        )
        self.assertEqual([item.result_code for item in results], [0, 0])
        self.assertGreaterEqual(results[0].elapsed_seconds, 0.06)
        self.assertGreaterEqual(results[1].elapsed_seconds, 0.02)

    def test_failure_keeps_panic_diagnostics_and_other_results(self) -> None:
        output = "\nrunning 2 tests\ntest a ... FAILED\ntest b ... ok\n\nfailures:\n\n---- a stdout ----\nPANIC DETAILS\n\nfailures:\n    a\n" + summary(1, failed=1)
        results = self.run_fixture(f"print({output!r}, end='')\nsys.exit(101)\n", ("a", "b"))
        self.assertEqual([item.result_code for item in results], [1, 0])
        self.assertIn("PANIC DETAILS", results[0].output)

    def test_nonzero_exit_and_missing_output_are_failures(self) -> None:
        complete = "\nrunning 1 test\ntest a ... ok\n" + summary(1)
        for program in (
            "sys.exit(0)\n",
            "print('\\nrunning 1 test\\ntest a ... ', end='')\n",
            f"print({complete!r}, end='')\nsys.exit(7)\n",
        ):
            with self.subTest(program=program):
                self.assertNotEqual(self.run_fixture(program)[0].result_code, 0)

    def test_timeout_covers_startup_test_and_exit_without_resetting_on_noise(self) -> None:
        complete = "\nrunning 1 test\ntest a ... ok\n" + summary(1)
        for prefix in (
            "",
            "print('\\nrunning 1 test\\ntest a ... ', end='', flush=True)\n",
            f"print({complete!r}, end='', flush=True)\n",
        ):
            with self.subTest(prefix=prefix):
                result = self.run_fixture(prefix + "time.sleep(60)\n", timeout=1.5)[0]
                self.assertEqual(result.result_code, 124)
                self.assertIn("timed out", result.output)

    def test_timeout_restarts_per_test_not_per_output_chunk(self) -> None:
        # Each test fits a generous deadline, while their combined sleep exceeds
        # it. This still detects a deadline that fails to reset at test boundaries.
        results = self.run_fixture(
            "print('\\nrunning 2 tests\\ntest a ... ', end='', flush=True)\n"
            "time.sleep(3)\n"
            "print('ok\\ntest b ... ', end='', flush=True)\n"
            "time.sleep(3)\n"
            f"print({'ok' + chr(10) + summary(2)!r}, end='', flush=True)\n",
            ("a", "b"), timeout=5.0,
        )
        self.assertEqual([item.result_code for item in results], [0, 0])
        result = self.run_fixture(
            "print('\\nrunning 1 test\\ntest a ... ', end='', flush=True)\n"
            "for _ in range(100):\n"
            "    time.sleep(0.04)\n"
            "    print('x', end='', flush=True)\n",
            timeout=1.5,
        )[0]
        self.assertEqual(result.result_code, 124)

    def test_bounded_output_fails_and_reaps_process(self) -> None:
        with patch.object(runner, "MAX_BATCH_OUTPUT_BYTES", 128):
            result = self.run_fixture("print('x' * 200, flush=True)\ntime.sleep(60)\n")[0]
        self.assertNotEqual(result.result_code, 0)
        self.assertIn("bounded diagnostic buffer", result.output)

    def test_cancellation_reaps_batch_and_output_reader(self) -> None:
        self.executable.write_text(f"#!{sys.executable}\nimport time\ntime.sleep(60)\n")
        self.executable.chmod(0o700)
        registry = runner.ProcessRegistry()
        timer = threading.Timer(0.1, registry.stop)
        timer.start()
        try:
            result = runner.run_batch([runner.TestCase(self.binary, "a")], 2, registry)[0]
        finally:
            timer.join()
        self.assertNotEqual(result.result_code, 0)
        self.assertTrue(registry.stopped)
        self.assertFalse(registry._processes)

    @unittest.skipUnless(os.name == "posix", "requires a process group")
    def test_exited_leader_cannot_leave_a_descendant_holding_output(self) -> None:
        child_pid = Path(self.temporary.name) / "child.pid"
        result = self.run_fixture(
            "import subprocess\n"
            "from pathlib import Path\n"
            "child = subprocess.Popen([sys.executable, '-c', 'import signal, time; signal.signal(signal.SIGTERM, signal.SIG_IGN); time.sleep(60)'])\n"
            f"Path({str(child_pid)!r}).write_text(str(child.pid))\n",
            # Allow interpreter startup under concurrent test load. This test
            # must reach the orphaned descendant, not merely kill its launcher.
            timeout=2.0,
        )[0]
        self.assertEqual(result.result_code, 124)
        pid = int(child_pid.read_text())
        # An orphan may remain a zombie briefly; it must not still be executing.
        status = subprocess.run(("ps", "-o", "stat=", "-p", str(pid)), capture_output=True, text=True)
        self.assertTrue(not status.stdout.strip() or status.stdout.lstrip().startswith("Z"))


if __name__ == "__main__":
    unittest.main()
