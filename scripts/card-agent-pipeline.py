#!/usr/bin/env python3
"""Drain editors and validate their candidates concurrently, then join both pools."""

import argparse
from contextlib import closing
import json
import os
from pathlib import Path
import sqlite3
import subprocess
import sys
import time

from card_agent_pool import process_pool
from card_agent_process import OperationalFailure
from card_agent_resources import ASTRA_SLOTS, MIXED_LUNA_SLOTS, MODEL_SLOTS
from card_agent_paths import ROOT


def count(database, condition):
    with closing(sqlite3.connect(f"file:{database.resolve()}?mode=ro", uri=True)) as connection:
        return connection.execute(f"SELECT COUNT(*) FROM jobs WHERE {condition}").fetchone()[0]


def check_exit(database, role, process, job_ids=None):
    status = process.poll()
    if status in (None, 0):
        return
    if status == 75:
        raise OperationalFailure("child", process.args, f"{role} pool reported an operational failure")
    condition = "kind!='investigation' AND status='failed'" if role == "editor" else "status='verification-failed'"
    if job_ids:
        with closing(sqlite3.connect(f"file:{database.resolve()}?mode=ro", uri=True)) as db:
            failures = db.execute("SELECT COUNT(*) FROM jobs WHERE " + condition + " AND id IN ("
                                  + ",".join("?" for _ in job_ids) + ")", tuple(job_ids)).fetchone()[0]
    else:
        failures = count(database, condition)
    if status != 4 or not failures:
        raise subprocess.CalledProcessError(status, process.args)


def drain(editor_command, validator_command, *, cwd, has_candidates, check, poll_seconds=1,
          external_pending=lambda: False, timeout_seconds=None):
    """One validator launcher owns all fixed slots, even as new candidates arrive."""
    with process_pool(cwd) as start:
        deadline = time.monotonic() + timeout_seconds if timeout_seconds is not None else None
        editor = start(editor_command)
        validator = None
        while True:
            if deadline is not None and time.monotonic() >= deadline:
                raise OperationalFailure("timeout", editor_command, "initial mixed prefill deadline exceeded")
            pending = external_pending()
            check("editor", editor)
            if validator is not None:
                check("validator", validator)
                if validator.poll() is not None:
                    validator = None
            if validator is None:
                # Read after polling the editor: its final committed candidate
                # must be visible before the final drain/empty decision.
                editor_done = editor.poll() is not None
                if has_candidates():
                    validator = start(validator_command)
                elif editor_done and not pending:
                    return
            time.sleep(poll_seconds)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("--state-dir", type=Path, required=True)
    parser.add_argument("--slot-root", type=Path, required=True)
    parser.add_argument("--workers", type=int, default=4)
    parser.add_argument("--validators", type=int, default=2)
    parser.add_argument("--initial-prefill", type=Path, help="trusted exact canary scope; wait for its external Astra editors")
    arguments = parser.parse_args()
    if not 1 <= arguments.workers <= MODEL_SLOTS or not 1 <= arguments.validators <= 3:
        raise ValueError("requires 1–12 editors and 1–3 validators")
    shared = (str(arguments.database), "--state-dir", str(arguments.state_dir))
    scope = json.loads(arguments.initial_prefill.read_text()) if arguments.initial_prefill else None
    if scope and arguments.workers > MIXED_LUNA_SLOTS:
        raise ValueError(f"mixed prefill reserves {ASTRA_SLOTS} of the {MODEL_SLOTS} model slots for local Astra")
    scoped = tuple(part for job_id in scope["jobs"] for part in ("--job-id", job_id)) if scope else ()
    editor = (sys.executable, str(ROOT / "scripts/card-agent-launch.py"), *shared,
              "--workers", str(arguments.workers), "--drain", "--retry-failures", "1",
              *((*scoped, "--base-commit", scope["base_commit"]) if scope else ("--split-consumers",)))
    validator = (sys.executable, str(ROOT / "scripts/card-agent-validation-launch.py"), *shared,
                 "--slot-root", str(arguments.slot_root), "--workers", str(arguments.validators),
                 "--drain", "--retry-failures", "1", *scoped)
    def pending():
        if scope is None:
            return False
        from card_agent_prefill import observe, ACTIVE
        rows = observe(arguments.database, scope, os.environ.get("VIZIER_CARD_QUEUE_AUTHORITY"))
        return any(row["status"] in ACTIVE for row in rows)
    # Check admission before starting either child, including unrelated candidates.
    pending()
    drain(editor, validator, cwd=ROOT,
          has_candidates=lambda: count(arguments.database, "status='candidate-unverified'") > 0,
          check=lambda role, process: check_exit(arguments.database, role, process, scope["jobs"] if scope else None),
          external_pending=pending, timeout_seconds=7200 if scope else None)
    return 0


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except OperationalFailure as error:
        print(f"card pipeline paused: {error}", file=sys.stderr)
        raise SystemExit(75) from error
    except (OSError, ValueError, sqlite3.Error, subprocess.CalledProcessError) as error:
        print(f"card pipeline failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
