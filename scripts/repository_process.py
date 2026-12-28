#!/usr/bin/env python3
"""Bound trusted checks and retain a distinct operational failure outcome."""

from __future__ import annotations

import os
import fcntl
import signal
import subprocess
import sys
import threading
import time
from pathlib import Path


OPERATIONAL_EXIT = 75
DEFAULT_STAGE_SECONDS = 1800
DEFAULT_GIT_SECONDS = 300
_LIVE = {}
_LIVE_LOCK = threading.RLock()


def stop_owned():
    """Stop every live owned group, whichever thread started it; returns cleanup failures."""
    with _LIVE_LOCK:
        live = list(_LIVE.values())
    failures = []
    for process, grace in live:
        try:
            stop_group(process, **grace)
        except (OSError, subprocess.SubprocessError) as error:
            failures.append(f'{type(error).__name__}: {error}')
    return failures


def process_listing(columns, *, attempts=3):
    """`ps` output; a listing a supervisor's signal sweep killed is retried once it has passed."""
    command = ('ps', '-axo', columns)
    for attempt in range(attempts):
        try:
            return subprocess.run(command, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                                  timeout=2, check=True).stdout
        except subprocess.CalledProcessError as error:
            if attempt == attempts - 1 or type(error.returncode) is not int or error.returncode >= 0:
                raise
            time.sleep(0.2)


class OperationalFailure(subprocess.CalledProcessError):
    def __init__(self, kind: str, command, detail: str):
        super().__init__(OPERATIONAL_EXIT, command)
        self.kind = kind
        self.detail = detail

    def __str__(self) -> str:
        return f"operational:{self.kind}: {self.detail} ({self.cmd!r})"


WORKTREE_SHIM_MARKER = b'cow-worktree shim'


def without_worktree_shims(environment):
    """The environment with every PATH directory whose `git` is a copy-on-write worktree shim dropped.

    The shim is useful for build worktrees but can make disposable test repositories
    unnecessarily expensive. Remove the whole PATH entry when its git carries the marker.
    """
    result = dict(environment)
    kept = []
    for directory in result.get('PATH', '').split(os.pathsep):
        candidate = Path(directory or '.') / 'git'
        try:
            shim = candidate.is_file() and WORKTREE_SHIM_MARKER in candidate.read_bytes()[:4096]
        except OSError:
            shim = False
        if not shim:
            kept.append(directory)
    result['PATH'] = os.pathsep.join(kept)
    return result


def git(
    repo,
    *arguments: str,
    timeout: float = DEFAULT_GIT_SECONDS,
    text: bool = True,
    strip: bool = True,
    config: tuple[str, ...] = (),
    **kwargs,
):
    """Run Git with bounded process and output conventions.

    Most callers consume stripped text. Binary object readers can request
    ``text=False`` and callers that need exact trailing bytes can also set
    ``strip=False``. Per-command Git configuration is explicit so hardened
    callers retain their protocol restrictions.
    """
    command = ["git"]
    for value in config:
        command.extend(("-c", value))
    command.extend(arguments)
    kwargs.setdefault("stdout", subprocess.PIPE)
    kwargs.setdefault("stderr", subprocess.PIPE)
    kwargs.setdefault("text", text)
    result = bounded_run(
        tuple(command), cwd=repo, timeout=timeout, check=True, **kwargs
    )
    output = result.stdout
    return output.strip() if strip else output


def acquire_flock(
    file,
    *,
    exclusive: bool = True,
    blocking: bool = True,
    timeout: float | None = None,
    poll_seconds: float = 0.05,
) -> None:
    """Acquire a lock whose descriptor must outlive a context manager.

    Closing the descriptor releases the lock.
    """
    if timeout is not None and timeout < 0:
        raise ValueError("lock timeout must not be negative")
    if poll_seconds <= 0:
        raise ValueError("lock poll interval must be positive")
    operation = fcntl.LOCK_EX if exclusive else fcntl.LOCK_SH
    if blocking and timeout is None:
        fcntl.flock(file, operation)
        return
    deadline = None if timeout is None else time.monotonic() + timeout
    while True:
        try:
            fcntl.flock(file, operation | fcntl.LOCK_NB)
            return
        except BlockingIOError:
            if not blocking or (deadline is not None and time.monotonic() >= deadline):
                raise
            time.sleep(min(poll_seconds, max(0, deadline - time.monotonic())))


def bounded_run(command, *, timeout: float | None = None, check: bool = False,
                stop_grace_seconds: float | None = None, **kwargs):
    """Run a process group; a deadline or supervisor termination kills its children too.

    `stop_grace_seconds` bounds how long cleanup waits before SIGKILL.
    """
    seconds = DEFAULT_STAGE_SECONDS if timeout is None else timeout
    if seconds <= 0:
        raise ValueError("process timeout must be positive")
    grace = {} if stop_grace_seconds is None else {'grace_seconds': stop_grace_seconds}
    with subprocess.Popen(command, start_new_session=True, **kwargs) as process:
        with _LIVE_LOCK:
            _LIVE[id(process)] = (process, grace)
        previous = None
        cleanup_failed = False
        if threading.current_thread() is threading.main_thread():
            previous = signal.getsignal(signal.SIGTERM)

            def terminated(signum, frame):
                failures = stop_owned()
                detail = 'supervisor terminated check'
                if failures:
                    detail += '; process-group cleanup failed: ' + '; '.join(failures)[:1500]
                raise OperationalFailure("interrupted", command, detail)

            signal.signal(signal.SIGTERM, terminated)
        try:
            try:
                stdout, stderr = process.communicate(timeout=seconds)
            except subprocess.TimeoutExpired as error:
                failure = OperationalFailure("timeout", command, f"deadline exceeded after {seconds:g}s")
                try:
                    stop_group(process, **grace)
                    stdout, stderr = process.communicate()
                except (OSError, subprocess.SubprocessError) as cleanup:
                    # A denied kill is not proof of quiescence. Retain both the
                    # deadline and cleanup failure instead of masking the former.
                    cleanup_failed = True
                    failure.detail += f"; process-group cleanup failed ({type(cleanup).__name__}): {cleanup}"
                    raise failure from cleanup
                failure.stdout, failure.stderr = stdout, stderr
                raise failure from error
            result = subprocess.CompletedProcess(command, process.returncode, stdout, stderr)
            if result.returncode == OPERATIONAL_EXIT:
                raise OperationalFailure("child", command, "child reported an operational failure; inspect its log")
            if check and result.returncode:
                result.check_returncode()
            return result
        except BaseException:
            if not cleanup_failed and process.poll() is None:
                stop_group(process, **grace)
            raise
        finally:
            with _LIVE_LOCK:
                _LIVE.pop(id(process), None)
            if previous is not None:
                signal.signal(signal.SIGTERM, previous)


def descendant_groups(group_id):
    """Capture separately led descendant groups before termination reparents them.

    A descendant sharing an unrelated group does not confer ownership of that
    group. Only the original group and group leaders in its process tree count.
    """
    listing = process_listing('pid=,ppid=,pgid=,stat=')
    rows = [line.split() for line in listing.splitlines() if line.strip()]
    if not rows or any(len(row) != 4 or not all(value.isdigit() for value in row[:3]) for row in rows):
        raise OSError('cannot establish owned descendants: malformed process census')
    rows = [(int(pid), int(parent), int(group), state) for pid, parent, group, state in rows]
    owned = {group_id} | {pid for pid, _, group, _ in rows if group == group_id}
    while True:
        found = {pid for pid, parent, _, _ in rows if parent in owned}
        if found <= owned:
            break
        owned.update(found)
    return {group_id} | {group for pid, _, group, state in rows
                        if pid == group and pid in owned and not state.startswith('Z')}


def stop_group(process: subprocess.Popen, *, grace_seconds: float = 2) -> None:
    """Stop the owned tree, including nested runners with the same grace period.

    Signaling only the outer group lets it kill a nested runner just before the
    runner kills its detached child. That child can retain our output pipes for
    its entire natural lifetime. Capture its ownership before signaling anyone.
    """
    groups = descendant_groups(process.pid)
    for group in sorted(groups):
        signal_group(group, signal.SIGTERM if grace_seconds else signal.SIGKILL)
    deadline = time.monotonic() + grace_seconds
    while time.monotonic() < deadline:
        process.poll()
        if not any(signal_group(group, 0) for group in sorted(groups)):
            break
        time.sleep(min(0.05, max(0, deadline - time.monotonic())))
    # Collect children started during graceful shutdown while still related.
    for group in tuple(groups):
        groups.update(descendant_groups(group))
    for group in sorted(groups, reverse=True):
        signal_group(group, signal.SIGKILL)
    process.wait()


def signal_group(group: int, signum: int) -> bool:
    try:
        os.killpg(group, signum)
    except ProcessLookupError:
        return False
    except PermissionError as error:
        detail = f"{error.strerror}; killpg(pgid={group}, signal={signum}) denied; quiescence unverified"
        # Darwin can report EPERM while the last group member is being reaped.
        # Verify that no live member remains; never ignore a denied live kill.
        if sys.platform == "darwin":
            try:
                listing = process_listing("pgid=,stat=")
            except (OSError, subprocess.SubprocessError) as inspection:
                raise PermissionError(error.errno, f"{detail}; group inspection failed: {inspection}") from inspection
            members = [line.split() for line in listing.splitlines()]
            if not any(fields[0] == str(group) and not fields[1].startswith("Z") for fields in members):
                return False
        raise PermissionError(error.errno, detail) from error
    return True
