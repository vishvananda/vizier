"""Correct an invalid intake plan before delivery, without another editor attempt."""

import copy
import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

from card_agent_fixtures import WORKSETS as fixtures
from test_card_agent_epoch_build import output as git
import card_agent_workset_contract as contract
import card_agent_supervisor_output as runner


class WorksetPreflightTests(unittest.TestCase):
    def setUp(self):
        self.fixture = fixtures.WorksetTests()
        self.fixture.setUp()
        self.addCleanup(self.fixture.doCleanups)
        self.plan = self.fixture.plan()
        self.repo = self.fixture.repo
        self.runtime = "crates/vizier-magic/src/game/actions.rs"
        path = self.repo / self.runtime
        path.parent.mkdir(parents=True)
        path.write_text("// existing runtime owner\n")
        git(("git", "add", "."), self.repo)
        git(("git", "commit", "-m", "Runtime owner"), self.repo)
        self.plan["base_ref"] = git(("git", "rev-parse", "HEAD"), self.repo)
        self.invalid = self.fixture.result(self.plan)
        self.invalid["assignment"]["path_grant"]["exact"].append(self.runtime)
        self.corrected = copy.deepcopy(self.invalid)
        assignment = self.corrected["assignment"]
        assignment.update(job_kind="typed-foundation", route="B", delivery_scope="engine-local")
        assignment["claims"]["semantic"] = ["tapped-entry"]
        assignment["evidence"].update(compiler_tests=["compiler::entry"], roundtrip_tests=["compiler::roundtrip"],
            runtime_tests=["vizier-magic::entry"], foundation_cases=["foundation.entry"])
        self.directory = self.fixture.root / "review-output"
        self.directory.mkdir()
        self.path = self.directory / "result.json"
        self.path.write_text(json.dumps(self.invalid))
        self.command = ["codex", "exec", "--model", "gpt-6-astra", "--sandbox", "read-only",
            "--output-last-message", str(self.path), "-"]
        for patch in (mock.patch.object(runner, "collect", return_value={"thread_id": "original-thread"}),
                      mock.patch.object(runner, "require_sandbox"),
                      mock.patch.object(runner.time, "monotonic", return_value=800)):
            patch.start()
            self.addCleanup(patch.stop)

    def validate(self):
        return runner.validate(self.plan, self.directory, self.repo, self.command, 0, 900, {}, result_contract=contract)

    def correct(self, command, **kwargs):
        Path(command[command.index("--output-last-message") + 1]).write_text(json.dumps(self.corrected))
        return subprocess.CompletedProcess(command, 0)

    def test_runtime_grant_needs_complete_foundation_plan_before_receipt(self):
        with self.assertRaisesRegex(ValueError, "runtime repairs require"):
            contract.preflight(self.invalid, self.plan, self.repo)
        with mock.patch.object(runner, "bounded_run", side_effect=self.correct) as run:
            self.assertEqual(self.validate(), self.corrected)
        self.assertEqual(run.call_args.kwargs["timeout"], 100)
        self.assertEqual(run.call_args.args[0][-3:], ["resume", "original-thread", "-"])
        retained = json.loads((self.directory / "result-correction.json").read_text())
        self.assertEqual(retained["contract"], "card-intake-plan-correction-v1")
        self.assertEqual(json.loads((self.directory / "result-invalid.json").read_text()), self.invalid)

    def test_invalid_correction_cannot_drop_original_evidence_or_retry(self):
        self.corrected["assignment"]["evidence"]["set_cases"] = []
        with mock.patch.object(runner, "bounded_run", side_effect=self.correct) as run:
            with self.assertRaises(ValueError):
                self.validate()
            with self.assertRaisesRegex(ValueError, "budget exhausted"):
                self.validate()
        run.assert_called_once()

    def test_unresolved_item_can_park_with_evidence_and_no_authorization(self):
        self.corrected = {"decision": "park", "assignment": None, "summary": "No complete runtime contract yet."}
        with mock.patch.object(runner, "bounded_run", side_effect=self.correct):
            self.assertEqual(self.validate(), self.corrected)

    def test_expired_review_does_not_launch_another_process(self):
        with mock.patch.object(runner.time, "monotonic", return_value=901), mock.patch.object(runner, "bounded_run") as run:
            with self.assertRaisesRegex(ValueError, "no original deadline"):
                self.validate()
        run.assert_not_called()
