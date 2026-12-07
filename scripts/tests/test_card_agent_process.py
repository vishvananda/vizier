"""Deadline diagnostics must not hide denied cleanup or claim quiescence."""

import errno
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import threading
import time
import unittest
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_process as process


class ProcessTests(unittest.TestCase):
    def child(self):
        child = Mock(pid=12345)
        child.__enter__ = Mock(return_value=child)
        child.__exit__ = Mock(return_value=False)
        child.communicate.side_effect = subprocess.TimeoutExpired(["model"], 900)
        child.poll.return_value = None
        return child

    def test_deadline_retains_denied_signal_without_retrying_cleanup(self):
        child = self.child()
        denied = PermissionError(errno.EPERM, "Operation not permitted")
        with patch.object(process.subprocess, "Popen", return_value=child), \
                patch.object(process, "descendant_groups", return_value={child.pid}), \
                patch.object(process.sys, "platform", "darwin"), \
                patch.object(process.os, "killpg", side_effect=denied) as kill, \
                patch.object(process.subprocess, "run", return_value=Mock(stdout="12345 S\n")):
            with self.assertRaises(process.OperationalFailure) as caught:
                process.bounded_run(["model"], timeout=900)
        failure = caught.exception
        self.assertEqual(failure.kind, "timeout")
        self.assertEqual(failure.returncode, process.OPERATIONAL_EXIT)
        self.assertIn("deadline exceeded after 900s", str(failure))
        self.assertIn("process-group cleanup failed (PermissionError)", str(failure))
        self.assertIn("killpg(pgid=12345, signal=15) denied; quiescence unverified", str(failure))
        self.assertIsInstance(failure.__cause__, PermissionError)
        self.assertIs(failure.__cause__.__cause__, denied)
        self.assertIsInstance(denied.__context__, subprocess.TimeoutExpired)
        kill.assert_called_once_with(child.pid, signal.SIGTERM)
        child.communicate.assert_called_once_with(timeout=900)
        child.wait.assert_not_called()

    def test_deadline_retains_other_cleanup_failure(self):
        child = self.child()
        error = subprocess.CalledProcessError(2, ["ps"])
        with patch.object(process.subprocess, "Popen", return_value=child), \
                patch.object(process, "stop_group", side_effect=error) as stop:
            with self.assertRaises(process.OperationalFailure) as caught:
                process.bounded_run(["model"], timeout=900)
        self.assertEqual(caught.exception.kind, "timeout")
        self.assertIs(caught.exception.__cause__, error)
        self.assertIn("cleanup failed (CalledProcessError)", str(caught.exception))
        stop.assert_called_once_with(child)

    def test_successful_cleanup_keeps_timeout_and_captured_output(self):
        child = self.child()
        expired = subprocess.TimeoutExpired(["model"], 900)
        child.communicate.side_effect = [expired, ("output", "error")]
        child.poll.return_value = -15
        with patch.object(process.subprocess, "Popen", return_value=child), \
                patch.object(process, "stop_group") as stop:
            with self.assertRaises(process.OperationalFailure) as caught:
                process.bounded_run(["model"], timeout=900)
        self.assertEqual(caught.exception.kind, "timeout")
        self.assertIs(caught.exception.__cause__, expired)
        self.assertEqual((caught.exception.stdout, caught.exception.stderr), ("output", "error"))
        self.assertNotIn("cleanup failed", str(caught.exception))
        stop.assert_called_once_with(child)

    def test_darwin_denied_signal_requires_no_live_group(self):
        for listing, expected in (("12345 Z\n999 S\n", False), ("12345 S\n", None)):
            with self.subTest(listing=listing), \
                    patch.object(process.sys, "platform", "darwin"), \
                    patch.object(process.os, "killpg", side_effect=PermissionError(errno.EPERM, "denied")), \
                    patch.object(process.subprocess, "run", return_value=Mock(stdout=listing)):
                if expected is False:
                    self.assertFalse(process.signal_group(12345, signal.SIGKILL))
                else:
                    with self.assertRaisesRegex(PermissionError, "signal=9.*quiescence unverified"):
                        process.signal_group(12345, signal.SIGKILL)

    def test_failed_group_inspection_retains_denied_signal(self):
        inspection = subprocess.CalledProcessError(2, ["ps"])
        with patch.object(process.sys, "platform", "darwin"), \
                patch.object(process.os, "killpg", side_effect=PermissionError(errno.EPERM, "denied")), \
                patch.object(process.subprocess, "run", side_effect=inspection):
            with self.assertRaisesRegex(PermissionError, "pgid=12345, signal=9.*group inspection failed") as caught:
                process.signal_group(12345, signal.SIGKILL)
        self.assertIs(caught.exception.__cause__, inspection)

    def test_real_deadline_is_still_an_operational_failure(self):
        with self.assertRaises(process.OperationalFailure) as caught:
            process.bounded_run([sys.executable, "-c", "import time; time.sleep(60)"], timeout=0.02)
        self.assertEqual(caught.exception.kind, "timeout")
        self.assertIsInstance(caught.exception.__cause__, subprocess.TimeoutExpired)

    def test_descendant_census_never_claims_an_unrelated_shared_group(self):
        listing = '100 1 100 S\n101 100 101 S\n102 101 101 S\n103 102 900 S\n900 1 900 S\n'
        with patch.object(process.subprocess, 'run', return_value=Mock(stdout=listing)):
            self.assertEqual(process.descendant_groups(100), {100, 101})
        with patch.object(process.subprocess, 'run', return_value=Mock(stdout='incomplete')):
            with self.assertRaisesRegex(OSError, 'malformed process census'):
                process.descendant_groups(100)

    def test_supervisor_termination_gives_nested_runner_time_to_stop(self):
        self.addCleanup(process.clear_stop_request)
        child = self.child()
        handlers = {}
        def install(signum, handler):
            handlers[signum] = handler
        def communicate(**kwargs):
            handlers[signal.SIGTERM](signal.SIGTERM, None)
        child.communicate.side_effect = communicate
        child.poll.return_value = -15
        with patch.object(process.subprocess, 'Popen', return_value=child), \
                patch.object(process.signal, 'signal', side_effect=install), \
                patch.object(process, 'stop_group') as stop:
            with self.assertRaises(process.OperationalFailure) as caught:
                process.bounded_run(['runner'], timeout=900)
        self.assertEqual(caught.exception.kind, 'interrupted')
        stop.assert_called_once_with(child)
        # A runner that does not handle stop signals remembers nothing and keeps running its cleanup.
        self.assertIsNone(process.stop_requested())

    def test_process_listing_retries_a_census_the_stop_sweep_killed(self):
        killed = subprocess.CalledProcessError(-15, ['ps'])
        with patch.object(process.subprocess, 'run', side_effect=[killed, Mock(stdout='1 S\n')]) as run, \
                patch.object(process.time, 'sleep'):
            self.assertEqual(process.process_listing('pgid=,stat='), '1 S\n')
        self.assertEqual(run.call_count, 2)
        with patch.object(process.subprocess, 'run', side_effect=subprocess.CalledProcessError(1, ['ps'])):
            with self.assertRaises(subprocess.CalledProcessError):
                process.process_listing('pgid=,stat=')
        with patch.object(process.subprocess, 'run', side_effect=killed), patch.object(process.time, 'sleep'):
            with self.assertRaises(subprocess.CalledProcessError):
                process.process_listing('pgid=,stat=')

    def test_stop_signal_stops_owned_groups_on_every_thread_and_unwinds_once(self):
        """Drive the worker's stop path: SIGTERM during a command on the main thread."""
        sleeper = [sys.executable, '-c', 'import time; time.sleep(30)']
        pids, results = [], []
        def helper():
            with process.observe_groups() as observations:
                results.append(process.bounded_run(sleeper, timeout=60))
            pids.append(observations[0]['pgid'])
        with process.stop_signals() as stopping:
            self.assertIsNone(stopping())
            thread = threading.Thread(target=helper)
            thread.start()
            deadline = time.monotonic() + 5
            while not process._LIVE and time.monotonic() < deadline:
                time.sleep(0.02)
            threading.Timer(0.3, os.kill, (os.getpid(), signal.SIGTERM)).start()
            with process.observe_groups() as observations:
                with self.assertRaises(process.OperationalFailure) as caught:
                    process.bounded_run(sleeper, timeout=60)
            thread.join(timeout=10)
            self.assertFalse(thread.is_alive())
            self.assertEqual(caught.exception.kind, 'interrupted')
            self.assertEqual(stopping()['signal'], 'SIGTERM')
            self.assertTrue(observations[0]['stopped'])
            self.assertEqual(len(results), 1)
            self.assertLess(results[0].returncode, 0)
            self.assertTrue(process.inspect_group(pids[0])['stopped'])
            # A second signal changes nothing and does not unwind a finalization.
            os.kill(os.getpid(), signal.SIGTERM)
            with process.defer_stop():
                os.kill(os.getpid(), signal.SIGINT)
            self.assertEqual(stopping()['signal'], 'SIGTERM')
        self.assertIsNone(process.stop_requested())
        self.assertEqual(process._LIVE, {})

    def test_stop_signal_between_commands_unwinds_the_main_thread(self):
        before = signal.getsignal(signal.SIGINT)  # ignored under nohup, the default in a terminal
        with process.stop_signals() as stopping:
            with self.assertRaises(process.OperationalFailure) as caught:
                os.kill(os.getpid(), signal.SIGINT)
                time.sleep(1)
            self.assertEqual(caught.exception.kind, 'interrupted')
            self.assertEqual(stopping()['signal'], 'SIGINT')
            with process.defer_stop():
                process.clear_stop_request()
                os.kill(os.getpid(), signal.SIGTERM)
                time.sleep(0.05)
            self.assertEqual(stopping()['signal'], 'SIGTERM')
        self.assertEqual(signal.getsignal(signal.SIGINT), before)

    def test_git_uses_bounded_runner_and_strips_text(self):
        result = Mock(stdout="abc123\n")
        with patch.object(process, "bounded_run", return_value=result) as run:
            self.assertEqual(
                process.git("/repo", "rev-parse", "HEAD", timeout=17), "abc123"
            )
        run.assert_called_once_with(
            ("git", "rev-parse", "HEAD"),
            cwd="/repo",
            timeout=17,
            check=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            text=True,
        )

    def test_git_preserves_binary_output_and_explicit_configuration(self):
        result = Mock(stdout=b"object\n")
        with patch.object(process, "bounded_run", return_value=result) as run:
            self.assertEqual(
                process.git(
                    "/repo",
                    "cat-file",
                    "blob",
                    text=False,
                    strip=False,
                    config=("protocol.ext.allow=never",),
                ),
                b"object\n",
            )
        self.assertEqual(
            run.call_args.args[0],
            ("git", "-c", "protocol.ext.allow=never", "cat-file", "blob"),
        )

    def test_flock_supports_nonblocking_and_timed_waits(self):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory) / "state" / "worker.lock"
            with process.flock(path, blocking=False):
                with self.assertRaises(BlockingIOError):
                    with process.flock(path, blocking=False):
                        pass
                started = process.time.monotonic()
                with self.assertRaises(BlockingIOError):
                    with process.flock(path, timeout=0.02, poll_seconds=0.005):
                        pass
                self.assertGreaterEqual(process.time.monotonic() - started, 0.015)
            with process.flock(path, blocking=False) as handle:
                self.assertFalse(handle.closed)


if __name__ == "__main__":
    unittest.main()
