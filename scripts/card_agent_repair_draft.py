"""Carry only a retained, unverified draft through an approved repair replan."""

import base64
import hashlib
import json

import card_agent_draft as draft
import card_agent_store as store
from card_agent_epoch_checkpoint import artifact
from card_agent_review import digest

EVENT = "repair-replan-draft-authorized"


def continuation(db, row, attempt_id):
    from card_agent_epoch_repair import pending, read_manifest
    from card_agent_foundation_approval import require_retained
    from card_agent_repair_replan import validate_budget, review_events
    from card_agent_supervisor_contract import context, parse_job

    issued = db.execute("SELECT id,payload_json FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                        (row["id"], EVENT)).fetchall()
    links = db.execute(
        "SELECT e.* FROM events e WHERE e.entity_type='job' AND e.event_type='repair-replanned' "
        "AND EXISTS(SELECT 1 FROM json_each(e.payload_json,'$.replacements') WHERE value=?)",
        (row["id"],),
    ).fetchall()
    if not links:
        if issued:
            raise ValueError("issued draft replan lost its supersession lineage")
        return None
    # A replan can contain several candidates; select this replacement by its
    # original candidate identity, never by a coincidentally overlapping path.
    plan_ids = {json.loads(link["payload_json"])["supervisor_job_id"] for link in links}
    if len(plan_ids) != 1:
        raise ValueError("draft replan has ambiguous approved lineage")
    plan_row = db.execute("SELECT job_json FROM jobs WHERE id=?", (next(iter(plan_ids)),)).fetchone()
    plan = parse_job(json.loads(plan_row[0]))
    header, _ = context(plan)
    prior = header["replan"]
    validate_budget(prior)
    admitted = pending(db, header["epoch_id"])
    payload = json.loads(admitted["payload_json"]) if admitted else {}
    if payload.get("supervisor", {}).get("job_id") != plan["job_id"]:
        raise ValueError("draft requires the current approved replan admission")
    manifest = read_manifest(artifact(db, payload["manifest_digest"]))
    require_retained(db, manifest, payload)
    enqueued = review_events(db, header["epoch_id"], header["review_id"])
    applied = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
                         "AND event_type='epoch-repair-replan-applied' AND json_extract(payload_json,'$.supervisor_job_id')=?",
                         (header["epoch_id"], plan["job_id"])).fetchall()
    if (len(enqueued) != 1 or len(applied) != 1
            or json.loads(enqueued[0][0]).get("job_id") != plan["job_id"]
            or json.loads(enqueued[0][0]).get("job_digest") != digest(plan)
            or json.loads(applied[0][0]).get("supervisor_job_id") != plan["job_id"]
            or json.loads(applied[0][0]).get("manifest_digest") != digest(manifest)
            or json.loads(applied[0][0]).get("previous_admission_event_id") != prior["admission_event_id"]):
        raise ValueError("draft requires its one applied replan receipt")
    new = [item for item in manifest["replacements"] if item["job"]["job_id"] == row["id"]]
    if len(new) != 1 or new[0]["job"] != json.loads(row["job_json"]):
        raise ValueError("draft replacement differs from the approved manifest")
    old = [item for item in prior["manifest"]["replacements"] if item["candidate_id"] == new[0]["candidate_id"]]
    if len(old) != 1 or old[0]["commit"] != new[0]["commit"]:
        raise ValueError("draft replan changed its original candidate")
    old_job, job = old[0]["job"], new[0]["job"]
    from card_agent_lanes import job_membership
    scopes = [job_membership(db, item) for item in (old_job["job_id"], row["id"], plan["job_id"])]
    if any(scopes) and (not all(scopes) or any(
            scope[key] != scopes[0][key] for scope in scopes for key in ("lane_id", "generation"))
            or payload.get("lane_id") != scopes[0]["lane_id"]
            or payload.get("lane_generation") != scopes[0]["generation"]):
        raise ValueError("draft replan lane membership changed")
    previous = db.execute("SELECT * FROM events WHERE id=?", (prior["admission_event_id"],)).fetchone()
    if (not previous or previous["entity_type"] != "epoch" or previous["entity_id"] != header["epoch_id"]
            or previous["event_type"] != "epoch-repair-admitted"
            or json.loads(previous["payload_json"])["manifest_digest"] != prior["manifest_digest"]
            or read_manifest(artifact(db, prior["manifest_digest"])) != prior["manifest"]):
        raise ValueError("draft lost its original repair admission")
    require_retained(db, prior["manifest"], json.loads(previous["payload_json"]))
    link = [entry for entry in links if entry["entity_id"] == old_job["job_id"]]
    blocked = [entry for entry in prior["blocked_jobs"] if entry["job_id"] == old_job["job_id"]]
    if len(link) != 1 or len(blocked) != 1:
        raise ValueError("draft requires exact stopped repair supersession")
    link_payload, blocked = json.loads(link[0]["payload_json"]), blocked[0]
    old_row = db.execute("SELECT * FROM jobs WHERE id=?", (old_job["job_id"],)).fetchone()
    parent = db.execute("SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number DESC LIMIT 1",
                        (old_job["job_id"],)).fetchone()
    finished = db.execute("SELECT * FROM events WHERE id=?", (blocked["finished_event_id"],)).fetchone()
    terminal = json.loads(finished["payload_json"]) if finished else {}
    if (any(link_payload.get(key) != value for key, value in blocked.items())
            or link_payload["previous_manifest_digest"] != prior["manifest_digest"]
            or not old_row or old_row["status"] != "superseded" or old_row["candidate_json"] is not None
            or json.loads(old_row["job_json"]) != old_job
            or digest(old_job) != blocked["job_digest"]
            or digest(json.loads(old_row["result_json"])) != blocked["result_digest"]
            or not parent or parent["id"] != blocked["attempt_id"] or not parent["finished_at"]
            or parent["stage"] != blocked["attempt_stage"] or parent["attempt_number"] != blocked["attempt_number"]
            or parent["base_commit"] != old_job["base_ref"] or old_job["base_ref"] != job["base_ref"]
            or not finished or finished["entity_type"] != "job" or finished["entity_id"] != old_job["job_id"]
            or finished["event_type"] != "job-finished" or terminal.get("attempt_id") != parent["id"]
            or terminal.get("status") != blocked["status"] or terminal.get("candidate_id") is not None
            or db.execute("SELECT 1 FROM candidates WHERE job_id=?", (old_job["job_id"],)).fetchone()
            or db.execute("SELECT 1 FROM claims WHERE job_id=?", (old_job["job_id"],)).fetchone()
            or db.execute("SELECT 1 FROM attempts WHERE job_id=? AND finished_at IS NULL", (old_job["job_id"],)).fetchone()
            or db.execute("SELECT 1 FROM refresh_requests WHERE job_id=? AND status IN ('pending','leased')",
                          (old_job["job_id"],)).fetchone()):
        raise ValueError("draft replan terminal source/history/base changed")
    retained = db.execute("SELECT * FROM events WHERE entity_type='attempt' AND entity_id=? "
                          "AND event_type='draft-retained'", (parent["id"],)).fetchall()
    if not retained:
        if issued:
            raise ValueError("issued draft replan lost its retained artifact")
        return None
    if len(retained) != 1:
        raise ValueError("draft replan has ambiguous retained artifacts")
    source = json.loads(retained[0]["payload_json"])
    if (source.get("job_id") != old_job["job_id"] or source.get("attempt_id") != parent["id"]
            or source.get("verification") != "unverified" or source.get("decision") != blocked["status"]
            or source.get("binding") != draft.job_binding(old_job)):
        raise ValueError("draft replan retained artifact binding changed")
    raw = draft.read_bounded(artifact(db, source["digest"]))
    if hashlib.sha256(raw).hexdigest() != source["digest"]:
        raise ValueError("draft replan artifact changed while reading")
    checkpoint = draft.validate_checkpoint(json.loads(raw), old_job, parent["id"])
    # The original registered bytes stay untouched. Only the derived binding
    # changes; the existing validator checks ALL file contents against NEW scope.
    checkpoint = {**checkpoint, "binding": draft.job_binding(job)}
    draft.validate_checkpoint(checkpoint, job, parent["id"])
    from card_agent_draft_queue import candidate_claims
    candidate_claims(db, job)
    attempt = db.execute("SELECT * FROM attempts WHERE id=?", (attempt_id,)).fetchone()
    if attempt["attempt_number"] != 1 or row["automatic_edit_retries"] or row["automatic_validation_retries"]:
        raise ValueError("draft replan handoff is not a replacement retry allowance")
    proof = {"admission_event_id": admitted["id"], "manifest_digest": payload["manifest_digest"],
             "supersession_event_id": link[0]["id"], "draft_event_id": retained[0]["id"],
             "source_digest": source["digest"], "source_binding": source["binding"],
             "source_attempt": dict(parent), "source_counters": {key: old_row[key] for key in
                 ("automatic_edit_retries", "automatic_validation_retries")},
             "binding": draft.job_binding(job), "attempt_id": attempt_id,
             "checkpoint_digest": draft.digest(checkpoint), "verification": "unverified"}
    if issued and (len(issued) != 1 or json.loads(issued[0]["payload_json"]) != proof):
        raise ValueError("draft replan handoff already issued or lineage changed")
    event_id = issued[0]["id"] if issued else store.record_event(db, "job", row["id"], EVENT, proof)
    authorization = {"contract": draft.CONTINUATION, **draft.job_binding(job), "parent_attempt_id": parent["id"],
                     "attempt_id": attempt_id, "checkpoint_sha256": draft.digest(checkpoint),
                     "authorization": {"event_id": event_id, "event_type": EVENT}}
    envelopes = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? "
                           "AND event_type='draft-continuation-issued'", (row["id"],)).fetchall()
    if issued and (len(envelopes) != 1 or json.loads(envelopes[0][0]) != authorization):
        raise ValueError("draft replan issued envelope changed")
    if not issued and envelopes:
        raise ValueError("draft replacement already has a different continuation")
    if not issued:
        store.record_event(db, "job", row["id"], "draft-continuation-issued", authorization)
    return {"authorization": authorization, "checkpoint_base64": base64.b64encode(draft.encode(checkpoint)).decode()}
