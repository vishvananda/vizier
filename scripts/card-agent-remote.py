#!/usr/bin/env python3
"""Mirror card-agent status and import idempotent operator requests."""

from __future__ import annotations

import argparse
from contextlib import closing
import importlib.util
import json
import os
from pathlib import Path
import sqlite3
import sys
import urllib.error
import urllib.parse
import urllib.request

import card_agent_store as store
from card_agent_paths import ROOT


DEFAULT_BATCH = 100
VALID_ACTIONS = frozenset(
    {"approve", "pause", "prioritize", "release-owner", "reserve-owner", "resume", "retry"}
)


def main() -> int:
    parser = argument_parser()
    arguments = parser.parse_args()
    token = arguments.token or os.environ.get("VIZIER_CARD_QUEUE_SYNC_TOKEN")
    if token is None or len(token) < 24:
        parser.error("set VIZIER_CARD_QUEUE_SYNC_TOKEN or pass --token")
    if arguments.command == "push":
        result = push(arguments.database, arguments.url, token, arguments.limit)
    elif arguments.command == "pull":
        result = pull(arguments.database, arguments.url, token, arguments.limit)
    elif arguments.command == "sync":
        result = {
            "push": push(arguments.database, arguments.url, token, arguments.limit),
            "pull": pull(arguments.database, arguments.url, token, arguments.limit),
        }
    else:
        result = remote_status(arguments.database)
    print(json.dumps(result, indent=2, sort_keys=True))
    return 0


def argument_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)
    for name in ("push", "pull", "sync"):
        command = subparsers.add_parser(name)
        command.add_argument("database", type=Path)
        command.add_argument("--url", required=True)
        command.add_argument("--token")
        command.add_argument("--limit", type=int, default=DEFAULT_BATCH)
    status = subparsers.add_parser("status")
    status.add_argument("database", type=Path)
    status.add_argument("--token")
    return parser


def push(database: Path, remote_url: str, token: str, limit: int = DEFAULT_BATCH) -> dict:
    if not 1 <= limit <= 200:
        raise ValueError("push limit must be between 1 and 200")
    normalized = normalize_url(remote_url)
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        coordinator_id = identity(connection)
        rows = connection.execute(
            "SELECT o.id AS outbox_id, o.event_id, e.* FROM outbox o "
            "JOIN events e ON e.id=o.event_id WHERE o.status='pending' "
            "ORDER BY o.event_id LIMIT ?",
            (limit,),
        ).fetchall()
        head = int(connection.execute("SELECT COALESCE(MAX(id), 0) FROM events").fetchone()[0])
        payload = {
            "schema_version": 1,
            "coordinator_id": coordinator_id,
            "source_head_event_id": head,
            "source_observed_at": store.now(),
            "events": [event_projection(connection, coordinator_id, row) for row in rows],
        }
    try:
        response = request_json(normalized + "/v1/sync/events", token, payload)
        if response.get("accepted") != len(rows):
            raise RuntimeError("remote acknowledged the wrong event count")
    except Exception as error:
        with closing(store.connect(database)) as connection:
            store.create_schema(connection)
            with connection:
                connection.executemany(
                    "UPDATE outbox SET attempts=attempts+1, last_error=?, updated_at=? "
                    "WHERE id=? AND status='pending'",
                    [(bounded_error(error), store.now(), row["outbox_id"]) for row in rows],
                )
        raise
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        with connection:
            connection.executemany(
                "UPDATE outbox SET status='delivered', attempts=attempts+1, last_error=NULL, "
                "delivered_at=?, updated_at=? WHERE id=? AND status='pending'",
                [(store.now(), store.now(), row["outbox_id"]) for row in rows],
            )
            touch_sync(connection, normalized, push=True)
    return {"coordinator_id": coordinator_id, "sent": len(rows), "source_head_event_id": head}


def pull(database: Path, remote_url: str, token: str, limit: int = DEFAULT_BATCH) -> dict:
    if not 1 <= limit <= 100:
        raise ValueError("pull limit must be between 1 and 100")
    normalized = normalize_url(remote_url)
    response = request_json(
        normalized + "/v1/sync/requests?" + urllib.parse.urlencode({"limit": limit}),
        token,
    )
    requests = response.get("requests")
    if response.get("schema_version") != 1 or not isinstance(requests, list):
        raise RuntimeError("remote returned an invalid operator inbox")
    results = []
    for request in requests:
        result = import_and_apply(database, request)
        try:
            request_json(
                normalized + "/v1/sync/requests/" + urllib.parse.quote(result["id"]) + "/imported",
                token,
                {"status": result["status"], "result": result["result"]},
            )
        except Exception as error:
            result = {**result, "acknowledged": False, "ack_error": bounded_error(error)}
        else:
            result = {**result, "acknowledged": True}
        results.append(result)
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        with connection:
            touch_sync(connection, normalized, pull=True)
    return {"received": len(requests), "requests": results}


def import_and_apply(database: Path, value: object) -> dict:
    request = parse_operator_request(value)
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        connection.execute("BEGIN IMMEDIATE")
        try:
            existing = connection.execute(
                "SELECT status, result_json, error FROM remote_operator_requests "
                "WHERE remote_request_id=? OR idempotency_key=?",
                (request["id"], request["idempotency_key"]),
            ).fetchone()
            if existing is not None:
                connection.rollback()
                return {
                    "id": request["id"],
                    "status": existing["status"],
                    "result": json.loads(existing["result_json"] or "{}"),
                    "duplicate": True,
                }
            stamp = store.now()
            connection.execute(
                "INSERT INTO remote_operator_requests(remote_request_id, idempotency_key, "
                "action, target_type, target_id, payload_json, actor, remote_created_at, "
                "status, imported_at) VALUES(?, ?, ?, ?, ?, ?, ?, ?, 'imported', ?)",
                (
                    request["id"], request["idempotency_key"], request["action"],
                    request["target_type"], request["target_id"],
                    store.canonical_json(request["payload"]), request["actor"],
                    request["created_at"], stamp,
                ),
            )
            try:
                result = apply_operator_request(connection, request)
                status = "applied"
                error = None
            except (KeyError, TypeError, ValueError, sqlite3.IntegrityError) as failure:
                result = {"error": bounded_error(failure)}
                status = "rejected"
                error = bounded_error(failure)
            connection.execute(
                "UPDATE remote_operator_requests SET status=?, result_json=?, error=?, "
                "applied_at=? WHERE remote_request_id=? AND status='imported'",
                (status, store.canonical_json(result), error, store.now(), request["id"]),
            )
            store.record_event(
                connection,
                "operator-request",
                request["id"],
                "operator-request-" + status,
                {
                    "action": request["action"],
                    "target_type": request["target_type"],
                    "target_id": request["target_id"],
                    "actor": request["actor"],
                    "result": result,
                },
            )
            connection.commit()
        except Exception:
            connection.rollback()
            raise
    return {"id": request["id"], "status": status, "result": result, "duplicate": False}


def apply_operator_request(connection: sqlite3.Connection, request: dict) -> dict:
    action = request["action"]
    target_type = request["target_type"]
    target_id = request["target_id"]
    payload = request["payload"]
    stamp = store.now()
    if action in {"pause", "resume"}:
        if target_type != "queue" or target_id != "global":
            raise ValueError("pause and resume require queue/global")
        paused = action == "pause"
        reason = required_string(payload, "reason", 1, 500) if paused else ""
        connection.execute(
            "UPDATE queue_control SET leasing_paused=?, reason=?, updated_at=? WHERE singleton=1",
            (int(paused), reason, stamp),
        )
        store.record_event(
            connection, "queue", "global", "leases-paused" if paused else "leases-resumed",
            {"reason": reason},
        )
        return {"leasing_paused": paused, "reason": reason}
    if action == "prioritize":
        require_target(target_type, "job")
        priority = payload.get("priority")
        if not isinstance(priority, int) or not 0 <= priority <= 1000:
            raise ValueError("priority must be an integer from 0 through 1000")
        changed = connection.execute(
            "UPDATE jobs SET priority=?, updated_at=? WHERE id=? AND status IN "
            "('proposed', 'blocked-base', 'queued')",
            (priority, stamp, target_id),
        ).rowcount
        if changed != 1:
            raise ValueError("only inactive proposed or queued jobs can be prioritized")
        store.record_event(connection, "job", target_id, "job-prioritized", {"priority": priority})
        return {"priority": priority}
    if action in {"reserve-owner", "release-owner"}:
        require_target(target_type, "owner")
        if ":" not in target_id:
            raise ValueError("owner target must be a claim key")
        if action == "release-owner":
            connection.execute("DELETE FROM owner_reservations WHERE claim_key=?", (target_id,))
            store.record_event(connection, "owner-reservation", target_id, "owner-released", {})
            return {"released": target_id}
        owner = required_string(payload, "owner", 1, 128)
        reason = required_string(payload, "reason", 1, 500)
        expires = payload.get("expires_epoch")
        if expires is not None and (not isinstance(expires, int) or expires < 1):
            raise ValueError("expires_epoch must be a positive integer")
        connection.execute(
            "INSERT INTO owner_reservations(claim_key, owner, reason, expires_epoch, "
            "created_at, updated_at) VALUES(?, ?, ?, ?, ?, ?) ON CONFLICT(claim_key) "
            "DO UPDATE SET owner=excluded.owner, reason=excluded.reason, "
            "expires_epoch=excluded.expires_epoch, updated_at=excluded.updated_at",
            (target_id, owner, reason, expires, stamp, stamp),
        )
        store.record_event(
            connection, "owner-reservation", target_id, "owner-reserved",
            {"owner": owner, "reason": reason, "expires_epoch": expires},
        )
        return {"reserved": target_id, "owner": owner, "expires_epoch": expires}
    if action == "retry":
        require_target(target_type, "job")
        reason = required_string(payload, "reason", 1, 500)
        row = connection.execute(
            "SELECT j.*, w.green_base FROM jobs j JOIN waves w ON w.id=j.wave_id WHERE j.id=?",
            (target_id,),
        ).fetchone()
        if row is None:
            raise ValueError("unknown job")
        refresh = connection.execute(
            "SELECT r.*, c.status AS candidate_status FROM refresh_requests r "
            "JOIN candidates c ON c.id=r.candidate_id "
            "WHERE r.job_id=? AND r.status='failed' "
            "ORDER BY r.created_at DESC, r.id DESC LIMIT 1",
            (target_id,),
        ).fetchone()
        if (
            row["status"] == "needs_review"
            and refresh is not None
            and refresh["candidate_status"] == "refresh-failed"
        ):
            target = "pending"
            changed = connection.execute(
                "UPDATE jobs SET status='verified-candidate', failure_reason=NULL, "
                "updated_at=? WHERE id=? AND status='needs_review'",
                (stamp, target_id),
            ).rowcount
            if changed != 1:
                raise ValueError("refresh job changed before retry")
            changed = connection.execute(
                "UPDATE candidates SET status=?, updated_at=? "
                "WHERE id=? AND status='refresh-failed'",
                (refresh["classification"], stamp, refresh["candidate_id"]),
            ).rowcount
            if changed != 1:
                raise ValueError("refresh candidate changed before retry")
            changed = connection.execute(
                "UPDATE refresh_requests SET status='pending', worker=NULL, "
                "lease_expires_at=NULL, attempt_id=NULL, failure_reason=NULL, "
                "finished_at=NULL, updated_at=? WHERE id=? AND status='failed'",
                (stamp, refresh["id"]),
            ).rowcount
            if changed != 1:
                raise ValueError("refresh request changed before retry")
            store.record_event(
                connection,
                "refresh",
                refresh["id"],
                "refresh-retried",
                {"reason": reason, "automatic": False, "automatic_limit": None},
            )
            result = {"status": target, "refresh_id": refresh["id"]}
        elif row["status"] == "needs_review":
            raise ValueError("reviewed semantic or source drift must be replanned locally")
        elif row["status"] == "verification-failed" and row["candidate_json"] is not None:
            target = "candidate-unverified"
            changed = connection.execute(
                "UPDATE jobs SET status=?, failure_reason=NULL, validation_worker=NULL, "
                "validation_lease_expires_at=NULL, verification_json=NULL, updated_at=? "
                "WHERE id=? AND status='verification-failed'",
                (target, stamp, target_id),
            ).rowcount
            if changed != 1:
                raise ValueError("validation changed before retry")
            result = {"status": target}
        elif row["status"] in {
            "failed", "verification-failed", "needs_foundation", "refused"
        }:
            target = "queued" if row["kind"] == "investigation" or row["green_base"] else "blocked-base"
            changed = connection.execute(
                "UPDATE jobs SET status=?, worker=NULL, lease_expires_at=NULL, "
                "result_json=NULL, candidate_json=NULL, failure_reason=NULL, "
                "validation_worker=NULL, validation_lease_expires_at=NULL, "
                "verification_json=NULL, updated_at=? WHERE id=? AND status=?",
                (target, stamp, target_id, row["status"]),
            ).rowcount
            if changed != 1:
                raise ValueError("job changed before retry")
            result = {"status": target}
        else:
            raise ValueError("job is not retryable")
        store.record_event(
            connection,
            "job",
            target_id,
            "job-retried",
            {"to": target, "reason": reason},
        )
        return result
    if action == "approve":
        require_target(target_type, "planner-run")
        return approve_planner_run(connection, target_id)
    raise ValueError("unsupported operator action")


def approve_planner_run(connection: sqlite3.Connection, run_id: str) -> dict:
    planner = load_script("card_agent_global_remote", ROOT / "scripts" / "card_agent_global.py")
    run = connection.execute(
        "SELECT * FROM planner_runs WHERE id=? AND status='shadow'", (run_id,)
    ).fetchone()
    if run is None:
        raise ValueError("planner run is absent or already activated")
    report = json.loads(run["selection_json"])
    snapshot = planner.planning_snapshot(connection, report["base_commit"])
    if snapshot["digest"] != report["input_digest"]:
        raise ValueError("planner inputs changed; create a new plan")
    selected_ids = [row["job_id"] for row in report["selected"]]
    jobs = []
    for job_id in selected_ids:
        row = connection.execute(
            "SELECT job_json FROM jobs WHERE id=? AND status='proposed'", (job_id,)
        ).fetchone()
        if row is None:
            raise ValueError(f"proposal changed before activation: {job_id}")
        jobs.append(json.loads(row["job_json"]))
    planner.ensure_conflict_free(jobs)
    for job in jobs:
        planner.acquire_job_claims(connection, job)
        connection.execute(
            "UPDATE jobs SET status='queued', updated_at=? WHERE id=? AND status='proposed'",
            (store.now(), job["job_id"]),
        )
        store.record_event(
            connection, "job", job["job_id"], "job-activated", {"planner_run": run_id}
        )
    connection.execute(
        "UPDATE planner_runs SET status='activated', activated_at=? WHERE id=? AND status='shadow'",
        (store.now(), run_id),
    )
    store.record_event(connection, "planner-run", run_id, "plan-activated", {"jobs": selected_ids})
    return {"run_id": run_id, "activated": selected_ids}


def event_projection(
    connection: sqlite3.Connection, coordinator_id: str, row: sqlite3.Row
) -> dict:
    event_id = int(row["event_id"])
    return {
        "idempotency_key": f"{coordinator_id}:{event_id}",
        "coordinator_id": coordinator_id,
        "source_event_id": event_id,
        "entity_type": row["entity_type"],
        "entity_id": row["entity_id"],
        "event_type": row["event_type"],
        "payload": json.loads(row["payload_json"]),
        "snapshot": entity_snapshot(connection, row["entity_type"], row["entity_id"]),
        "source_created_at": row["created_at"],
    }


def entity_snapshot(
    connection: sqlite3.Connection, entity_type: str, entity_id: str
) -> dict | None:
    if entity_type == "job":
        row = connection.execute(
            "SELECT id, kind, route, priority, status, worker, lease_expires_at, "
            "validation_worker, validation_lease_expires_at, failure_reason, updated_at, "
            "automatic_edit_retries, automatic_validation_retries "
            "FROM jobs WHERE id=?", (entity_id,),
        ).fetchone()
        if row is None:
            return None
        value = dict(row)
        value["sets"] = [entry[0] for entry in connection.execute(
            "SELECT set_code FROM job_sets WHERE job_id=? ORDER BY set_code", (entity_id,)
        ).fetchall()]
        value["cards"] = [dict(entry) for entry in connection.execute(
            "SELECT oracle_id, set_code FROM job_cards WHERE job_id=? ORDER BY set_code, oracle_id",
            (entity_id,),
        ).fetchall()]
        return value
    query = {
        "set": ("SELECT set_code AS id, total_cards, implemented_cards, audit_digest, updated_at FROM set_inventory WHERE set_code=?", "set_code"),
        "capability": ("SELECT id, current_revision, updated_at FROM capabilities WHERE id=?", "id"),
        "epoch": ("SELECT id, epoch_number, status, base_commit, cutoff_at, integration_head, delivery_commit, updated_at FROM epochs WHERE id=?", "id"),
        "candidate": ("SELECT id, job_id, generation, base_commit, commit_hash, status, updated_at FROM candidates WHERE id=?", "id"),
        "validation": ("SELECT id, candidate_id, status, worker, lease_expires_at, failure_reason, updated_at FROM validations WHERE id=?", "id"),
        "attempt": ("SELECT id, job_id, kind, stage AS status, worker, base_commit, updated_at FROM attempts WHERE id=?", "id"),
        "refresh": ("SELECT id, epoch_id, job_id, classification, status, worker, failure_reason, updated_at FROM refresh_requests WHERE id=?", "id"),
        "planner-run": ("SELECT id, status, base_commit, requested_slots, available_slots, created_at AS updated_at FROM planner_runs WHERE id=?", "id"),
        "wave": ("SELECT id, set_code, base_commit, green_base, created_at AS updated_at FROM waves WHERE id=?", "id"),
        "phase": ("SELECT id, phase, status, created_at AS updated_at FROM phase_runs WHERE id=?", "id"),
        "owner-reservation": ("SELECT claim_key AS id, owner, reason, expires_epoch, updated_at FROM owner_reservations WHERE claim_key=?", "claim_key"),
        "epoch-build": (
            "SELECT id, epoch_id, status, executor, branch, frozen_base, publication_base, "
            "delivery_commit, rebase_count, failure_reason, updated_at FROM epoch_builds WHERE id=?",
            "id",
        ),
        "workflow-review": (
            "SELECT r.id, r.status, r.start_commit, r.end_commit, r.workflow_versions_json, "
            "r.updated_at, x.rebase_base_commit, x.dark_head_commit, x.rebased_commit, "
            "x.report_digest AS rebase_report_digest FROM workflow_reviews r "
            "LEFT JOIN workflow_reconciliations x ON x.review_id=r.id WHERE r.id=?",
            "id",
        ),
        "workflow-finding": (
            "SELECT id, source, finding_class, summary, decision AS status, owner, "
            "adopted_version, updated_at FROM workflow_findings WHERE id=?",
            "id",
        ),
        "canary": (
            "SELECT c.id, CASE WHEN x.status='failed' THEN 'comparison-failed' "
            "WHEN x.status='not-comparable' THEN 'comparison-required' "
            "ELSE c.status END AS status, c.status AS run_status, c.review_id, "
            "c.initial_base, c.current_base, "
            "c.target_epochs, c.completed_epochs, c.failure_reason, c.updated_at, "
            "x.status AS comparison_status FROM canary_runs c LEFT JOIN "
            "canary_comparisons x ON x.canary_id=c.id WHERE c.id=?",
            "id",
        ),
        "operator-request": (
            "SELECT remote_request_id AS id, action, target_type, target_id, actor, "
            "status, error, imported_at AS updated_at FROM remote_operator_requests "
            "WHERE remote_request_id=?",
            "remote_request_id",
        ),
    }.get(entity_type)
    if query is not None:
        row = connection.execute(query[0], (entity_id,)).fetchone()
        if row is None:
            return None
        value = dict(row)
        if entity_type == "workflow-review":
            value["sets"] = [
                entry[0]
                for entry in connection.execute(
                    "SELECT set_code FROM workflow_review_sets WHERE review_id=? "
                    "ORDER BY set_code",
                    (entity_id,),
                ).fetchall()
            ]
        return value
    if entity_type == "queue":
        row = connection.execute(
            "SELECT leasing_paused, reason, lease_authority, updated_at "
            "FROM queue_control WHERE singleton=1"
        ).fetchone()
        return {"id": "global", "status": "paused" if row["leasing_paused"] else "running", **dict(row)}
    return {"id": entity_id, "updated_at": store.now()}


def remote_status(database: Path) -> dict:
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        return {
            "coordinator_id": identity(connection),
            "outbox": [dict(row) for row in connection.execute(
                "SELECT status, COUNT(*) AS count, COALESCE(MAX(attempts), 0) AS max_attempts "
                "FROM outbox GROUP BY status ORDER BY status"
            ).fetchall()],
            "operator_requests": [dict(row) for row in connection.execute(
                "SELECT status, COUNT(*) AS count FROM remote_operator_requests "
                "GROUP BY status ORDER BY status"
            ).fetchall()],
            "remotes": [dict(row) for row in connection.execute(
                "SELECT * FROM remote_sync_state ORDER BY remote_url"
            ).fetchall()],
        }


def request_json(url: str, token: str, payload: object | None = None) -> dict:
    data = None if payload is None else store.canonical_json(payload).encode("utf-8")
    request = urllib.request.Request(
        url,
        data=data,
        method="GET" if data is None else "POST",
        headers={
            "authorization": f"Bearer {token}",
            "accept": "application/json",
            **({"content-type": "application/json"} if data is not None else {}),
        },
    )
    try:
        with urllib.request.urlopen(request, timeout=20) as response:
            value = json.loads(response.read().decode("utf-8"))
    except urllib.error.HTTPError as error:
        detail = error.read(4096).decode("utf-8", errors="replace")
        raise RuntimeError(f"remote request failed with HTTP {error.code}: {detail}") from error
    if not isinstance(value, dict):
        raise RuntimeError("remote returned a non-object response")
    return value


def parse_operator_request(value: object) -> dict:
    if not isinstance(value, dict):
        raise ValueError("operator request is not an object")
    required = ("id", "idempotency_key", "action", "target_type", "target_id", "actor", "created_at")
    if any(not isinstance(value.get(key), str) or not value[key] for key in required):
        raise ValueError("operator request has invalid identity fields")
    if value["action"] not in VALID_ACTIONS or not isinstance(value.get("payload"), dict):
        raise ValueError("operator request has an invalid action or payload")
    return value


def identity(connection: sqlite3.Connection) -> str:
    return str(connection.execute(
        "SELECT coordinator_id FROM coordinator_identity WHERE singleton=1"
    ).fetchone()[0])


def touch_sync(
    connection: sqlite3.Connection, remote_url: str, *, push: bool = False, pull: bool = False
) -> None:
    stamp = store.now()
    connection.execute(
        "INSERT INTO remote_sync_state(remote_url, last_pull_at, last_push_at, updated_at) "
        "VALUES(?, ?, ?, ?) ON CONFLICT(remote_url) DO UPDATE SET "
        "last_pull_at=COALESCE(excluded.last_pull_at, last_pull_at), "
        "last_push_at=COALESCE(excluded.last_push_at, last_push_at), updated_at=excluded.updated_at",
        (remote_url, stamp if pull else None, stamp if push else None, stamp),
    )


def normalize_url(value: str) -> str:
    parsed = urllib.parse.urlparse(value)
    if parsed.scheme not in {"http", "https"} or not parsed.netloc or parsed.query or parsed.fragment:
        raise ValueError("remote URL must be an HTTP(S) origin and path")
    return value.rstrip("/")


def load_script(name: str, path: Path):
    specification = importlib.util.spec_from_file_location(name, path)
    if specification is None or specification.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(specification)
    sys.modules[name] = module
    specification.loader.exec_module(module)
    return module


def require_target(actual: str, expected: str) -> None:
    if actual != expected:
        raise ValueError(f"action requires target type {expected}")


def required_string(value: dict, key: str, minimum: int, maximum: int) -> str:
    item = value.get(key)
    if not isinstance(item, str) or not minimum <= len(item.strip()) <= maximum:
        raise ValueError(f"{key} is invalid")
    return item.strip()


def bounded_error(error: Exception) -> str:
    return str(error).replace("\x00", "")[:2000]


if __name__ == "__main__":
    raise SystemExit(main())
