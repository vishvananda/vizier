"""Authorize one retained-draft retry for the approved test-budget change."""

import argparse
from contextlib import closing
import json
from pathlib import Path

import card_agent_store as store
from card_agent_draft import validate_checkpoint
from card_agent_draft_queue import candidate_claims
from card_agent_epoch_checkpoint import artifact
from card_agent_test_budget import POLICY_COMMIT


def authorize(database, job_id, attempt_id, approved_by):
    if not isinstance(approved_by, str) or not 1 <= len(approved_by.strip()) <= 200:
        raise ValueError("policy retry requires a named approver")
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        store.require_lease_authority(db, None)
        if not store.leasing_paused(db) or store.live_lease_count(db) or db.execute(
                "SELECT 1 FROM canary_runs WHERE status='running'").fetchone():
            raise ValueError("policy retry requires a paused, quiescent queue")
        if db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? "
                      "AND event_type='terminal-retry-authorized' AND json_extract(payload_json,'$.policy_commit')=?",
                      (job_id, POLICY_COMMIT)).fetchone():
            raise ValueError("approved policy retry already consumed")
        row = db.execute("SELECT j.*,w.green_base FROM jobs j JOIN waves w ON w.id=j.wave_id WHERE j.id=?",
                         (job_id,)).fetchone()
        parent = db.execute("SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number DESC LIMIT 1",
                            (job_id,)).fetchone()
        if (not row or row["status"] != "needs_review" or not row["green_base"] or not parent
                or parent["id"] != attempt_id or parent["stage"] != "needs_review" or not parent["finished_at"]):
            raise ValueError("policy retry requires the latest retained needs-review attempt")
        if db.execute("SELECT 1 FROM candidates WHERE job_id=? AND status NOT IN ('unverified','needs_review')",
                      (job_id,)).fetchone():
            raise ValueError("policy retry cannot replace accepted candidate evidence")
        entry = db.execute("SELECT payload_json FROM events WHERE entity_type='attempt' AND entity_id=? "
                           "AND event_type='draft-retained'", (attempt_id,)).fetchone()
        if not entry:
            raise ValueError("policy retry requires a retained draft")
        retained = json.loads(entry[0])
        checkpoint = json.loads(artifact(db, retained["digest"]).read_text())
        assignment = json.loads(row["job_json"])
        validate_checkpoint(checkpoint, assignment, attempt_id)
        claims = candidate_claims(db, assignment)
        reason = ("Owner approved Rust tests up to 10s; 2s is advisory, superseding the prior retry's <2s instruction. "
                  "Resume this retained draft without further timing optimization. Rerun scoped check and audit, then submit an unverified "
                  "candidate if they pass. Preserve all assertions and semantics. Independent validation and review remain required.")
        receipt = {"policy_commit": POLICY_COMMIT, "approved_by": approved_by,
                   "reason": reason, "prior_job": dict(row), "parent_attempt_id": attempt_id,
                   "draft_digest": retained["digest"], "claims": claims, "target": "queued"}
        store.record_event(db, "job", job_id, "terminal-retry-authorized", receipt)
        db.execute("UPDATE jobs SET status='queued',worker=NULL,lease_expires_at=NULL,result_json=NULL,"
                   "candidate_json=NULL,failure_reason=NULL,validation_worker=NULL,validation_lease_expires_at=NULL,"
                   "verification_json=NULL,updated_at=? WHERE id=?", (store.now(), job_id))
        return {"job_id": job_id, "policy_commit": POLICY_COMMIT, "draft_digest": retained["digest"], "status": "queued"}


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("job_id")
    parser.add_argument("attempt_id")
    parser.add_argument("--approved-by", required=True)
    args = parser.parse_args()
    print(json.dumps(authorize(args.database, args.job_id, args.attempt_id, args.approved_by), indent=2))
