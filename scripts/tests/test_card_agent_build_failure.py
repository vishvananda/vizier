"""Infrastructure failures retain their cause before or after build admission."""

import contextlib
import importlib
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
builder = importlib.import_module("card-agent-epoch-build")
from card_agent_lane_runner import Parent
from card_agent_process import OperationalFailure, OPERATIONAL_EXIT


class BuildFailureTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)
        self.report = self.root / "new" / "report.json"
        self.argv = ["epoch-build", "build", str(self.root / "queue.sqlite"), "epoch-1",
                     "--worktree", str(self.root / "worktree"), "--branch", "card-agent/epoch-test",
                     "--report", str(self.report)]

    def invoke(self, **behavior):
        with mock.patch.object(sys, "argv", self.argv), mock.patch.object(
                builder, "build_epoch", **behavior), contextlib.redirect_stdout(io.StringIO()):
            return builder.main()

    def test_preflight_capacity_retains_reason_without_inventing_build(self):
        error = OperationalFailure("capacity", ("fixture",), "6.8 GiB free; 8 GiB required")
        self.assertEqual(self.invoke(side_effect=error), OPERATIONAL_EXIT)
        report = json.loads(self.report.read_text())
        self.assertEqual(report["epoch_id"], "epoch-1")
        self.assertEqual(report["reason"], str(error))
        self.assertEqual(report["contract"], "card-agent-build-preflight-failure-v1")
        self.assertNotIn("build_id", report)
        self.assertFalse((self.root / "queue.sqlite").exists())

    def test_existing_report_is_never_overwritten(self):
        self.report.parent.mkdir()
        self.report.write_bytes(b"retained evidence\n")
        self.assertEqual(self.invoke(side_effect=OperationalFailure("child", (), "cleanup failed")),
                         OPERATIONAL_EXIT)
        self.assertEqual(self.report.read_bytes(), b"retained evidence\n")

    def test_completed_build_outcomes_keep_operational_and_semantic_distinct(self):
        for report, expected in [
            ({"status": "ready", "reason": ""}, 0),
            ({"status": "waiting-review", "reason": "review pending"}, 2),
            ({"status": "failed", "reason": "review requested repair"}, 2),
            ({"status": "failed", "reason": "operational:timeout: gate deadline exceeded"}, OPERATIONAL_EXIT),
        ]:
            with self.subTest(report=report):
                self.assertEqual(self.invoke(return_value=report), expected)

    def test_retention_disk_error_does_not_mask_operational_exit(self):
        with mock.patch.object(Path, "mkdir", side_effect=OSError("disk full")), contextlib.redirect_stderr(io.StringIO()):
            self.assertEqual(self.invoke(side_effect=OperationalFailure("capacity", (), "disk full")), OPERATIONAL_EXIT)

    def test_parent_preserves_report_cause(self):
        self.report.parent.mkdir()
        self.report.write_text(json.dumps({"reason": "operational:capacity: 6.8 GiB free"}))
        parent = Parent.__new__(Parent)
        parent.editors, parent.validators = {}, {}
        parent.tasks = {"task": {"child": mock.Mock(poll=lambda: OPERATIONAL_EXIT, args=("build",)),
                                 "report": self.report}}
        with self.assertRaisesRegex(OperationalFailure, "operational:capacity: 6.8 GiB free"):
            parent.poll_children()
        self.assertFalse(parent.tasks)

    def test_missing_or_invalid_report_still_fences_operational_failure(self):
        self.report.parent.mkdir()
        for content in (None, "invalid json", "[]", "{}"):
            with self.subTest(content=content):
                if content is not None:
                    self.report.write_text(content)
                parent = Parent.__new__(Parent)
                parent.editors, parent.validators = {}, {}
                parent.tasks = {"task": {"child": mock.Mock(poll=lambda: OPERATIONAL_EXIT, args=("build",)),
                                         "report": self.report}}
                with self.assertRaisesRegex(OperationalFailure, "shared build infrastructure failed"):
                    parent.poll_children()


if __name__ == "__main__":
    unittest.main()
