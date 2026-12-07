"""Fence background intake and editor claims in the ordinary lease transaction."""

import json
from pathlib import Path

import card_agent_store as store
import card_agent_supersession as supersession
from card_agent_epoch_checkpoint import artifact
from card_agent_review import digest
from card_agent_resources import ASTRA_SLOTS
from card_agent_paths import ROOT

def scope(db, authority, *, include_paused=False, lane_id=None, generation=None):
    if lane_id is not None:
        from card_agent_lanes import require_lane
        try:
            saved = require_lane(db, lane_id, generation, authority, include_paused=include_paused)
        except ValueError:
            return None
        row = db.execute("SELECT id,payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
                         "AND event_type='workset-dispatch-started' ORDER BY id DESC LIMIT 1", (lane_id,)).fetchone()
        if not row or db.execute("SELECT 1 FROM events WHERE entity_type='lane' AND entity_id=? "
                                "AND event_type='workset-dispatch-closed' "
                                "AND json_extract(payload_json,'$.started_event')=?", (lane_id, row["id"])).fetchone():
            return None
        value = json.loads(row["payload_json"])
        if value["generation"] != generation or value["base_commit"] != saved["base_commit"]:
            return None
        return {**value, "started_event": row["id"]}
    owner = db.execute("SELECT current_base FROM canary_runs WHERE id=? AND status='running'", (authority,)).fetchone()
    if not owner or store.leasing_paused(db) and not include_paused:
        return None
    row = db.execute("SELECT id,payload_json FROM events WHERE entity_type='canary' AND entity_id=? "
                     "AND event_type='workset-dispatch-started' ORDER BY id DESC LIMIT 1", (authority,)).fetchone()
    if not row or db.execute("SELECT 1 FROM events WHERE entity_type='canary' AND entity_id=? "
                             "AND event_type='workset-dispatch-closed' "
                             "AND json_extract(payload_json,'$.started_event')=?", (authority, row["id"])).fetchone():
        return None
    value = json.loads(row["payload_json"])
    if value["base_commit"] != owner["current_base"] or not db.execute(
            "SELECT 1 FROM epochs WHERE id=? AND status='frozen' AND base_commit=?",
            (value["epoch_id"], value["base_commit"])).fetchone():
        return None
    return {**value, "started_event": row["id"]}


def workset(db, job_id):
    return db.execute("SELECT * FROM card_worksets WHERE review_job_id=? OR implementation_job_id=?",
                      (job_id, job_id)).fetchone()


def background_astra_available(db):
    import card_agent_fleet_resources as fleet
    if not fleet.available(db, {'model': 1, 'astra': 1}, background=True):
        return False
    from card_agent_foundation_intake_contract import CONTRACT
    from card_agent_lane_retirement_contract import CONTRACT as RETIREMENT_CONTRACT
    from card_agent_reconciliation_patch import CONTRACT as RECONCILIATION_CONTRACT
    from card_agent_integration_maintenance_contract import CONTRACT as MAINTENANCE_CONTRACT
    from card_agent_prefill import repair_scope
    repair = repair_scope(db)
    critical = set(repair[0]) if repair else set()
    rows = db.execute("SELECT id,kind,job_json FROM jobs WHERE status='leased' "
                      "AND json_extract(job_json,'$.execution_profile') LIKE 'astra-%'").fetchall()
    background = sum(row["id"] not in critical and (
        row["kind"] in {"parsed-consumer", "compiler-cluster", "typed-foundation"}
        or workset(db, row["id"]) is not None
        or row["kind"] == "semantic-review" and row["id"].startswith("catalog-review-")
        or json.loads(row["job_json"]).get("contract") in {CONTRACT, RETIREMENT_CONTRACT, RECONCILIATION_CONTRACT, MAINTENANCE_CONTRACT}) for row in rows)
    return background < ASTRA_SLOTS - 1 and len(rows) < ASTRA_SLOTS


def proof(db, entry, row):
    event = db.execute("SELECT payload_json FROM events WHERE entity_type='workset' AND entity_id=? "
                       "AND event_type='workset-admitted' ORDER BY id DESC LIMIT 1", (entry["source_id"],)).fetchone()
    if not event:
        return False
    retained = json.loads(event[0])
    manifest = json.loads(artifact(db, retained["admission_digest"]).read_text())
    source = db.execute("SELECT * FROM job_supersessions WHERE job_id=?", (entry["source_id"],)).fetchone()
    superseded = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? "
                           "AND event_type='job-superseded' ORDER BY id DESC LIMIT 1", (entry["source_id"],)).fetchone()
    if source is None or superseded is None:
        return False
    saved = json.loads(superseded[0])
    job = json.loads(row["job_json"])
    plan = db.execute("SELECT job_json FROM jobs WHERE id=?", (entry["review_job_id"],)).fetchone()
    from card_agent_foundation_intake_contract import CONTRACT
    foundation = db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? "
                            "AND event_type='foundation-reassessment-enqueued'", (entry["review_job_id"],)).fetchone()
    if foundation or (plan and json.loads(plan[0]).get("contract") == CONTRACT):
        from card_agent_foundation_admission import proof as foundation_proof
        if not foundation_proof(db, entry, row, retained):
            return False
    return (source is not None and source["review_digest"] == retained["admission_digest"]
            and saved["review_digest"] == retained["admission_digest"]
            and source["snapshot_digest"] == supersession.digest(saved["previous"])
            and manifest["sources"][0]["snapshot_sha256"] == source["snapshot_digest"]
            and entry["source_digest"] == digest(saved["previous"])
            and manifest["base_commit"] == entry["base_commit"]
            and manifest["reviewed_by"] == entry["review_job_id"]
            and retained["job_id"] == row["id"]
            and retained["job_digest"] == digest(job)
            and manifest["replacements"][0]["job_sha256"] == supersession.digest(job))


def ready(db, row, authority):
    """Non-workset claims keep their existing policy; worksets need live scope."""
    from card_agent_optimistic_transfer import blocked_job
    if blocked_job(db, row['id']):
        return False
    entry = workset(db, row["id"])
    if entry is None:
        from card_agent_foundation_intake_contract import CONTRACT
        if json.loads(row["job_json"]).get("contract") == CONTRACT:
            from card_agent_foundation_intake import retained_packet
            from card_agent_lanes import job_membership
            member = job_membership(db, row["id"])
            if not member:
                return False
            selected = {"lane_id": member["lane_id"], "generation": member["generation"]}
            allowed = scope(db, authority, **selected)
            if allowed is None or db.execute(
                    "SELECT 1 FROM attempts WHERE job_id=?", (row["id"],)).fetchone():
                return False
            if db.execute("SELECT COUNT(*) FROM jobs WHERE status='leased'").fetchone()[0] >= allowed["workers"] - 1:
                return False
            try:
                retained_packet(db, row["id"], ROOT, authority=authority, **selected)
            except (ValueError, KeyError, TypeError):
                return False
            return background_astra_available(db)
        return True
    if authority is None and row["id"] == entry["review_job_id"]:
        # Explicit offline intake keeps its existing read-only runner. Queue
        # authority validation has already excluded a live canary here.
        return entry["status"] == "reviewing"
    from card_agent_lanes import job_membership
    member = job_membership(db, row["id"])
    lane_scope = {"lane_id": member["lane_id"], "generation": member["generation"]} if member else {}
    allowed = scope(db, authority, **lane_scope)
    if allowed is None or entry["base_commit"] != allowed["base_commit"]:
        return False
    job = json.loads(row["job_json"])
    if job["base_ref"] != allowed["base_commit"]:
        return False
    total = db.execute("SELECT COUNT(*) FROM jobs WHERE status='leased'").fetchone()[0]
    if total >= allowed["workers"] - 1:
        return False
    if job.get("execution_profile", "luna-edit").startswith("astra-"):
        if not background_astra_available(db):
            return False
    if row["id"] == entry["review_job_id"]:
        return entry["status"] == "reviewing"
    from card_agent_workset_retry import retry_ready
    if entry["status"] != "admitted" or (db.execute("SELECT 1 FROM attempts WHERE job_id=?", (row["id"],)).fetchone()
                                        and not retry_ready(db, row["id"])):
        return False
    if not proof(db, entry, row):
        return False
    wave = db.execute("SELECT base_commit,green_base FROM waves WHERE id=?", (row["wave_id"],)).fetchone()
    if not wave or wave[0] != job["base_ref"] or not wave[1]:
        return False
    dependencies = {r[0] for r in db.execute("SELECT dependency_id FROM dependencies WHERE job_id=?", (row["id"],))}
    if dependencies != set(job["dependencies"]):
        return False
    from card_agent_worksets import blockers
    if blockers(db, job, row["id"]):
        return False
    return all(db.execute("SELECT 1 FROM claims WHERE claim_key=? AND job_id=?", (key, row["id"])).fetchone()
               for key, _ in store.job_requirement_rows(job))


def claim_scope(db, authority, profile, *, lane_id=None, generation=None):
    allowed = scope(db, authority, lane_id=lane_id, generation=generation)
    if allowed is None:
        return None
    rows = db.execute("SELECT j.* FROM jobs j JOIN card_worksets w ON j.id=w.implementation_job_id "
                      "WHERE j.status='queued' AND COALESCE(json_extract(j.job_json,'$.execution_profile'),'luna-edit')=? "
                      "ORDER BY j.created_at,j.id", (profile,)).fetchall()
    from card_agent_lane_claims import ready as lane_ready
    rows = [row for row in rows if lane_ready(db, row, authority, lane_id=lane_id, generation=generation)
            and ready(db, row, authority)]
    return ({"job_ids": [row["id"] for row in rows], "base_commit": allowed["base_commit"],
             "job_digests": {row["id"]: digest(json.loads(row["job_json"])) for row in rows},
             **({"lane_id": lane_id, "generation": generation} if lane_id is not None else {})} if rows else None)
