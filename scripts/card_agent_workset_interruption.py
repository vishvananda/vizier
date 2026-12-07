"""Resume one coordinator-cancelled workset attempt with its retained draft."""

from contextlib import closing
import json

import card_agent_store as store
from card_agent_epoch_checkpoint import artifact
from card_agent_review import digest

EVENT = "workset-interruption-retried"
REASON = "Coordinator cancelled this editor after an unrelated repair stopped. Resume the retained unverified draft; keep the exact assignment and run its required checks."


def retry_ready(db, job_id):
    """The one retry is available only before its new attempt is started."""
    row = db.execute("SELECT status FROM jobs WHERE id=?", (job_id,)).fetchone()
    return bool(row and row["status"] == "queued" and retry_authorized(db, job_id))


def retry_authorized(db, job_id):
    """Check the retained, unspent cancellation authority across phase closure."""
    event = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? "
                       "AND event_type=? ORDER BY id DESC LIMIT 1", (job_id, EVENT)).fetchone()
    if event is None:
        return False
    value = json.loads(event[0])
    row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    parent = db.execute("SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number DESC LIMIT 1", (job_id,)).fetchone()
    approved = db.execute("SELECT payload_json FROM events WHERE id=? AND entity_type='job' "
                          "AND entity_id=? AND event_type='terminal-retry-authorized'",
                          (value["authorization_id"], job_id)).fetchone()
    if not row or not parent or not approved:
        return False
    approval = json.loads(approved[0])
    return (not row["worker"] and not row["result_json"] and row["candidate_json"] is None
            and digest(json.loads(row["job_json"])) == value["job_digest"]
            and digest(json.loads(approval["prior_job"]["job_json"])) == value["job_digest"]
            and approval["prior_attempt_id"] == parent["id"] == value["parent_attempt_id"]
            and approval["interrupted_canary"] == value["canary_id"]
            and parent["stage"] == "executor-failed" and parent["finished_at"] is not None
            and json.loads(parent["state_json"]).get("reason") == "job lease released by operator"
            and not db.execute("SELECT 1 FROM candidates WHERE job_id=?", (job_id,)).fetchone())


def restore(database, stopped_canary, *, authority=None):
    """Restart boundary only: do not reset semantic failures or live attempts."""
    if not stopped_canary:
        return []
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        store.require_lease_authority(db, authority)
        if authority is None and (not store.leasing_paused(db) or store.live_lease_count(db)):
            raise ValueError("offline workset recovery requires paused, quiescent leasing")
        run = db.execute("SELECT * FROM canary_runs WHERE id=?", (stopped_canary,)).fetchone()
        if (not run or run["status"] != "failed" or not run["report_digest"]
                or not (run["failure_reason"] or "").startswith("epoch repair requires owner action:")):
            return []
        report = json.loads(artifact(db, run["report_digest"]).read_text())
        if (report.get("canary_id") != stopped_canary or report.get("status") != "failed"
                or report.get("reason") != run["failure_reason"] or report.get("manual_interventions") != 0):
            raise ValueError("interruption recovery requires the retained unattended failure report")
        if authority is not None and not db.execute(
                "SELECT 1 FROM canary_runs WHERE id=? AND status='running' AND current_base=?",
                (authority, run["current_base"])).fetchone():
            raise ValueError("interruption recovery requires the unchanged accepted base")
        phases = db.execute("SELECT id,created_at FROM events WHERE entity_type='canary' AND entity_id=? "
                            "AND event_type='workset-dispatch-started'", (stopped_canary,)).fetchall()
        if not phases:
            return []
        rows = db.execute("SELECT j.*,w.source_id FROM jobs j JOIN card_worksets w ON w.implementation_job_id=j.id "
                          "WHERE j.status='queued' AND w.status='admitted' AND w.base_commit=?", (run["current_base"],)).fetchall()
        resumed = []
        from card_agent_workset_claim import proof, workset
        for row in rows:
            if db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? "
                          "AND event_type='terminal-retry-authorized'", (row["id"],)).fetchone():
                continue
            attempts = db.execute("SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number", (row["id"],)).fetchall()
            if len(attempts) != 1:
                continue
            parent = attempts[0]
            state = json.loads(parent["state_json"])
            lease = db.execute("SELECT created_at FROM events WHERE entity_type='job' AND entity_id=? "
                               "AND event_type='job-leased' ORDER BY id DESC LIMIT 1", (row["id"],)).fetchone()
            if (parent["stage"] != "executor-failed" or not parent["finished_at"]
                    or state.get("reason") != "job lease released by operator"
                    or not run["started_at"] <= parent["started_at"] <= parent["finished_at"] <= run["finished_at"]
                    or row["worker"] or row["result_json"] or not lease
                    or not any(p["created_at"] <= lease[0] <= run["finished_at"] for p in phases)
                    or db.execute("SELECT 1 FROM candidates WHERE job_id=?", (row["id"],)).fetchone()
                    or not proof(db, workset(db, row["id"]), row)):
                continue
            identifier = store.record_event(db, "job", row["id"], "terminal-retry-authorized", {
                "reason": REASON, "prior_job": dict(row), "target": "queued",
                "prior_attempt_id": parent["id"], "interrupted_canary": stopped_canary,
            })
            store.record_event(db, "job", row["id"], EVENT, {
                "canary_id": stopped_canary, "parent_attempt_id": parent["id"],
                "job_digest": digest(json.loads(row["job_json"])), "authorization_id": identifier,
            })
            resumed.append(row["id"])
        return resumed
