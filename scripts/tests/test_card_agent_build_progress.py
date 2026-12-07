from contextlib import closing
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_store as store
from card_agent_build_progress import step
from card_agent_dashboard_read import read


class BuildProgressTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.database = Path(directory.name) / "queue.sqlite"
        with closing(store.connect(self.database)) as db:
            store.create_schema(db)

    def test_start_is_visible_before_work_and_finish_keeps_identity(self):
        with step(self.database, "epoch:build", "production-gate"):
            events = read(self.database)["tables"]["events"]
            self.assertEqual(len(events), 1)
            self.assertEqual(events[0]["event_type"], "epoch-build-step-started")
            self.assertEqual(events[0]["build_step"]["step"], "production-gate")
        events = read(self.database)["tables"]["events"]
        self.assertEqual(events[1]["event_type"], "epoch-build-step-finished")
        self.assertEqual(events[1]["build_step"]["step_id"], events[0]["build_step"]["step_id"])
        self.assertEqual(events[1]["build_step"]["status"], "completed")
        # Progress must not manufacture a passed stage or change gate evidence.
        self.assertEqual(read(self.database)["tables"]["epoch_build_stages"], [])

    def test_interruption_does_not_leave_step_running_or_expose_error(self):
        with self.assertRaisesRegex(ValueError, "private error"):
            with step(self.database, "epoch:build", "semantic-review", mode="review"):
                raise ValueError("private error")
        events = read(self.database)["tables"]["events"]
        self.assertEqual(events[-1]["build_step"]["status"], "interrupted")
        self.assertEqual(events[-1]["build_step"]["mode"], "review")
        self.assertNotIn("private error", str(events))

    def test_export_only_includes_safe_progress_fields(self):
        with closing(store.connect(self.database)) as db, db:
            store.record_event(db, "epoch-build", "build", "epoch-build-step-started", {
                "step_id": "s", "step": "production-gate", "mode": "deterministic",
                "status": "running", "command": "PRIVATE COMMAND", "path": "/private/path"})
        events = read(self.database)["tables"]["events"]
        self.assertEqual(set(events[0]["build_step"]), {"step_id", "step", "mode", "status"})
        self.assertNotIn("PRIVATE COMMAND", str(events))
        self.assertNotIn("/private/path", str(events))


if __name__ == "__main__":
    unittest.main()
