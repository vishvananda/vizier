"""Carry an unspent candidate authorization through an explicit stopped upgrade.

This is maintenance-time authorization, never an ancestor fallback at claim time.
Only the executor pin changes; all source receipts and retry limits survive.
"""

import json

import card_agent_store as store
from card_agent_draft import job_binding, read_bounded, validate_checkpoint
from card_agent_draft_queue import require_candidate_history
from card_agent_epoch_checkpoint import artifact
from card_agent_review import digest
from card_agent_semantic_gate import git

PIN_FAILURE = "candidate continuation changed its job, candidate, next attempt or executor pin"


def require_quiescence(db):
    store.require_lease_authority(db, None)
    if not store.leasing_paused(db) or store.live_lease_count(db) or db.execute(
            "SELECT 1 FROM canary_runs WHERE status='running'").fetchone():
        raise ValueError("candidate executor maintenance requires a paused, quiescent queue")


def require_source(db, row, approval, repo):
    """Recheck immutable source, ownership, validation and checkpoint evidence."""
    from card_agent_provenance import validate
    if db.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='lane_jobs'").fetchone() and db.execute(
            "SELECT 1 FROM lane_jobs WHERE job_id=?", (row["id"],)).fetchone():
        raise ValueError("legacy candidate executor maintenance cannot change lane-bound work")
    job = json.loads(row["job_json"])
    expected = approval.get("continuation_job", json.loads(approval["prior_job"]["job_json"]))
    candidate = store.latest_candidate(db, row["id"])
    parent = approval["parent_attempt"]
    if (job_binding(job) != job_binding(expected)
            or any(row[key] != approval["prior_job"][key] for key in ("id", "wave_id", "kind", "route"))
            or not candidate or dict(candidate) != approval["candidate"]
            or candidate["job_id"] != row["id"] or candidate["status"] != "unverified"
            or candidate["attempt_id"] != parent["id"] or parent["stage"] != "candidate"
            or not parent["finished_at"] or parent["job_id"] != row["id"]
            or candidate["base_commit"] != job["base_ref"]
            or approval["validation"]["candidate_id"] != candidate["id"]
            or approval["validation"]["status"] != "failed" or not approval["validation"]["finished_at"]):
        raise ValueError("candidate or assignment changed before executor maintenance")
    if approval.get("scope_amendment") is not None:
        from card_agent_candidate_scope import require_receipt
        require_receipt(db, approval["scope_amendment"])
    wave = db.execute("SELECT base_commit,green_base FROM waves WHERE id=?", (row["wave_id"],)).fetchone()
    if not wave or wave[0] != job["base_ref"] or not wave[1]:
        raise ValueError("candidate maintenance requires the unchanged admitted green base")
    require_candidate_history(db, row, job, approval)
    if approval.get("preparation_failure_event") is not None:
        retained = approval["preparation_failure_event"]
        failed = db.execute("SELECT * FROM events WHERE id=?", (retained["id"],)).fetchone()
        if not failed or dict(failed) != retained:
            raise ValueError("candidate preparation failure receipt changed before executor maintenance")
    failure = db.execute("SELECT * FROM events WHERE id=? AND entity_type='validation' AND entity_id=? "
        "AND event_type='validation-failed'", (approval["failure_event"]["id"], approval["validation"]["id"])).fetchone()
    interrupted = [dict(value) for value in db.execute("SELECT * FROM validations WHERE candidate_id=? "
        "AND validation_number>? ORDER BY validation_number DESC",
        (candidate["id"], approval["validation"]["validation_number"]))]
    if not failure or dict(failure) != approval["failure_event"] or interrupted != approval.get("interrupted_validations", []):
        raise ValueError("candidate validation receipts changed before executor maintenance")
    metadata = json.loads(candidate["metadata_json"])
    if (metadata != json.loads(approval["prior_job"]["candidate_json"])
            or metadata["job_id"] != row["id"] or metadata["base_commit"] != job["base_ref"]
            or metadata["commit"] != candidate["commit_hash"] or metadata["tree"] != candidate["tree_hash"]
            or metadata["bundle_sha256"] != candidate["bundle_digest"]):
        raise ValueError("candidate source metadata changed before executor maintenance")
    validate(metadata["executor_provenance"], repo, job["job_kind"])
    artifact(db, candidate["bundle_digest"])
    failure_payload = json.loads(failure["payload_json"])
    for checksum in failure_payload.get("log_artifacts", []) + failure_payload.get("retained_artifacts", []):
        artifact(db, checksum)
    checkpoint = json.loads(read_bounded(artifact(db, approval["checkpoint_digest"])))
    validate_checkpoint(checkpoint, job, parent["id"])
    if checkpoint["executor_provenance"] != metadata["executor_provenance"]:
        raise ValueError("candidate checkpoint changed its source executor provenance")
    return job


def require_unissued(db, row, approval):
    # Check the candidate's whole lineage, not just the latest bridge event.
    if db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? "
            "AND event_type='draft-continuation-issued' AND json_extract(payload_json,'$.parent_attempt_id')=?",
            (row["id"], approval["parent_attempt"]["id"])).fetchone():
        raise ValueError("candidate continuation was issued or already rebound")
    if any(row[key] is not None for key in ("worker", "lease_expires_at", "result_json", "candidate_json",
            "verification_json", "validation_worker", "validation_lease_expires_at")):
        raise ValueError("candidate continuation has active or delivered execution state")


def require_preexecution(db, row, attempt, authorization_event_id):
    reason = row["failure_reason"] or ""
    if reason != PIN_FAILURE and not reason.startswith("operational:claim-prepare:"):
        raise ValueError("rebind requires exactly one failed pre-executor preparation")
    expected = {"schema_version": 1, "stage": "executor-failed", "reason": reason}
    events = db.execute("SELECT * FROM events WHERE entity_type='attempt' AND entity_id=? ORDER BY id",
                        (attempt["id"],)).fetchall()
    if (json.loads(attempt["state_json"]) != expected or len(events) != 2
            or events[0]["id"] <= authorization_event_id
            or [(r["event_type"], json.loads(r["payload_json"])) for r in events] != [
                ("attempt-started", {"job_id": row["id"], "number": attempt["attempt_number"], "worker": attempt["worker"]}),
                ("attempt-stage", {"from": "leased", "to": "executor-failed"})]):
        raise ValueError("rebind requires exact pre-execution state without model or draft activity")


def require_upgrade_receipt(db, event, new_commit):
    """Match the immutable receipt to its exact retained stopped canary."""
    checksum = json.loads(event["payload_json"])["digest"]
    value = json.loads(artifact(db, checksum).read_text())
    prior = db.execute("SELECT * FROM canary_runs WHERE id=?", (event["entity_id"],)).fetchone()
    latest = db.execute("SELECT id FROM events WHERE entity_type='canary' AND entity_id=? "
        "AND event_type='workflow-upgrade-authorized' ORDER BY id DESC LIMIT 1", (event["entity_id"],)).fetchone()
    config = json.loads(prior["config_json"]) if prior else {}
    if (event["entity_type"] != "canary" or event["event_type"] != "workflow-upgrade-authorized"
            or not prior or prior["status"] != "failed" or not prior["completed_epochs"]
            or not latest or latest[0] != event["id"] or value.get("canary_id") != prior["id"]
            or value.get("new_commit") != new_commit or value.get("old_commit") != config.get("workflow_commit")
            or value.get("prior_config_digest") != digest(config)
            or value.get("prior_report_digest") != prior["report_digest"]):
        raise ValueError("candidate maintenance requires the exact recorded executor upgrade")
    artifact(db, prior["report_digest"])
    return {"event_id": event["id"], "digest": checksum, "canary_id": prior["id"]}


def require_workflow_delta(repo, old, new):
    if git(repo, "merge-base", old, new) != old:
        raise ValueError("rebound executor must descend from the approved executor")
    if any(not path.startswith(("scripts/", "design/")) for path in git(
            repo, "diff", "--name-only", old, new).splitlines()):
        raise ValueError("executor rebind cannot change engine or source")


def bridge_unused(db, repo, upgrade_event_id, new_commit):
    """Append exact pin-only authorizations in the caller's upgrade transaction.

    Failed or begun jobs are not a maintenance opportunity. A queued unused
    authorization whose evidence changed aborts the upgrade instead of rebinding.
    """
    require_quiescence(db)
    event = db.execute("SELECT * FROM events WHERE id=?", (upgrade_event_id,)).fetchone()
    receipt = require_upgrade_receipt(db, event, new_commit)
    bridged = []
    for row in db.execute("SELECT * FROM jobs WHERE status IN ('queued','blocked-base') ORDER BY id").fetchall():
        authorization = db.execute("SELECT * FROM events WHERE entity_type='job' AND entity_id=? "
            "AND event_type IN ('candidate-retry-authorized','terminal-retry-authorized') ORDER BY id DESC LIMIT 1",
            (row["id"],)).fetchone()
        if not authorization or authorization["event_type"] != "candidate-retry-authorized":
            continue
        approval = json.loads(authorization["payload_json"])
        if approval["executor_commit"] == new_commit:
            continue
        previous = db.execute("SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number DESC LIMIT 1",
                              (row["id"],)).fetchone()
        retained = approval.get("preparation_failure", approval["parent_attempt"])
        if previous and previous["attempt_number"] > retained["attempt_number"]:
            continue  # Starting any newer attempt consumes unused eligibility.
        expected = approval.get("next_attempt_number", approval["parent_attempt"]["attempt_number"] + 1)
        if (not previous or dict(previous) != retained or not previous["finished_at"]
                or type(expected) is not int or expected != previous["attempt_number"] + 1
                or authorization["id"] >= upgrade_event_id):
            raise ValueError("unused candidate authorization changed its exact next attempt")
        require_unissued(db, row, approval)
        require_source(db, row, approval, repo)
        require_workflow_delta(repo, approval["executor_commit"], new_commit)
        link = {"prior_authorization": authorization["id"], "prior_authorization_digest": digest(approval),
                "old_executor": approval["executor_commit"], "new_executor": new_commit,
                "workflow_upgrade": receipt}
        bridge_id = store.record_event(db, "job", row["id"], "candidate-retry-executor-bridged", link)
        store.record_event(db, "job", row["id"], "candidate-retry-authorized", {
            **approval, "executor_commit": new_commit, "executor_bridge": {**link, "event_id": bridge_id}})
        bridged.append(row["id"])
    return bridged
