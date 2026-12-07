#!/usr/bin/env python3
"""Run bounded Luna refreshes for stale immutable card candidates."""

from __future__ import annotations

import argparse
from contextlib import closing
from datetime import datetime, timedelta, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import sqlite3
import subprocess
import sys
from typing import Callable

import card_agent_store as store
from card_agent_heartbeat import LeaseHeartbeat
from card_agent_usage import collect
from card_agent_profiles import invocation
from card_agent_snapshots import materialize as materialize_snapshots
from card_agent_resources import build_environment, require_capacity
from card_agent_process import OperationalFailure, OPERATIONAL_EXIT, bounded_run
from card_agent_process import git
from card_agent_paths import ROOT


AGENT = ROOT / "scripts" / "card-agent-codex.sh"
PROMPT = ROOT / "scripts" / "card-agent-refresh-prompt-v1.txt"
GOAL = ROOT / "scripts" / "card-agent-refresh-goal-v1.txt"
DECISIONS = frozenset(
    {"reused", "adapted", "absorbed", "semantic-conflict", "needs-review", "refused"}
)
PATCH_DECISIONS = frozenset({"reused", "adapted"})
RESULT_KEYS = {
    "contract",
    "schema_version",
    "refresh_id",
    "candidate_id",
    "decision",
    "summary",
    "changed_paths",
    "case_ids",
    "test_filters",
    "reason",
}


def main() -> int:
    parser = argument_parser()
    arguments = parser.parse_args()
    if arguments.command == "enqueue":
        result = enqueue(
            arguments.database,
            arguments.epoch_id,
            arguments.candidate_id,
            arguments.new_base,
            arguments.failure,
        )
    elif arguments.command == "claim":
        result = claim(
            arguments.database,
            arguments.worker,
            arguments.lease_seconds,
            epoch_id=arguments.epoch_id,
            authority=os.environ.get("VIZIER_CARD_QUEUE_AUTHORITY"),
        )
        if result is None:
            return 3
        arguments.output.parent.mkdir(parents=True, exist_ok=True)
        arguments.output.write_text(store.pretty_json(result), encoding="utf-8")
    elif arguments.command == "run":
        result = run_refresh(
            arguments.database,
            arguments.refresh_id,
            arguments.worker,
            arguments.state_dir,
            arguments.agent,
            arguments.repo,
            keep_worktree=arguments.keep_worktree,
            lease_seconds=arguments.lease_seconds,
        )
    elif arguments.command == "work-once":
        require_capacity(arguments.repo, arguments.state_dir)
        request = claim(
            arguments.database,
            arguments.worker,
            arguments.lease_seconds,
            epoch_id=arguments.epoch_id,
            authority=os.environ.get("VIZIER_CARD_QUEUE_AUTHORITY"),
        )
        if request is None:
            return 3
        result = run_refresh(
            arguments.database,
            request["id"],
            arguments.worker,
            arguments.state_dir,
            arguments.agent,
            arguments.repo,
            keep_worktree=arguments.keep_worktree,
            lease_seconds=arguments.lease_seconds,
        )
    elif arguments.command == "retry":
        retry(
            arguments.database,
            arguments.refresh_id,
            arguments.reason,
            automatic_limit=arguments.automatic_limit,
        )
        result = {"refresh_id": arguments.refresh_id, "status": "pending"}
    elif arguments.command == "exhaust":
        exhaust(
            arguments.database,
            arguments.refresh_id,
            arguments.reason,
            automatic_limit=arguments.automatic_limit,
        )
        result = {"refresh_id": arguments.refresh_id, "status": "needs-review"}
    else:
        result = refresh_status(arguments.database, arguments.refresh_id)
    print(store.pretty_json(result), end="")
    return 0


def argument_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)
    enqueue_parser = subparsers.add_parser(
        "enqueue", help="queue one selected stale candidate for Luna refresh"
    )
    enqueue_parser.add_argument("database", type=Path)
    enqueue_parser.add_argument("epoch_id")
    enqueue_parser.add_argument("candidate_id")
    enqueue_parser.add_argument("--new-base", required=True)
    enqueue_parser.add_argument("--failure", type=Path)
    claim_parser = subparsers.add_parser("claim", help="lease one pending refresh")
    claim_parser.add_argument("database", type=Path)
    claim_parser.add_argument("--worker", required=True)
    claim_parser.add_argument("--epoch-id")
    claim_parser.add_argument("--lease-seconds", type=int, default=2400)
    claim_parser.add_argument("--output", required=True, type=Path)
    run_parser = subparsers.add_parser("run", help="run one leased refresh")
    run_parser.add_argument("database", type=Path)
    run_parser.add_argument("refresh_id")
    run_parser.add_argument("--worker", required=True)
    run_parser.add_argument("--state-dir", required=True, type=Path)
    run_parser.add_argument("--agent", type=Path, default=AGENT)
    run_parser.add_argument("--repo", type=Path, default=ROOT)
    run_parser.add_argument("--lease-seconds", type=int, default=2400)
    run_parser.add_argument("--keep-worktree", action="store_true")
    work_parser = subparsers.add_parser(
        "work-once", help="claim and run one pending refresh"
    )
    work_parser.add_argument("database", type=Path)
    work_parser.add_argument("--worker", required=True)
    work_parser.add_argument("--epoch-id")
    work_parser.add_argument("--state-dir", required=True, type=Path)
    work_parser.add_argument("--agent", type=Path, default=AGENT)
    work_parser.add_argument("--repo", type=Path, default=ROOT)
    work_parser.add_argument("--lease-seconds", type=int, default=2400)
    work_parser.add_argument("--keep-worktree", action="store_true")
    retry_parser = subparsers.add_parser("retry", help="retry one failed refresh")
    retry_parser.add_argument("database", type=Path)
    retry_parser.add_argument("refresh_id")
    retry_parser.add_argument("--reason", required=True)
    retry_parser.add_argument("--automatic-limit", type=int)
    exhaust_parser = subparsers.add_parser(
        "exhaust", help="move one exhausted refresh to explicit review"
    )
    exhaust_parser.add_argument("database", type=Path)
    exhaust_parser.add_argument("refresh_id")
    exhaust_parser.add_argument("--reason", required=True)
    exhaust_parser.add_argument(
        "--automatic-limit", type=int, default=store.MAX_REFRESH_RETRIES
    )
    status_parser = subparsers.add_parser("status", help="show refresh requests")
    status_parser.add_argument("database", type=Path)
    status_parser.add_argument("--refresh-id")
    return parser


def enqueue(
    database: Path,
    epoch_id: str,
    candidate_id: str,
    new_base: str,
    failure_path: Path | None,
) -> dict:
    validate_commit(new_base)
    failure = (
        json.loads(failure_path.read_text(encoding="utf-8"))
        if failure_path is not None
        else {}
    )
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        entry = connection.execute(
            "SELECT e.disposition, e.refresh_count, e.result_json, "
            "p.epoch_number, p.status "
            "FROM epoch_candidates e JOIN epochs p ON p.id=e.epoch_id "
            "WHERE e.epoch_id=? AND e.candidate_id=?",
            (epoch_id, candidate_id),
        ).fetchone()
        candidate = connection.execute(
            "SELECT c.*, l.origin_candidate_id, l.created_epoch, "
            "l.expires_after_epoch, l.refresh_generation FROM candidates c "
            "JOIN candidate_lifecycle l ON l.candidate_id=c.id WHERE c.id=?",
            (candidate_id,),
        ).fetchone()
        if entry is None or candidate is None or entry["status"] != "completed":
            raise ValueError("refresh requires a classified candidate and completed epoch")
        if entry["disposition"] not in {
            "absorbed", "semantic-stale", "text-drift", "replayable"
        }:
            raise ValueError(f"candidate disposition cannot refresh: {entry['disposition']}")
        if entry["refresh_count"] != 0:
            raise ValueError("candidate already used its epoch refresh")
        if candidate["refresh_generation"] >= 2:
            stamp = store.now()
            with connection:
                changed = connection.execute(
                    "UPDATE jobs SET status='needs_review', "
                    "failure_reason='refresh-generation-limit', updated_at=? "
                    "WHERE id=? AND status='verified-candidate'",
                    (stamp, candidate["job_id"]),
                ).rowcount
                if changed != 1:
                    raise ValueError("refresh-limit job changed before review")
                connection.execute(
                    "UPDATE candidates SET status='conflict-review', updated_at=? "
                    "WHERE id=?",
                    (stamp, candidate_id),
                )
                store.record_event(
                    connection,
                    "job",
                    candidate["job_id"],
                    "refresh-generation-limit-reached",
                    {"epoch_id": epoch_id, "candidate_id": candidate_id},
                )
            return {
                "refresh_id": None,
                "candidate_id": candidate_id,
                "status": "needs-review",
                "reason": "refresh-generation-limit",
            }
        if candidate["expires_after_epoch"] < entry["epoch_number"] + 1:
            raise ValueError("candidate expired before refresh")
        job = connection.execute(
            "SELECT job_json FROM jobs WHERE id=?", (candidate["job_id"],)
        ).fetchone()
        context = {
            "classification": entry["disposition"],
            "classification_details": json.loads(entry["result_json"] or "{}"),
            "failure": failure,
            "old_candidate": json.loads(candidate["metadata_json"]),
            "job": json.loads(job["job_json"]),
        }
        refresh_id = "refresh-" + hashlib.sha256(
            f"{epoch_id}:{candidate['job_id']}".encode()
        ).hexdigest()[:20]
        stamp = store.now()
        with connection:
            connection.execute(
                "INSERT INTO refresh_requests(id, epoch_id, candidate_id, job_id, "
                "new_base, classification, context_json, status, created_at, updated_at) "
                "VALUES(?, ?, ?, ?, ?, ?, ?, 'pending', ?, ?)",
                (
                    refresh_id,
                    epoch_id,
                    candidate_id,
                    candidate["job_id"],
                    new_base,
                    entry["disposition"],
                    store.canonical_json(context),
                    stamp,
                    stamp,
                ),
            )
            store.record_event(
                connection,
                "refresh",
                refresh_id,
                "refresh-queued",
                {
                    "epoch_id": epoch_id,
                    "candidate_id": candidate_id,
                    "classification": entry["disposition"],
                },
            )
    return {"refresh_id": refresh_id, "status": "pending"}


def claim(
    database: Path,
    worker: str,
    lease_seconds: int,
    *,
    epoch_id: str | None = None,
    authority: str | None = None,
) -> dict | None:
    if not worker or not 60 <= lease_seconds <= 7200:
        raise ValueError("refresh lease is invalid")
    connection = store.connect(database)
    store.create_schema(connection)
    connection.execute("BEGIN IMMEDIATE")
    try:
        stamp = datetime.now(timezone.utc)
        store.require_lease_authority(connection, authority)
        store.reclaim_expired_leases(connection, at=stamp.isoformat())
        if store.leasing_paused(connection):
            connection.commit()
            return None
        epoch_clause = " AND epoch_id=?" if epoch_id is not None else ""
        parameters = (epoch_id,) if epoch_id is not None else ()
        row = connection.execute(
            "SELECT * FROM refresh_requests WHERE status='pending'"
            f"{epoch_clause} ORDER BY created_at, id LIMIT 1",
            parameters,
        ).fetchone()
        if row is None:
            connection.rollback()
            return None
        expires = (stamp + timedelta(seconds=lease_seconds)).isoformat()
        changed = connection.execute(
            "UPDATE refresh_requests SET status='leased', worker=?, lease_expires_at=?, "
            "updated_at=? WHERE id=? AND status='pending'",
            (worker, expires, stamp.isoformat(), row["id"]),
        ).rowcount
        if changed != 1:
            connection.rollback()
            return None
        store.record_event(
            connection,
            "refresh",
            row["id"],
            "refresh-leased",
            {"worker": worker, "lease_expires_at": expires},
        )
        connection.commit()
        return refresh_envelope(connection, row["id"])
    except Exception:
        connection.rollback()
        raise
    finally:
        connection.close()


def run_refresh(
    database: Path,
    refresh_id: str,
    worker: str,
    state_dir: Path,
    agent: Path,
    repo: Path,
    *,
    keep_worktree: bool,
    lease_seconds: int = 2400,
) -> dict:
    repo = repo.resolve()
    state_dir = state_dir.resolve()
    request = owned_request(database, refresh_id, worker)
    attempt_id = start_refresh_attempt(database, request, worker)
    paths = refresh_paths(state_dir, refresh_id, attempt_id)
    if paths["directory"].exists():
        raise ValueError(f"refresh state already exists: {paths['directory']}")
    paths["directory"].mkdir(parents=True)
    heartbeat = LeaseHeartbeat(database, "refresh", refresh_id, worker, lease_seconds)
    try:
        heartbeat.start()
        try:
            prepare_refresh(paths, request, repo)
            rendered_job = json.loads(paths["job"].read_text(encoding="utf-8"))
            environment = refresh_environment(paths, rendered_job)
            store.update_attempt(
                database,
                attempt_id,
                "editing",
                {"schema_version": 1, "stage": "editing", "refresh_id": refresh_id,
                 **invocation("luna-edit")},
            )
            try:
                with paths["log"].open("w", encoding="utf-8") as log:
                    process = bounded_run(
                        (str(agent), str(paths["job"]), str(paths["result"])),
                        cwd=paths["worktree"],
                        env=environment,
                        text=True,
                        stdout=log,
                        stderr=subprocess.STDOUT,
                        timeout=36 * 60,
                    )
            finally:
                store.update_attempt(database, attempt_id, "editing", {
                    "schema_version": 1, "stage": "editing", "refresh_id": refresh_id,
                    **invocation("luna-edit"), "usage": collect(paths["directory"])})
            if process.returncode != 0:
                raise subprocess.CalledProcessError(process.returncode, process.args)
            result = validate_result(
                json.loads(paths["result"].read_text(encoding="utf-8")),
                request,
                rendered_job,
            )
            outcome = finish_refresh(
                database,
                request,
                attempt_id,
                result,
                paths,
                rendered_job,
                environment,
                before_persist=heartbeat.stop,
            )
        finally:
            heartbeat.stop()
    except Exception as error:
        fail_refresh(database, refresh_id, attempt_id, str(error))
        raise
    finally:
        if not keep_worktree:
            remove_worktree(repo, paths["worktree"])
    return outcome


def prepare_refresh(paths: dict[str, Path], request: dict, repo: Path) -> None:
    if request["context"]["job"].get("execution_profile", "luna-edit") != "luna-edit":
        raise ValueError("Astra candidate refresh requires a reviewed local repair job; do not silently run it with Luna")
    new_base = request["new_base"]
    git(repo, *("cat-file", "-e", f"{new_base}^{{commit}}"))
    git(repo, *("worktree", "add", "--detach", str(paths["worktree"]), new_base))
    materialize_snapshots(repo, paths["worktree"], "candidate refresh")
    context = request["context"]
    old = context["old_candidate"]
    bundle = Path(old["bundle"])
    if not bundle.is_file() or store.sha256(bundle) != old["bundle_sha256"]:
        raise ValueError("refresh candidate bundle is missing or corrupt")
    git(paths["worktree"], *("fetch", str(bundle), old["commit"]))
    patch = subprocess.run(
        ("git", "show", "--binary", "--format=", old["commit"]),
        cwd=paths["worktree"],
        check=True,
        stdout=subprocess.PIPE,
    ).stdout
    paths["patch"].write_bytes(patch)
    replay = cherry_pick(paths["worktree"], old["commit"], no_commit=True)
    replay_applied = replay.returncode == 0
    if not replay_applied:
        subprocess.run(
            ("git", "cherry-pick", "--abort"),
            cwd=paths["worktree"],
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
        git(paths["worktree"], *("reset", "--hard", new_base))
    replay_digest = diff_digest(paths["worktree"], new_base) if replay_applied else None
    original_job = context["job"]
    job = {
        **original_job,
        "base_ref": new_base,
        "base_commit": new_base,
        "allowed_paths": original_job["path_grant"]["exact"],
        "prompt_version": "card-refresh-v1",
        "runner_version": "card-agent-refresh-v1",
        "model": "gpt-6-luna",
        "reasoning_effort": "max",
        "executor_provenance": old.get("executor_provenance", {}),
        "result_contract": refresh_result_contract(request, original_job),
    }
    paths["job"].write_text(store.pretty_json(job), encoding="utf-8")
    refresh_context = {
        "refresh_id": request["id"],
        "epoch_id": request["epoch_id"],
        "candidate_id": request["candidate_id"],
        "classification": request["classification"],
        "new_base": new_base,
        "replay_applied": replay_applied,
        "replay_digest": replay_digest,
        "failure": context["failure"],
        "old_patch": patch.decode("utf-8", errors="replace")[:16000],
        "owner_excerpts": owner_excerpts(paths["worktree"], original_job),
    }
    paths["context"].write_text(store.pretty_json(refresh_context), encoding="utf-8")
    tool = (
        f"VIZIER_CARD_AGENT_JOB={shell_quote(paths['job'])} "
        f"VIZIER_CARD_AGENT_TOOL_STATE={shell_quote(paths['tool_state'])} "
        f"python3 {shell_quote(ROOT / 'scripts' / 'card-agent-tools.py')}"
    )
    prompt = PROMPT.read_text(encoding="utf-8")
    prompt = prompt.replace("{{CARD_AGENT_TOOL}}", tool).replace(
        "{{CARD_AGENT_REFRESH_CONTEXT}}", store.pretty_json(refresh_context)
    )
    paths["prompt"].write_text(prompt, encoding="utf-8")
    paths["preparation"].write_text(
        store.pretty_json(
            {"replay_applied": replay_applied, "replay_digest": replay_digest}
        ),
        encoding="utf-8",
    )


def validate_result(value: object, request: dict, job: dict) -> dict:
    if not isinstance(value, dict) or set(value) != RESULT_KEYS:
        raise ValueError("refresh result has invalid keys")
    if (
        value["contract"] != "card-edit-refresh-result-v1"
        or value["schema_version"] != 1
        or value["refresh_id"] != request["id"]
        or value["candidate_id"] != request["candidate_id"]
        or value["decision"] not in DECISIONS
    ):
        raise ValueError("refresh result does not match its request")
    for key in ("summary", "reason"):
        if (
            not isinstance(value[key], str)
            or len(value[key]) > 2000
            or (key == "summary" and not value[key])
        ):
            raise ValueError(f"refresh result has invalid {key}")
    for key in ("changed_paths", "case_ids", "test_filters"):
        if (
            not isinstance(value[key], list)
            or any(not isinstance(item, str) or not item for item in value[key])
            or len(value[key]) != len(set(value[key]))
        ):
            raise ValueError(f"refresh result has invalid {key}")
    expected_cases = sorted(
        job["evidence"]["foundation_cases"] + job["evidence"]["set_cases"]
    )
    expected_tests = sorted(
        job["evidence"]["compiler_tests"]
        + job["evidence"]["roundtrip_tests"]
        + job["evidence"]["runtime_tests"]
    )
    if value["decision"] in PATCH_DECISIONS:
        if sorted(value["case_ids"]) != expected_cases:
            raise ValueError("successful refresh omits contract-owned cases")
        if sorted(value["test_filters"]) != expected_tests:
            raise ValueError("successful refresh omits contract-owned tests")
    elif value["changed_paths"] or value["case_ids"] or value["test_filters"]:
        raise ValueError("classification refresh result cannot claim patch evidence")
    return value


def finish_refresh(
    database: Path,
    request: dict,
    attempt_id: str,
    result: dict,
    paths: dict[str, Path],
    job: dict,
    environment: dict[str, str],
    *,
    before_persist: Callable[[], None] | None = None,
) -> dict:
    worktree = paths["worktree"]
    new_base = request["new_base"]
    decision = result["decision"]
    if decision in PATCH_DECISIONS:
        run_tools(paths["job"], worktree, environment, "check")
        run_tools(paths["job"], worktree, environment, "audit")
    elif decision == "absorbed":
        # The new base already owns the candidate bytes. Its focused evidence
        # must pass, but a candidate-diff audit would incorrectly require the
        # superseded patch to remain present as a new change.
        run_tools(paths["job"], worktree, environment, "check")
    actual_paths = changed_paths(worktree, new_base)
    if decision in PATCH_DECISIONS:
        if actual_paths != sorted(result["changed_paths"]):
            raise ValueError("refresh changed paths differ from its result")
        unexpected = sorted(set(actual_paths) - set(job["allowed_paths"]))
        if unexpected:
            raise ValueError(f"refresh changed an ungranted path: {unexpected[0]}")
        preparation = json.loads(paths["preparation"].read_text(encoding="utf-8"))
        if decision == "reused" and (
            not preparation["replay_applied"]
            or preparation["replay_digest"] != diff_digest(worktree, new_base)
        ):
            raise ValueError("reused refresh changed the replayed candidate")
        candidate = commit_refresh_candidate(paths, request, job, result)
        if before_persist is not None:
            before_persist()
        result_candidate_id = persist_patch_outcome(
            database, request, attempt_id, result, candidate, paths
        )
        return {
            "refresh_id": request["id"],
            "decision": decision,
            "candidate_id": result_candidate_id,
            "validation": "pending",
        }
    if actual_paths:
        raise ValueError("non-patch refresh left worktree changes")
    if before_persist is not None:
        before_persist()
    persist_classification_outcome(database, request, attempt_id, result, paths)
    return {"refresh_id": request["id"], "decision": decision}


def persist_patch_outcome(
    database: Path,
    request: dict,
    attempt_id: str,
    result: dict,
    candidate: dict,
    paths: dict[str, Path],
) -> str:
    connection = store.connect(database)
    store.create_schema(connection)
    connection.execute("BEGIN IMMEDIATE")
    try:
        row = require_owned_refresh(connection, request["id"], request["worker"])
        lifecycle = connection.execute(
            "SELECT * FROM candidate_lifecycle WHERE candidate_id=?",
            (request["candidate_id"],),
        ).fetchone()
        if lifecycle["refresh_generation"] >= 2:
            raise ValueError("candidate reached its two-generation refresh limit")
        result_candidate_id = store.record_candidate(
            connection, request["job_id"], attempt_id, candidate
        )
        connection.execute(
            "UPDATE candidate_lifecycle SET origin_candidate_id=?, created_epoch=?, "
            "expires_after_epoch=?, refresh_generation=? WHERE candidate_id=?",
            (
                lifecycle["origin_candidate_id"],
                lifecycle["created_epoch"],
                lifecycle["expires_after_epoch"],
                lifecycle["refresh_generation"] + 1,
                result_candidate_id,
            ),
        )
        connection.execute(
            "UPDATE candidates SET status='superseded', superseded_by=?, updated_at=? "
            "WHERE id=?",
            (result_candidate_id, store.now(), request["candidate_id"]),
        )
        connection.execute(
            "UPDATE jobs SET status='candidate-unverified', candidate_json=?, "
            "verification_json=NULL, updated_at=? WHERE id=?",
            (store.canonical_json(candidate), store.now(), request["job_id"]),
        )
        finish_request(
            connection,
            row,
            attempt_id,
            result,
            paths,
            result_candidate_id=result_candidate_id,
        )
        connection.commit()
    except Exception:
        connection.rollback()
        raise
    finally:
        connection.close()
    return result_candidate_id


def persist_classification_outcome(
    database: Path,
    request: dict,
    attempt_id: str,
    result: dict,
    paths: dict[str, Path],
) -> None:
    connection = store.connect(database)
    store.create_schema(connection)
    connection.execute("BEGIN IMMEDIATE")
    try:
        row = require_owned_refresh(connection, request["id"], request["worker"])
        candidate_status = {
            "absorbed": "absorbed",
            "semantic-conflict": "conflict-review",
            "needs-review": "conflict-review",
            "refused": "refused",
        }[result["decision"]]
        job_status = {
            "absorbed": "absorbed",
            "semantic-conflict": "needs_review",
            "needs-review": "needs_review",
            "refused": "refused",
        }[result["decision"]]
        connection.execute(
            "UPDATE candidates SET status=?, updated_at=? WHERE id=?",
            (candidate_status, store.now(), request["candidate_id"]),
        )
        connection.execute(
            "UPDATE jobs SET status=?, updated_at=? WHERE id=?",
            (job_status, store.now(), request["job_id"]),
        )
        if result["decision"] == "absorbed":
            job = json.loads(
                connection.execute(
                    "SELECT job_json FROM jobs WHERE id=?", (request["job_id"],)
                ).fetchone()[0]
            )
            connection.execute("DELETE FROM claims WHERE job_id=?", (request["job_id"],))
            for card in job["cards"]:
                connection.execute(
                    "UPDATE card_identities SET implementation_status='verified', "
                    "updated_at=? WHERE oracle_id=?",
                    (store.now(), card["oracle_id"]),
                )
            store.refresh_set_implementation_counts(connection, [job["set_code"]])
        finish_request(connection, row, attempt_id, result, paths)
        connection.commit()
    except Exception:
        connection.rollback()
        raise
    finally:
        connection.close()


def finish_request(
    connection: sqlite3.Connection,
    request: sqlite3.Row,
    attempt_id: str,
    result: dict,
    paths: dict[str, Path],
    *,
    result_candidate_id: str | None = None,
) -> None:
    for name, media_type in (
        ("prompt", "text/plain"),
        ("context", "application/json"),
        ("patch", "text/x-diff"),
        ("result", "application/json"),
        ("log", "text/plain"),
        ("thread", "application/json"),
        ("goal", "application/json"),
    ):
        if paths[name].is_file():
            store.register_artifact(connection, paths[name], media_type)
    stamp = store.now()
    stage = "candidate" if result_candidate_id is not None else result["decision"]
    changed = connection.execute(
        "UPDATE attempts SET stage=?, state_json=?, updated_at=?, finished_at=? "
        "WHERE id=? AND stage='editing'",
        (
            stage,
            store.canonical_json(
                {"schema_version": 1, "stage": stage, "result": result,
                 **invocation("luna-edit"), "usage": collect(paths["directory"])}
            ),
            stamp,
            stamp,
            attempt_id,
        ),
    ).rowcount
    if changed != 1:
        raise ValueError("refresh attempt changed before completion")
    changed = connection.execute(
        "UPDATE refresh_requests SET status='completed', result_candidate_id=?, "
        "result_json=?, lease_expires_at=NULL, updated_at=?, finished_at=? "
        "WHERE id=? AND status='leased' AND worker=?",
        (
            result_candidate_id,
            store.canonical_json(result),
            stamp,
            stamp,
            request["id"],
            request["worker"],
        ),
    ).rowcount
    if changed != 1:
        raise ValueError("refresh lease changed before completion")
    replay_id = f"{request['epoch_id']}:{request['job_id']}:luna"
    changed = connection.execute(
        "INSERT INTO candidate_replays(id, epoch_id, job_id, candidate_id, "
        "result_candidate_id, kind, disposition, result_json, created_at) "
        "VALUES(?, ?, ?, ?, ?, 'luna', ?, ?, ?)",
        (
            replay_id,
            request["epoch_id"],
            request["job_id"],
            request["candidate_id"],
            result_candidate_id,
            result["decision"],
            store.canonical_json(result),
            stamp,
        ),
    ).rowcount
    if changed != 1:
        raise ValueError("refresh budget changed before completion")
    changed = connection.execute(
        "UPDATE epoch_candidates SET disposition=?, refresh_count=1, result_json=? "
        "WHERE epoch_id=? AND candidate_id=? AND refresh_count=0",
        (
            result["decision"],
            store.canonical_json(result),
            request["epoch_id"],
            request["candidate_id"],
        ),
    ).rowcount
    if changed != 1:
        raise ValueError("epoch refresh allowance changed before completion")
    store.record_event(
        connection,
        "refresh",
        request["id"],
        "refresh-completed",
        {"decision": result["decision"], "result_candidate_id": result_candidate_id},
    )


def commit_refresh_candidate(
    paths: dict[str, Path], request: dict, job: dict, result: dict
) -> dict:
    worktree = paths["worktree"]
    if git(worktree, *("rev-parse", "HEAD")) != request["new_base"]:
        raise ValueError("refresh agent changed Git history")
    git(worktree, *("add", "--all"))
    git(worktree, *(
            "-c",
            "user.name=Vizier Card Agent",
            "-c",
            "user.email=card-agent@vizier.invalid",
            "commit",
            "-m",
            f"Refresh {request['job_id']} onto {request['new_base'][:12]}",
        ))
    commit = git(worktree, *("rev-parse", "HEAD"))
    tree = git(worktree, *("rev-parse", "HEAD^{tree}"))
    git(worktree, *(
            "bundle",
            "create",
            str(paths["bundle"]),
            "HEAD",
            f"^{request['new_base']}",
        ))
    old = request["context"]["old_candidate"]
    return {
        **old,
        "base_commit": request["new_base"],
        "commit": commit,
        "tree": tree,
        "bundle": str(paths["bundle"]),
        "bundle_sha256": store.sha256(paths["bundle"]),
        "changed_paths": sorted(result["changed_paths"]),
        "verification": "candidate-refresh-pending",
        "refreshed_from": request["candidate_id"],
        "refresh_decision": result["decision"],
        "claims": job["claims"],
    }


def start_refresh_attempt(database: Path, request: dict, worker: str) -> str:
    connection = store.connect(database)
    store.create_schema(connection)
    connection.execute("BEGIN IMMEDIATE")
    try:
        row = require_owned_refresh(connection, request["id"], worker)
        number = connection.execute(
            "SELECT COALESCE(MAX(attempt_number), 0) + 1 FROM attempts WHERE job_id=?",
            (request["job_id"],),
        ).fetchone()[0]
        attempt_id = f"{request['id']}-a{number}"
        stamp = store.now()
        state = {"schema_version": 1, "stage": "prepared", "refresh_id": request["id"]}
        connection.execute(
            "INSERT INTO attempts(id, job_id, attempt_number, kind, stage, worker, "
            "base_commit, state_json, started_at, updated_at) "
            "VALUES(?, ?, ?, 'candidate-refresh', 'prepared', ?, ?, ?, ?, ?)",
            (
                attempt_id,
                request["job_id"],
                number,
                worker,
                request["new_base"],
                store.canonical_json(state),
                stamp,
                stamp,
            ),
        )
        connection.execute(
            "UPDATE refresh_requests SET attempt_id=?, updated_at=? WHERE id=?",
            (attempt_id, stamp, row["id"]),
        )
        store.record_event(
            connection,
            "attempt",
            attempt_id,
            "refresh-attempt-started",
            {"refresh_id": request["id"], "worker": worker},
        )
        connection.commit()
        return attempt_id
    except Exception:
        connection.rollback()
        raise
    finally:
        connection.close()


def fail_refresh(
    database: Path, refresh_id: str, attempt_id: str, reason: str
) -> None:
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        with connection:
            row = connection.execute(
                "SELECT status FROM refresh_requests WHERE id=?", (refresh_id,)
            ).fetchone()
            if row is None or row["status"] != "leased":
                return
            store.fail_attempt_if_live(connection, attempt_id, reason)
            stamp = store.now()
            connection.execute(
                "UPDATE refresh_requests SET status='failed', failure_reason=?, "
                "lease_expires_at=NULL, updated_at=?, finished_at=? "
                "WHERE id=? AND status='leased'",
                (reason[:2000], stamp, stamp, refresh_id),
            )
            store.record_event(
                connection,
                "refresh",
                refresh_id,
                "refresh-failed",
                {"reason": reason[:2000]},
            )


def retry(
    database: Path,
    refresh_id: str,
    reason: str,
    *,
    automatic_limit: int | None = None,
) -> None:
    if not reason.strip():
        raise ValueError("refresh retry requires a reason")
    if automatic_limit is not None and automatic_limit < 0:
        raise ValueError("automatic refresh retry limit cannot be negative")
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        with connection:
            row = connection.execute(
                "SELECT r.status, r.retry_count, r.classification, r.candidate_id, "
                "r.job_id, j.status AS job_status, c.status AS candidate_status "
                "FROM refresh_requests r JOIN jobs j ON j.id=r.job_id "
                "JOIN candidates c ON c.id=r.candidate_id WHERE r.id=?",
                (refresh_id,),
            ).fetchone()
            if row is None or row["status"] != "failed":
                raise ValueError("refresh retry requires a failed request")
            if automatic_limit is not None and row["retry_count"] >= automatic_limit:
                raise ValueError("failed refresh exhausted its automatic retry budget")
            if automatic_limit is not None and (
                row["job_status"] != "verified-candidate"
                or row["candidate_status"] != row["classification"]
            ):
                raise ValueError("automatic refresh retry cannot leave explicit review")
            if automatic_limit is None and row["job_status"] == "needs_review":
                changed = connection.execute(
                    "UPDATE jobs SET status='verified-candidate', failure_reason=NULL, "
                    "updated_at=? WHERE id=? AND status='needs_review'",
                    (store.now(), row["job_id"]),
                ).rowcount
                if changed != 1:
                    raise ValueError("refresh review state changed before retry")
                connection.execute(
                    "UPDATE candidates SET status=?, updated_at=? "
                    "WHERE id=? AND status='refresh-failed'",
                    (row["classification"], store.now(), row["candidate_id"]),
                )
            retry_update = (
                ", retry_count=retry_count+1" if automatic_limit is not None else ""
            )
            changed = connection.execute(
                "UPDATE refresh_requests SET status='pending', worker=NULL, "
                "lease_expires_at=NULL, attempt_id=NULL, failure_reason=NULL, "
                f"finished_at=NULL{retry_update}, updated_at=? "
                "WHERE id=? AND status='failed'",
                (store.now(), refresh_id),
            ).rowcount
            if changed != 1:
                raise ValueError("failed refresh changed before retry")
            store.record_event(
                connection,
                "refresh",
                refresh_id,
                "refresh-retried",
                {
                    "reason": reason.strip(),
                    "automatic": automatic_limit is not None,
                    "automatic_limit": automatic_limit,
                },
            )


def exhaust(
    database: Path,
    refresh_id: str,
    reason: str,
    *,
    automatic_limit: int = store.MAX_REFRESH_RETRIES,
) -> None:
    if not reason.strip():
        raise ValueError("refresh exhaustion requires a reason")
    if automatic_limit < 0:
        raise ValueError("automatic refresh retry limit cannot be negative")
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        with connection:
            row = connection.execute(
                "SELECT r.status, r.retry_count, r.candidate_id, r.job_id, "
                "j.status AS job_status, c.status AS candidate_status "
                "FROM refresh_requests r JOIN jobs j ON j.id=r.job_id "
                "JOIN candidates c ON c.id=r.candidate_id WHERE r.id=?",
                (refresh_id,),
            ).fetchone()
            if row is None or row["status"] != "failed":
                raise ValueError("refresh exhaustion requires a failed request")
            if row["retry_count"] < automatic_limit:
                raise ValueError("refresh still has an automatic retry available")
            if (
                row["job_status"] == "needs_review"
                and row["candidate_status"] == "refresh-failed"
            ):
                return
            changed = connection.execute(
                "UPDATE jobs SET status='needs_review', failure_reason=?, worker=NULL, "
                "lease_expires_at=NULL, validation_worker=NULL, "
                "validation_lease_expires_at=NULL, updated_at=? "
                "WHERE id=? AND status='verified-candidate'",
                (
                    f"refresh-exhausted: {reason.strip()}"[:2000],
                    store.now(),
                    row["job_id"],
                ),
            ).rowcount
            if changed != 1:
                raise ValueError("refresh job changed before exhaustion")
            connection.execute(
                "UPDATE candidates SET status='refresh-failed', updated_at=? "
                "WHERE id=?",
                (store.now(), row["candidate_id"]),
            )
            store.record_event(
                connection,
                "refresh",
                refresh_id,
                "refresh-exhausted",
                {
                    "reason": reason.strip(),
                    "retry_count": row["retry_count"],
                    "automatic_limit": automatic_limit,
                },
            )


def owned_request(database: Path, refresh_id: str, worker: str) -> dict:
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        row = require_owned_refresh(connection, refresh_id, worker)
        return refresh_envelope(connection, row["id"])


def require_owned_refresh(
    connection: sqlite3.Connection, refresh_id: str, worker: str
) -> sqlite3.Row:
    row = connection.execute(
        "SELECT * FROM refresh_requests WHERE id=?", (refresh_id,)
    ).fetchone()
    if row is None or row["status"] != "leased" or row["worker"] != worker:
        raise ValueError("worker does not own this refresh lease")
    return row


def refresh_envelope(connection: sqlite3.Connection, refresh_id: str) -> dict:
    row = connection.execute(
        "SELECT * FROM refresh_requests WHERE id=?", (refresh_id,)
    ).fetchone()
    return {
        "id": row["id"],
        "epoch_id": row["epoch_id"],
        "candidate_id": row["candidate_id"],
        "job_id": row["job_id"],
        "new_base": row["new_base"],
        "classification": row["classification"],
        "worker": row["worker"],
        "context": json.loads(row["context_json"]),
    }


def refresh_status(database: Path, refresh_id: str | None) -> dict:
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        if refresh_id is None:
            rows = connection.execute(
                "SELECT id, epoch_id, job_id, classification, status, worker, "
                "failure_reason FROM refresh_requests ORDER BY created_at, id"
            ).fetchall()
            return {"refreshes": [dict(row) for row in rows]}
        row = connection.execute(
            "SELECT * FROM refresh_requests WHERE id=?", (refresh_id,)
        ).fetchone()
        if row is None:
            raise ValueError(f"unknown refresh: {refresh_id}")
        return dict(row)


def refresh_result_contract(request: dict, job: dict) -> dict:
    return {
        "contract": "card-edit-refresh-result-v1",
        "schema_version": 1,
        "refresh_id": request["id"],
        "candidate_id": request["candidate_id"],
        "decisions": sorted(DECISIONS),
        "allowed_paths": job["path_grant"]["exact"],
        "case_ids": sorted(
            job["evidence"]["foundation_cases"] + job["evidence"]["set_cases"]
        ),
        "test_filters": sorted(
            job["evidence"]["compiler_tests"]
            + job["evidence"]["roundtrip_tests"]
            + job["evidence"]["runtime_tests"]
        ),
    }


def owner_excerpts(worktree: Path, job: dict) -> list[dict]:
    paths = [
        *job["path_grant"]["exact"],
        *job.get("examples", []),
    ]
    excerpts = []
    for value in paths:
        path = worktree / value
        if not path.is_file() or path.stat().st_size > 128 * 1024:
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        excerpts.append({"path": value, "text": "\n".join(text.splitlines()[:80])})
        if len(excerpts) >= 8:
            break
    return excerpts


def run_tools(job: Path, worktree: Path, environment: dict[str, str], command: str) -> None:
    bounded_run(
        ("python3", str(ROOT / "scripts" / "card-agent-tools.py"), command),
        cwd=worktree,
        env={
            **environment,
            "VIZIER_CARD_AGENT_JOB": str(job),
            "VIZIER_CARD_AGENT_EXECUTOR": "1",
        },
        check=True,
        timeout=7200,
    )


def refresh_environment(paths: dict[str, Path], job: dict) -> dict[str, str]:
    environment = build_environment()
    environment.update(
        {
            "VIZIER_CARD_AGENT_JOB": str(paths["job"]),
            "VIZIER_CARD_AGENT_PROMPT_PATH": str(paths["prompt"]),
            "VIZIER_CARD_AGENT_THREAD_PATH": str(paths["thread"]),
            "VIZIER_CARD_AGENT_GOAL_STATUS_PATH": str(paths["goal"]),
            "VIZIER_CARD_AGENT_GOAL_FILE": str(GOAL),
            "VIZIER_CARD_AGENT_TOOL_STATE": str(paths["tool_state"]),
            "VIZIER_CARD_AGENT_MODEL": "gpt-6-luna",
            "VIZIER_CARD_AGENT_REASONING_EFFORT": "max",
            "VIZIER_CARD_AGENT_SANDBOX": "workspace-write",
            "VIZIER_CARD_AGENT_EXECUTOR": "0",
            "CARGO_TARGET_DIR": str(ROOT / "target" / "card-agent-edit"),
        }
    )
    return environment


def refresh_paths(
    state_dir: Path, refresh_id: str, attempt_id: str
) -> dict[str, Path]:
    directory = state_dir / "refreshes" / refresh_id / "attempts" / attempt_id
    return {
        "directory": directory,
        "worktree": directory / "worktree",
        "job": directory / "job.json",
        "context": directory / "context.json",
        "patch": directory / "old.patch",
        "preparation": directory / "preparation.json",
        "prompt": directory / "prompt.txt",
        "result": directory / "result.json",
        "log": directory / "agent.log",
        "thread": directory / "thread.json",
        "goal": directory / "goal.json",
        "tool_state": directory / "tool-state.json",
        "bundle": directory / "candidate.bundle",
    }


def changed_paths(worktree: Path, base: str) -> list[str]:
    tracked = git(worktree, *("diff", "--no-renames", "--name-only", "--diff-filter=ACMD", base))
    untracked = git(worktree, *("ls-files", "--others", "--exclude-standard"))
    return sorted(set(lines(tracked)) | set(lines(untracked)))


def diff_digest(worktree: Path, base: str) -> str:
    process = subprocess.run(
        ("git", "diff", "--binary", base),
        cwd=worktree,
        check=True,
        stdout=subprocess.PIPE,
    )
    return hashlib.sha256(process.stdout).hexdigest()


def cherry_pick(
    worktree: Path, commit: str, *, no_commit: bool
) -> subprocess.CompletedProcess:
    command = [
        "git",
        "-c",
        "user.name=Vizier Card Agent",
        "-c",
        "user.email=card-agent@vizier.invalid",
        "cherry-pick",
    ]
    if no_commit:
        command.append("--no-commit")
    command.append(commit)
    return subprocess.run(
        command,
        cwd=worktree,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )


def remove_worktree(repo: Path, worktree: Path) -> None:
    if worktree.exists():
        subprocess.run(
            ("git", "worktree", "remove", "--force", str(worktree)),
            cwd=repo,
            check=False,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )


def shell_quote(path: Path) -> str:
    import shlex

    return shlex.quote(str(path))


def lines(value: str) -> list[str]:
    return [line for line in value.splitlines() if line]


def validate_commit(value: str) -> None:
    if re.fullmatch(r"[0-9a-f]{40}", value) is None:
        raise ValueError("commit must be a 40-character lowercase hash")


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except OperationalFailure as error:
        print(f"card refresh admission paused: {error}", file=sys.stderr)
        raise SystemExit(OPERATIONAL_EXIT) from error
    except (
        OSError,
        ValueError,
        KeyError,
        json.JSONDecodeError,
        sqlite3.Error,
        subprocess.SubprocessError,
    ) as error:
        print(f"card-agent refresh failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
