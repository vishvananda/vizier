from contextlib import redirect_stderr, redirect_stdout
import io
import json
import os
from pathlib import Path
import sys
import tempfile
from types import SimpleNamespace
import unittest
from unittest.mock import patch

from mtg_compliance.cli import (
    CASE_TARGET_SECONDS,
    LOCAL_CASE_LIMIT_SECONDS,
    LOCAL_SELF_TEST_LIMIT_SECONDS,
    SELF_TEST_TARGET_SECONDS,
    _case_limit_seconds,
    _record_results,
    _self_test,
    _self_test_limit_seconds,
    _self_test_timing_findings,
)


class CaseBudgetTests(unittest.TestCase):
    def test_a_case_keeps_the_two_second_cpu_ceiling_on_the_reference_runner(self) -> None:
        for environment in ({"CI": "true"}, {"VIZIER_REFERENCE_BUDGETS": "1"},
                            {"CI": "true", "VIZIER_REFERENCE_BUDGETS": "0"}):
            with self.subTest(environment=environment):
                self.assertEqual(_case_limit_seconds(environment), 2.0)
        self.assertEqual(CASE_TARGET_SECONDS, 2.0)

    def test_a_case_on_a_shared_host_fails_only_above_three_times_the_target(self) -> None:
        # On 2026-09-27 at load 20 on Ralph, cases of 0.9 s alone measured 2.0 s to 2.9 s of process CPU
        # and the integrator's gate refused a tree on timing alone; a local run follows the self-tests' rule.
        for environment in ({}, {"VIZIER_REFERENCE_BUDGETS": "0"}, {"CI": "false"},
                            {"CI": "true", "VIZIER_HOSTED_CI": "1"}):
            with self.subTest(environment=environment):
                self.assertEqual(_case_limit_seconds(environment), 6.0)
        self.assertEqual(LOCAL_CASE_LIMIT_SECONDS, 3 * CASE_TARGET_SECONDS)

    def test_a_case_measurement_names_its_boundary_and_outcome(self) -> None:
        # A case over its budget is re-measured through the same boundary, and only a passing re-measure
        # stands in for the first measurement (scripts/compliance_budget_remeasure.py, 2026-10-18).
        results = [SimpleNamespace(case_id=case_id, path=Path(f"/corpus/{case_id}.mtg"), result_code=code,
                                   failures=failures, elapsed_seconds=2.5, wall_seconds=3.0, clock="process-cpu",
                                   result_diagnostic="", stderr=b"", passed=not failures)
                   for case_id, code, failures in (("set.PLC.passing", 0, ()),
                                                   ("set.PLC.failing", 1, (SimpleNamespace(message="x"),)))]
        with tempfile.TemporaryDirectory() as directory:
            timing = Path(directory) / "timing.jsonl"
            with patch.dict(os.environ, {"VIZIER_TIMING_FILE": str(timing), "CI": "false",
                                         "VIZIER_REFERENCE_BUDGETS": "0"}), \
                    redirect_stdout(io.StringIO()):
                _record_results(results, None, "player-view")
            records = [json.loads(line) for line in timing.read_text().splitlines()]
        self.assertEqual([(row["name"], row["boundary"], row["passed"], row["limit_seconds"]) for row in records], [
            ("compliance-case:set.PLC.passing", "player-view", True, 6.0),
            ("compliance-case:set.PLC.failing", "player-view", False, 6.0),
        ])


class SelfTestBudgetTests(unittest.TestCase):
    def test_reference_profiles_keep_the_two_second_ceiling(self) -> None:
        for environment in ({"CI": "true"}, {"VIZIER_REFERENCE_BUDGETS": "1"},
                            {"CI": "true", "VIZIER_REFERENCE_BUDGETS": "0"}):
            with self.subTest(environment=environment):
                self.assertEqual(_self_test_limit_seconds(environment), 2.0)
        slow, advisories = _self_test_timing_findings([("reference", 2.041)], 2.0)
        self.assertEqual(slow, ["runner self-test exceeded 2s: reference took 2.041s"])
        self.assertEqual(advisories, [])

    def test_local_runs_fail_only_above_three_times_the_target(self) -> None:
        for environment in ({}, {"VIZIER_REFERENCE_BUDGETS": "0"}, {"CI": "false"},
                            {"CI": "true", "VIZIER_HOSTED_CI": "1"}):
            with self.subTest(environment=environment):
                self.assertEqual(_self_test_limit_seconds(environment), 6.0)
        self.assertEqual(SELF_TEST_TARGET_SECONDS, 2.0)
        self.assertEqual(LOCAL_SELF_TEST_LIMIT_SECONDS, 6.0)
        slow, advisories = _self_test_timing_findings(
            [("fast", 2.0), ("loaded", 2.160), ("edge", 6.0), ("stalled", 6.001)], 6.0
        )
        self.assertEqual(slow, ["runner self-test exceeded 6s: stalled took 6.001s"])
        self.assertEqual(advisories, [
            "runner self-test optimization follow-up: loaded took 2.160s; target is 2s",
            "runner self-test optimization follow-up: edge took 6.000s; target is 2s",
        ])

    def test_command_fails_only_on_a_limit_overrun(self) -> None:
        # A 50 ms probe stands in for a slow runner test; scaled budgets keep
        # the command's exit status and measurements under test.
        with tempfile.TemporaryDirectory() as directory:
            tests = Path(directory) / "runner" / "tests"
            tests.mkdir(parents=True)
            (tests / "test_budget_probe.py").write_text(
                "import time\nimport unittest\n\n\n"
                "class Probe(unittest.TestCase):\n"
                "    def test_probe(self):\n"
                "        time.sleep(0.05)\n"
            )
            timing = Path(directory) / "timing.jsonl"
            self.addCleanup(sys.modules.pop, "test_budget_probe", None)
            self.addCleanup(lambda: sys.path.remove(str(tests)) if str(tests) in sys.path else None)
            for limit, expected in ((1.0, 0), (0.02, 1)):
                with self.subTest(limit=limit):
                    timing.unlink(missing_ok=True)
                    sys.modules.pop("test_budget_probe", None)
                    stderr = io.StringIO()
                    with patch.dict(os.environ, {"VIZIER_TIMING_FILE": str(timing)}), \
                            patch("mtg_compliance.cli.SELF_TEST_TARGET_SECONDS", 0.01), \
                            patch("mtg_compliance.cli._self_test_limit_seconds", return_value=limit), \
                            redirect_stderr(stderr):
                        self.assertEqual(_self_test(Path(directory), []), expected)
                    [measurement] = [json.loads(line) for line in timing.read_text().splitlines()]
                    self.assertEqual(measurement["limit_seconds"], limit)
                    self.assertEqual(measurement["target_seconds"], 0.01)
                    self.assertEqual(measurement["clock"], "wall")
                    self.assertIn("runner self-test exceeded" if expected
                                  else "runner self-test optimization follow-up", stderr.getvalue())
