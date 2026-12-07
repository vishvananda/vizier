"""CPU clocks for the per-case time budgets.

The hosts that run the verification gate are shared, so a budget reads CPU
time: what the case cost, whatever else the machine was doing. Timeouts stay
on the wall clock; a slow host makes them late, which is what they are for.

A case runs in an adapter child process. A single-transport child exits when
its case ends, so its `wait4` rusage is the whole cost. A batch-transport child
serves many cases one at a time, so the driver reads that process's live CPU
clock before and after each request; the platform keeps it in `/proc` on Linux
and behind `proc_pidinfo` on macOS. Where neither exists the budget falls back
to the wall clock and says so.
"""

from __future__ import annotations

import os
import resource
import struct
import subprocess
import sys
import time

PROCESS_CPU = "process-cpu"
WALL = "wall"


def rusage_cpu_seconds(usage: resource.struct_rusage) -> float:
    """User plus system CPU seconds from a `wait4` or `getrusage` record."""
    return usage.ru_utime + usage.ru_stime


class RusagePopen(subprocess.Popen):
    """A child whose CPU cost is kept when it is reaped.

    `rusage` is the `wait4` record of the exited child, or None while it runs
    or where the interpreter reaps children some other way.
    """

    rusage: resource.struct_rusage | None = None

    def _try_wait(self, wait_flags):  # type: ignore[override]
        try:
            pid, status, usage = os.wait4(self.pid, wait_flags)
        except ChildProcessError:
            return (self.pid, 0)
        if pid == self.pid:
            self.rusage = usage
        return (pid, status)

    def cpu_seconds(self) -> float | None:
        return None if self.rusage is None else rusage_cpu_seconds(self.rusage)


def linux_process_cpu_clock_id(pid: int) -> int:
    """The clock ID `clock_getcpuclockid` returns for another process.

    Linux encodes a process CPU clock as `(~pid << 3) | CPUCLOCK_SCHED`, and
    `clock_gettime` on it reads the whole process's scheduler runtime in
    nanoseconds, which is finer than the 10 ms ticks of `/proc/<pid>/stat`.
    """
    return (~pid << 3) | 2


def _linux_process_cpu_seconds(pid: int) -> float | None:
    try:
        return time.clock_gettime(linux_process_cpu_clock_id(pid))
    except (OSError, OverflowError, ValueError):
        pass
    try:
        with open(f"/proc/{pid}/stat", "rb") as stat:
            line = stat.read()
    except OSError:
        return None
    return parse_linux_stat_cpu_seconds(line, os.sysconf("SC_CLK_TCK"))


def parse_linux_stat_cpu_seconds(line: bytes, ticks_per_second: int) -> float | None:
    """Sum the utime and stime fields of a `/proc/<pid>/stat` line.

    The command name is parenthesized and may hold spaces, so the fields are
    counted from the last closing parenthesis: state is the first, utime and
    stime are the twelfth and thirteenth.
    """
    _, _, rest = line.rpartition(b")")
    fields = rest.split()
    if len(fields) < 13 or ticks_per_second <= 0:
        return None
    try:
        return (int(fields[11]) + int(fields[12])) / ticks_per_second
    except ValueError:
        return None


_PROC_PIDTASKINFO = 4
_PROC_TASKINFO_SIZE = 96
_libproc = None


def _macos_process_cpu_seconds(pid: int) -> float | None:
    global _libproc  # noqa: PLW0603 - one lazily loaded library handle
    import ctypes

    if _libproc is None:
        try:
            _libproc = ctypes.CDLL("/usr/lib/libproc.dylib")
        except OSError:
            return None
        _libproc.proc_pidinfo.restype = ctypes.c_int
        _libproc.proc_pidinfo.argtypes = [
            ctypes.c_int,
            ctypes.c_int,
            ctypes.c_uint64,
            ctypes.c_void_p,
            ctypes.c_int,
        ]
    buffer = ctypes.create_string_buffer(_PROC_TASKINFO_SIZE)
    filled = _libproc.proc_pidinfo(pid, _PROC_PIDTASKINFO, 0, buffer, _PROC_TASKINFO_SIZE)
    if filled != _PROC_TASKINFO_SIZE:
        return None
    # struct proc_taskinfo: virtual size, resident size, then the task's total
    # user and system time in nanoseconds, terminated threads included.
    user, system = struct.unpack_from("<QQ", buffer.raw, 16)
    return (user + system) / 1e9


if sys.platform.startswith("linux"):
    process_cpu_seconds = _linux_process_cpu_seconds
elif sys.platform == "darwin":
    process_cpu_seconds = _macos_process_cpu_seconds
else:

    def process_cpu_seconds(pid: int) -> float | None:  # noqa: ARG001 - platform stub
        return None


class ProcessCpuTimer:
    """CPU consumed by one live process between `start` and `elapsed`.

    A batch worker executes one request at a time, so the delta across a
    request is that case's cost. The reading is None where the platform keeps
    no per-process clock or the process has already gone.
    """

    def __init__(self, pid: int) -> None:
        self.pid = pid
        self.started = process_cpu_seconds(pid)

    def elapsed(self) -> float | None:
        if self.started is None:
            return None
        now = process_cpu_seconds(self.pid)
        if now is None:
            return None
        return max(0.0, now - self.started)


def budget_timing(wall_seconds: float, cpu_seconds: float | None) -> tuple[float, str]:
    """The seconds a budget applies to and the clock they were read from."""
    if cpu_seconds is None:
        return wall_seconds, WALL
    return cpu_seconds, PROCESS_CPU
