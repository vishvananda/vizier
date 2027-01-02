import subprocess
import sys
import time
import unittest

from mtg_compliance.cpu_time import (
    PROCESS_CPU,
    WALL,
    ProcessCpuTimer,
    RusagePopen,
    budget_timing,
    parse_linux_stat_cpu_seconds,
    process_cpu_seconds,
)


# Burn about 100 ms of CPU, then sleep 200 ms: work the budget should see,
# then waiting it should not.
BURN_THEN_SLEEP = (
    "import time\n"
    "started = time.process_time()\n"
    "while time.process_time() - started < 0.1:\n"
    "    pass\n"
    "time.sleep(0.2)\n"
)


# The same, but only after a line on the standard input.
WAIT_THEN_BURN = "import sys\nsys.stdin.readline()\n" + BURN_THEN_SLEEP


class CpuTimeTests(unittest.TestCase):
    def test_reaped_child_reports_its_own_cpu_and_not_its_sleep(self) -> None:
        wall_started = time.monotonic()
        with RusagePopen([sys.executable, "-c", BURN_THEN_SLEEP]) as child:
            self.assertIsNone(child.cpu_seconds())
            child.wait()
        wall = time.monotonic() - wall_started
        cpu = child.cpu_seconds()
        self.assertIsNotNone(cpu)
        self.assertGreaterEqual(cpu, 0.1)
        self.assertLess(cpu, wall, "the sleep is wall time only")

    def test_live_process_clock_counts_a_running_child_and_not_its_sleep(self) -> None:
        wall_started = time.monotonic()
        command = [sys.executable, "-c", WAIT_THEN_BURN]
        with subprocess.Popen(command, stdin=subprocess.PIPE) as child:
            # The clock is readable once the child is past exec.
            deadline = time.monotonic() + 2
            while process_cpu_seconds(child.pid) is None and time.monotonic() < deadline:
                time.sleep(0.002)
            timer = ProcessCpuTimer(child.pid)
            self.assertIsNotNone(timer.started, "this platform must expose a live process clock")
            # The burn starts after the first reading, however late that was.
            child.stdin.write(b"\n")
            child.stdin.flush()
            last = None
            while child.poll() is None:
                sample = timer.elapsed()
                if sample is not None:
                    last = sample
                time.sleep(0.01)
            wall = time.monotonic() - wall_started
            # A reaped process has no clock left to read.
            self.assertIsNone(process_cpu_seconds(child.pid))
        self.assertIsNotNone(last)
        self.assertGreaterEqual(last, 0.1, "the burn is the child's CPU")
        self.assertLess(last, wall - 0.15, "the sleep is wall time only")

    def test_linux_stat_fields_are_counted_after_the_command_name(self) -> None:
        # The command name may hold spaces and parentheses.
        line = (
            b"4242 (vizier (compliance) adapter) S 1 4242 4242 0 -1 4194560 "
            b"1234 0 0 0 250 50 0 0 20 0 1 0 99999 1000000 500 18446744073709551615"
        )
        self.assertEqual(parse_linux_stat_cpu_seconds(line, 100), 3.0)
        self.assertIsNone(parse_linux_stat_cpu_seconds(b"4242 (short) S 1", 100))
        self.assertIsNone(parse_linux_stat_cpu_seconds(line, 0))

    def test_budget_falls_back_to_wall_and_says_so(self) -> None:
        self.assertEqual(budget_timing(2.269, 0.411), (0.411, PROCESS_CPU))
        self.assertEqual(budget_timing(2.269, None), (2.269, WALL))


if __name__ == "__main__":
    unittest.main()
