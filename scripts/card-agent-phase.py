#!/usr/bin/env python3
"""Run one unattended card-worker phase and write its durable checkpoint."""

from __future__ import annotations

import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import sqlite3
import subprocess
import sys

import card_agent_store as store
from card_agent_paths import ROOT


LAUNCH = ROOT / "scripts" / "card-agent-launch.py"
VALIDATE = ROOT / "scripts" / "card-agent-validation-launch.py"
COORDINATOR = ROOT / "scripts" / "card-agent-coordinator.py"
COHORT = ROOT / "scripts" / "card-agent-cohort.py"
CHECK_TOOLS = ROOT / "scripts" / "check-tools.sh"
OPERATIONAL = {"failed", "verification-failed"}
SEMANTIC = {"needs_foundation", "needs_review", "refused"}
LIVE = {"blocked-base", "queued", "leased", "candidate-unverified", "validating"}


def main() -> int:
    arguments = parse_args()
    if arguments.phase in {"investigate", "edit"}:
        if not 1 <= arguments.workers <= 12:
            raise ValueError("editor worker count must be from 1 through 12")
        if not 0 <= arguments.retry_failures <= 3:
            raise ValueError("failure retry count must be from 0 through 3")
    if arguments.phase == "investigate":
        return investigate(arguments)
    if arguments.phase == "edit":
        return edit(arguments)
    return promote(arguments)


def parse_args() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="phase", required=True)
    investigate_parser = subparsers.add_parser("investigate")
    add_common(investigate_parser)
    investigate_parser.add_argument("--draft-output-dir", required=True, type=Path)
    edit_parser = subparsers.add_parser("edit")
    add_common(edit_parser)
    edit_parser.add_argument("--slot-root", required=True, type=Path)
    edit_parser.add_argument("--validators", type=int, default=1)
    edit_parser.add_argument("--promotion-output", required=True, type=Path)
    edit_parser.add_argument("--max-cards", type=int, default=16)
    promote_parser = subparsers.add_parser("promote")
    promote_parser.add_argument("database", type=Path)
    promote_parser.add_argument("manifest", type=Path)
    promote_parser.add_argument("--worktree", required=True, type=Path)
    promote_parser.add_argument("--branch", required=True)
    promote_parser.add_argument("--report", required=True, type=Path)
    promote_parser.add_argument("--checkpoint", required=True, type=Path)
    return parser.parse_args()


def add_common(parser: argparse.ArgumentParser) -> None:
    parser.add_argument("database", type=Path)
    parser.add_argument("--state-dir", required=True, type=Path)
    parser.add_argument("--checkpoint", required=True, type=Path)
    parser.add_argument("--workers", type=int, default=12)
    parser.add_argument("--retry-failures", type=int, default=1)


def investigate(arguments: argparse.Namespace) -> int:
    status = run(
        (
            sys.executable,
            str(LAUNCH),
            str(arguments.database),
            "--state-dir",
            str(arguments.state_dir),
            "--workers",
            str(arguments.workers),
            "--kind",
            "investigation",
            "--drain",
            "--split-reviews",
            "--retry-failures",
            str(arguments.retry_failures),
        )
    )
    draft_manifest = arguments.draft_output_dir.resolve() / "draft-batch.json"
    if status == 0:
        status = run(
            (
                sys.executable,
                str(COORDINATOR),
                "draft-ready",
                str(arguments.database),
                "--output-dir",
                str(arguments.draft_output_dir),
            )
        )
    checkpoint = checkpoint_value(
        arguments.database,
        "investigation",
        status,
        {"draft_manifest": str(draft_manifest) if draft_manifest.is_file() else ""},
    )
    persist_checkpoint(arguments.database, arguments.checkpoint, checkpoint)
    return checkpoint_exit(checkpoint)


def edit(arguments: argparse.Namespace) -> int:
    if not 1 <= arguments.validators <= 3:
        raise ValueError("validator count must be from 1 through 3")
    editor_status = run(
        (
            sys.executable,
            str(LAUNCH),
            str(arguments.database),
            "--state-dir",
            str(arguments.state_dir),
            "--workers",
            str(arguments.workers),
            "--drain",
            "--split-consumers",
            "--retry-failures",
            str(arguments.retry_failures),
        )
    )
    validation_status = 0
    if status_count(arguments.database, "candidate-unverified"):
        validation_status = run(
            (
                sys.executable,
                str(VALIDATE),
                str(arguments.database),
                "--state-dir",
                str(arguments.state_dir),
                "--slot-root",
                str(arguments.slot_root),
                "--workers",
                str(arguments.validators),
                "--drain",
                "--retry-failures",
                str(arguments.retry_failures),
            )
        )
    promotion = arguments.promotion_output.resolve()
    promotion_status = 0
    if status_count(arguments.database, "verified-candidate"):
        promotion_status = run(
            (
                sys.executable,
                str(COORDINATOR),
                "plan-promotion",
                str(arguments.database),
                "--output",
                str(promotion),
                "--max-cards",
                str(arguments.max_cards),
            )
        )
    exit_status = max(editor_status, validation_status, promotion_status)
    checkpoint = checkpoint_value(
        arguments.database,
        "edit",
        exit_status,
        {"promotion_manifest": str(promotion) if promotion.is_file() else ""},
    )
    persist_checkpoint(arguments.database, arguments.checkpoint, checkpoint)
    return checkpoint_exit(checkpoint)


def promote(arguments: argparse.Namespace) -> int:
    cohort_status = run((str(CHECK_TOOLS), "all"))
    if cohort_status == 0:
        cohort_status = run(
            (
                sys.executable,
                str(COHORT),
                str(arguments.manifest),
                "--worktree",
                str(arguments.worktree),
                "--branch",
                arguments.branch,
                "--report",
                str(arguments.report),
            )
        )
    finish_status = 0
    if cohort_status == 0:
        finish_status = run(
            (
                sys.executable,
                str(COORDINATOR),
                "finish-promotion",
                str(arguments.database),
                "--report",
                str(arguments.report),
            )
        )
    report = arguments.report.resolve()
    checkpoint = checkpoint_value(
        arguments.database,
        "promote",
        max(cohort_status, finish_status),
        {
            "branch": arguments.branch,
            "cohort_worktree": str(arguments.worktree.resolve()),
            "promotion_report": str(report) if report.is_file() else "",
        },
    )
    persist_checkpoint(arguments.database, arguments.checkpoint, checkpoint)
    return checkpoint_exit(checkpoint)


def checkpoint_value(database: Path, phase: str, command_status: int, outputs: dict) -> dict:
    summary, jobs = queue_summary(database)
    phase_summary = {
        kind: statuses
        for kind, statuses in summary.items()
        if (phase == "investigation") == (kind == "investigation")
    }
    operational = sum(
        statuses.get(status, 0)
        for statuses in phase_summary.values()
        for status in OPERATIONAL
    )
    live = sum(
        statuses.get(status, 0) for statuses in phase_summary.values() for status in LIVE
    )
    semantic = sum(
        statuses.get(status, 0)
        for statuses in phase_summary.values()
        for status in SEMANTIC
    )
    if command_status or (phase != "promote" and (operational or live)):
        state = "blocked"
    elif phase == "investigation":
        state = "review-required"
    elif phase == "edit" and outputs.get("promotion_manifest"):
        state = "promotion-review"
    elif phase == "promote" and outputs.get("promotion_report"):
        state = "publication-review"
    elif semantic:
        state = "review-required"
    else:
        state = "complete"
    return {
        "contract": "card-agent-phase-checkpoint-v1",
        "schema_version": 1,
        "phase": phase,
        "status": state,
        "command_status": command_status,
        "created_at": datetime.now(timezone.utc).isoformat(),
        "queue": summary,
        "jobs": jobs,
        "outputs": outputs,
    }


def queue_summary(database: Path) -> tuple[dict[str, dict[str, int]], dict[str, list[str]]]:
    connection = sqlite3.connect(database)
    try:
        rows = connection.execute(
            "SELECT kind, status, COUNT(*) FROM jobs GROUP BY kind, status ORDER BY kind, status"
        ).fetchall()
        summary: dict[str, dict[str, int]] = {}
        for kind, status, count in rows:
            summary.setdefault(kind, {})[status] = count
        jobs = {
            status: [
                row[0]
                for row in connection.execute(
                    "SELECT id FROM jobs WHERE status=? ORDER BY id", (status,)
                ).fetchall()
            ]
            for status in sorted(OPERATIONAL | SEMANTIC | LIVE | {"verified-candidate"})
        }
        return summary, {status: values for status, values in jobs.items() if values}
    finally:
        connection.close()


def status_count(database: Path, status: str) -> int:
    connection = sqlite3.connect(database)
    try:
        row = connection.execute(
            "SELECT COUNT(*) FROM jobs WHERE status=?", (status,)
        ).fetchone()
        return 0 if row is None else row[0]
    finally:
        connection.close()


def write_checkpoint(path: Path, value: dict) -> None:
    path = path.resolve()
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_suffix(path.suffix + ".tmp")
    temporary.write_text(
        json.dumps(value, indent=2, sort_keys=True, ensure_ascii=False) + "\n",
        encoding="utf-8",
    )
    temporary.replace(path)


def persist_checkpoint(database: Path, path: Path, value: dict) -> None:
    phase_id = f"{value['phase']}:{value['created_at']}"
    store.record_phase(database, phase_id, value)
    write_checkpoint(path, value)


def checkpoint_exit(checkpoint: dict) -> int:
    return 4 if checkpoint["status"] == "blocked" else 0


def run(command: tuple[str, ...]) -> int:
    return subprocess.run(command, cwd=ROOT).returncode


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, sqlite3.Error) as error:
        print(f"card-agent phase failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
