#!/usr/bin/env python3
"""Launch a bounded pool of fixed-path card candidate validators."""

from __future__ import annotations

import argparse
from pathlib import Path
import sqlite3
import subprocess
import sys

from card_agent_pool import run_pool as run_worker_pool
from card_agent_process import OperationalFailure
from card_agent_paths import ROOT


WORKER = ROOT / "scripts" / "card-agent-validation-worker.py"
COORDINATOR = ROOT / "scripts" / "card-agent-coordinator.py"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("--state-dir", required=True, type=Path)
    parser.add_argument("--slot-root", required=True, type=Path)
    parser.add_argument("--workers", type=int, default=2)
    parser.add_argument("--drain", action="store_true")
    parser.add_argument("--job-id", action="append", default=[], help="limit drain-boundary retries to the admitted cohort")
    parser.add_argument(
        "--retry-failures",
        type=int,
        default=0,
        help="retry each failed validation this many times at a drain boundary",
    )
    arguments = parser.parse_args()
    if not 1 <= arguments.workers <= 3:
        raise ValueError("validation worker count must be from 1 through 3")
    if not 0 <= arguments.retry_failures <= 3:
        raise ValueError("failure retry count must be from 0 through 3")
    if arguments.retry_failures and not arguments.drain:
        raise ValueError("automatic failure retries require --drain")
    while True:
        status = run_pool(arguments)
        if status != 0:
            return status
        failures = failed_jobs(arguments.database, arguments.job_id)
        exhausted = [
            job_id
            for job_id in failures
            if automatic_retry_count(arguments.database, job_id)
            >= arguments.retry_failures
        ]
        if exhausted:
            print("validation drain has failed jobs: " + ", ".join(exhausted), file=sys.stderr)
            return 4
        if not failures:
            return 0
        retry_jobs(arguments.database, failures, arguments.retry_failures)


def run_pool(arguments: argparse.Namespace) -> int:
    commands = []
    for index in range(1, arguments.workers + 1):
        command = [
            sys.executable,
            str(WORKER),
            str(arguments.database),
            "--worker",
            f"validator-{index:02d}",
            "--slot",
            str(arguments.slot_root.resolve() / f"slot-{index:02d}"),
            "--state-dir",
            str(arguments.state_dir),
        ]
        if arguments.drain:
            command.append("--drain")
        commands.append(command)
    try:
        return run_worker_pool(commands, cwd=ROOT)
    except KeyboardInterrupt:
        return 130


def failed_jobs(database: Path, job_ids=None) -> list[str]:
    connection = sqlite3.connect(database)
    try:
        scope = " AND id IN (" + ",".join("?" for _ in job_ids) + ")" if job_ids else ""
        return [
            row[0]
            for row in connection.execute(
                "SELECT id FROM jobs WHERE status='verification-failed'" + scope + " ORDER BY id", tuple(job_ids or ())
            ).fetchall()
        ]
    finally:
        connection.close()


def automatic_retry_count(database: Path, job_id: str) -> int:
    connection = sqlite3.connect(database)
    try:
        row = connection.execute(
            "SELECT automatic_validation_retries FROM jobs WHERE id=?",
            (job_id,),
        ).fetchone()
        if row is None:
            raise ValueError(f"unknown validation retry job: {job_id}")
        return int(row[0])
    finally:
        connection.close()


def retry_jobs(database: Path, job_ids: list[str], automatic_limit: int) -> None:
    for job_id in job_ids:
        subprocess.run(
            [
                sys.executable,
                str(COORDINATOR),
                "retry-validation",
                str(database),
                job_id,
                "--automatic-limit",
                str(automatic_limit),
            ],
            cwd=ROOT,
            check=True,
        )


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except OperationalFailure as error:
        print(f"card-agent validation launcher paused: {error}", file=sys.stderr)
        raise SystemExit(75) from error
    except (OSError, ValueError) as error:
        print(f"card-agent validation launcher failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
