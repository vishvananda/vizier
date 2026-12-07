#!/usr/bin/env python3
"""Prune disposable card-agent worktrees while retaining attempt evidence."""

from __future__ import annotations

import argparse
from datetime import datetime, timezone
import json
from pathlib import Path
import subprocess
import sys
import time

import card_agent_store as store
from card_agent_paths import ROOT


TERMINAL_STAGES = store.TERMINAL_ATTEMPT_STATES


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("state_dir", type=Path)
    parser.add_argument("--database", type=Path)
    parser.add_argument("--stale-hours", type=float, default=4.0)
    parser.add_argument("--dry-run", action="store_true")
    arguments = parser.parse_args()
    if not 1 <= arguments.stale_hours <= 168:
        raise ValueError("stale hours must be from 1 through 168")
    removed = prune_attempt_worktrees(
        arguments.state_dir.resolve(),
        stale_seconds=arguments.stale_hours * 60 * 60,
        dry_run=arguments.dry_run,
        database=arguments.database,
    )
    print(json.dumps({"removed": len(removed), "worktrees": removed}, indent=2))
    return 0


def prune_attempt_worktrees(
    state_dir: Path,
    *,
    stale_seconds: float,
    dry_run: bool = False,
    now: float | None = None,
    process_commands: str | None = None,
    database: Path | None = None,
) -> list[str]:
    attempts = (state_dir / "attempts").resolve()
    if not attempts.is_dir():
        return []
    current_time = time.time() if now is None else now
    commands = active_process_commands() if process_commands is None else process_commands
    removed = []
    for worktree in sorted(attempts.glob("*/jobs/*/worktree")):
        if not worktree.is_dir():
            continue
        resolved = worktree.resolve()
        relative = resolved.relative_to(attempts)
        if len(relative.parts) != 4 or relative.parts[1] != "jobs":
            raise ValueError(f"unexpected attempt worktree path: {resolved}")
        attempt = attempts / relative.parts[0]
        if str(attempt) in commands or str(resolved) in commands:
            continue
        state_path = resolved.parent / "state.json"
        snapshot = (
            store.attempt_snapshot(database, relative.parts[0])
            if database is not None
            else None
        )
        state = snapshot["state"] if snapshot is not None else read_state(state_path)
        if state.get("worktree_retained") is True:
            continue
        if snapshot is not None:
            timestamp = datetime.fromisoformat(snapshot["updated_at"]).timestamp()
        else:
            timestamp = (
                state_path.stat().st_mtime
                if state_path.is_file()
                else resolved.stat().st_mtime
            )
        terminal = state.get("stage") in TERMINAL_STAGES
        if not terminal and current_time - timestamp < stale_seconds:
            continue
        removed.append(str(resolved))
        if dry_run:
            continue
        remove_worktree(resolved)
        state.update(
            {
                "worktree_retained": False,
                "worktree_pruned_at": datetime.now(timezone.utc).isoformat(),
            }
        )
        if database is not None:
            store.update_attempt(database, relative.parts[0], state["stage"], state)
        state_path.write_text(store.pretty_json(state), encoding="utf-8")
    if removed and not dry_run:
        subprocess.run(("git", "worktree", "prune"), cwd=ROOT, check=True)
    return removed


def active_process_commands() -> str:
    result = subprocess.run(
        ("ps", "-eo", "args=", "-ww"),
        check=True,
        text=True,
        stdout=subprocess.PIPE,
    )
    return result.stdout


def read_state(path: Path) -> dict:
    if not path.is_file():
        return {}
    value = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(value, dict):
        raise ValueError(f"attempt state is not an object: {path}")
    return value


def remove_worktree(worktree: Path) -> None:
    subprocess.run(
        ("git", "worktree", "remove", "--force", str(worktree)),
        cwd=ROOT,
        check=True,
        stdout=subprocess.DEVNULL,
    )


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, json.JSONDecodeError, subprocess.CalledProcessError) as error:
        print(f"card-agent cleanup failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
