#!/usr/bin/env python3
"""Lease and execute route-aware card jobs for one local worker process."""

from __future__ import annotations

import argparse
import importlib.util
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import time

import card_agent_backend as backend
from card_agent_heartbeat import LeaseHeartbeat
import card_agent_profiles as profiles
from card_agent_profiles import resolve as resolve_profile
from card_agent_resources import require_capacity
from card_agent_process import OperationalFailure, OPERATIONAL_EXIT
from card_agent_sandbox import require_sandbox
import card_agent_store as store
import card_agent_draft as draft
from card_agent_paths import ROOT


COORDINATOR = ROOT / "scripts" / "card-agent-coordinator.py"
RUNNER = ROOT / "scripts" / "card-agent-runner.py"


def coordinator_api():
    spec = importlib.util.spec_from_file_location("worker_coordinator", COORDINATOR)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("--worker", required=True)
    parser.add_argument(
        "--kind",
        choices=["investigation", "parsed-consumer", "compiler-cluster", "typed-foundation"],
    )
    parser.add_argument("--state-dir", required=True, type=Path)
    parser.add_argument("--job-id", action="append", default=[])
    parser.add_argument("--base-commit")
    parser.add_argument("--lane-id")
    parser.add_argument("--lane-generation", type=int)
    parser.add_argument("--execution-profile", default="luna-edit")
    parser.add_argument("--once", action="store_true")
    parser.add_argument("--drain", action="store_true")
    parser.add_argument("--max-jobs", type=int, default=0)
    parser.add_argument("--poll-seconds", type=int, default=10)
    arguments = parser.parse_args()
    if (arguments.lane_id is None) != (arguments.lane_generation is None):
        raise ValueError("lane worker requires both identity and generation")
    profile = resolve_profile(arguments.execution_profile)
    if re.fullmatch(r"[A-Za-z0-9._-]{1,80}", arguments.worker) is None:
        raise ValueError("invalid worker identifier")
    if not 1 <= arguments.poll_seconds <= 30:
        raise ValueError("poll interval must be from 1 through 30 seconds")
    completed = 0
    while arguments.max_jobs == 0 or completed < arguments.max_jobs:
        channel = profiles.credential_channel(profile.backend)
        hold = backend.capacity_hold(channel) if channel else None
        if hold is not None:
            print(json.dumps({"status": "waiting-for-claude-capacity", "until": hold["until"],
                              "profile": arguments.execution_profile}), flush=True)
            if arguments.once or arguments.drain:
                return 0
            time.sleep(max(1, min(300, hold["until"] - time.time())))
            continue
        require_capacity(ROOT, arguments.state_dir)
        try:
            require_sandbox(ROOT)
        except OperationalFailure as error:
            store.set_leasing_paused(arguments.database, True, str(error))
            raise
        job_path = lease_path(arguments.state_dir, arguments.worker)
        claim = [
            sys.executable,
            str(COORDINATOR),
            "claim",
            str(arguments.database),
            "--worker",
            arguments.worker,
            "--lease-seconds",
            "3600",
            "--execution-profile",
            arguments.execution_profile,
            "--output",
            str(job_path),
        ]
        if arguments.kind:
            claim.extend(("--kind", arguments.kind))
        for job_id in arguments.job_id:
            claim.extend(("--job-id", job_id))
        if arguments.base_commit:
            claim.extend(("--base-commit", arguments.base_commit))
        if arguments.lane_id is not None:
            claim.extend(("--lane-id", arguments.lane_id, "--lane-generation", str(arguments.lane_generation)))
        claimed = subprocess.run(claim, cwd=ROOT, text=True)
        if claimed.returncode == 3:
            if arguments.once or arguments.drain:
                return 0
            time.sleep(arguments.poll_seconds)
            continue
        if claimed.returncode != 0:
            return claimed.returncode
        job = json.loads(job_path.read_text(encoding="utf-8"))
        current_attempt_id = attempt_id(job["job_id"])
        attempt_root = arguments.state_dir / "attempts" / current_attempt_id
        attempt_started = False
        try:
            subprocess.run(
                [
                    sys.executable,
                    str(COORDINATOR),
                    "start-attempt",
                    str(arguments.database),
                    job["job_id"],
                    "--worker",
                    arguments.worker,
                    "--attempt-id",
                    current_attempt_id,
                    "--kind",
                    job["job_kind"],
                    "--base-commit",
                    job["base_ref"],
                ],
                cwd=ROOT,
                check=True,
            )
            attempt_started = True
            environment = os.environ.copy()
            environment.update(
                {
                    "VIZIER_CARD_AGENT_DATABASE": str(arguments.database.resolve()),
                    "VIZIER_CARD_AGENT_ATTEMPT_ID": current_attempt_id,
                }
            )
            continuation = coordinator_api().retained_draft_continuation(
                arguments.database, job["job_id"], arguments.worker, current_attempt_id
            )
            resume_arguments = []
            if continuation is not None:
                attempt_root.mkdir(parents=True, exist_ok=True)
                resume_path = attempt_root / "resume-draft.json"
                draft.write_json(resume_path, continuation, draft.MAX_ENVELOPE_BYTES)
                resume_arguments = ["--resume-draft", str(resume_path)]
            with LeaseHeartbeat(
                arguments.database,
                "job",
                job["job_id"],
                arguments.worker,
                3600,
            ):
                subprocess.run(
                    [
                        sys.executable,
                        str(RUNNER),
                        "--state-dir",
                        str(attempt_root),
                        "--base-cache",
                        str(arguments.state_dir / "base-cache"),
                        "run",
                        str(job_path),
                        "--quiet",
                        *resume_arguments,
                    ],
                    cwd=ROOT,
                    env=environment,
                    check=True,
                )
            paths = attempt_root / "jobs" / job["job_id"]
            finish = [
                sys.executable,
                str(COORDINATOR),
                "finish",
                str(arguments.database),
                job["job_id"],
                "--worker",
                arguments.worker,
                "--result",
                str(paths / "result.json"),
                "--attempt-id",
                current_attempt_id,
            ]
            candidate = paths / "candidate.json"
            if candidate.is_file():
                finish.extend(("--candidate", str(candidate)))
            subprocess.run(finish, cwd=ROOT, check=True)
        except (OSError, subprocess.CalledProcessError, KeyError, ValueError) as error:
            checkpoint = attempt_root / "jobs" / job["job_id"] / "draft-checkpoint.json"
            if attempt_started and checkpoint.is_file():
                try:
                    coordinator_api().retain_failed_draft(
                        arguments.database, job["job_id"], arguments.worker, current_attempt_id, checkpoint
                    )
                except (OSError, ValueError):
                    pass  # Expired leases must never attach late artifacts.
            fail = [
                sys.executable,
                str(COORDINATOR),
                "fail",
                str(arguments.database),
                job["job_id"],
                "--worker",
                arguments.worker,
                "--reason",
                str(error)[:2000],
            ]
            if attempt_started:
                fail.extend(("--attempt-id", current_attempt_id))
            subprocess.run(fail, cwd=ROOT, check=False)
            if isinstance(error, subprocess.CalledProcessError) and error.returncode == OPERATIONAL_EXIT:
                store.set_leasing_paused(arguments.database, True, "Card executor reported an operational failure; inspect retained attempt logs")
                return OPERATIONAL_EXIT
        completed += 1
        if arguments.once:
            break
    return 0


def lease_path(state_dir: Path, worker: str) -> Path:
    path = state_dir.resolve() / "leases" / f"{worker}.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    return path


def attempt_id(job_id: str) -> str:
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%S%fZ")
    return f"{job_id}-{stamp}"


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except OperationalFailure as error:
        print(f"card-agent worker admission paused: {error}", file=sys.stderr)
        raise SystemExit(OPERATIONAL_EXIT) from error
    except (OSError, ValueError) as error:
        print(f"card-agent worker failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
