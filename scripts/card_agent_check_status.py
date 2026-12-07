"""Bounded last-check feedback; advisory only, never candidate validation credit.

Two records exist: the budgeted scoped `check` and the unbudgeted exit
`gates`. A completed implementation needs both passed for the final tree.
"""

from contextlib import contextmanager
import hashlib
import json
import os
from pathlib import Path
import shlex
import stat
import subprocess
import tempfile
import uuid
from datetime import datetime, timezone

import card_agent_draft as draft


MAX_STATE_BYTES = 64 * 1024
MAX_TAIL_BYTES = 6 * 1024
MAX_STAGE_OUTPUT_BYTES = 32 * 1024
MAX_FINGERPRINT_FILES = 1024
SLOTS = {"check": "last_check", "gates": "last_gates"}
NOT_RUN = {"check": "No scoped check has passed in this attempt.",
           "gates": "The exit gates have not passed in this attempt."}
ACTIVE = None


ATTEMPT_STATE = "tool-state.path"


def require_attempt_state():
    """Refuse another attempt's state file before any command runs.

    A continuation forks the parent attempt's model session, and that session
    remembers the parent's helper command with the parent's state path. Checks
    run through it pass and are recorded where this attempt's executor never
    looks, so a finished packet is refused as having run nothing."""
    job, value = os.environ.get("VIZIER_CARD_AGENT_JOB"), os.environ.get("VIZIER_CARD_AGENT_TOOL_STATE")
    if not job or not value:
        return
    named = Path(job).with_name(ATTEMPT_STATE)
    if not named.is_file():
        return
    expected = named.read_text(encoding="utf-8").strip()
    if expected and Path(value) != Path(expected):
        raise ValueError(
            "VIZIER_CARD_AGENT_TOOL_STATE names another attempt's state file. This attempt's is "
            f"{expected}: use the helper command exactly as this attempt's prompt gives it, and "
            "rebuild any wrapper script you kept from an earlier attempt.")


def state_path():
    value = os.environ.get("VIZIER_CARD_AGENT_TOOL_STATE")
    if not value:
        raise ValueError("VIZIER_CARD_AGENT_TOOL_STATE is required; no successful check is recorded")
    return Path(value)


def read_state(path):
    state = json.loads(draft.read_bounded(path, MAX_STATE_BYTES)) if path.exists() else {}
    if not isinstance(state, dict):
        raise ValueError("invalid card-agent tool state")
    return state


def write_state(path, state):
    data = (json.dumps(state, indent=2, sort_keys=True, ensure_ascii=False) + "\n").encode()
    if len(data) > MAX_STATE_BYTES:
        raise ValueError("card-agent tool state exceeds its bound")
    with tempfile.NamedTemporaryFile(dir=path.parent, prefix=".card-check-", delete=False) as stream:
        temporary = Path(stream.name)
        try:
            stream.write(data)
            stream.flush()
            os.replace(temporary, path)
        finally:
            temporary.unlink(missing_ok=True)


def worktree_changes(root):
    """Every file whose working copy differs from HEAD, and every untracked, unignored file.

    The index is not read: the candidate is `git add --all` of the working tree, and the editor's sandbox keeps
    its own view of the index. A rebase successor's editor stages its seed with `git apply --3way --index`; a
    path staged there and later restored to HEAD entered only the editor's fingerprint, so the runner judged
    corpus-fnd-f5ecccdf-rebase's passing check and gates stale (2026-10-10) for an unchanged tree.
    """
    names = set()
    for args in (("diff", "--no-renames", "--name-only", "-z", "HEAD"),
                 ("ls-files", "--others", "--exclude-standard", "-z")):
        names.update(
            part.decode("utf-8")
            for part in draft.git(root, *args, text=False, strip=False).split(b"\0")
            if part
        )
    return names


def file_digest(path):
    """Stream one regular file without following a symlink."""
    digest = hashlib.sha256()
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb") as stream:
        info = os.fstat(stream.fileno())
        if not stat.S_ISREG(info.st_mode):
            raise ValueError(f"check freshness requires regular files: {path}")
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.digest(), info.st_mode & 0o777


def fingerprint(root, job):
    """Hash HEAD, every exact granted file and every other changed file.

    An open grant lets an editor change files its exact list never names, so
    a pass binds the whole final tree: any later edit, anywhere, is stale.
    """
    value = hashlib.sha256()
    value.update(draft.git(root, "rev-parse", "HEAD", text=False, strip=False))
    names = set(job["path_grant"]["exact"]) | worktree_changes(root)
    if len(names) > MAX_FINGERPRINT_FILES:
        raise ValueError(f"check freshness covers at most {MAX_FINGERPRINT_FILES} changed files")
    for relative in sorted(names):
        path = draft.safe_file(root, relative)
        value.update(relative.encode() + b"\0")
        if not path.exists():
            value.update(b"missing\0")
            continue
        data, mode = file_digest(path)
        value.update(b"file\0" + data + str(mode).encode() + b"\0")
    return value.hexdigest()


def timestamp():
    return datetime.now(timezone.utc).isoformat()


def save(record, *, starting=False, path=None):
    slot = SLOTS[record.get("kind", "check")]
    path = path or state_path()
    state = read_state(path)
    current = state.get(slot)
    if not starting and isinstance(current, dict) and current.get("check_id") != record["check_id"]:
        return  # Do not replace an already-visible later invocation.
    state[slot] = record
    write_state(path, state)


def status(root, job, kind="check", *, path=None):
    record = read_state(path or state_path()).get(SLOTS[kind])
    missing = {"status": "not-run", "diagnostic": NOT_RUN[kind]}
    if record is None:
        return missing
    if not isinstance(record, dict) or record.get("status") not in {"running", "passed", "failed"}:
        raise ValueError(f"invalid retained {kind} status")
    if record.get("binding") != draft.job_binding(job) or record.get("worktree") != str(root.resolve()):
        return {**missing, "diagnostic": f"Retained {kind} belongs to a different assignment or worktree."}
    result = dict(record)
    if record["status"] == "passed":
        try:
            current = fingerprint(root, job) == record.get("fingerprint")
        except (OSError, ValueError, subprocess.SubprocessError) as error:
            current = False
            result["diagnostic"] = f"Cannot establish current {kind} freshness: {error}"[:2000]
        result["current_tree"] = current
        if not current:
            result["status"] = "stale"
            result["diagnostic"] = result.get("diagnostic") or f"Files or HEAD changed after the passing {kind}."
    else:
        result["current_tree"] = None
    return result


def require_passed(root, job):
    result = status(root, job)
    if result["status"] != "passed":
        raise ValueError(
            f"completed template unavailable: check-status={result['status']}; "
            f"{result.get('diagnostic') or result.get('stage') or 'check has not finished'}. "
            "Use check-status for the retained failure; audit/case-check/test cannot replace a passing check."
        )


def exit_criteria(root, job, *, path=None):
    """Unmet exit criteria for a completed implementation; empty when ready.

    The editor's result-check and the runner call this same rule, so a result
    the editor saw accepted is the result the runner accepts.
    """
    problems = []
    for kind in SLOTS:
        result = status(root, job, kind, path=path)
        if result["status"] != "passed":
            detail = result.get("diagnostic") or result.get("stage") or "not finished"
            problems.append(f"{kind}-status={result['status']}: {detail}"[:600])
    return problems


def running(root, job):
    """The editor record, check or gates, that is still running, if any."""
    return next((kind for kind in SLOTS if status(root, job, kind)["status"] == "running"), None)


BANNERS = {
    "check": ("CHECK", "current granted files passed; independent validation is still required.",
              "Do not report completed. Run check-status; audit does not override this failure."),
    "gates": ("GATES", "the exit gates passed for the current tree; independent validation is still required.",
              "Do not report completed. Fix every reported finding, then run gates again; check-status shows the tail."),
}


@contextmanager
def track(root, job, kind="check"):
    global ACTIVE
    # Independent validators do not consume editor budgets or mint editor
    # feedback. They continue running their existing authoritative checks.
    if os.environ.get("VIZIER_CARD_AGENT_EXECUTOR") == "1":
        yield
        return
    record = {"status": "running", "check_id": uuid.uuid4().hex, "binding": draft.job_binding(job),
              "worktree": str(root.resolve()), "started_at": timestamp(),
              "finished_at": None, "stage": f"{kind} preflight / build lock",
              "diagnostic": "", "stage_tail": "", "fingerprint": None, "kind": kind}
    save(record, starting=True)
    previous, ACTIVE = ACTIVE, record
    label, passed, failed = BANNERS[kind]
    try:
        try:
            yield
            record["fingerprint"] = fingerprint(root, job)
        except BaseException as error:
            record.update(status="failed", diagnostic=f"{type(error).__name__}: {error}"[:2000],
                          exit_code=getattr(error, "returncode", None))
            raise
        else:
            record.update(status="passed", diagnostic="", exit_code=0)
        finally:
            record["finished_at"] = timestamp()
            save(record)
            print(f"{label} {record['status'].upper()}: "
                  + (passed if record["status"] == "passed" else f"{record['diagnostic']}\n{failed}"),
                  flush=True)
    finally:
        ACTIVE = previous


@contextmanager
def capture_stage(command):
    """Use the existing process runner; retain only a bounded disk-backed tail."""
    if ACTIVE is None:
        yield {}
        return
    note_stage(shlex.join(str(part) for part in command))
    with tempfile.TemporaryFile() as output:
        try:
            yield {"stdout": output, "stderr": subprocess.STDOUT}
        finally:
            output.flush()
            size = output.seek(0, os.SEEK_END)
            output.seek(max(0, size - MAX_STAGE_OUTPUT_BYTES))
            tail = output.read().decode("utf-8", errors="replace")
            if size > MAX_STAGE_OUTPUT_BYTES:
                print("[earlier stage output omitted; bounded tail follows]")
            print(tail, end="" if tail.endswith("\n") or not tail else "\n", flush=True)
            # Drop only a partial leading code point; a replacement character
            # could expand the byte-bounded tail beyond MAX_TAIL_BYTES.
            ACTIVE["stage_tail"] = tail.encode()[-MAX_TAIL_BYTES:].decode("utf-8", errors="ignore")
            save(ACTIVE)


def note_stage(label):
    if ACTIVE is not None:
        ACTIVE.update(stage=label[:600], stage_tail="")
        save(ACTIVE)
