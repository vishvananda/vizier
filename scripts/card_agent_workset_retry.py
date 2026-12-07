"""Recognize an unused workset continuation without granting another retry."""

import json

import card_agent_store as store
from card_agent_draft import read_bounded, validate_checkpoint
from card_agent_draft_queue import require_candidate_history
from card_agent_epoch_checkpoint import artifact
from card_agent_workset_interruption import retry_authorized as interruption_authorized


def candidate_authorized(db, job_id):
    """Read-only check of the unchanged assignment's exact next candidate attempt.

    The coordinator remains the sole retry authorizer. The ordinary lease and
    continuation paths still check authority, base, claims and executor pin.
    Starting the next attempt consumes eligibility even before draft issuance.
    """
    event = db.execute("SELECT * FROM events WHERE entity_type='job' AND entity_id=? "
        "AND event_type IN ('terminal-retry-authorized','candidate-retry-authorized') ORDER BY id DESC LIMIT 1",
        (job_id,)).fetchone()
    row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    if not event or event["event_type"] != "candidate-retry-authorized" or not row:
        return False
    if row["status"] not in {"queued", "blocked-base"} or any(row[key] is not None for key in (
            "worker", "lease_expires_at", "result_json", "candidate_json", "verification_json",
            "validation_worker", "validation_lease_expires_at")):
        return False
    try:
        approval = json.loads(event["payload_json"])
        job = json.loads(row["job_json"])
        # Workset admission proved this exact immutable job, not an amended grant.
        if approval.get("scope_amendment") is not None or job != json.loads(approval["prior_job"]["job_json"]):
            return False
        parent = approval["parent_attempt"]
        previous = db.execute("SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number DESC LIMIT 1",
                              (job_id,)).fetchone()
        expected = approval.get("next_attempt_number", parent["attempt_number"] + 1)
        candidate = store.latest_candidate(db, job_id)
        if (not previous or type(expected) is not int or previous["attempt_number"] + 1 != expected
                or dict(previous) != approval.get("preparation_failure", parent)
                or previous["finished_at"] is None or not candidate or dict(candidate) != approval["candidate"]
                or candidate["job_id"] != job_id or candidate["status"] != "unverified"
                or candidate["attempt_id"] != parent["id"] or parent["stage"] != "candidate"
                or approval["validation"]["candidate_id"] != candidate["id"]
                or approval["validation"]["status"] != "failed" or not approval["validation"]["finished_at"]):
            return False
        if db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? "
                "AND event_type='draft-continuation-issued' AND json_extract(payload_json,'$.authorization.event_id')=?",
                (job_id, event["id"])).fetchone():
            return False
        failure = db.execute("SELECT * FROM events WHERE id=? AND entity_type='validation' AND entity_id=? "
            "AND event_type='validation-failed'", (approval["failure_event"]["id"], approval["validation"]["id"])).fetchone()
        interrupted = [dict(value) for value in db.execute("SELECT * FROM validations WHERE candidate_id=? "
            "AND validation_number>? ORDER BY validation_number DESC",
            (candidate["id"], approval["validation"]["validation_number"]))]
        if not failure or dict(failure) != approval["failure_event"] or interrupted != approval.get("interrupted_validations", []):
            return False
        require_candidate_history(db, row, job, approval)
        checkpoint = json.loads(read_bounded(artifact(db, approval["checkpoint_digest"])))
        validate_checkpoint(checkpoint, job, parent["id"])
    except (ValueError, KeyError, TypeError):
        return False
    return True


def retry_authorized(db, job_id):
    """Both existing authorizers are one-use; this helper creates no receipt."""
    return interruption_authorized(db, job_id) or candidate_authorized(db, job_id)


def retry_ready(db, job_id):
    row = db.execute("SELECT status FROM jobs WHERE id=?", (job_id,)).fetchone()
    return bool(row and row["status"] == "queued" and retry_authorized(db, job_id))
