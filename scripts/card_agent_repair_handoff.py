"""Defer untouched queued reservations for an independently approved repair.

No editor retry is spent. The original assignment and nonoverlapping claims
remain parked for re-admission after the foundation changes its execution base.
"""

import json

import card_agent_contract as contract
import card_agent_store as store
from card_agent_review import digest


def unstarted_claim(db, key, job_id):
    row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    if (not row or not key.startswith("path:") or row["status"] != "queued"
            or row["kind"] not in contract.IMPLEMENTATION_KINDS
            or row["worker"] or row["lease_expires_at"] or row["result_json"]
            or db.execute("SELECT 1 FROM attempts WHERE job_id=?", (job_id,)).fetchone()
            or db.execute("SELECT 1 FROM candidates WHERE job_id=?", (job_id,)).fetchone()
            or db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? "
                          "AND event_type='job-leased'", (job_id,)).fetchone()):
        return None
    return {"claim_key": key, "job_id": job_id, "status": row["status"],
            "job_digest": digest(json.loads(row["job_json"])),
            "result_digest": digest(None), "unstarted": True}


def defer(db, claims, manifest_digest, epoch_id):
    """Called inside repair admission's transaction, after all grants pass."""
    jobs = {}
    for entry in claims.values():
        if not entry.get("unstarted"):
            continue
        if unstarted_claim(db, entry["claim_key"], entry["job_id"]) != entry:
            raise ValueError("queued reservation changed before repair handoff")
        jobs.setdefault(entry["job_id"], []).append(entry["claim_key"])
    for job_id, keys in jobs.items():
        reason = f"Deferred before execution for approved foundation repair {epoch_id}; re-admit after delivery"
        db.execute("UPDATE jobs SET status='needs_review',failure_reason=?,updated_at=? WHERE id=?",
                   (reason, store.now(), job_id))
        db.execute("UPDATE card_worksets SET status='parked',reason=?,updated_at=? "
                   "WHERE implementation_job_id=?", (reason, store.now(), job_id))
        store.record_event(db, "job", job_id, "unstarted-reservation-deferred", {
            "manifest_digest": manifest_digest, "epoch_id": epoch_id,
            "claims": sorted(keys), "reason": reason,
            "job_digest": next(v["job_digest"] for v in claims.values() if v["job_id"] == job_id),
        })
