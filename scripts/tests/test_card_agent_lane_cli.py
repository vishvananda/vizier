"""Exercise the CLI wiring without launching a worker or changing a queue."""

import importlib
import json
from pathlib import Path
import unittest
from unittest import mock

cli = importlib.import_module("card-agent-lanes")
canary = importlib.import_module("card_agent_canary")


class LaneCliTests(unittest.TestCase):
    def test_terminal_budget_status_exits_normally_and_releases_owned_pool(self):
        args = ["card-agent-lanes.py", "run", "queue.sqlite", "--authority", "parent",
                "--repo", "/executor", "--state-dir", "state", "--slot-root", "slots",
                "--ledger", "ledger", "--publish"]
        retained = {"initial_base": "a" * 40,
                    "config_json": json.dumps({"workflow_commit": "b" * 40})}
        for status in ("target-complete", "cohort-budget-exhausted"):
            with self.subTest(status=status):
                runner = mock.Mock()
                runner.tick.return_value = {"status": status}
                with (mock.patch("sys.argv", args), mock.patch.object(cli.store, "connect"),
                      mock.patch.object(cli.lanes, "_parent", return_value=retained),
                      mock.patch.object(canary, "canary_lock"),
                      mock.patch.object(canary, "require_execution_checkout"),
                      mock.patch.object(cli, "process_pool"), mock.patch.object(cli, "FailurePause") as failure,
                      mock.patch.object(cli.time, "sleep") as sleep, mock.patch("builtins.print"),
                      mock.patch.object(cli, "Parent", return_value=runner)):
                    self.assertEqual(cli.main(), 0)
                runner.tick.assert_called_once()
                runner.close_claims.assert_called_once()
                runner.release_stopped.assert_called_once()
                failure.return_value.capture.assert_not_called()
                sleep.assert_not_called()

    def test_run_checks_exact_local_executor_before_starting_parent(self):
        args = ["card-agent-lanes.py", "run", "queue.sqlite", "--authority", "parent",
                "--repo", "/executor", "--state-dir", "state", "--slot-root", "slots",
                "--ledger", "ledger"]
        retained = {"initial_base": "a" * 40,
                    "config_json": json.dumps({"workflow_commit": "b" * 40})}
        runner = mock.Mock()
        runner.tick.side_effect = KeyboardInterrupt
        with (mock.patch("sys.argv", args), mock.patch.object(cli.store, "connect"),
              mock.patch.object(cli.lanes, "_parent", return_value=retained),
              mock.patch.object(canary, "canary_lock"),
              mock.patch.object(canary, "require_execution_checkout", autospec=True) as check,
              mock.patch.object(cli, "process_pool"),
              mock.patch.object(cli, "Parent", return_value=runner) as parent):
            with self.assertRaises(KeyboardInterrupt):
                cli.main()
        check.assert_called_once_with(Path("/executor"), "a" * 40,
                                      allow_external=False, workflow_commit="b" * 40)
        parent.assert_called_once()
        self.assertEqual(parent.call_args.args[:6], (
            Path("queue.sqlite").resolve(), "parent", Path("/executor"),
            Path("state").resolve(), Path("slots").resolve(), Path("ledger").resolve()))
        runner.close_claims.assert_called_once()
        runner.release_stopped.assert_called_once()


if __name__ == "__main__":
    unittest.main()
