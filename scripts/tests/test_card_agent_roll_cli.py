from contextlib import redirect_stdout
import importlib.util
import io
from pathlib import Path
import sys
from types import SimpleNamespace
import unittest
from unittest import mock

SCRIPTS = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(SCRIPTS))
SPEC = importlib.util.spec_from_file_location("card_agent_roll_cli_test", SCRIPTS / "card-agent-roll.py")
roll = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(roll)


class RollingCliTests(unittest.TestCase):
    def test_exact_failed_build_retry_is_forwarded_without_changing_chain(self):
        for retry in ([], ["--retry-failed-build", "epoch-0004:build-1", "--retry-reason", "Fix candidate census deferral"]):
            with self.subTest(retry=retry):
                canary = SimpleNamespace(run_canary=mock.Mock(return_value={"status": "ready-for-publication"}),
                                         DEFAULT_REVIEW_SETS=["DRK", "FEM"])
                spec = SimpleNamespace(name="rolling_cli_canary_fixture", loader=SimpleNamespace(exec_module=lambda module: None))
                args = ["card-agent-roll.py", "/queue.sqlite", "--review-id", "same-review", "--base-commit", "a" * 40,
                        "--workflow-commit", "b" * 40, "--state-dir", "/state", "--slot-root", "/slots",
                        "--report", "/new-report", "--ledger-dir", "/same-ledger", "--batches", "24", *retry]
                with mock.patch.object(sys, "argv", args), \
                        mock.patch.object(roll.importlib.util, "spec_from_file_location", return_value=spec), \
                        mock.patch.object(roll.importlib.util, "module_from_spec", return_value=canary), \
                        redirect_stdout(io.StringIO()):
                    self.assertEqual(roll.main(), 0)
                call = canary.run_canary.call_args
                self.assertEqual(call.args[:3], (Path("/queue.sqlite"), "same-review", "a" * 40))
                self.assertEqual(call.kwargs["workflow_commit"], "b" * 40)
                self.assertEqual(call.kwargs["target_epochs"], 24)
                self.assertEqual(call.kwargs["rolling_publication"]["expected_main"], "a" * 40)
                self.assertEqual(call.kwargs["rolling_publication"]["ledger_dir"], "/same-ledger")
                self.assertEqual(call.kwargs["retry_failed_build"], "epoch-0004:build-1" if retry else None)
                self.assertEqual(call.kwargs["retry_reason"], "Fix candidate census deferral" if retry else None)


if __name__ == "__main__":
    unittest.main()
