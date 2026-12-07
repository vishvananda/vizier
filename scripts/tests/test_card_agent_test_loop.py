"""Focused iteration cannot consume, replace or widen candidate validation."""

import json
import os
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

from test_card_agent_workflow import card_tools, implementation_job


class FocusedTestLoopTests(unittest.TestCase):
    def test_changed_design_docs_run_repository_checker_before_publication(self):
        root = Path("/owned/attempt")
        with mock.patch.object(card_tools, "checked") as checked, \
                mock.patch.object(card_tools, "check_environment", return_value={}):
            card_tools.check_changed_design_documents(root, ["crates/card.rs", "compliance/case.check"])
            checked.assert_not_called()
            card_tools.check_changed_design_documents(root, ["design/repair.md"])
            command = ("cargo", "check", "--locked", "-p", "vizier-structure")
            checked.assert_called_once_with(command, root, {})
            checked.side_effect = subprocess.CalledProcessError(1, command)
            with self.assertRaises(subprocess.CalledProcessError):
                card_tools.check_changed_design_documents(root, ["design/repair.md"])

    def test_separate_bounded_counters_are_retained(self):
        with tempfile.TemporaryDirectory() as directory:
            state = Path(directory) / "state.json"
            with mock.patch.dict(os.environ, {"VIZIER_CARD_AGENT_TOOL_STATE": str(state),
                                             "VIZIER_CARD_AGENT_EXECUTOR": "0"}):
                for _ in range(8):
                    card_tools.claim_agent_budget("focused_tests", 8)
                card_tools.claim_agent_check()
                with self.assertRaisesRegex(ValueError, "budget exhausted"):
                    card_tools.claim_agent_budget("focused_tests", 8)
                self.assertEqual(json.loads(state.read_text()), {"focused_tests": 8, "candidate_checks": 1})

    def test_only_declared_nonempty_subset_runs_under_build_lock(self):
        job = implementation_job()
        job["job_kind"] = "typed-foundation"
        job["evidence"]["compiler_tests"] = ["package::first", "package::second"]
        with tempfile.TemporaryDirectory() as directory, \
                mock.patch.object(card_tools, "claim_agent_budget") as claim, \
                mock.patch.object(card_tools, "check_exact_rust_tests") as run, \
                mock.patch.object(card_tools, "check_environment", return_value={}), \
                mock.patch.object(card_tools, "exclusive_check_lock") as lock:
            root = Path(directory)
            with self.assertRaisesRegex(ValueError, "exact declared"):
                card_tools.test_job(root, job, ["package::ungranted"])
            claim.assert_not_called()
            run.assert_not_called()
            card_tools.test_job(root, job, ["package::second"])
            lock.assert_called_once_with(root / "target/.card-agent-check.lock")
            claim.assert_called_once_with("focused_tests", 8, mock.ANY)
            run.assert_called_once_with(root, ["package::second"], {})

    def test_readonly_and_empty_evidence_are_rejected(self):
        job = implementation_job()
        job["job_kind"] = "investigation"
        with self.assertRaisesRegex(ValueError, "implementation assignment"):
            card_tools.test_job(Path("/unused"), job, [])
        job["job_kind"] = "typed-foundation"
        for key in ("compiler_tests", "roundtrip_tests", "runtime_tests"):
            job["evidence"][key] = []
        with self.assertRaisesRegex(ValueError, "nonempty"):
            card_tools.test_job(Path("/unused"), job, [])
