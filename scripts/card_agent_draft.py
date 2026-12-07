"""Bounded, unverified edit checkpoints; only a trusted retry may restore one."""

from __future__ import annotations

import base64
import hashlib
import json
import os
from pathlib import Path, PurePosixPath
import re
import stat
import subprocess
import sys
import tempfile

import card_agent_contract as contract
from card_agent_process import git
import card_agent_store as store
from card_agent_store import json_line_digest as digest

CONTRACT = "card-edit-draft-v1"
CONTINUATION = "card-draft-continuation-v1"
MEDIA_TYPE = "application/vnd.vizier.card-draft+json"
# Retention keeps whatever the grant would accept as a candidate. A separate,
# lower file count only ever contradicts it: a packet granted 256 files changed
# more than 96 while adding two fields to a widely built struct, so retention
# refused and two hours of work was discarded at the timeout. The contract
# already bounds max_changed_files, and the byte limits below bound the cost.
MAX_FILES = contract.OPEN_GRANT_MAX_FILES
MAX_FILE_BYTES = 1024 * 1024
MAX_CONTENT_BYTES = 8 * 1024 * 1024
MAX_ARTIFACT_BYTES = 12 * 1024 * 1024
MAX_ENVELOPE_BYTES = MAX_ARTIFACT_BYTES * 2
MAX_NOTE_BYTES = 32 * 1024
MAX_RETRY_REASON_CHARS = 500


def encode(value: object) -> bytes:
    return (json.dumps(value, sort_keys=True, separators=(",", ":")) + "\n").encode()


def identifier(value: object) -> str:
    if not isinstance(value, str) or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]{0,159}", value):
        raise ValueError("invalid draft attempt identifier")
    return value


def retry_reason(event: dict) -> str | None:
    """Only the coordinator's authorization carries operator retry guidance."""
    if "reason" not in event:
        return None  # Previously issued continuation envelopes remain valid.
    reason = event["reason"]
    if (not isinstance(reason, str) or not 1 <= len(reason) <= MAX_RETRY_REASON_CHARS
            or not reason.strip()):
        raise ValueError("invalid bounded operator retry reason")
    return reason.strip()


def retry_guidance(event: dict) -> str:
    reason = retry_reason(event)
    if reason is None:
        return ""
    return (f"\nOperator retry guidance from {event['event_type']} event {event['event_id']} "
            "(current authorized job grants, evidence requirements and budgets still apply):\n"
            f"{reason}\n")


def job_binding(job: dict) -> dict:
    source = {key: value for key, value in job.items()
              if key in contract.IMPLEMENTATION_KEYS | {"execution_profile", "template_generation", "registration", "discovery",
                                                        "migration"}}
    contract.parse_job(source)
    base = job.get("base_commit", job["base_ref"])
    if not re.fullmatch(r"[0-9a-f]{40}", base) or base != job["base_ref"]:
        raise ValueError("draft requires the exact immutable base SHA")
    exact = job["path_grant"]["exact"]
    if sorted(job.get("allowed_paths", exact)) != sorted(exact):
        raise ValueError("draft allowed paths differ from the exact grant")
    for path in exact:
        relative_path(path)
    return {"job_id": job["job_id"], "base_commit": base,
            "job_digest": store.json_line_digest(source), "path_grant_digest": store.json_line_digest(job["path_grant"])}


def relative_path(value: object) -> str:
    if (not isinstance(value, str) or not value or len(value) > 512
            or any(ord(char) < 32 for char in value) or "\\" in value):
        raise ValueError("invalid draft path")
    path = PurePosixPath(value)
    if (path.is_absolute() or path.as_posix() != value
            or any(part in {".", "..", ".git"} or part.startswith("-") for part in path.parts)):
        raise ValueError("invalid draft path")
    return value


def safe_file(root: Path, relative: str) -> Path:
    path = root
    for part in PurePosixPath(relative_path(relative)).parts:
        path = path / part
        if path.is_symlink():
            raise ValueError(f"draft rejects symlinks: {relative}")
        if path.exists() and path != root / relative and not path.is_dir():
            raise ValueError(f"draft parent is not a directory: {relative}")
    if path.exists() and not path.is_file():
        raise ValueError(f"draft path is not a regular file: {relative}")
    return path


def read_bounded(path: Path, limit: int = MAX_ARTIFACT_BYTES) -> bytes:
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb") as stream:
        info = os.fstat(stream.fileno())
        if not stat.S_ISREG(info.st_mode) or info.st_size > limit:
            raise ValueError("draft file exceeds its regular-file size bound")
        data = stream.read(limit + 1)
    if len(data) > limit:
        raise ValueError("draft file exceeds size bound")
    return data


def write_json(path: Path, value: dict, limit: int = MAX_ARTIFACT_BYTES) -> str:
    data = encode(value)
    if len(data) > limit or path.is_symlink():
        raise ValueError("draft artifact exceeds bound or is a symlink")
    with tempfile.NamedTemporaryFile(dir=path.parent, prefix=".card-draft-", delete=False) as stream:
        temporary = Path(stream.name)
        try:
            stream.write(data)
            stream.flush()
            os.replace(temporary, path)
        finally:
            temporary.unlink(missing_ok=True)
    return hashlib.sha256(data).hexdigest()


def changed_paths(root: Path, base: str) -> list[str]:
    if git(root, "rev-parse", "HEAD", text=False, strip=False).decode().strip() != base:
        raise ValueError("draft worktree changed its exact base")
    names = set()
    for args in (("diff", "--no-renames", "--name-only", "-z", base),
                 ("diff", "--cached", "--no-renames", "--name-only", "-z", base),
                 ("ls-files", "--others", "--exclude-standard", "-z")):
        names.update(part.decode("utf-8") for part in git(root, *args, text=False, strip=False).split(b"\0") if part)
    return sorted(names)


def check_base_path(root: Path, base: str, relative: str) -> None:
    entry = git(root, "ls-tree", "-z", base, "--", relative, text=False, strip=False)
    if entry and entry.split(b" ", 1)[0] not in {b"100644", b"100755"}:
        raise ValueError(f"draft base path is not a regular file: {relative}")


def snapshot(root: Path, job: dict) -> dict | None:
    binding = job_binding(job)
    changed = changed_paths(root, binding["base_commit"])
    outside = [path for path in changed if not contract.grant_allows(job["path_grant"], path)]
    if outside and not job["path_grant"].get("roots"):
        raise ValueError("draft changes exceed the exact path grant")
    if outside:
        # Integration regenerates trackers and other shared artifacts. Keep an
        # open-grant editor's work instead of losing it all to one stray file.
        print("draft omits changes outside its open roots: " + ", ".join(outside[:10]), file=sys.stderr)
        changed = [path for path in changed if path not in outside]
    limit = min(MAX_FILES, job["path_grant"]["max_changed_files"])
    if len(changed) > limit:
        raise ValueError(f"draft file count exceeds bound: {len(changed)} changed, {limit} allowed")
    files = []
    total = 0
    for relative in changed:
        path = safe_file(root, relative)
        check_base_path(root, binding["base_commit"], relative)
        content = read_bounded(path, MAX_FILE_BYTES) if path.exists() else None
        total += len(content or b"")
        if total > MAX_CONTENT_BYTES:
            raise ValueError("draft content exceeds total bound")
        files.append({"path": relative,
                      "mode": ("100755" if path.stat().st_mode & 0o111 else "100644") if content is not None else None,
                      "content": base64.b64encode(content).decode() if content is not None else None,
                      "sha256": hashlib.sha256(content).hexdigest() if content is not None else None})
    return {"binding": binding, "files": files} if files else None


def candidate_checkpoint(root: Path, job: dict, candidate: dict, attempt_id: str, notes: dict) -> dict:
    """Read an immutable candidate into the existing unverified draft format."""
    from card_agent_provenance import validate
    binding = job_binding(job)
    commit, base = candidate["commit"], binding["base_commit"]
    if (candidate.get("job_id") != job["job_id"] or candidate.get("base_commit") != base
            or re.fullmatch(r"[0-9a-f]{40}", commit) is None
            or git(root, "rev-list", "--parents", "-n", "1", commit, text=False, strip=False).decode().split() != [commit, base]
            or git(root, "rev-parse", f"{commit}^{{tree}}", text=False, strip=False).decode().strip() != candidate["tree"]):
        raise ValueError("candidate draft requires its exact one-commit base/tree")
    validate(candidate.get("executor_provenance"), root, job["job_kind"])
    changed = sorted(p.decode() for p in git(root, "diff", "--no-renames", "--name-only", "-z", base, commit, text=False, strip=False).split(b"\0") if p)
    if (changed != sorted(candidate["changed_paths"])
            or not all(contract.grant_allows(job["path_grant"], path) for path in changed)
            or not 1 <= len(changed) <= min(MAX_FILES, job["path_grant"]["max_changed_files"])):
        raise ValueError("candidate draft delta exceeds its unchanged grant")
    files, total = [], 0
    for name in changed:
        relative_path(name)
        check_base_path(root, base, name)
        entry = git(root, "ls-tree", "-z", commit, "--", name, text=False, strip=False)
        mode, content = None, None
        if entry:
            header, path = entry[:-1].split(b"\t", 1)
            mode, kind, blob = header.decode().split()
            if path.decode() != name or mode not in {"100644", "100755"} or kind != "blob":
                raise ValueError("candidate draft requires regular files")
            size = int(git(root, "cat-file", "-s", blob, text=False, strip=False))
            total += size
            if size > MAX_FILE_BYTES or total > MAX_CONTENT_BYTES:
                raise ValueError("candidate draft content exceeds bound")
            content = git(root, "cat-file", "blob", blob, text=False, strip=False)
        files.append({"path": name, "mode": mode,
                      "content": base64.b64encode(content).decode() if content is not None else None,
                      "sha256": hashlib.sha256(content).hexdigest() if content is not None else None})
    checkpoint = {"contract": CONTRACT, "schema_version": 1, "verification": "unverified", "binding": binding,
                  "attempt_id": identifier(attempt_id), "parent": None, "files": files,
                  "executor_provenance": candidate["executor_provenance"], "notes": notes}
    return validate_checkpoint(checkpoint, job, attempt_id)


def validate_files(value: dict, job: dict) -> list[tuple[str, str | None, bytes | None]]:
    if value.get("binding") != job_binding(job):
        raise ValueError("draft assignment/base/grant binding differs")
    files = value.get("files")
    if not isinstance(files, list) or not 1 <= len(files) <= min(MAX_FILES, job["path_grant"]["max_changed_files"]):
        raise ValueError("invalid draft file count")
    result = []
    seen = set()
    total = 0
    for entry in files:
        if not isinstance(entry, dict) or set(entry) != {"path", "mode", "content", "sha256"}:
            raise ValueError("invalid draft file entry")
        relative = relative_path(entry["path"])
        if not contract.grant_allows(job["path_grant"], relative) or relative in seen:
            raise ValueError("draft path is ungranted or duplicated")
        seen.add(relative)
        content = entry["content"]
        if content is None:
            if entry["mode"] is not None or entry["sha256"] is not None:
                raise ValueError("invalid draft deletion")
        else:
            if not isinstance(content, str) or len(content) > (MAX_FILE_BYTES * 4 // 3 + 4):
                raise ValueError("draft content exceeds file bound")
            content = base64.b64decode(content, validate=True)
            total += len(content)
            if (len(content) > MAX_FILE_BYTES or total > MAX_CONTENT_BYTES
                    or entry["mode"] not in {"100644", "100755"}
                    or hashlib.sha256(content).hexdigest() != entry["sha256"]):
                raise ValueError("draft file mode, bound or digest differs")
        result.append((relative, entry["mode"], content))
    return result


def runtime_path(tool_state: Path) -> Path:
    return tool_state.with_suffix(".draft.json")


def capture_before_abandon(root: Path, job: dict) -> None:
    state = os.environ.get("VIZIER_CARD_AGENT_TOOL_STATE")
    if state and (value := snapshot(root, job)):
        write_json(runtime_path(Path(state)), value)


def note(path: Path) -> dict | None:
    if not path.exists():
        return None
    with os.fdopen(os.open(path, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK), "rb") as stream:
        info = os.fstat(stream.fileno())
        if not stat.S_ISREG(info.st_mode):
            raise ValueError("draft note is not a regular file")
        stream.seek(max(0, info.st_size - MAX_NOTE_BYTES))
        data = stream.read(MAX_NOTE_BYTES)
    return {"text": data.decode("utf-8", errors="replace"), "bytes": info.st_size,
            "truncated": info.st_size > MAX_NOTE_BYTES,
            "retained_sha256": hashlib.sha256(data).hexdigest()}


def retain(paths: dict, job: dict) -> dict | None:
    """Seal safe current edits or the pre-abandon snapshot before worktree removal."""
    if job["job_kind"] == "investigation":
        return None
    value = snapshot(paths["worktree"], job)
    runtime = runtime_path(paths["runtime_tool_state"])
    if value is None and runtime.exists():
        value = json.loads(read_bounded(runtime))
        validate_files(value, job)
    if value is None:
        return None
    previous = json.loads(read_bounded(paths["continuation"])) if paths["continuation"].exists() else None
    parent = ({"attempt_id": previous["parent_attempt_id"], "sha256": previous["checkpoint_sha256"]}
              if previous else None)
    checkpoint = {"contract": CONTRACT, "schema_version": 1, "verification": "unverified",
                  "binding": job_binding(job), "attempt_id": identifier(job["attempt_id"]),
                  "parent": parent, "files": value["files"],
                  "executor_provenance": job["executor_provenance"],
                  "notes": {key: note(paths[key]) for key in ("result", "state", "tool_state", "log")}}
    sha256 = write_json(paths["checkpoint"], checkpoint)
    return {"verification": "unverified", "sha256": sha256,
            "attempt_id": checkpoint["attempt_id"], "parent": parent,
            "path": str(paths["checkpoint"]), "changed_paths": [row["path"] for row in value["files"]]}


def validate_continuation(envelope: dict, job: dict, attempt_id: str) -> tuple[dict, dict]:
    if not isinstance(envelope, dict) or set(envelope) != {"authorization", "checkpoint_base64"}:
        raise ValueError("invalid draft continuation envelope")
    authorization = envelope["authorization"]
    binding = job_binding(job)
    if (not isinstance(authorization, dict)
            or set(authorization) != {"contract", *binding, "parent_attempt_id", "attempt_id",
                                     "checkpoint_sha256", "authorization"}
            or authorization["contract"] != CONTINUATION
            or any(authorization[key] != value for key, value in binding.items())
            or authorization["attempt_id"] != identifier(attempt_id)):
        raise ValueError("draft retry authorization differs from this attempt")
    parent = identifier(authorization["parent_attempt_id"])
    event = authorization["authorization"]
    if (parent == attempt_id or not isinstance(event, dict)
            or set(event) - {"reason"} != {"event_id", "event_type"}
            or event.get("event_type") not in {"terminal-retry-authorized", "candidate-retry-authorized",
                                              "repair-replan-draft-authorized"}
            or type(event.get("event_id")) is not int or event["event_id"] < 1):
        raise ValueError("draft requires explicit terminal retry authorization or reviewed candidate retry")
    if event["event_type"] == "candidate-retry-authorized" and "reason" not in event:
        raise ValueError("candidate retry requires operator guidance")
    retry_reason(event)
    encoded = envelope["checkpoint_base64"]
    if not isinstance(encoded, str) or len(encoded) > MAX_ARTIFACT_BYTES * 4 // 3 + 4:
        raise ValueError("draft transfer exceeds bound")
    data = base64.b64decode(encoded, validate=True)
    if len(data) > MAX_ARTIFACT_BYTES or hashlib.sha256(data).hexdigest() != authorization["checkpoint_sha256"]:
        raise ValueError("draft checkpoint digest differs from authorization")
    checkpoint = json.loads(data)
    validate_checkpoint(checkpoint, job, parent)
    return authorization, checkpoint


def validate_checkpoint(checkpoint: dict, job: dict, parent_attempt_id: str) -> dict:
    if (not isinstance(checkpoint, dict) or checkpoint.get("contract") != CONTRACT
            or set(checkpoint) != {"contract", "schema_version", "verification", "binding", "attempt_id",
                                   "parent", "files", "executor_provenance", "notes"}
            or checkpoint.get("schema_version") != 1 or checkpoint.get("verification") != "unverified"
            or checkpoint.get("attempt_id") != identifier(parent_attempt_id)):
        raise ValueError("draft checkpoint parent or contract differs")
    if len(encode(checkpoint)) > MAX_ARTIFACT_BYTES:
        raise ValueError("draft checkpoint exceeds artifact bound")
    parent = checkpoint["parent"]
    if parent is not None:
        if (not isinstance(parent, dict) or set(parent) != {"attempt_id", "sha256"}
                or not isinstance(parent["sha256"], str) or not re.fullmatch(r"[0-9a-f]{64}", parent["sha256"])
                or identifier(parent["attempt_id"]) == parent_attempt_id):
            raise ValueError("invalid draft parent provenance")
    provenance = checkpoint["executor_provenance"]
    if not isinstance(provenance, dict) or not provenance or len(encode(provenance)) > 8192:
        raise ValueError("invalid draft executor provenance")
    notes = checkpoint["notes"]
    if not isinstance(notes, dict) or set(notes) != {"result", "state", "tool_state", "log"}:
        raise ValueError("invalid draft diagnostic notes")
    for value in notes.values():
        if value is not None and (
            not isinstance(value, dict) or set(value) != {"text", "bytes", "truncated", "retained_sha256"}
            or not isinstance(value["text"], str) or len(value["text"].encode()) > MAX_NOTE_BYTES * 3
            or type(value["bytes"]) is not int or value["bytes"] < 0
            or type(value["truncated"]) is not bool
            or not isinstance(value["retained_sha256"], str)
            or not re.fullmatch(r"[0-9a-f]{64}", value["retained_sha256"])
        ):
            raise ValueError("invalid draft diagnostic note bound")
    validate_files(checkpoint, job)
    return checkpoint


def restore(paths: dict, job: dict, envelope: dict) -> dict:
    authorization, checkpoint = validate_continuation(envelope, job, job["attempt_id"])
    root = paths["worktree"]
    if changed_paths(root, job["base_commit"]):
        raise ValueError("draft restore requires a clean exact-base worktree")
    files = validate_files(checkpoint, job)
    # Validate every target before the first write; file data is never executed.
    for relative, _, _ in files:
        safe_file(root, relative)
        check_base_path(root, job["base_commit"], relative)
    for relative, mode, content in files:
        path = safe_file(root, relative)
        if content is None:
            path.unlink(missing_ok=True)
        else:
            path.parent.mkdir(parents=True, exist_ok=True)
            with os.fdopen(os.open(path, os.O_WRONLY | os.O_CREAT | os.O_TRUNC | os.O_NOFOLLOW, 0o600), "wb") as output:
                output.write(content)
            path.chmod(0o755 if mode == "100755" else 0o644)
    write_json(paths["continuation"], authorization)
    write_json(paths["continuation_notes"], {"verification": "unverified",
                                          "parent_attempt_id": checkpoint["attempt_id"],
                                          "notes": checkpoint.get("notes", {})})
    return {"verification": "unverified", "parent_attempt_id": checkpoint["attempt_id"],
            "checkpoint_sha256": authorization["checkpoint_sha256"],
            "authorization": authorization["authorization"],
            "changed_paths": [relative for relative, _, _ in files]}
