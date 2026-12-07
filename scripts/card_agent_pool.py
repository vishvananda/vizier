"""Own worker process groups and stop sibling work on supervisor failure."""

from contextlib import contextmanager
import json
import os
import signal
import subprocess
import sys
import threading
import time

from card_agent_process import OperationalFailure, signal_group


class OwnedGroup:
    """Observe exit without freeing the leader PID before its group is stopped."""

    def __init__(self, command, cwd):
        if not hasattr(os, "waitid") or not hasattr(os, "WNOWAIT"):
            raise OperationalFailure("pool", command, "worker pools require non-reaping child observation")
        self.process = subprocess.Popen(command, cwd=cwd, start_new_session=True)
        self.pid, self.args = self.process.pid, self.process.args
        self.returncode = None

    def poll(self):
        if self.returncode is None:
            result = os.waitid(os.P_PID, self.pid, os.WEXITED | os.WNOHANG | os.WNOWAIT)
            if result is not None:
                self.returncode = result.si_status if result.si_code == os.CLD_EXITED else -result.si_status
        return self.returncode

    def wait(self, timeout=None):
        deadline = None if timeout is None else time.monotonic() + timeout
        while self.poll() is None:
            if deadline is not None and time.monotonic() >= deadline:
                raise subprocess.TimeoutExpired(self.args, timeout)
            time.sleep(.01)
        return self.returncode

    def reap(self):
        self.returncode = self.process.wait()


def live_groups(groups):
    listing = subprocess.run(("ps", "-axo", "pgid=,stat="), text=True,
                             stdout=subprocess.PIPE, stderr=subprocess.PIPE, timeout=2, check=True)
    identifiers = {str(process.pid): process.pid for process in groups}
    return {identifiers[fields[0]] for line in listing.stdout.splitlines()
            if len(fields := line.split()) == 2 and fields[0] in identifiers and not fields[1].startswith("Z")}


def reap_observed_groups(groups, *, census_failure=None):
    """Release only observed exited leaders whose whole group is now quiescent."""
    # Do not poll here: callers must first retain the child's terminal outcome
    # and any DB cleanup ownership. WNOWAIT still pins every inspected group ID.
    finished = [process for process in groups if process.returncode is not None]
    if not finished:
        return 0
    try:
        live = live_groups(finished)
    except (OSError, subprocess.SubprocessError) as error:
        # This is optional resource cleanup, not a shutdown proof. Keep every
        # group pinned and retry later without stopping unrelated live work.
        if census_failure is not None:
            census_failure(error)
        return 0
    reaped = 0
    for process in finished:
        if process.pid not in live:
            # Removal must precede waitpid: shutdown must never signal this ID
            # after the kernel can recycle it. The pool serializes this boundary.
            groups.remove(process)
            process.reap()
            reaped += 1
    return reaped


def stop_owned_groups(groups):
    if not groups:
        return
    # A zombie leader still reserves its PID. Do not reap any leader until the
    # last signal/check for every owned group is complete; group IDs cannot be
    # recycled underneath this cleanup, including after an abrupt worker exit.
    try:
        for process in groups:
            signal_group(process.pid, signal.SIGTERM)
        quiescent = False
        for _ in range(2):
            deadline = time.monotonic() + 2
            while remaining := live_groups(groups):
                if time.monotonic() >= deadline:
                    break
                time.sleep(.05)
            if not remaining:
                quiescent = True
                break
            for process in groups:
                if process.pid in remaining:
                    signal_group(process.pid, signal.SIGKILL)
        if not quiescent:
            raise OperationalFailure("cleanup", (), "worker process groups remained live after termination")
    except BaseException:
        # A failed process census still gets a bounded stop attempt. The caller
        # must retain leases when quiescence could not be proved.
        for process in groups:
            signal_group(process.pid, signal.SIGKILL)
        raise
    # No signal may follow reaping: a formerly owned group ID can now be reused.
    for process in groups:
        process.reap()


@contextmanager
def process_pool(cwd):
    processes = []
    ownership = threading.RLock()
    closing = False
    last_census_error = None

    def start(command):
        with ownership:
            if closing:
                raise OperationalFailure("pool", command, "worker pool is closed")
            process = OwnedGroup(command, cwd)
            processes.append(process)
            return process

    def reap_finished():
        with ownership:
            if closing:
                return 0  # Never inspect IDs already released during shutdown.
            return reap_observed_groups(processes, census_failure=census_failure)

    def census_failure(error):
        nonlocal last_census_error
        reason = f"{type(error).__name__}: {error}"[:500]
        if reason != last_census_error:
            print(json.dumps({"event": "pool-reap-census-deferred", "reason": reason}), file=sys.stderr, flush=True)
            last_census_error = reason

    start.reap_finished = reap_finished

    def terminated(signum, frame):
        raise OperationalFailure("interrupted", (), "supervisor terminated worker pool")

    previous = signal.signal(signal.SIGTERM, terminated)
    try:
        yield start
    finally:
        # Forward termination before waiting, including through nested launchers.
        signal.signal(signal.SIGTERM, signal.SIG_IGN)
        try:
            with ownership:
                closing = True
                stop_owned_groups(processes)
        finally:
            signal.signal(signal.SIGTERM, previous)


def run_pool(commands, *, cwd):
    with process_pool(cwd) as start:
        pending = [start(command) for command in commands]
        while pending:
            for process in pending[:]:
                status = process.poll()
                if status is not None:
                    if status:
                        return status
                    pending.remove(process)
            if pending:
                time.sleep(0.1)
    return 0
