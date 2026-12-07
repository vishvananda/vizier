#!/usr/bin/env python3
"""Launch a bounded local pool of durable card-agent worker processes."""

from __future__ import annotations

import argparse
from pathlib import Path
import sqlite3
import subprocess
import sys

from card_agent_pool import run_pool as run_worker_pool
from card_agent_process import OperationalFailure
from card_agent_paths import ROOT


WORKER = ROOT / "scripts" / "card-agent-worker.py"
COORDINATOR = ROOT / "scripts" / "card-agent-coordinator.py"
CLEANUP = ROOT / "scripts" / "card-agent-cleanup.py"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("--state-dir", required=True, type=Path)
    parser.add_argument("--workers", type=int, default=2)
    parser.add_argument("--jobs-per-worker", type=int, default=0)
    parser.add_argument("--job-id", action="append", default=[])
    parser.add_argument("--base-commit")
    parser.add_argument(
        "--drain",
        action="store_true",
        help="exit each worker when no matching queued job remains",
    )
    parser.add_argument(
        "--kind",
        choices=["investigation", "parsed-consumer", "compiler-cluster", "typed-foundation"],
    )
    parser.add_argument(
        "--split-reviews",
        action="store_true",
        help="after each investigation drain, split multi-card reviews and drain again",
    )
    parser.add_argument(
        "--split-consumers",
        action="store_true",
        help="split multi-card parsed consumers after a needs-foundation result",
    )
    parser.add_argument(
        "--split-output-dir",
        type=Path,
        help="directory for one-card investigation envelopes (defaults under state-dir)",
    )
    parser.add_argument("--max-split-passes", type=int, default=4)
    parser.add_argument(
        "--retry-failures",
        type=int,
        default=0,
        help="retry each failed job this many times at a drain boundary",
    )
    arguments = parser.parse_args()
    if bool(arguments.job_id) != bool(arguments.base_commit):
        raise ValueError("scoped launch requires both exact jobs and base")
    if arguments.job_id and (arguments.split_consumers or arguments.split_reviews):
        raise ValueError("scoped launch cannot create unadmitted split jobs")
    if not 1 <= arguments.workers <= 12:
        raise ValueError("worker count must be from 1 through 12")
    if not 1 <= arguments.max_split_passes <= 16:
        raise ValueError("split pass count must be from 1 through 16")
    if not 0 <= arguments.retry_failures <= 3:
        raise ValueError("failure retry count must be from 0 through 3")
    if arguments.retry_failures and not arguments.drain:
        raise ValueError("automatic failure retries require --drain")
    if arguments.split_reviews and (arguments.kind != "investigation" or not arguments.drain):
        raise ValueError("automatic review splitting requires --kind investigation --drain")
    if arguments.split_consumers and (
        not arguments.drain or arguments.kind not in {None, "parsed-consumer"}
    ):
        raise ValueError("automatic consumer splitting requires a parsed edit drain")
    if arguments.split_reviews and arguments.split_consumers:
        raise ValueError("investigation and consumer splitting are separate phases")
    cleanup = subprocess.run(
        (
            sys.executable,
            str(CLEANUP),
            str(arguments.state_dir),
            "--database",
            str(arguments.database),
            "--stale-hours",
            "4",
        ),
        cwd=ROOT,
        check=False,
    )
    if cleanup.returncode != 0:
        print("card-agent worktree cleanup failed; continuing", file=sys.stderr)
    split_output_dir = arguments.split_output_dir or arguments.state_dir / "split"
    split_pass = 0
    while True:
        status = run_pool(arguments)
        if status != 0:
            return status
        failures = failed_jobs(arguments.database, arguments.kind, arguments.job_id)
        exhausted = [
            job_id
            for job_id in failures
            if automatic_retry_count(arguments.database, job_id, validation=False)
            >= arguments.retry_failures
        ]
        if exhausted:
            if arguments.split_consumers:
                status = split_consumers(arguments, split_output_dir)
                if status != 0:
                    return status
                failures = failed_jobs(arguments.database, arguments.kind, arguments.job_id)
                exhausted = [job_id for job_id in exhausted if job_id in failures]
                if not exhausted and queued_consumers(arguments.database):
                    split_pass += 1
                    if split_pass >= arguments.max_split_passes:
                        raise ValueError("automatic consumer splitting exceeded the pass limit")
                    continue
            if not exhausted:
                return 0
            print("drain has failed jobs: " + ", ".join(exhausted), file=sys.stderr)
            return 4
        if failures:
            retry_jobs(arguments.database, failures, arguments.retry_failures)
            continue
        if not arguments.split_reviews:
            if not arguments.split_consumers:
                return 0
            status = split_consumers(arguments, split_output_dir)
            if status != 0:
                return status
            if not queued_consumers(arguments.database):
                return 0
            split_pass += 1
            if split_pass >= arguments.max_split_passes:
                raise ValueError("automatic consumer splitting exceeded the pass limit")
            continue
        split = subprocess.run(
            [
                sys.executable,
                str(COORDINATOR),
                "split-ready",
                str(arguments.database),
                "--output-dir",
                str(split_output_dir),
            ],
            cwd=ROOT,
            check=False,
        )
        if split.returncode != 0:
            return split.returncode
        if not queued_investigations(arguments.database):
            return 0
        split_pass += 1
        if split_pass >= arguments.max_split_passes:
            raise ValueError("automatic review splitting exceeded the pass limit")


def run_pool(arguments: argparse.Namespace) -> int:
    commands = []
    for index in range(1, arguments.workers + 1):
        command = [
            sys.executable,
            str(WORKER),
            str(arguments.database),
            "--worker",
            f"local-{index:02d}",
            "--state-dir",
            str(arguments.state_dir),
        ]
        if arguments.jobs_per_worker:
            command.extend(("--max-jobs", str(arguments.jobs_per_worker)))
        if arguments.kind:
            command.extend(("--kind", arguments.kind))
        if arguments.drain:
            command.append("--drain")
        for job_id in getattr(arguments, "job_id", []):
            command.extend(("--job-id", job_id))
        if getattr(arguments, "base_commit", None):
            command.extend(("--base-commit", arguments.base_commit))
        commands.append(command)
    try:
        return run_worker_pool(commands, cwd=ROOT)
    except KeyboardInterrupt:
        return 130


def queued_investigations(database: Path) -> bool:
    connection = sqlite3.connect(database)
    try:
        row = connection.execute(
            "SELECT COUNT(*) FROM jobs WHERE kind='investigation' AND status='queued'"
        ).fetchone()
        return row is not None and row[0] > 0
    finally:
        connection.close()


def queued_consumers(database: Path) -> bool:
    connection = sqlite3.connect(database)
    try:
        row = connection.execute(
            "SELECT COUNT(*) FROM jobs WHERE kind='parsed-consumer' AND status='queued'"
        ).fetchone()
        return row is not None and row[0] > 0
    finally:
        connection.close()


def split_consumers(arguments: argparse.Namespace, output_dir: Path) -> int:
    split = subprocess.run(
        [
            sys.executable,
            str(COORDINATOR),
            "split-consumer-ready",
            str(arguments.database),
            "--output-dir",
            str(output_dir),
        ],
        cwd=ROOT,
        check=False,
    )
    return split.returncode


def failed_jobs(database: Path, kind: str | None, job_ids=None) -> list[str]:
    connection = sqlite3.connect(database)
    try:
        if kind is None:
            condition = "kind!='investigation' AND status='failed'"
            parameters: tuple[str, ...] = ()
        else:
            condition = "kind=? AND status='failed'"
            parameters = (kind,)
        if job_ids:
            condition += " AND id IN (" + ",".join("?" for _ in job_ids) + ")"
            condition += " AND COALESCE(json_extract(job_json,'$.execution_profile'),'luna-edit')='luna-edit'"
            parameters += tuple(job_ids)
        return [
            row[0]
            for row in connection.execute(
                f"SELECT id FROM jobs WHERE {condition} ORDER BY id", parameters
            ).fetchall()
        ]
    finally:
        connection.close()


def automatic_retry_count(database: Path, job_id: str, *, validation: bool) -> int:
    connection = sqlite3.connect(database)
    try:
        column = (
            "automatic_validation_retries" if validation else "automatic_edit_retries"
        )
        row = connection.execute(
            f"SELECT {column} FROM jobs WHERE id=?",
            (job_id,),
        ).fetchone()
        if row is None:
            raise ValueError(f"unknown retry job: {job_id}")
        return int(row[0])
    finally:
        connection.close()


def retry_jobs(database: Path, job_ids: list[str], automatic_limit: int) -> None:
    for job_id in job_ids:
        subprocess.run(
            [
                sys.executable,
                str(COORDINATOR),
                "retry",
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
        print(f"card-agent launcher paused: {error}", file=sys.stderr)
        raise SystemExit(75) from error
    except (OSError, ValueError) as error:
        print(f"card-agent launcher failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
