#!/usr/bin/env python3
"""Find the model session an earlier attempt of the same job left on this host.

A draft continuation that forks that session keeps the earlier reasoning and
edits in context instead of rediscovering them from notes. Only a session
whose working directory was that attempt's worktree for this exact job
qualifies. When none is found the continuation starts a fresh session, as
before, so nothing here can make a retry fail.
"""

from __future__ import annotations

import json
import os
from pathlib import Path
import re
import shutil
import sys

ATTEMPT = re.compile(r"[A-Za-z0-9._-]{1,200}")
SESSION = re.compile(r"[0-9a-f-]{36}")
CODEX_SCAN_LIMIT = 5000
# Attempt ids a staging packet can carry, by role: an editor retry, an
# in-process reviewer retry and a remote reviewer retry. The role suffix is
# part of the attempt identity, not the directory, so it must be matched here.
ATTEMPT_SUFFIXES = ("-attempt-", "-opus-review-", "-packet-review-")


def worktree_of(cwd: object, parent: str, job_id: str) -> bool:
    """The runner's layout is <...>/<attempt>/<...>/jobs/<job>/worktree.

    The attempt directory is named after the parent attempt when one exists,
    so matching the parent against the path is the precise check. Staging
    instead names attempts after the packet, and names them differently per
    role: `<packet>`, `<packet>-attempt-<hex>` for an editor retry,
    `<packet>-opus-review-<hex>` for an in-process reviewer retry and
    `<packet>-packet-review-<hex>` for a remote one. Those suffixes are part
    of the attempt identity, not the path, so a reviewer retry could never
    find its own prior session and restarted from scratch instead of
    continuing the conversation it was asked to resume.

    Only the suffixes the pipeline actually mints are accepted, so an
    unrelated id that merely starts with this job's id stays excluded and a
    shared prefix cannot admit another job.
    """
    if not isinstance(cwd, str) or not isinstance(parent, str) or not isinstance(job_id, str):
        return False
    parts = Path(cwd).parts
    if parts[-3:] != ("jobs", job_id, "worktree"):
        return False
    return (parent in parts[:-3] or parent == job_id
            or any(parent.startswith(job_id + suffix) for suffix in ATTEMPT_SUFFIXES))


def claude_projects() -> Path:
    return Path(os.environ.get("CLAUDE_CONFIG_DIR") or Path.home() / ".claude") / "projects"


def claude_project(cwd: Path) -> Path:
    """Claude Code keys sessions by the resolved working directory."""
    return claude_projects() / re.sub(r"[^A-Za-z0-9]", "-", str(Path(cwd).resolve()))


def recorded_cwd(path: Path, lines: int = 50) -> str | None:
    with path.open(encoding="utf-8", errors="replace") as stream:
        for _, line in zip(range(lines), stream):
            try:
                value = json.loads(line)
            except ValueError:
                continue
            if isinstance(value, dict) and isinstance(value.get("cwd"), str):
                return value["cwd"]
    return None


def claude_session(parent: str, job_id: str, current: Path | None = None) -> dict | None:
    """The parent attempt's editor session; corrections resume the same file."""
    if not ATTEMPT.fullmatch(parent) or not ATTEMPT.fullmatch(job_id):
        return None
    token = re.sub(r"[^A-Za-z0-9]", "-", job_id)
    here = str(Path(current).resolve()) if current else None
    found = []
    for path in claude_projects().glob(f"*{token}*/*.jsonl"):
        cwd = recorded_cwd(path) if SESSION.fullmatch(path.stem) else None
        if cwd != here and worktree_of(cwd, parent, job_id):
            found.append((path.stat().st_mtime, str(path), cwd))
    if not found:
        return None
    _, path, cwd = max(found)
    return {"session": Path(path).stem, "transcript": path, "cwd": cwd}


def stage_claude(parent: str, job_id: str, cwd: Path) -> dict | None:
    """Copy the parent's transcript where Claude resolves --resume for cwd."""
    found = claude_session(parent, job_id, cwd)
    if found is None:
        return None
    target = claude_project(cwd)
    target.mkdir(parents=True, exist_ok=True)
    copy = target / Path(found["transcript"]).name
    shutil.copyfile(found["transcript"], copy)
    return {**found, "copy": str(copy)}


def codex_thread(parent: str, job_id: str, home: Path | None = None, current: Path | None = None) -> dict | None:
    """The newest Codex rollout whose session started in the parent's worktree."""
    if (not isinstance(parent, str) or not isinstance(job_id, str)
            or not ATTEMPT.fullmatch(parent) or not ATTEMPT.fullmatch(job_id)):
        return None
    here = str(Path(current).resolve()) if current else None
    root = Path(home or os.environ.get("CODEX_HOME") or Path.home() / ".codex") / "sessions"
    rollouts = sorted(root.glob("*/*/*/rollout-*.jsonl"), reverse=True)[:CODEX_SCAN_LIMIT]
    for path in rollouts:
        try:
            with path.open(encoding="utf-8", errors="replace") as stream:
                meta = json.loads(stream.readline())
        except (OSError, ValueError):
            continue
        payload = meta.get("payload") if isinstance(meta, dict) and meta.get("type") == "session_meta" else None
        if isinstance(payload, dict) and payload.get("cwd") != here and worktree_of(payload.get("cwd"), parent, job_id):
            thread = payload.get("id")
            if isinstance(thread, str) and thread:
                return {"session": thread, "transcript": str(path), "cwd": payload["cwd"]}
    return None


def continuation_note(prior_cwd: str, cwd: Path) -> str:
    return ("# Continuing your earlier attempt\n\n"
            "This session continues the conversation of your earlier attempt at this job. "
            f"Its worktree was {prior_cwd}; this attempt's worktree is {cwd}, and the retained "
            "draft has been restored here. Use paths under this worktree only. The job "
            "instructions below are current: they may grant more paths or add guidance, and "
            "they replace any earlier grant or budget you remember. The job helper command "
            "below is also new: its job and state file paths belong to this attempt, so copy it "
            "from these instructions and rebuild any wrapper script you kept.\n\n"
            "Every check, test and gate counter starts this attempt at zero, however many the "
            "earlier attempt spent. If that attempt stopped because a budget was exhausted, "
            "that limit is spent and gone: it is the reason you were continued, not a reason "
            "to stand down again. Read `task` for the counters that actually bind you now, and "
            "finish the retained draft.\n")


def main(argv: list[str]) -> int:
    """codex-thread PARENT JOB_JSON prints "<thread>\t<prior cwd>" or nothing;
    note PRIOR_CWD CWD prints the continuation note for a forked session."""
    if len(argv) == 3 and argv[0] == "codex-thread":
        try:
            found = codex_thread(argv[1], json.loads(Path(argv[2]).read_text())["job_id"], current=Path.cwd())
        except (OSError, ValueError, KeyError):
            found = None
        if found:
            print(f"{found['session']}\t{found['cwd']}")
        return 0
    if len(argv) == 3 and argv[0] == "note":
        print(continuation_note(argv[1], Path(argv[2])))
        return 0
    print("usage: card_agent_session_fork.py codex-thread PARENT JOB_JSON | note PRIOR_CWD CWD", file=sys.stderr)
    return 2


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
