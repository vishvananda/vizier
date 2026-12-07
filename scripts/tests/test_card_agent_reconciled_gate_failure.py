"""A resumed publication failure cannot be isolated on the old engine base."""

from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

import test_card_agent_epoch_build as fixtures

builder = fixtures.builder


class ReconciledGateFailureTests(unittest.TestCase):
    setUp = fixtures.CardAgentEpochBuildTests.setUp

    def test_restored_reconciliation_retains_failure_without_old_base_bisection(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            repo, base = fixtures.create_repo(root / "repo")
            database = root / "queue.sqlite"
            candidates = [fixtures.seed_candidate(database, root, repo, base,
                fixtures.job(code, name, oracle, f"cards/{name}.txt"))
                for code, name, oracle in (("DRK", "a", fixtures.ORACLES[0]), ("HML", "b", fixtures.ORACLES[1]))]
            epoch = fixtures.epoch.freeze_epoch(database, base, {"prompt": "test"}, root / "epoch.json",
                candidate_ids=candidates, max_cards=4)
            fixtures.run(("git", "checkout", "--quiet", "-B", "main", base), repo)
            (repo / "README.md").write_text("new upstream test owner\n")
            fixtures.run(("git", "commit", "--quiet", "-am", "advance main"), repo)
            new_main = fixtures.output(("git", "rev-parse", "HEAD"), repo)
            self.review_epoch.side_effect = [{"test_only": True}, builder.ReviewPending("await review"), {"test_only": True}]
            seen = []

            def runner(command, cwd, log, stage):
                seen.append(stage)
                if stage == "rebase-production-gate":
                    self.assertEqual((cwd / "README.md").read_text(), "new upstream test owner\n")
                    raise subprocess.CalledProcessError(1, command)
                return {"stage": stage, "status": "passed"}

            with mock.patch.object(builder, "materialize_snapshots"), mock.patch.object(builder, "bisect_gate_failure") as bisect:
                reports = [builder.build_epoch(database, epoch["epoch_id"], root / f"integration-{number}",
                    f"card-agent/epoch-reconciled-{number}", root / f"report-{number}.json",
                    repo=repo, current_main=new_main, stage_runner=runner) for number in range(2)]
            self.assertEqual(reports[0]["status"], "waiting-review", reports[0]["reason"])
            failure = reports[1]
            self.assertEqual(failure["status"], "failed", failure["reason"])
            self.assertEqual(failure["rebase_count"], 1)
            self.assertEqual(failure["bisect"], {"status": "reconciliation-required", "gates": 0,
                "suspects": [], "publication_base": new_main})
            self.assertEqual(failure["stages"][-1]["stage"], "rebase-production-gate")
            self.assertEqual(failure["stages"][-1]["status"], "failed")
            self.assertTrue(failure["log_sha256"])
            self.assertEqual(seen.count("production-gate"), 1)
            self.assertEqual(seen.count("rebase-production-gate"), 1)
            bisect.assert_not_called()
            self.assertFalse(any(root.glob("integration-*")))
