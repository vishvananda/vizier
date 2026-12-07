"""Focused case runs share the test budget and earn no candidate credit."""

from contextlib import nullcontext, redirect_stdout
import io
import json
import os
from pathlib import Path
import tempfile
import unittest
from unittest import mock

from test_card_agent_store import parsed_job
from test_card_agent_workflow import card_tools
import card_agent_check_status as status


class CaseRunTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name).resolve()
        self.state = self.root / "tool-state.json"
        self.job = parsed_job()
        self.output = io.StringIO()
        self.checked = mock.Mock()
        self.lock = mock.MagicMock()
        for patch in (mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_TOOL_STATE": str(self.state),
                                                   "VIZIER_CARD_AGENT_EXECUTOR": "0"}),
                      mock.patch.object(card_tools, "check_environment", return_value={}),
                      mock.patch.object(card_tools, "check_assigned_cases"),
                      mock.patch.object(card_tools, "case_is_indexed", return_value=False),
                      mock.patch.object(card_tools, "exclusive_check_lock", self.lock),
                      mock.patch.object(card_tools, "checked", self.checked),
                      mock.patch.object(card_tools.canonical_sources, "prepared", return_value=nullcontext()),
                      redirect_stdout(self.output)):
            patch.__enter__()
            self.addCleanup(patch.__exit__, None, None, None)

    def test_the_assigned_cases_run_as_check_runs_them_and_spend_only_the_test_budget(self):
        case = self.job["cards"][0]["case_id"]
        card_tools.case_run_job(self.root, self.job, [])
        self.lock.assert_called_once_with(self.root / "target/.card-agent-check.lock")
        prepare, build, run = (call.args[0] for call in self.checked.call_args_list)
        self.assertIn("prepare-compliance-corpus.py", prepare[1])
        self.assertEqual(prepare[prepare.index("--pending-set-case") + 1], case)
        self.assertIn("--locked", build)
        self.assertEqual(list(run[run.index("--case"):]), ["--case", case])
        self.assertEqual(run[run.index("--jobs") + 1], str(card_tools.CASE_JOBS))
        card_tools.case_run_job(self.root, self.job, [case])
        self.assertEqual(json.loads(self.state.read_text())["case_runs"], 2)
        self.assertEqual(status.status(self.root, self.job)["status"], "not-run")
        self.assertIn("no check credit", self.output.getvalue())

    def test_each_case_gets_the_liveness_timeout_the_knob_names_and_a_bad_value_runs_nothing(self):
        # At load 90 to 120 on alpha (2026-10-17) debug-adapter cases outlasted the runner's 30 s default even
        # on its one-shot rerun, and each timeout spent a conversion packet's attempt. check, case-run and the
        # increment gate pass the runner one timeout: 180 s unless VIZIER_CARD_CASE_TIMEOUT_SECONDS says
        # otherwise, read before any build so a bad value costs nothing.
        card_tools.case_run_job(self.root, self.job, [])
        run = self.checked.call_args_list[-1].args[0]
        self.assertEqual(run[run.index("--timeout") + 1], str(card_tools.DEFAULT_CASE_TIMEOUT_SECONDS))
        self.assertEqual(card_tools.DEFAULT_CASE_TIMEOUT_SECONDS, 180)
        self.checked.reset_mock()
        with mock.patch.dict(os.environ, {card_tools.CASE_TIMEOUT_VARIABLE: "45"}):
            card_tools.case_run_job(self.root, self.job, [])
        run = self.checked.call_args_list[-1].args[0]
        self.assertEqual(run[run.index("--timeout") + 1], "45")
        self.checked.reset_mock()
        for value in ("0", "7201", "soon"):
            with self.subTest(value=value), mock.patch.dict(os.environ, {card_tools.CASE_TIMEOUT_VARIABLE: value}):
                with self.assertRaises(ValueError):
                    card_tools.case_run_job(self.root, self.job, [])
        self.checked.assert_not_called()
        self.assertEqual(json.loads(self.state.read_text())["case_runs"], 2)
        # The gate script reads the same variable with the same default.
        gate = card_tools.INCREMENT_GATE.read_text(encoding="utf-8")
        self.assertIn(f"case_timeout_seconds=${{{card_tools.CASE_TIMEOUT_VARIABLE}:-"
                      f"{card_tools.DEFAULT_CASE_TIMEOUT_SECONDS}}}\n", gate)
        self.assertIn(f"must be from 1 through {card_tools.MAX_CASE_TIMEOUT_SECONDS}", gate)

    def test_a_failed_run_still_spends_and_an_exhausted_budget_runs_nothing(self):
        self.checked.side_effect = [None, None, ValueError("case failed")]
        with self.assertRaisesRegex(ValueError, "case failed"):
            card_tools.case_run_job(self.root, self.job, [])
        self.assertEqual(json.loads(self.state.read_text())["case_runs"], 1)
        self.state.write_text(json.dumps({"case_runs": card_tools.MAX_CASE_RUNS}))
        self.checked.reset_mock(side_effect=True)
        with self.assertRaisesRegex(ValueError, "budget exhausted"):
            card_tools.case_run_job(self.root, self.job, [])
        self.checked.assert_not_called()

    def test_only_exact_declared_cases_of_an_implementation_job_are_accepted(self):
        case = self.job["cards"][0]["case_id"]
        for arguments in (["set.ICE.not-declared"], [case, case], ["../escape"], ["foundation.x"] * 9):
            with self.subTest(arguments=arguments), self.assertRaisesRegex(ValueError, "exact declared case"):
                card_tools.case_run_job(self.root, self.job, arguments)
        with self.assertRaisesRegex(ValueError, "implementation assignment"):
            card_tools.case_run_job(self.root, {**self.job, "job_kind": "investigation"}, [])
        self.checked.assert_not_called()
        self.assertFalse(self.state.exists())


if __name__ == "__main__":
    unittest.main()
