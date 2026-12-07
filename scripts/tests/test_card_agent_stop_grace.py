"""A stopped runner gets long enough to retain the draft it is writing.

A wrapper deadline SIGKILLed the card runner two seconds after SIGTERM. The
runner retains its unverified draft on the way out and that checkpoint is
megabytes of worktree diff, so the kill landed mid-write and discarded the whole
attempt: on 2026-09-19 a packet review lost three hours whose `check` had already
passed on all fifteen cases, and resume had to fall back to the draft that
attempt started from. The grace is an upper bound, so a prompt exit is unchanged.
"""

from pathlib import Path
import subprocess
import sys
import time
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_process as process
import card_agent_optimistic_execution as execution


class StopGraceTests(unittest.TestCase):
    def child(self, timeout=True):
        child = Mock(pid=4242)
        child.__enter__ = Mock(return_value=child)
        child.__exit__ = Mock(return_value=False)
        if timeout:
            child.communicate.side_effect = subprocess.TimeoutExpired(["runner"], 10)
        else:
            child.communicate.return_value = (b"", b"")
        child.poll.return_value = None
        child.returncode = 0
        return child

    def run_bounded(self, child, **kwargs):
        with patch.object(process.subprocess, "Popen", return_value=child), \
                patch.object(process, "stop_group") as stop:
            try:
                process.bounded_run(["runner"], timeout=10, **kwargs)
            except process.OperationalFailure:
                pass
        return stop

    def test_deadline_passes_the_requested_grace_to_the_stop(self):
        stop = self.run_bounded(self.child(), stop_grace_seconds=120)
        self.assertTrue(stop.called)
        for call in stop.call_args_list:
            self.assertEqual(call.kwargs.get("grace_seconds"), 120)

    def test_default_keeps_the_existing_stop_behaviour(self):
        stop = self.run_bounded(self.child())
        self.assertTrue(stop.called)
        for call in stop.call_args_list:
            self.assertNotIn("grace_seconds", call.kwargs)

    def test_supervisor_termination_uses_the_same_grace(self):
        child = self.child(timeout=False)

        def terminate(*_args, **_kwargs):
            # Stand in for the SIGTERM the wrapper's own supervisor delivers.
            process.signal.getsignal(process.signal.SIGTERM)(process.signal.SIGTERM, None)

        child.communicate.side_effect = terminate
        stop = self.run_bounded(child, stop_grace_seconds=120)
        self.assertTrue(stop.called)
        for call in stop.call_args_list:
            self.assertEqual(call.kwargs.get("grace_seconds"), 120)

    def test_every_runner_launch_asks_for_the_draft_grace(self):
        source = Path(execution.__file__).read_text()
        # The editor, the model packet review and the foundation packet's no-model review.
        self.assertEqual(source.count("card-agent-runner.py"), 3)
        self.assertEqual(source.count("stop_grace_seconds=RUNNER_STOP_GRACE_SECONDS"), 3)
        self.assertGreaterEqual(execution.RUNNER_STOP_GRACE_SECONDS, 60)

    def test_a_prompt_exit_is_not_waited_on(self):
        # The grace bounds the wait; it never adds one for a group that is gone.
        child = Mock(pid=7, returncode=0)
        child.poll.return_value = 0
        with patch.object(process, "descendant_groups", return_value={7}), \
                patch.object(process, "signal_group", return_value=False) as signalled, \
                patch.object(process, "inspect_group", return_value={"pgid": 7, "stopped": True}):
            started = time.monotonic()
            process.stop_group(child, grace_seconds=120)
            self.assertLess(time.monotonic() - started, 5)
        self.assertTrue(signalled.called)


if __name__ == "__main__":
    unittest.main()
