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
from contextlib import contextmanager
from contextvars import ContextVar
from pathlib import Path


OPERATIONAL_EXIT = 75
DEFAULT_STAGE_SECONDS = 1800
DEFAULT_GIT_SECONDS = 300
_GROUP_OBSERVER = ContextVar('card_agent_group_observer', default=None)
_GROUP_JOURNAL = ContextVar('card_agent_group_journal', default=None)
# The first stop request a supervisor sends a process that handles stop signals,
# and the owned process groups that are live right now on any thread. A stop
# stops all of them. A process outside `stop_signals` keeps its old behavior:
# a SIGTERM interrupts the current command and nothing is remembered.
_STOP = {'request': None, 'deferred': 0, 'scopes': 0}
_LIVE = {}
_LIVE_LOCK = threading.RLock()


def request_stop(signum):
    """Record the first stop request inside `stop_signals`; later requests change nothing."""
    if _STOP['scopes'] and _STOP['request'] is None:
        _STOP['request'] = {'signal': signal.Signals(signum).name, 'at': time.time()}
        return True
    return False


def stop_requested():
    return _STOP['request']


def clear_stop_request():
    _STOP['request'] = None


@contextmanager
def defer_stop():
    """Let a short finalization (a record write) complete before the stop unwinds the stack."""
    _STOP['deferred'] += 1
    try:
        yield
    finally:
        _STOP['deferred'] -= 1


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


def interrupt(signum, frame=None):
    """SIGTERM/SIGINT: stop the owned groups, then unwind the main thread once.

    A failed cleanup is retained in the failure, never a reason to keep running:
    the wrapper's final census decides what the record says, and the supervisor
    kills the whole control group when this returns too slowly.
    """
    first = request_stop(signum)
    failures = stop_owned()
    if first and not _STOP['deferred']:
        name = signal.Signals(signum).name
        detail = f'stop requested by {name}'
        if failures:
            detail += '; process-group cleanup failed: ' + '; '.join(failures)[:1500]
        raise OperationalFailure('interrupted', (name,), detail)


@contextmanager
def stop_signals():
    """Handle SIGTERM and SIGINT as one stop request for this process's owned work.

    Inside this context, the first signal stops every live owned group and
    raises an `interrupted` operational failure on the main thread; the caller
    finalizes its records and exits instead of starting new work.
    """
    if threading.current_thread() is not threading.main_thread():
        raise ValueError('stop signals are handled on the main thread')
    previous = {number: signal.getsignal(number) for number in (signal.SIGTERM, signal.SIGINT)}
    clear_stop_request()
    _STOP['scopes'] += 1
    for number in previous:
        signal.signal(number, interrupt)
    try:
        yield stop_requested
    finally:
        for number, handler in previous.items():
            signal.signal(number, handler)
        _STOP['scopes'] -= 1
        clear_stop_request()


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


@contextmanager
def journal_groups(callback):
    """Trusted durable lifecycle sink; a failed start journal aborts the child."""
    token = _GROUP_JOURNAL.set(callback)
    try:
        yield
    finally:
        _GROUP_JOURNAL.reset(token)


@contextmanager
def observe_groups():
    """Opt-in census evidence, limited to bounded_run's owned process groups.

    Separately detached children remain their runner/reviewer's responsibility.
    This never kills a lingering group or treats leader exit as quiescence.
    """
    observations = []
    parent = _GROUP_OBSERVER.get()
    token = _GROUP_OBSERVER.set(observations)
    try:
        yield observations
    finally:
        _GROUP_OBSERVER.reset(token)
        if parent is not None:
            parent.extend(observations)


@contextmanager
def without_group_observation():
    """Exclude trusted orchestration checks from a model-process census."""
    token = _GROUP_OBSERVER.set(None)
    try:
        yield
    finally:
        _GROUP_OBSERVER.reset(token)


def inspect_group(group_id):
    """Read-only bounded census; a reaped leader is not itself stop evidence."""
    receipt = {'pgid': group_id, 'stopped': False, 'evidence': 'owned process-group census pending'}
    if type(group_id) is not int or group_id <= 0:
        raise ValueError('inspect one exact positive process group ID')
    try:
        listing = process_listing('pgid=,stat=')
        rows = [line.split() for line in listing.splitlines() if line.strip()]
        if not rows or any(len(fields) != 2 or not fields[0].isdigit() for fields in rows):
            raise ValueError('malformed process-group census')
        live = any(fields[0] == str(receipt['pgid']) and not fields[1].startswith('Z') for fields in rows)
        receipt.update(stopped=not live, evidence='owned process-group census: ' + ('live members' if live else 'no live members'))
    except (OSError, subprocess.SubprocessError, ValueError) as error:
        receipt.update(stopped=False, evidence='owned process-group census failed: ' + str(error)[:1500])
    return receipt


def observe_quiescence(receipt):
    receipt.update(inspect_group(receipt['pgid']))


class OperationalFailure(subprocess.CalledProcessError):
    def __init__(self, kind: str, command, detail: str):
        super().__init__(OPERATIONAL_EXIT, command)
        self.kind = kind
        self.detail = detail

    def __str__(self) -> str:
        return f"operational:{self.kind}: {self.detail} ({self.cmd!r})"


def stage_timeout() -> int:
    value = int(os.environ.get("VIZIER_CARD_STAGE_SECONDS", DEFAULT_STAGE_SECONDS))
    if not 1 <= value <= 7200:
        raise ValueError("VIZIER_CARD_STAGE_SECONDS must be from 1 through 7200")
    return value


WORKTREE_SHIM_MARKER = b'cow-worktree shim'


def without_worktree_shims(environment):
    """The environment with every PATH directory whose `git` is a copy-on-write worktree shim dropped.

    The pipeline units put the shim first on PATH: it turns `git worktree add` into a btrfs snapshot of a
    warmed base checkout, which is right for a gate's build worktree and wrong for a Python test that makes a
    throwaway repository under the unit's TMPDIR on the same volume. On ralph (batch 04cb4ce2, 2026-09-26)
    each worktree test_card_agent_epoch_repair.py made snapshotted and cleaned the whole base, so the module
    took minutes instead of seconds. The shim honours no variable. Its own real-git lookup skips a `git` that
    carries this marker line, and so does this; the rest of the directory goes with it.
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
    """Run Git with the pipeline's bounded process and output conventions.

    Most callers consume stripped text. Binary object readers can request
    ``text=False`` and callers that need exact trailing bytes can also set
    ``strip=False``. Per-command Git configuration is explicit so hardened
    publication calls retain their protocol restrictions.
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


@contextmanager
def flock(
    path_or_file,
    *,
    exclusive: bool = True,
    blocking: bool = True,
    timeout: float | None = None,
    poll_seconds: float = 0.05,
):
    """Hold one advisory file lock while preserving each caller's wait policy.

    A path is opened in append mode and its parent is created. An existing file
    object or descriptor is borrowed and never closed. ``blocking=False`` makes
    one attempt; a timeout uses nonblocking attempts until its deadline.
    """
    if timeout is not None and timeout < 0:
        raise ValueError("lock timeout must not be negative")
    if poll_seconds <= 0:
        raise ValueError("lock poll interval must be positive")
    owned = isinstance(path_or_file, (str, os.PathLike))
    handle = None
    if owned:
        path = Path(path_or_file)
        path.parent.mkdir(parents=True, exist_ok=True)
        handle = path.open("a+")
    else:
        handle = path_or_file
    acquired = False
    try:
        acquire_flock(
            handle,
            exclusive=exclusive,
            blocking=blocking,
            timeout=timeout,
            poll_seconds=poll_seconds,
        )
        acquired = True
        yield handle
    finally:
        if acquired:
            release_flock(handle)
        if owned and handle is not None:
            handle.close()


@contextmanager
def canary_lock(database: Path):
    """Exclude concurrent queue coordinators without importing an entry point."""
    path = Path(str(database.resolve()) + ".canary.lock")
    try:
        with flock(path, blocking=False):
            yield
    except BlockingIOError as error:
        raise ValueError("another canary coordinator process is active") from error


def acquire_flock(
    file,
    *,
    exclusive: bool = True,
    blocking: bool = True,
    timeout: float | None = None,
    poll_seconds: float = 0.05,
) -> None:
    """Acquire a lock whose descriptor must outlive a context manager.

    Prefer :func:`flock`. Stable validation slots return their locked file
    descriptor to an outer lease, so they use this primitive and release it by
    closing that descriptor.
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


def release_flock(file) -> None:
    """Explicitly release a borrowed lock descriptor."""
    fcntl.flock(file, fcntl.LOCK_UN)


def bounded_run(command, *, timeout: float | None = None, check: bool = False,
                stop_grace_seconds: float | None = None, **kwargs):
    """Run a process group; a deadline or supervisor termination kills its children too.

    `stop_grace_seconds` bounds how long a stop waits before SIGKILL. It is an
    upper bound, not a fixed wait: `stop_group` returns as soon as every group
    has exited, so a longer grace costs nothing for a child that stops promptly.
    Raise it for a child that has cleanup worth finishing -- a card runner
    retains its unverified draft on the way out, and the default two seconds
    cannot serialize a multi-megabyte checkpoint.
    """
    seconds = stage_timeout() if timeout is None else timeout
    if seconds <= 0:
        raise ValueError("process timeout must be positive")
    grace = {} if stop_grace_seconds is None else {'grace_seconds': stop_grace_seconds}
    with subprocess.Popen(command, start_new_session=True, **kwargs) as process:
        observation = None
        if _GROUP_OBSERVER.get() is not None:
            observation = {'pgid': process.pid, 'command': list(command), 'stopped': False,
                           'evidence': 'owned process-group census pending'}
            _GROUP_OBSERVER.get().append(observation)
        with _LIVE_LOCK:
            _LIVE[id(process)] = (process, grace)
        previous = None
        cleanup_failed = False
        if threading.current_thread() is threading.main_thread():
            previous = signal.getsignal(signal.SIGTERM)

            def terminated(signum, frame):
                # Let a runner forward termination to its separately owned
                # model group before escalating against the runner itself;
                # every other live owned group stops with it.
                request_stop(signum)
                failures = stop_owned()
                detail = 'supervisor terminated check'
                if failures:
                    detail += '; process-group cleanup failed: ' + '; '.join(failures)[:1500]
                raise OperationalFailure("interrupted", command, detail)

            signal.signal(signal.SIGTERM, terminated)
        try:
            if _GROUP_JOURNAL.get() is not None:
                _GROUP_JOURNAL.get()({'kind': 'started', 'pgid': process.pid,
                                      'command': list(command)})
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
            if observation is not None:
                observe_quiescence(observation)
            if _GROUP_JOURNAL.get() is not None:
                _GROUP_JOURNAL.get()({'kind': 'finished', 'command': list(command),
                                      **inspect_group(process.pid)})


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
    try:
        if _GROUP_JOURNAL.get() is not None:
            for group in sorted(groups - {process.pid}):
                _GROUP_JOURNAL.get()({'kind': 'started', 'pgid': group, 'owned_by': process.pid})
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
    finally:
        for group in sorted(groups - {process.pid}):
            receipt = {**inspect_group(group), 'owned_by': process.pid}
            if _GROUP_OBSERVER.get() is not None:
                _GROUP_OBSERVER.get().append(receipt)
            if _GROUP_JOURNAL.get() is not None:
                _GROUP_JOURNAL.get()({'kind': 'finished', **receipt})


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
