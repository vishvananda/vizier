#!/usr/bin/env python3
"""Drain a bounded pool of candidate-refresh Luna workers."""

from __future__ import annotations

import argparse
from pathlib import Path
import sqlite3
import subprocess
import sys
from card_agent_paths import ROOT


REFRESH = ROOT / "scripts" / "card-agent-refresh.py"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("--state-dir", required=True, type=Path)
    parser.add_argument("--workers", type=int, default=2)
    parser.add_argument("--epoch-id")
    parser.add_argument("--retry-failures", type=int, default=1)
    parser.add_argument("--repo", type=Path, default=ROOT)
    parser.add_argument("--agent", type=Path)
    arguments = parser.parse_args()
    if not 1 <= arguments.workers <= 4:
        raise ValueError("refresh worker count must be from 1 through 4")
    if not 0 <= arguments.retry_failures <= 1:
        raise ValueError("refresh retry count must be zero or one")
    return drain(
        arguments.database,
        arguments.state_dir,
        arguments.workers,
        arguments.repo,
        arguments.agent,
        arguments.epoch_id,
        arguments.retry_failures,
    )


def drain(
    database: Path,
    state_dir: Path,
    workers: int,
    repo: Path,
    agent: Path | None,
    epoch_id: str | None,
    retry_failures: int,
) -> int:
    while True:
        pending = pending_count(database, epoch_id)
        if pending == 0:
            failures = failed_rows(database, epoch_id)
            exhausted = [
                row["id"] for row in failures if row["retry_count"] >= retry_failures
            ]
            if exhausted:
                for refresh_id in exhausted:
                    subprocess.run(
                        (
                            sys.executable,
                            str(REFRESH),
                            "exhaust",
                            str(database),
                            refresh_id,
                            "--reason",
                            "bounded automatic refresh retries exhausted",
                            "--automatic-limit",
                            str(retry_failures),
                        ),
                        cwd=ROOT,
                        check=True,
                        stdout=subprocess.DEVNULL,
                    )
                return 4
            if not failures:
                return 0
            for row in failures:
                subprocess.run(
                    (
                        sys.executable,
                        str(REFRESH),
                        "retry",
                        str(database),
                        row["id"],
                        "--reason",
                        "bounded automatic retry after refresh worker failure",
                        "--automatic-limit",
                        str(retry_failures),
                    ),
                    cwd=ROOT,
                    check=True,
                    stdout=subprocess.DEVNULL,
                )
            continue
        processes = []
        for index in range(min(workers, pending)):
            command = [
                sys.executable,
                str(REFRESH),
                "work-once",
                str(database),
                "--worker",
                f"refresh-{index + 1:02d}",
                "--state-dir",
                str(state_dir.resolve()),
                "--repo",
                str(repo.resolve()),
            ]
            if epoch_id is not None:
                command.extend(("--epoch-id", epoch_id))
            if agent is not None:
                command.extend(("--agent", str(agent.resolve())))
            processes.append(subprocess.Popen(command, cwd=ROOT, start_new_session=True))
        statuses = [process.wait() for process in processes]
        if any(status not in {0, 3} for status in statuses) and not failed_rows(
            database, epoch_id
        ):
            return max(statuses)


def pending_count(database: Path, epoch_id: str | None = None) -> int:
    connection = sqlite3.connect(database)
    try:
        clause = " AND epoch_id=?" if epoch_id is not None else ""
        parameters = (epoch_id,) if epoch_id is not None else ()
        row = connection.execute(
            f"SELECT COUNT(*) FROM refresh_requests WHERE status='pending'{clause}",
            parameters,
        ).fetchone()
        return 0 if row is None else int(row[0])
    finally:
        connection.close()


def failed_rows(database: Path, epoch_id: str | None = None) -> list[dict]:
    connection = sqlite3.connect(database)
    try:
        clause = " AND epoch_id=?" if epoch_id is not None else ""
        parameters = (epoch_id,) if epoch_id is not None else ()
        return [
            {"id": row[0], "retry_count": int(row[1])}
            for row in connection.execute(
                f"SELECT id, retry_count FROM refresh_requests WHERE status='failed'{clause} "
                "ORDER BY created_at, id",
                parameters,
            ).fetchall()
        ]
    finally:
        connection.close()


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, sqlite3.Error) as error:
        print(f"card-agent refresh launcher failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
