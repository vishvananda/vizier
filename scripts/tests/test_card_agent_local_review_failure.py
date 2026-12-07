"""Invalid review output parks its job without retiring a local listener."""

import json
from pathlib import Path
import subprocess
import tempfile
import unittest
from unittest import mock

from test_card_agent_astra import module, review_job
from card_agent_review import digest

worker = module("local_review_failure_tests", "card-agent-local-worker.py")


class LocalReviewFailureTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.job = review_job()
        self.failure = {"contract": "card-review-failure-v1", "kind": "invalid-result",
                        "job_digest": digest(self.job), "reason": "contract_spec exceeds 4000 characters"}

    def test_only_exact_review_failure_marker_is_recoverable(self):
        path = self.root / "failure.json"
        for marker, code, job in (
            (None, 3, self.job), ([], 3, self.job), ({}, 3, self.job),
            ({**self.failure, "job_digest": "stale"}, 3, self.job),
            (self.failure, 2, self.job),
            (self.failure, 3, {**self.job, "job_kind": "typed-foundation"}),
        ):
            if marker is not None:
                path.write_text(json.dumps(marker))
            self.assertNotIsInstance(worker.executor_failure(self.root, job, code), worker.RejectedReview)
        path.write_text(json.dumps(self.failure))
        self.assertIsInstance(worker.executor_failure(self.root, self.job, 3), worker.RejectedReview)

    def execute(self, acknowledge=True):
        bridge = mock.Mock(ssh="ralph", checkout=Path("/remote/executor"))
        def request(operation, **fields):
            if operation == "fail":
                if not acknowledge:
                    raise subprocess.CalledProcessError(2, ["ssh"])
                return {"status": "failed"}
            return {}
        bridge.request.side_effect = request
        outputs = self.root / "attempt-1/review"
        def start(*args, **kwargs):
            outputs.mkdir()
            (outputs / "failure.json").write_text(json.dumps(self.failure))
            (outputs / "executor.log").write_text("retained invalid output")
            return mock.Mock(returncode=3, poll=mock.Mock(return_value=3))
        with mock.patch.object(worker.subprocess, "run"), \
                mock.patch.object(worker.subprocess, "Popen", side_effect=start), \
                mock.patch.object(worker, "collect", return_value=None):
            result = worker.execute(bridge, {"job": self.job, "attempt_id": "attempt-1"}, "mac-1", self.root)
        return result, bridge

    def test_acknowledged_terminal_failure_returns_to_the_listener_loop(self):
        result, bridge = self.execute()
        self.assertEqual(result["status"], "failed")
        self.assertEqual(result["job_id"], self.job["job_id"])
        self.assertIn("4000", result["reason"])
        failures = [call for call in bridge.request.call_args_list if call.args == ("fail",)]
        self.assertEqual(len(failures), 1)
        self.assertEqual(failures[0].kwargs["attempt_id"], "attempt-1")
        self.assertNotIn("finish", [call.args[0] for call in bridge.request.call_args_list])
        bridge.upload.assert_called_once()

    def test_missing_coordinator_acknowledgement_still_stops_the_listener(self):
        with self.assertRaises(worker.RejectedReview):
            self.execute(acknowledge=False)


if __name__ == "__main__":
    unittest.main()
