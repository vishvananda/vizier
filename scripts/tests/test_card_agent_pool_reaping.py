"""A long-lived parent reaps completed groups without losing shutdown safety."""
import json
import io
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import card_agent_pool as pool
from card_agent_lane_runner import Parent


class PoolReapingTests(unittest.TestCase):
    def setUp(self):
        directory = tempfile.TemporaryDirectory()
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def observed(self, child):
        return os.waitid(os.P_PID, child.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)

    def reaped(self, child):
        with self.assertRaises(ChildProcessError):
            self.observed(child)

    def test_unobserved_exit_stays_owned_then_repeated_batches_are_bounded(self):
        signals = []
        original = pool.signal_group
        with mock.patch.object(pool, "signal_group", side_effect=lambda pid, sig: (signals.append((pid, sig)), original(pid, sig))[1]):
            with pool.process_pool(self.root) as start:
                for _ in range(5):
                    children = [start((sys.executable, "-c", "pass")) for _ in range(3)]
                    deadline = time.monotonic() + 5
                    while any(self.observed(child) is None for child in children):
                        self.assertLess(time.monotonic(), deadline)
                        time.sleep(.01)
                    # Kernel exit alone is not the parent's terminal observation.
                    self.assertTrue(all(child.returncode is None for child in children))
                    self.assertEqual(start.reap_finished(), 0)
                    for child in children:
                        self.assertEqual(child.poll(), 0)
                    self.assertEqual(start.reap_finished(), 3)
                    self.assertEqual(start.reap_finished(), 0)
                    for child in children:
                        self.reaped(child)
                self.assertEqual(signals, [])  # Periodic reaping never signals.
                active = start((sys.executable, "-c", "import time; time.sleep(60)"))
            self.assertTrue(signals)
            self.assertTrue(all(pid == active.pid for pid, _ in signals))
            self.assertEqual(signals[0], (active.pid, signal.SIGTERM))
            self.reaped(active)  # Shutdown still owns the genuinely live sibling.
            self.assertEqual(start.reap_finished(), 0)
            with self.assertRaisesRegex(pool.OperationalFailure, "closed"):
                start((sys.executable, "-c", "pass"))

    def test_live_descendant_retains_leader_until_normal_shutdown(self):
        descendant = "import os,time; from pathlib import Path; Path('descendant').write_text(str(os.getpid())); time.sleep(60)"
        leader = ("import subprocess,sys,time; from pathlib import Path; "
                  f"subprocess.Popen([sys.executable, '-c', {descendant!r}]); "
                  "\nwhile not Path('descendant').exists(): time.sleep(.01)\n")
        with pool.process_pool(self.root) as start:
            child = start((sys.executable, "-c", leader))
            self.assertEqual(child.wait(timeout=5), 0)
            descendant_pid = int((self.root / "descendant").read_text())
            self.assertEqual(os.getpgid(descendant_pid), child.pid)
            self.assertEqual(start.reap_finished(), 0)
            self.assertEqual(self.observed(child).si_pid, child.pid)
            self.assertIn(child.pid, pool.live_groups([child]))
        self.reaped(child)
        self.assertNotIn(child.pid, pool.live_groups([child]))

    def test_failed_census_reaps_nothing_and_retains_shutdown_ownership(self):
        with pool.process_pool(self.root) as start:
            child = start((sys.executable, "-c", "pass"))
            self.assertEqual(child.wait(timeout=5), 0)
            with mock.patch.object(pool, "live_groups", side_effect=subprocess.CalledProcessError(1, "ps")), \
                    mock.patch.object(child, "reap", wraps=child.reap) as reap:
                self.assertEqual(start.reap_finished(), 0)
                reap.assert_not_called()
                self.assertEqual(self.observed(child).si_pid, child.pid)
            self.assertEqual(start.reap_finished(), 1)
            self.reaped(child)

    def test_shutdown_census_failure_remains_fatal_and_never_reaps(self):
        process = mock.Mock(pid=123, returncode=0)
        with mock.patch.object(pool, "signal_group"), mock.patch.object(pool, "live_groups", side_effect=OSError("unavailable")), \
                self.assertRaisesRegex(OSError, "unavailable"):
            pool.stop_owned_groups([process])
        process.reap.assert_not_called()

    def test_remove_precedes_reap_so_failure_cannot_leave_a_signal_target(self):
        process = mock.Mock(pid=123, returncode=0)
        groups = [process]
        def reaped():
            self.assertEqual(groups, [])
            raise OSError("wait failure after detaching an already-quiescent group")
        process.reap.side_effect = reaped
        with mock.patch.object(pool, "live_groups", return_value=set()), self.assertRaises(OSError):
            pool.reap_observed_groups(groups)
        self.assertEqual(groups, [])

    def parent(self, start):
        # Exercise the real polling/finish_refill path; no queue behavior is
        # mocked because a successful exact report requires no DB mutation.
        parent = Parent.__new__(Parent)
        parent.start = start
        parent.editors, parent.validators, parent.tasks = {}, {}, {}
        parent.refill_waits, parent.results = {}, {}
        return parent

    def test_generation_advanced_refill_is_collected_before_its_leader_is_reaped(self):
        with pool.process_pool(self.root) as start:
            parent = self.parent(start)
            report = self.root / "refill.json"
            expected = {"status": "admitted", "lane_id": "a", "generation": 6}
            command = f"from pathlib import Path; Path({str(report)!r}).write_text({json.dumps(expected)!r})"
            child = start((sys.executable, "-c", command))
            child.wait(timeout=5)
            parent.tasks["refill"] = {"kind": "packet-refill", "lane": {"id": "a", "generation": 5},
                                      "report": report, "child": child}
            original = parent.finish_refill
            def finish(task, code):
                self.assertEqual(self.observed(child).si_pid, child.pid)
                original(task, code)
            with mock.patch.object(parent, "finish_refill", side_effect=finish):
                parent.poll_children()
            self.assertEqual(parent.results["a"], expected)
            self.assertEqual(parent.tasks, {})
            self.reaped(child)
            parent.poll_children()  # Repeated ordinary parent polls remain safe.

    def test_operational_child_failure_retains_pool_for_shutdown_cleanup(self):
        with pool.process_pool(self.root) as start:
            parent = self.parent(start)
            child = start((sys.executable, "-c", "raise SystemExit(75)"))
            child.wait(timeout=5)
            report = self.root / "failure.json"
            report.write_text(json.dumps({"reason": "retained operational cause"}))
            parent.tasks["refill"] = {"kind": "packet-refill", "lane": {"id": "a", "generation": 5},
                                      "report": report, "child": child}
            with self.assertRaisesRegex(pool.OperationalFailure, "retained operational cause"):
                parent.poll_children()
            self.assertEqual(self.observed(child).si_pid, child.pid)
        self.reaped(child)

    def test_parent_continues_after_census_error_then_reaps_next_good_poll(self):
        with pool.process_pool(self.root) as start:
            parent = self.parent(start)
            report = self.root / "refill.json"
            expected = {"status": "admitted", "lane_id": "a", "generation": 6}
            report.write_text(json.dumps(expected))
            child = start((sys.executable, "-c", "pass"))
            child.wait(timeout=5)
            parent.tasks["refill"] = {"kind": "packet-refill", "lane": {"id": "a", "generation": 5},
                                      "report": report, "child": child}
            diagnostics = io.StringIO()
            with mock.patch.object(pool, "live_groups", side_effect=OSError("transient process census")), \
                    mock.patch.object(pool.sys, "stderr", diagnostics):
                parent.poll_children()
                parent.poll_children()
            self.assertEqual(parent.results["a"], expected)
            self.assertEqual(parent.tasks, {})
            self.assertEqual(self.observed(child).si_pid, child.pid)
            self.assertEqual(len(diagnostics.getvalue().splitlines()), 1)
            self.assertEqual(json.loads(diagnostics.getvalue())["event"], "pool-reap-census-deferred")
            parent.poll_children()
            self.reaped(child)


if __name__ == "__main__":
    unittest.main()
