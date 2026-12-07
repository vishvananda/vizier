"""Approve one bounded retained-draft continuation of a terminal lane repair."""

import argparse
from contextlib import closing
import hashlib
import json
from pathlib import Path

from card_agent_backend import CAPACITY_MARKER as CLAUDE_CAPACITY
import card_agent_draft as draft
from card_agent_draft_queue import candidate_claims
from card_agent_epoch_checkpoint import artifact
import card_agent_lane_candidate_retry as candidate_retry
import card_agent_lanes as lanes
import card_agent_store as store

VERSION = "card-lane-terminal-continuation-v1"
STOP = "repair replan requires blocked candidate-free repair jobs"
BUDGET_STOP = "epoch repair replan budget exhausted; retained planning input cannot reset"


def terminal_pause_proof(db, saved, epoch_id):
    """Recompute the budget boundary; a matching pause string is insufficient."""
    if saved['phase'] != 'repairing':
        raise ValueError('continuation requires the exact terminal-replan pause; preserve owner pauses')
    if saved['pause_reason'] == STOP:
        return {'reason': STOP}
    if saved['pause_reason'] != BUDGET_STOP:
        raise ValueError('continuation requires the exact terminal-replan pause; preserve owner pauses')
    import card_agent_repair_replan as replan
    plan, _ = replan.packet(db, epoch_id)
    header, _ = replan.contract.context(plan)
    events = replan.review_events(db, epoch_id, header['review_id'])
    if not events:
        raise ValueError('budget continuation requires a retained replan for the exact review')
    previous = json.loads(events[0]['payload_json'])
    if previous['job_id'] == plan['job_id']:
        raise ValueError('retained planning input has not exhausted its replan allowance')
    return {'reason': BUDGET_STOP, 'retained_replan': previous,
            'blocked_input_digest': replan.digest(plan), 'review_id': header['review_id']}



def authorize(database, job_id, attempt_id, *, epoch_id, lane_id, generation, authority,
              approved_by, reason):
    reason = draft.retry_reason({"reason": reason})
    if not isinstance(approved_by, str) or not 1 <= len(approved_by.strip()) <= 200:
        raise ValueError("continuation requires a named approver")
    scope = dict(epoch_id=epoch_id, lane_id=lane_id, generation=generation, authority=authority)
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        saved = lanes.require_lane(db, lane_id, generation, authority, epoch_id=epoch_id, include_paused=True)
        terminal_boundary = terminal_pause_proof(db, saved, epoch_id)
        # Resume and admission share a transaction: every failed check restores the pause.
        lanes.resume_lane(db, lane_id, generation, authority)
        proof = candidate_retry.boundary(db, job_id, scope)
        candidate_retry.repair.require_quiescent_jobs(db, [job_id])
        row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
        parent = db.execute("SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number DESC LIMIT 1",
                            (job_id,)).fetchone()
        if (row["status"] not in {"refused", "needs_review", "needs_foundation", "failed"} or not parent
                or parent["id"] != attempt_id or parent["stage"] != ("executor-failed" if row["status"] == "failed" else row["status"]) or not parent["finished_at"]
                or any(row[k] is not None for k in ("worker", "lease_expires_at", "validation_worker", "validation_lease_expires_at"))):
            raise ValueError("continuation requires the latest terminal attempt without leases")
        if row["status"] != "failed" and (row["candidate_json"] is not None or db.execute("SELECT 1 FROM candidates WHERE job_id=?", (job_id,)).fetchone()):
            raise ValueError("terminal continuation cannot replace candidate history")
        if db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? "
                      "AND event_type='terminal-retry-authorized'", (job_id,)).fetchone():
            raise ValueError("terminal continuation allowance already consumed")
        entry = db.execute("SELECT payload_json FROM events WHERE entity_type='attempt' AND entity_id=? "
                           "AND event_type='draft-retained'", (attempt_id,)).fetchone()
        if not entry:
            raise ValueError("continuation requires a retained draft")
        retained = json.loads(entry[0])
        data = draft.read_bounded(artifact(db, retained["digest"]))
        job = json.loads(row["job_json"])
        if hashlib.sha256(data).hexdigest() != retained["digest"] or retained["binding"] != draft.job_binding(job):
            raise ValueError("retained draft digest or assignment changed")
        checkpoint = draft.validate_checkpoint(json.loads(data), job, attempt_id)
        interruption = capacity_interruption(db, row, parent, checkpoint) if row["status"] == "failed" else None
        receipt = {"policy": VERSION, "approved_by": approved_by.strip(), "reason": reason,
                   "prior_job": dict(row), "parent_attempt": dict(parent), "lane_repair": proof,
                   "draft_digest": retained["digest"], "claims": candidate_claims(db, job), "target": "queued",
                   "interruption": interruption, "terminal_boundary": terminal_boundary,
                   "new_allowance": {"attempts": 1, "tool_budget": "one fresh attempt under unchanged executor limits",
                                     "independent_validation_required": True}}
        event_id = store.record_event(db, "job", job_id, "terminal-retry-authorized", receipt)
        db.execute("UPDATE jobs SET status='queued',result_json=NULL,failure_reason=NULL,updated_at=? WHERE id=?",
                   (store.now(), job_id))
        return {"status": "queued", "job_id": job_id, "event_id": event_id,
                "draft_digest": retained["digest"], "new_allowance": receipt["new_allowance"]}


def capacity_interruption(db, row, parent, checkpoint):
    """Permit one retained model-capacity interruption, never a semantic reset."""
    log = checkpoint["notes"].get("log") or {}
    text = log.get("text", "")
    # Codex reports capacity itself; the Claude wrapper normalizes usage limits
    # and throttling from Claude's stream into one marker line.
    if "ERROR: Selected model is at capacity." not in text and CLAUDE_CAPACITY not in text:
        raise ValueError("failed continuation requires retained model-capacity evidence")
    issued = db.execute("SELECT * FROM events WHERE entity_type='job' AND entity_id=? "
        "AND event_type='draft-continuation-issued' AND json_extract(payload_json,'$.attempt_id')=?",
        (row["id"], parent["id"])).fetchone()
    failure = db.execute("SELECT * FROM events WHERE entity_type='job' AND entity_id=? "
        "AND event_type='job-failed' ORDER BY id DESC LIMIT 1", (row["id"],)).fetchone()
    if not issued or not failure or json.loads(failure["payload_json"]).get("attempt_id") != parent["id"]:
        raise ValueError("capacity continuation requires exact issued and failed attempt receipts")
    authorization = json.loads(issued["payload_json"])["authorization"]
    approved = db.execute("SELECT * FROM events WHERE id=? AND entity_id=? AND event_type='candidate-retry-authorized'",
                          (authorization["event_id"], row["id"])).fetchone()
    if not approved or not json.loads(approved["payload_json"]).get("operator_allowance"):
        raise ValueError("capacity continuation requires a retained operator candidate attempt")
    candidate = store.latest_candidate(db, row["id"])
    if not candidate or dict(candidate) != json.loads(approved["payload_json"])["candidate"]:
        raise ValueError("capacity continuation cannot change retained candidate history")
    return {"kind": "model-capacity", "issued": dict(issued), "failure": dict(failure),
            "prior_authorization": dict(approved), "candidate": dict(candidate)}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("job_id")
    parser.add_argument("attempt_id")
    for name in ("epoch-id", "lane-id", "authority", "approved-by", "reason"):
        parser.add_argument("--" + name, required=True)
    parser.add_argument("--generation", type=int, required=True)
    print(json.dumps(authorize(**vars(parser.parse_args())), indent=2))
