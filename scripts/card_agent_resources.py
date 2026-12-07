#!/usr/bin/env python3
"""Bound card-worker admission, shared build slots, and process measurements."""

from __future__ import annotations

from contextlib import contextmanager
import json
import os
from pathlib import Path
import shutil
import sys
import time

from card_agent_process import OperationalFailure, flock, stage_timeout
import card_agent_cache_cleanup as cache_cleanup


GIB = 1024 ** 3
STARTUP_FREE_BYTES = 10 * GIB
LOW_WATER_BYTES = 8 * GIB
MODEL_SLOTS = 12
ASTRA_SLOTS = 3
MIXED_LUNA_SLOTS = MODEL_SLOTS - ASTRA_SLOTS


def require_capacity(*paths: Path, startup: bool = False, cache_roots: tuple[Path, ...] = ()) -> list[dict]:
    """Check admission space, then reclaim registered idle caches and retry once."""
    minimum = STARTUP_FREE_BYTES if startup else LOW_WATER_BYTES
    paths = (*paths, *(
        Path(value) for key in ("CARGO_TARGET_DIR", "VIZIER_CARD_AGENT_EPOCH_TARGET_DIR")
        if (value := os.environ.get(key))
    ))
    filesystems = {}
    for path in paths:
        existing = path.resolve()
        while not existing.exists():
            existing = existing.parent
        device = existing.stat().st_dev
        if device in filesystems:
            continue
        free = shutil.disk_usage(existing).free
        cleanup = None
        if free < minimum:
            roots = (*cache_roots, *(Path(value) for value in
                os.environ.get("VIZIER_CARD_CACHE_ROOTS", "").split(os.pathsep) if value))
            cleanup = cache_cleanup.reclaim(
                roots, device, lambda: shutil.disk_usage(existing).free >= minimum,
            )
            free = shutil.disk_usage(existing).free
            print(json.dumps({"event": "capacity-cleanup-retry", "path": str(existing),
                              "free_bytes": free, "minimum_bytes": minimum, **cleanup}),
                  file=sys.stderr, flush=True)
        if free < minimum:
            raise OperationalFailure(
                "capacity", (str(path),),
                f"{free / GIB:.1f} GiB free after cache cleanup/retry; "
                f"{minimum / GIB:g} GiB required before new work",
            )
        filesystems[device] = {"path": str(existing), "free_bytes": free, "minimum_bytes": minimum}
        if cleanup is not None:
            filesystems[device]["cleanup"] = cleanup
    return list(filesystems.values())


def build_environment(environment: dict[str, str] | None = None) -> dict[str, str]:
    """Bound Cargo fan-out independently from the number of editing workers."""
    result = dict(os.environ if environment is None else environment)
    jobs = int(result.get("VIZIER_CARD_BUILD_JOBS", "4"))
    if not 1 <= jobs <= 8:
        raise ValueError("VIZIER_CARD_BUILD_JOBS must be from 1 through 8")
    result["CARGO_BUILD_JOBS"] = str(jobs)
    result["CARGO_INCREMENTAL"] = "0"
    return result


def check_environment(root: Path, environment: dict[str, str] | None = None) -> dict[str, str]:
    """Model builds stay disposable; only trusted checks select shared caches."""
    result = build_environment(environment)
    if result.get("VIZIER_CARD_AGENT_EXECUTOR") != "1":
        target = root.resolve() / "target"
        if target.resolve() != target:
            raise OperationalFailure("build-target", (str(target),), "model target must not be a symlink")
        result["CARGO_TARGET_DIR"] = str(target)
    return result


@contextmanager
def exclusive_check_lock(path: Path):
    """Keep a shared target's compiled binaries stable for the whole check."""
    path.parent.mkdir(parents=True, exist_ok=True)
    started = time.monotonic()
    try:
        with flock(path, timeout=stage_timeout()):
            print(f"check lock acquired after {time.monotonic() - started:.3f}s: {path}", flush=True)
            yield
    except BlockingIOError as error:
        raise OperationalFailure(
            "lock-timeout", (str(path),), "shared check slot stayed busy"
        ) from error


def maximum_resident_kib(usage, platform: str | None = None) -> int:
    """Return ru_maxrss in KiB on both Darwin and Linux."""

    value = int(usage.ru_maxrss)
    if (platform or sys.platform) == "darwin":
        return (value + 1023) // 1024
    return value


def timed_command(command: tuple[str, ...], platform: str | None = None) -> tuple[str, ...]:
    """Use Darwin counters where available; child rusage covers other hosts."""
    if (platform or sys.platform) == "darwin" and Path("/usr/bin/time").is_file():
        return ("/usr/bin/time", "-lp", *command)
    return command


def verification_environment(job_path: Path | None = None, base: dict[str, str] | None = None) -> dict[str, str]:
    """Build the trusted verifier environment without an agent-loop budget, from `base` or this process's."""
    environment = build_environment(base)
    # Tests and candidate checks do not own the coordinator's live queue.
    # Nested canary tests must acquire authority only for their disposable DB.
    environment.pop("VIZIER_CARD_QUEUE_AUTHORITY", None)
    # The outer epoch process owns its target symlink. Verification subprocesses
    # (including workflow tests) must not link that cache into their own trees.
    environment.pop("VIZIER_CARD_AGENT_EPOCH_TARGET_DIR", None)
    # Nested test queues must not reclaim the live host's validation caches.
    environment.pop("VIZIER_CARD_CACHE_ROOTS", None)
    environment["VIZIER_CARD_AGENT_EXECUTOR"] = "1"
    if job_path is not None:
        environment["VIZIER_CARD_AGENT_JOB"] = str(job_path.resolve())
    return environment
