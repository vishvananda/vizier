"""Fence a returned read-only executor failure without inventing a verdict.

This permits another distinct source only. It neither proves host-wide process
quiescence nor releases ownership: the exact old lease is revoked, so any late
output remains inadmissible. The source and model attempt stay spent unchanged.
"""

import json
import re

import card_agent_foundation_intake_contract as contract
import card_agent_store as store
from card_agent_epoch_repair import require_quiescent_jobs
from card_agent_profiles import trusted_runtime_execution
from card_agent_review import digest

ACK = "card-foundation-failure-ack-v1"


def acknowledge(db, job_id, attempt_id, repo, authority):
    """Only a checked returned attempt with recorded model work may continue."""
    from card_agent_foundation_intake import retained_packet
    from card_agent_lanes import job_membership
    from card_agent_usage import counts, SOURCE_BACKENDS, THREAD, trusted_models
    member = job_membership(db, job_id)
    if not member:
        raise ValueError("foundation failure acknowledgement requires its exact lane")
    row, plan = retained_packet(db, job_id, repo, authority=authority, lane_id=member["lane_id"],
        generation=member["generation"], include_paused=True)
    proof = require_terminal(db, row, plan)
    attempt = db.execute("SELECT * FROM attempts WHERE id=?", (attempt_id,)).fetchone()
    if proof["attempt_id"] != attempt_id or not attempt:
        raise ValueError("foundation failure acknowledgement belongs to another attempt")
    usage = json.loads(attempt["state_json"]).get("usage")
    tokens = counts(usage)
    if (not tokens or min(tokens["input_tokens"], tokens["output_tokens"]) <= 0
            or usage.get("contract") != "card-agent-usage-v1" or usage.get("status") not in {"recorded", "partial"}
            or usage.get("source") not in SOURCE_BACKENDS or not isinstance(usage.get("thread_id"), str)
            or not THREAD.fullmatch(usage["thread_id"]) or not isinstance(usage.get("source_sha256"), str)
            or not re.fullmatch(r"[0-9a-f]{64}", usage["source_sha256"])
            or not trusted_models(usage)):
        raise ValueError("foundation failure cannot prove returned model work; listener must stop")
    return {"contract": ACK, **proof, "job_digest": digest(plan), "worker": attempt["worker"],
            "reason": row["failure_reason"], "usage_digest": digest(usage)}


def acknowledged(value, job, attempt_id, worker, reason, usage):
    """Check the exact trusted bridge acknowledgement; missing proof stops."""
    if not isinstance(value, dict):
        return False
    header, _ = contract.context(job)
    expected = {"contract": ACK, "disposition": "terminal-executor-failure", "job_id": job["job_id"],
        "attempt_id": attempt_id, "source_digest": header["source_digest"], "job_digest": digest(job),
        "worker": worker, "reason": reason, "usage_digest": digest(usage),
        "retry_authorized": False, "implementation_authorized": False}
    return (set(value) == set(expected) | {"execution_digest", "failure_event_id"}
        and all(value[key] == item for key, item in expected.items())
        and value["retry_authorized"] is False and value["implementation_authorized"] is False
        and type(value["failure_event_id"]) is int and value["failure_event_id"] > 0
        and isinstance(value["execution_digest"], str) and re.fullmatch(r"[0-9a-f]{64}", value["execution_digest"]) is not None)


def execution_boundary(db, job_id):
    """DB-only evidence used both by the validator and intake's short CAS."""
    def rows(sql, args=(job_id,)):
        return [dict(row) for row in db.execute(sql, args)]
    return {
        "job": rows("SELECT * FROM jobs WHERE id=?"),
        "attempts": rows("SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number"),
        "events": rows("SELECT * FROM events WHERE (entity_type='job' AND entity_id=?) OR "
            "(entity_type='attempt' AND entity_id IN (SELECT id FROM attempts WHERE job_id=?)) ORDER BY id",
            (job_id, job_id)),
        "claims": rows("SELECT * FROM claims WHERE job_id=? ORDER BY claim_key"),
        "reservations": rows("SELECT * FROM owner_reservations WHERE owner=? ORDER BY claim_key"),
        "candidates": rows("SELECT * FROM candidates WHERE job_id=? ORDER BY id"),
        "worksets": rows("SELECT * FROM card_worksets WHERE review_job_id=? ORDER BY source_id"),
        "refreshes": rows("SELECT * FROM refresh_requests WHERE job_id=? ORDER BY id"),
    }


def require_terminal(db, row, plan):
    """Caller first checks the immutable retained foundation/source packet."""
    header, _ = contract.context(plan)
    saved = execution_boundary(db, plan["job_id"])
    require_quiescent_jobs(db, [plan["job_id"], header["source_id"]])
    if (saved["job"] != [dict(row)] or row["kind"] != "supervisor" or row["status"] != "failed"
            or any(row[key] is not None for key in ("result_json", "candidate_json", "worker", "lease_expires_at",
                    "validation_worker", "validation_lease_expires_at", "verification_json"))
            or row["automatic_edit_retries"] or row["automatic_validation_retries"]
            or len(saved["attempts"]) != 1
            or any(saved[key] for key in ("claims", "reservations", "candidates", "worksets", "refreshes"))):
        raise ValueError("foundation failure lacks an exact terminal unowned review boundary")
    attempt = saved["attempts"][0]
    state = json.loads(attempt["state_json"])
    reason = row["failure_reason"]
    if (attempt["attempt_number"] != 1 or attempt["kind"] != "supervisor"
            or attempt["stage"] != "executor-failed" or not attempt["finished_at"]
            or attempt["base_commit"] != plan["base_ref"] or not isinstance(reason, str)
            # Exit 3 is a rejected model result, not an executor failure.
            or not re.fullmatch(r"executor exited 2; retained /[^\n]+/" + re.escape(attempt["id"]), reason)
            or not isinstance(state, dict) or state.get("stage") != "executor-failed" or state.get("reason") != reason
            or state.get("profile") != "astra-supervise"
            or not trusted_runtime_execution("astra-supervise", state)
            or state.get("result") is not None):
        raise ValueError("foundation failure is not the retained returned reassessment executor")
    forbidden = {"foundation-reassessment-blocked", "foundation-reassessment-collected", "supervisor-finished",
                 "foundation-output-recovered", "job-lease-expired", "job-lease-released"}
    if any(event["event_type"] in forbidden for event in saved["events"]):
        raise ValueError("foundation failure cannot replace a blocked, completed or expired decision")
    def payload(item):
        value = json.loads(item["payload_json"])
        if not isinstance(value, dict):
            raise ValueError("foundation failure has a malformed execution receipt")
        return value
    def event(kind, entity_type, entity_id):
        matches = [item for item in saved["events"] if item["event_type"] == kind]
        if len(matches) != 1 or (matches[0]["entity_type"], matches[0]["entity_id"]) != (entity_type, entity_id):
            raise ValueError("foundation failure lacks its unique execution receipt: " + kind)
        return matches[0], payload(matches[0])
    leased, lease = event("job-leased", "job", plan["job_id"])
    started, start = event("attempt-started", "attempt", attempt["id"])
    failed, failure = event("job-failed", "job", plan["job_id"])
    terminal = [item for item in saved["events"] if item["event_type"] == "attempt-stage"
                and payload(item).get("to") == "executor-failed"]
    lane = {key: header["lane"][key] for key in ("id", "generation", "authority", "base_commit")}
    if (lease.get("worker") != attempt["worker"] or lease.get("lane") != lane or not lease.get("lease_expires_at")
            or start != {"job_id": plan["job_id"], "number": 1, "worker": attempt["worker"], "lane": lane}
            or failure != {"worker": attempt["worker"], "attempt_id": attempt["id"], "reason": reason}
            or len(terminal) != 1 or payload(terminal[0]).get("from") not in store.LIVE_ATTEMPT_STATES
            or (terminal[0]["entity_type"], terminal[0]["entity_id"]) != ("attempt", attempt["id"])
            or not leased["id"] < started["id"] < terminal[0]["id"] < failed["id"]):
        raise ValueError("foundation failure changed its exact lease, attempt or terminal receipt")
    return {"disposition": "terminal-executor-failure", "job_id": plan["job_id"], "attempt_id": attempt["id"],
            "source_digest": header["source_digest"], "execution_digest": digest(saved),
            "failure_event_id": failed["id"], "retry_authorized": False, "implementation_authorized": False}
