#!/usr/bin/env python3
"""Drain reviewed card edits in conflict-free batches, then validate them."""

from __future__ import annotations

import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import re
import sqlite3
import subprocess
import sys

import card_agent_store as store
from card_agent_paths import ROOT


COORDINATOR = ROOT / "scripts" / "card-agent-coordinator.py"
LAUNCH = ROOT / "scripts" / "card-agent-launch.py"
VALIDATE = ROOT / "scripts" / "card-agent-validation-launch.py"


def main() -> int:
    arguments = parse_args()
    if not 1 <= arguments.workers <= 12:
        raise ValueError("editor worker count must be from 1 through 12")
    if not 1 <= arguments.validators <= 3:
        raise ValueError("validator count must be from 1 through 3")
    if not 0 <= arguments.retry_failures <= 3:
        raise ValueError("failure retry count must be from 0 through 3")
    manifest = arguments.manifest.resolve()
    if not manifest.is_file():
        raise ValueError("draft manifest does not exist")
    state_dir = arguments.state_dir.resolve()
    state_dir.mkdir(parents=True, exist_ok=True)
    batches: list[dict] = []
    initial_candidates = set(status_ids(arguments.database, {"verified-candidate"}))

    pending = set(
        implementation_status_ids(
            arguments.database, {"blocked-base", "queued", "leased"}
        )
    )
    if pending:
        drain_existing(arguments, pending)
    while True:
        if not unadmitted_drafts(arguments.database, manifest):
            break
        index = next_batch_index(manifest.parent)
        output = manifest.parent / f"frontload-batch-{index:02d}.json"
        run_checked(
            (
                sys.executable,
                str(COORDINATOR),
                "plan-edit-batch",
                str(arguments.database),
                str(manifest),
                "--output",
                str(output),
                "--slots",
                str(arguments.workers),
            )
        )
        planned = json.loads(output.read_text(encoding="utf-8"))
        job_ids = [entry["job_id"] for entry in planned["drafts"]]
        if not job_ids:
            raise ValueError("planner produced an empty front-load batch")
        run_checked(
            (
                sys.executable,
                str(COORDINATOR),
                "admit-batch",
                str(arguments.database),
                str(output),
            )
        )
        exhausted = drain_existing(arguments, set(job_ids))
        batches.append(
            {
                "manifest": str(output),
                "job_ids": job_ids,
                "exhausted_failures": sorted(exhausted),
            }
        )

    validation_failures = drain_validations(arguments, state_dir)

    candidates = set(status_ids(arguments.database, {"verified-candidate"}))
    checkpoint = {
        "contract": "card-agent-backlog-checkpoint-v1",
        "schema_version": 1,
        "created_at": datetime.now(timezone.utc).isoformat(),
        "status": "promotion-ready" if candidates - initial_candidates else "review-required",
        "validation_status": 4 if validation_failures else 0,
        "exhausted_validation_failures": sorted(validation_failures),
        "batches": batches,
        "new_verified_candidates": sorted(candidates - initial_candidates),
        "queue": queue_summary(arguments.database),
    }
    checkpoint_path = arguments.checkpoint.resolve()
    store.record_phase(
        arguments.database,
        f"backlog:{checkpoint['created_at']}",
        {**checkpoint, "phase": "backlog"},
    )
    write_json(checkpoint_path, checkpoint)
    return 0


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("manifest", type=Path)
    parser.add_argument("--state-dir", required=True, type=Path)
    parser.add_argument("--slot-root", required=True, type=Path)
    parser.add_argument("--checkpoint", required=True, type=Path)
    parser.add_argument("--workers", type=int, default=12)
    parser.add_argument("--validators", type=int, default=3)
    parser.add_argument("--retry-failures", type=int, default=1)
    return parser.parse_args()


def drain_existing(arguments: argparse.Namespace, batch_jobs: set[str] | None) -> set[str]:
    if not queued_implementation_jobs(arguments.database):
        return set()
    retries = 0
    while True:
        run(
            (
                sys.executable,
                str(LAUNCH),
                str(arguments.database),
                "--state-dir",
                str(arguments.state_dir.resolve()),
                "--workers",
                str(arguments.workers),
                "--drain",
            )
        )
        failures = set(status_ids(arguments.database, {"failed"}))
        if batch_jobs is not None:
            failures &= batch_jobs
        if not failures or retries >= arguments.retry_failures:
            return failures
        for job_id in sorted(failures):
            run_checked(
                (
                    sys.executable,
                    str(COORDINATOR),
                    "retry",
                    str(arguments.database),
                    job_id,
                )
            )
        retries += 1


def drain_validations(arguments: argparse.Namespace, state_dir: Path) -> set[str]:
    if not status_ids(arguments.database, {"candidate-unverified"}):
        return set()
    ignored = set(status_ids(arguments.database, {"verification-failed"}))
    retries = 0
    while True:
        run(
            (
                sys.executable,
                str(VALIDATE),
                str(arguments.database),
                "--state-dir",
                str(state_dir),
                "--slot-root",
                str(arguments.slot_root.resolve()),
                "--workers",
                str(arguments.validators),
                "--drain",
            )
        )
        failures = set(status_ids(arguments.database, {"verification-failed"})) - ignored
        if not failures or retries >= arguments.retry_failures:
            return failures
        for job_id in sorted(failures):
            run_checked(
                (
                    sys.executable,
                    str(COORDINATOR),
                    "retry-validation",
                    str(arguments.database),
                    job_id,
                )
            )
        retries += 1


def unadmitted_drafts(database: Path, manifest: Path) -> list[str]:
    value = json.loads(manifest.read_text(encoding="utf-8"))
    draft_ids = [entry["job_id"] for entry in value.get("drafts", [])]
    connection = sqlite3.connect(database)
    try:
        admitted = {
            row[0]
            for row in connection.execute(
                "SELECT id FROM jobs WHERE kind != 'investigation'"
            ).fetchall()
        }
    finally:
        connection.close()
    return [job_id for job_id in draft_ids if job_id not in admitted]


def next_batch_index(directory: Path) -> int:
    indexes = []
    for path in directory.glob("frontload-batch-*.json"):
        match = re.fullmatch(r"frontload-batch-([0-9]+)\.json", path.name)
        if match:
            indexes.append(int(match.group(1)))
    return max(indexes, default=0) + 1


def queued_implementation_jobs(database: Path) -> bool:
    connection = sqlite3.connect(database)
    try:
        row = connection.execute(
            "SELECT COUNT(*) FROM jobs WHERE kind != 'investigation' "
            "AND status IN ('blocked-base', 'queued', 'leased')"
        ).fetchone()
        return row is not None and row[0] > 0
    finally:
        connection.close()


def status_ids(database: Path, statuses: set[str]) -> list[str]:
    connection = sqlite3.connect(database)
    try:
        placeholders = ",".join("?" for _ in statuses)
        return [
            row[0]
            for row in connection.execute(
                f"SELECT id FROM jobs WHERE status IN ({placeholders}) ORDER BY id",
                tuple(sorted(statuses)),
            ).fetchall()
        ]
    finally:
        connection.close()


def implementation_status_ids(database: Path, statuses: set[str]) -> list[str]:
    connection = sqlite3.connect(database)
    try:
        placeholders = ",".join("?" for _ in statuses)
        return [
            row[0]
            for row in connection.execute(
                f"SELECT id FROM jobs WHERE kind != 'investigation' "
                f"AND status IN ({placeholders}) ORDER BY id",
                tuple(sorted(statuses)),
            ).fetchall()
        ]
    finally:
        connection.close()


def queue_summary(database: Path) -> dict[str, dict[str, int]]:
    connection = sqlite3.connect(database)
    try:
        summary: dict[str, dict[str, int]] = {}
        for kind, status, count in connection.execute(
            "SELECT kind, status, COUNT(*) FROM jobs GROUP BY kind, status "
            "ORDER BY kind, status"
        ):
            summary.setdefault(kind, {})[status] = count
        return summary
    finally:
        connection.close()


def write_json(path: Path, value: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(path.suffix + ".tmp")
    temporary.write_text(
        json.dumps(value, indent=2, sort_keys=True, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
    temporary.replace(path)


def run(command: tuple[str, ...]) -> int:
    return subprocess.run(command, cwd=ROOT).returncode


def run_checked(command: tuple[str, ...]) -> None:
    subprocess.run(command, cwd=ROOT, check=True)


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, KeyError, json.JSONDecodeError, sqlite3.Error) as error:
        print(f"card-agent backlog failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
