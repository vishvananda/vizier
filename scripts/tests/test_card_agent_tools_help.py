"""Help is inspection, not a scoped command execution or a check attempt."""

from contextlib import redirect_stdout
import importlib.util
import io
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest import mock


SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
PATH = SCRIPTS / "card_agent_tools.py"
SPEC = importlib.util.spec_from_file_location("card_agent_tools_help_fixture", PATH)
tools = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(tools)


class CardAgentToolsHelpTests(unittest.TestCase):
    def call(self, arguments):
        with mock.patch.object(sys, "argv", [str(PATH), *arguments]), redirect_stdout(io.StringIO()) as output:
            result = tools.main()
        return result, output.getvalue()

    def test_all_command_help_forms_skip_job_repo_and_execution(self):
        commands = ("task", "context", "map", "owners", "result-template", "result-check", "read", "search", "locate",
                    "case-check", "foundation-cases", "format", "test", "check", "gates", "check-status", "audit", "candidate-audit",
                    "abandon", "clean", "draft-notes")
        with mock.patch.object(tools, "repository_root", side_effect=AssertionError("help accessed repository")), \
                mock.patch.object(tools, "load_job", side_effect=AssertionError("help loaded assignment")), \
                mock.patch.object(tools, "run", side_effect=AssertionError("help executed a process")):
            for arguments in ([], ["--help"], ["-h"], ["help"],
                              *(["--job", "missing.json", command, flag]
                                for command in commands for flag in ("--help", "-h"))):
                with self.subTest(arguments=arguments):
                    code, text = self.call(arguments)
                    self.assertEqual(code, 0)
                    self.assertIn("locate [REGEX] [PATH...]", text)
                    self.assertIn("Help never runs a command or spends a check", text)

    def test_real_locate_help_succeeds_outside_a_worktree_without_assignment(self):
        environment = dict(os.environ)
        environment.pop("VIZIER_CARD_AGENT_JOB", None)
        environment["PYTHONDONTWRITEBYTECODE"] = "1"
        with tempfile.TemporaryDirectory() as directory:
            for prefix in ([], ["--job", "missing.json"]):
                result = subprocess.run([sys.executable, str(PATH), *prefix, "locate", "--help"],
                                        cwd=directory, env=environment, capture_output=True, text=True, timeout=10)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stderr, "")
                self.assertIn("locate [REGEX] [PATH...]", result.stdout)
            self.assertEqual(list(Path(directory).iterdir()), [])

    def test_help_advertises_the_open_budgets_it_actually_enforces(self):
        # The numbers in help are what an editor plans against, so they drift
        # silently when a budget is raised. Each raise has to reach both.
        words = {3: "three", 6: "six", 8: "eight", 10: "ten", 12: "twelve",
                 16: "sixteen", 20: "twenty", 24: "twenty-four", 28: "twenty-eight"}
        _, text = self.call(["--help"])
        for key in ("candidate_checks", "focused_tests", "gate_runs", "case_runs"):
            with self.subTest(budget=key):
                self.assertIn(words[tools.OPEN_BUDGETS[key]] + " on an open grant", text)

    def test_unknown_command_and_extra_help_arguments_still_fail_closed(self):
        with self.assertRaisesRegex(ValueError, "unknown command"):
            self.call(["not-a-command", "--help"])
        with mock.patch.object(tools, "repository_root", return_value=Path("/fixture")), \
                mock.patch.object(tools, "load_job", return_value={}):
            with self.assertRaisesRegex(ValueError, "REGEX is outside its bounds"):
                self.call(["locate", "--help", "compliance/cases/foundation"])
            with self.assertRaisesRegex(ValueError, "REGEX is outside its bounds"):
                self.call(["locate", "--unknown-option"])

    def test_normal_locate_retains_exact_argument_and_authority_loading(self):
        root, job = Path("/fixture"), {"job_id": "exact-assignment"}
        with mock.patch.object(tools, "repository_root", return_value=root) as repository, \
                mock.patch.object(tools, "load_job", return_value=job) as load, \
                mock.patch.object(tools, "locate_files") as locate:
            self.assertEqual(self.call(["--job", "job.json", "locate", "counter|draw", "compliance/cases/foundation"])[0], 0)
            repository.assert_called_once_with()
            load.assert_called_once_with("job.json")
            locate.assert_called_once_with(root, job, ["counter|draw", "compliance/cases/foundation"])


if __name__ == "__main__":
    unittest.main()
