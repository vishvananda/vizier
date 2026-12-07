"""An integration patch must finish deterministic evidence before review."""

from contextlib import nullcontext
from pathlib import Path
import subprocess
import sys
import types
import unittest
from unittest import mock

from card_agent_reconciliation_validation import refresh
from card_agent_reconciliation_patch_contract import POLICY


class ReconciliationValidationTests(unittest.TestCase):
    def run_refresh(self, fail=None, *, policy_repo=None, resume_validation=False):
        api = mock.Mock(ROOT=Path("/workflow"))
        api.build_step.return_value = nullcontext()
        contexts = [{"candidate": {"id": "first"}}, {"candidate": {"id": "second"}}]
        checkpoint = {"publication_base": "observed-main", "primary_tree": "primary", "alternate_tree": "alternate"}
        tests = ["vizier-magic::tests::original", "vizier-magic::tests::expansion"]
        prepared = {"checkpoint": checkpoint, "ticket": {"policy": POLICY, "required_tests": tests}}
        prepared["resume_validation"] = resume_validation
        stage = {"stage": "reconciliation-patch", "status": "passed", "ticket_digest": "receipt"}
        patcher = types.SimpleNamespace(apply_patch=mock.Mock(return_value=stage))
        seen, stages, reviews = [], [], []
        worktree_path = policy_repo.repo if policy_repo else Path("/tree")
        if resume_validation:
            stages.append(stage)

        def commit(worktree, message):
            self.assertEqual(worktree, policy_repo.repo)
            if policy_repo.git("status", "--porcelain"):
                policy_repo.git("add", ".")
                policy_repo.git("commit", "-qm", message)

        if policy_repo:
            api.commit_changes.side_effect = commit

        def execute(database, build, retained, runner, command, worktree, log, label):
            seen.append(label)
            if label == fail:
                raise subprocess.CalledProcessError(1, ("check",))
            if policy_repo and label == "reconciliation-required-test-inventory":
                (worktree / "generated-inventory.json").write_text("{\"test_count\": 1879}\n")
            if policy_repo and label == "reconciliation-test-budget-policy":
                import card_agent_test_budget as budget
                self.assertEqual(budget.apply(worktree)["status"], "already-applied")
            retained.append({"stage": label, "status": "passed"})

        api.run_recorded_stage.side_effect = execute
        with mock.patch.dict(sys.modules, {"card_agent_reconciliation_patch": patcher}):
            args = (api, Path("/db"), {"id": "epoch"}, contexts, worktree_path, Path("/state"),
                    "build", prepared, None, stages, reviews, mock.Mock(), mock.Mock())
            if fail:
                with self.assertRaises(subprocess.CalledProcessError):
                    refresh(*args)
            else:
                refresh(*args)
        if resume_validation:
            patcher.apply_patch.assert_not_called()
        else:
            patcher.apply_patch.assert_called_once_with(Path("/db"), "epoch", "build", worktree_path)
        self.assertEqual(stages[0], stage)
        required_command = api.run_recorded_stage.call_args_list[0].args[4]
        self.assertEqual(required_command, (sys.executable, "/workflow/scripts/card_agent_evidence.py",
                                           "--repo", str(worktree_path), *tests))
        return api, seen

    def test_all_evidence_precedes_checkpoint_and_review(self):
        api, seen = self.run_refresh()
        self.assertEqual(seen, ["reconciliation-" + label for label in (
            "required-tests", "focused:first", "focused:second", "consolidation",
            "publication", "test-inventory", "required-test-inventory", "test-budget-policy", "characterization")])
        for call in api.focused_command.call_args_list:
            self.assertEqual(call.args[2], "observed-main")
        command = api.characterization_command.call_args
        self.assertEqual(command.args, (Path("/tree"), Path("/state/reconciliation-characterization"), "observed-main"))
        self.assertEqual(command.kwargs["database"], Path("/db"))
        self.assertEqual(command.kwargs["epoch_id"], "epoch")
        self.assertEqual([item["candidate"]["id"] for item in command.kwargs["contexts"]], ["first", "second"])
        proof = api.checkpoints.retain.call_args.args[-1]
        self.assertEqual(proof["publication_base"], "observed-main")
        self.assertEqual(proof["rebase_count"], 1)
        self.assertTrue(all(item["status"] == "passed" for item in proof["stages"]))

    def test_failed_required_evidence_stops_before_other_checks(self):
        api, seen = self.run_refresh("reconciliation-required-tests")
        self.assertEqual(seen, ["reconciliation-required-tests"])
        api.checkpoints.retain.assert_not_called()
        api.commit_changes.assert_not_called()

    def test_generated_inventory_is_committed_before_real_budget_check(self):
        import card_agent_test_budget as budget
        from test_card_agent_test_budget import TestBudgetMigrationTests

        fixture = TestBudgetMigrationTests()
        fixture.setUp()
        self.addCleanup(fixture.doCleanups)
        budget.apply(fixture.repo)
        for resumed in (False, True):
            with self.subTest(resume_validation=resumed):
                path = fixture.repo / "generated-inventory.json"
                if path.exists():
                    path.unlink()
                    fixture.git("commit", "-qam", "Restore pre-validation fixture")
                api, seen = self.run_refresh(policy_repo=fixture, resume_validation=resumed)
                self.assertEqual(fixture.git("status", "--porcelain"), "")
                self.assertEqual(fixture.git("show", "HEAD:generated-inventory.json"), '{"test_count": 1879}')
                self.assertIn("reconciliation-characterization", seen)
                api.checkpoints.retain.assert_called_once()
