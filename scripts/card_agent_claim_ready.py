"""Shared read-only editor eligibility; the coordinator still owns each lease."""

import json

import card_agent_lane_claims as lane_claims
import card_agent_store as store


def scoped(db, row, base):
    """Recheck the exact staged baseline, promoted prerequisites and owners."""
    from card_agent_optimistic_transfer import blocked_job
    if blocked_job(db, row['id']):
        return False
    job = json.loads(row["job_json"])
    wave = db.execute("SELECT base_commit,green_base FROM waves WHERE id=?", (row["wave_id"],)).fetchone()
    if not wave or not wave["green_base"] or wave["base_commit"] != base:
        return False
    epoch = db.execute("SELECT COALESCE(MAX(epoch_number),0) FROM epochs").fetchone()[0]
    for dependency in job.get("dependencies", []):
        parent = db.execute("SELECT status FROM jobs WHERE id=?", (dependency,)).fetchone()
        if not parent or parent[0] not in {"promoted", "investigated"}:
            return False
    for key, _ in store.job_requirement_rows(job):
        claim = db.execute("SELECT job_id FROM claims WHERE claim_key=?", (key,)).fetchone()
        reservation = db.execute("SELECT owner FROM owner_reservations WHERE claim_key=? "
                                 "AND (expires_epoch IS NULL OR expires_epoch>=?)", (key, epoch)).fetchone()
        if not claim or claim[0] != row["id"] or (reservation and reservation[0] != row["id"]):
            return False
    return True


def ready(db, row, authority, *, lane_id=None, generation=None, scoped_base=None, scope_proposal=None):
    """Match claim selection without creating a worker or changing queue state."""
    from card_agent_optimistic_transfer import blocked_job
    if blocked_job(db,row['id']):
        return False
    if scope_proposal != row["id"] and not lane_claims.ready(db, row, authority, lane_id=lane_id, generation=generation):
        return False
    if db.execute("SELECT 1 FROM dependencies d LEFT JOIN jobs parent ON parent.id=d.dependency_id "
                  "WHERE d.job_id=? AND COALESCE(parent.status,'') NOT IN ('verified-candidate','promoted','investigated') LIMIT 1",
                  (row["id"],)).fetchone():
        return False
    from card_agent_workset_claim import ready as workset_ready
    return workset_ready(db, row, authority) and (scoped_base is None or scoped(db, row, scoped_base))
