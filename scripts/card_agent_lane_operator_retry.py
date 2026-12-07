"""Bounded operator continuations with explicit retained allowance lineage."""
import argparse
from contextlib import closing
import json
from pathlib import Path

import card_agent_draft_queue as drafts
import card_agent_lane_candidate_retry as automatic
import card_agent_lanes as lanes
import card_agent_store as store

VERSION = "card-lane-operator-candidate-retry-v1"
STOP = "retained candidate automatic edit retry budget exhausted"


def require_retry_authority(db, job_id, scope):
    scope = dict(scope)
    predecessor_id = scope.pop("prior_approval_event_id", None)
    proof = automatic.boundary(db, job_id, scope)
    automatic.repair.require_quiescent_jobs(db, [job_id])
    row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    if (row["status"] != "verification-failed" or row["automatic_edit_retries"] != automatic.MAX_EDIT_RETRIES
            or any(row[k] is not None for k in ("worker", "lease_expires_at", "validation_worker", "validation_lease_expires_at"))):
        raise ValueError("operator retry requires the exhausted automatic attempt without leases")
    if not db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? "
                      "AND event_type='candidate-retry-authorized' AND json_extract(payload_json,'$.automatic_retry') IS NOT NULL",
                      (job_id,)).fetchone():
        raise ValueError("operator retry requires retained automatic retry authority")
    previous = db.execute("SELECT * FROM events WHERE entity_type='job' AND entity_id=? "
        "AND event_type='candidate-retry-authorized' AND json_extract(payload_json,'$.operator_retry') IS NOT NULL "
        "ORDER BY id DESC LIMIT 1", (job_id,)).fetchone()
    if previous is not None:
        if predecessor_id is None:
            raise ValueError("operator candidate continuation already consumed; explicit predecessor required")
        if type(predecessor_id) is not int or predecessor_id != previous["id"]:
            raise ValueError("operator extension requires the exact latest prior approval event")
        retained = json.loads(previous["payload_json"])
        candidate = store.latest_candidate(db, job_id)
        if candidate is None or candidate["id"] == retained["candidate"]["id"]:
            raise ValueError("operator extension requires a new failed candidate")
        proof["prior_operator_approval"] = dict(previous)
    elif predecessor_id is not None:
        raise ValueError("operator extension has no prior approval event")
    return proof


def require_continuation_authority(db, job_id, approval):
    retained = dict(approval["operator_retry"])
    predecessor = retained.pop("prior_operator_approval", None)
    if predecessor is not None:
        current = db.execute("SELECT * FROM events WHERE id=?", (predecessor["id"],)).fetchone()
        if current is None or dict(current) != predecessor:
            raise ValueError("operator continuation lost its prior allowance receipt")
    if retained != automatic.boundary(db, job_id, retained["scope"]):
        raise ValueError("operator candidate continuation lost its lane repair boundary")
    allowance = approval.get("operator_allowance", {})
    if (allowance.get("policy") != VERSION or allowance.get("attempts") != 1
            or not isinstance(allowance.get("approved_by"), str) or not allowance["approved_by"].strip()):
        raise ValueError("operator candidate continuation lost its bounded approval")
    # Generic candidate history checks also require unchanged prior counters,
    # claims, validation, candidate, parent attempt and exact next executor/attempt.


def authorize(database, job_id, candidate_id, validation_id, *, epoch_id, lane_id, generation,
              authority, approved_by, reason, repo, directory, prior_approval_event_id=None):
    if not isinstance(approved_by, str) or not 1 <= len(approved_by.strip()) <= 200:
        raise ValueError("operator continuation requires a named approver")
    scope = dict(epoch_id=epoch_id, lane_id=lane_id, generation=generation, authority=authority)
    if prior_approval_event_id is not None:
        scope["prior_approval_event_id"] = prior_approval_event_id
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        saved = lanes.require_lane(db, lane_id, generation, authority, epoch_id=epoch_id, include_paused=True)
        if saved["phase"] != "repairing" or saved["pause_reason"] != STOP:
            raise ValueError("operator continuation requires the exact budget pause; preserve owner pauses")
        # Keep the pause if any admission or artifact check fails. Preparation is
        # bounded local bundle processing; no model execution occurs in this transaction.
        lanes.resume_lane(db, lane_id, generation, authority)
        prepared = drafts.prepare_candidate_retry(db, job_id, candidate_id, validation_id, reason,
                                                   Path(repo), Path(directory), operator_scope=scope)
        prepared["operator_allowance"] = {"policy": VERSION, "approved_by": approved_by.strip(),
            "attempts": 1, "tool_budget": "one fresh attempt under unchanged executor limits",
            "independent_validation_required": True}
        if prior_approval_event_id is not None:
            prepared["operator_allowance"]["prior_approval_event_id"] = prior_approval_event_id
        drafts.authorize_candidate_retry(db, job_id, prepared, Path(repo), operator_scope=scope)
        db.execute("UPDATE jobs SET status='queued',result_json=NULL,candidate_json=NULL,failure_reason=NULL,"
                   "verification_json=NULL,updated_at=? WHERE id=?", (store.now(), job_id))
        event_id = store.record_event(db, "job", job_id, "job-retried", {
            "target": "queued", "automatic": False, "policy": VERSION, "candidate_id": candidate_id,
            "validation_id": validation_id, "new_allowance": prepared["operator_allowance"]})
        return {"status": "queued", "job_id": job_id, "event_id": event_id,
                "candidate_id": candidate_id, "new_allowance": prepared["operator_allowance"]}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    for name in ("job_id", "candidate_id", "validation_id"):
        parser.add_argument(name)
    for name in ("epoch-id", "lane-id", "authority", "approved-by", "reason"):
        parser.add_argument("--" + name, required=True)
    parser.add_argument("--prior-approval-event-id", type=int)
    parser.add_argument("--generation", type=int, required=True)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--directory", type=Path, required=True)
    print(json.dumps(authorize(**vars(parser.parse_args())), indent=2))
