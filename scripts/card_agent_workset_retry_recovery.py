"""Materialize an already-authorized candidate retry's exact workset admission.

No retry is granted here. The sole mutation is parked -> admitted, with an
audit link to the original admission, preparation failure and one-time rebind.
"""

from contextlib import closing
import json
from pathlib import Path

import card_agent_store as store
import card_agent_worksets as intake
from card_agent_candidate_upgrade import PIN_FAILURE, require_preexecution, require_unissued
from card_agent_epoch_checkpoint import artifact
from card_agent_review import digest
from card_agent_workset_claim import proof, workset
from card_agent_workset_retry import candidate_authorized
from card_agent_paths import ROOT
from card_agent_process import canary_lock

EVENT = "workset-candidate-retry-restored"


def _event(db, entity_type, entity_id, kind):
    return db.execute("SELECT * FROM events WHERE entity_type=? AND entity_id=? AND event_type=? "
                      "ORDER BY id DESC LIMIT 1", (entity_type, entity_id, kind)).fetchone()


def _scope(db, entry, row, owner, lane_id, generation, maintenance):
    if lane_id is None:
        intake.authority(db, owner, entry["base_commit"], generation=generation)
        for key in (entry["source_id"], entry["review_job_id"], row["id"]):
            intake.require_membership(db, key, None, generation, owner)
        return
    import card_agent_lanes as lanes
    saved = lanes.require_lane(db, lane_id, generation, owner, base_commit=entry["base_commit"],
                               include_paused=maintenance)
    for key in (entry["source_id"], entry["review_job_id"], row["id"]):
        lanes.require_job_membership(db, key, lane_id, generation, owner, include_paused=maintenance)
    lanes.require_job_lane(db, row["id"], lane_id, generation, owner, include_paused=maintenance)
    job = lanes._job_scope(db, saved, row)
    lanes.require_dependencies(db, lane_id, generation, job)


def _boundary(db, row, entry):
    if not candidate_authorized(db, row["id"]):
        raise ValueError("parked workset requires its exact unused candidate authorization")
    authorization = _event(db, "job", row["id"], "candidate-retry-authorized")
    approval = json.loads(authorization["payload_json"])
    failed = approval.get("preparation_failure")
    failed_event = approval.get("preparation_failure_event")
    original = db.execute("SELECT * FROM events WHERE id=? AND entity_type='job' AND entity_id=? "
        "AND event_type='candidate-retry-authorized'", (approval.get("rebound_from_event_id"), row["id"])).fetchone()
    if not failed or not failed_event or not original:
        raise ValueError("parked workset has no retained one-time preparation rebind")
    original_approval = json.loads(original["payload_json"])
    failure = json.loads(failed_event["payload_json"])
    actual_failure = _event(db, "job", row["id"], "job-failed")
    parked = _event(db, "workset", entry["source_id"], "workset-parked")
    rebound = _event(db, "job", row["id"], "candidate-retry-rebound")
    if (not actual_failure or dict(actual_failure) != failed_event or not parked or not rebound
            or failure != {"worker": failed["worker"], "attempt_id": failed["id"], "reason": entry["reason"]}
            or json.loads(parked["payload_json"]) != {"reason": entry["reason"]}
            or not original["id"] < failed_event["id"] < parked["id"] < rebound["id"] < authorization["id"]):
        raise ValueError("parked workset differs from its exact preparation failure and rebind")
    if entry["reason"] != PIN_FAILURE and not entry["reason"].startswith("operational:claim-prepare:"):
        raise ValueError("semantic or exhausted worksets cannot use preparation recovery")
    require_preexecution(db, {**dict(row), "failure_reason": entry["reason"]}, failed, original["id"])
    require_unissued(db, row, approval)
    rebound_value = json.loads(rebound["payload_json"])
    upgrade_receipt = approval["rebound_upgrade"]
    upgrade_event = db.execute("SELECT * FROM events WHERE id=? AND event_type='workflow-upgrade-authorized'",
                               (upgrade_receipt["event_id"],)).fetchone()
    upgrade = json.loads(artifact(db, upgrade_receipt["digest"]).read_text())
    if (not upgrade_event or upgrade_event["entity_type"] != "canary"
            or upgrade_event["entity_id"] != upgrade_receipt["canary_id"]
            or json.loads(upgrade_event["payload_json"]) != {"digest": upgrade_receipt["digest"]}
            or rebound_value.get("prior_authorization") != original["id"]
            or rebound_value.get("prior_authorization_digest") != digest(original_approval)
            or rebound_value.get("failed_attempt") != failed["id"]
            or rebound_value.get("failure_event_id") != failed_event["id"]
            or rebound_value.get("old_executor") != original_approval["executor_commit"]
            or rebound_value.get("new_executor") != upgrade["new_commit"]
            or rebound_value.get("workflow_upgrade") != upgrade_receipt):
        raise ValueError("parked workset lost its exact executor rebind receipt")
    # Carry forward only the changes the existing one-time rebind can make.
    expected = {**original_approval, "executor_commit": upgrade["new_commit"],
                "next_attempt_number": failed["attempt_number"] + 1, "preparation_failure": failed,
                "rebound_from_event_id": original["id"], "rebound_upgrade": upgrade_receipt,
                "preparation_failure_event": failed_event}
    if approval != expected:
        raise ValueError("parked workset authorization changed after the exact rebind")
    admitted = _event(db, "workset", entry["source_id"], "workset-admitted")
    job = json.loads(row["job_json"])
    if (not admitted or admitted["id"] >= parked["id"] or not proof(db, entry, row)
            or job["base_ref"] != entry["base_commit"]
            or intake.blockers(db, job, row["id"])
            or {r[0] for r in db.execute("SELECT dependency_id FROM dependencies WHERE job_id=?", (row["id"],))}
               != set(job["dependencies"])):
        raise ValueError("parked workset lost its original admission or ownership proof")
    return {"job_id": row["id"], "prior_workset": dict(entry), "admission_event_id": admitted["id"],
            "parked_event_id": parked["id"], "failure_event_id": failed_event["id"],
            "rebound_event_id": rebound["id"], "authorization_event_id": authorization["id"],
            "authorization_digest": digest(approval), "executor_commit": approval["executor_commit"],
            "candidate_id": approval["candidate"]["id"], "next_attempt_number": approval["next_attempt_number"]}


def restore_in_transaction(db, job_id, *, owner=None, lane_id=None, generation=None,
                           maintenance=False, check_only=False, tooling=None):
    """Restore only this parked workset; caller owns the SQLite transaction."""
    if not db.in_transaction:
        raise ValueError("workset restoration requires a transaction")
    if maintenance and (not store.leasing_paused(db) or store.live_lease_count(db)):
        raise ValueError("workset maintenance requires globally paused, quiescent execution")
    row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    entry = workset(db, job_id)
    if not row or not entry or entry["implementation_job_id"] != job_id:
        return None
    _scope(db, entry, row, owner, lane_id, generation, maintenance)
    if entry["status"] != "parked":
        return None
    if row["status"] == "blocked-base":
        from card_agent_workset_dispatch import DEFERRED
        if row["failure_reason"] != DEFERRED:
            raise ValueError("parked workset has another blocked-base reason")
    elif row["status"] != "queued" or row["failure_reason"] is not None:
        raise ValueError("parked workset retry is not queued and unused")
    boundary = _boundary(db, row, entry)
    if lane_id is not None:
        config = json.loads(db.execute("SELECT config_json FROM canary_runs WHERE id=?", (owner,)).fetchone()[0])
        if config["workflow_commit"] != boundary["executor_commit"]:
            raise ValueError("workset restoration cannot change its active executor pin")
    boundary.update(authority=owner, lane_id=lane_id, generation=generation)
    if tooling is not None:
        boundary["maintenance_tooling"] = tooling
    if not check_only:
        db.execute("UPDATE card_worksets SET status='admitted',reason='',updated_at=? WHERE source_id=? AND status='parked'",
                   (store.now(), entry["source_id"]))
        store.record_event(db, "workset", entry["source_id"], EVENT, boundary)
    return boundary


def _tooling(executor):
    from card_agent_semantic_gate import git
    from card_agent_candidate_upgrade import require_workflow_delta
    if git(ROOT, "status", "--porcelain=v1", "--untracked-files=all"):
        raise ValueError("workset maintenance requires a clean trusted tooling checkout")
    git(ROOT, "ls-files", "--error-unmatch", "scripts/card_agent_workset_retry_recovery.py",
        "scripts/card-agent-workset-retry-recover.py")
    head = git(ROOT, "rev-parse", "HEAD")
    require_workflow_delta(ROOT, executor, head)
    return {"checkout": str(ROOT), "commit": head, "executor_commit_unchanged": executor}


def recover(database, job_id, *, authority, lane_id, generation, reason, check_only=False):
    """Paused maintenance using new tooling, without upgrading the model executor."""
    import card_agent_lanes as lanes
    if not isinstance(reason, str) or not 1 <= len(reason.strip()) <= 500:
        raise ValueError("maintenance requires a bounded operator reason")
    database = Path(database).resolve()
    if not database.is_file():
        raise ValueError("maintenance requires an existing queue")
    with canary_lock(database), closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        saved = lanes.require_job_lane(db, job_id, lane_id, generation, authority, include_paused=True)
        if (not store.leasing_paused(db) or store.live_lease_count(db)
                or db.execute("SELECT 1 FROM canary_runs WHERE status='running' AND id<>?", (authority,)).fetchone()
                or db.execute("SELECT 1 FROM epoch_builds WHERE status='building'").fetchone()
                or db.execute("SELECT 1 FROM lane_publications WHERE status='leased'").fetchone()):
            raise ValueError("workset maintenance requires globally paused, quiescent execution")
        config = json.loads(db.execute("SELECT config_json FROM canary_runs WHERE id=?", (authority,)).fetchone()[0])
        tooling = {**_tooling(config["workflow_commit"]), "reason": reason.strip()}
        result = restore_in_transaction(db, job_id, owner=authority, lane_id=lane_id, generation=generation,
                                        maintenance=True, check_only=check_only, tooling=tooling)
        if result is None:
            raise ValueError("maintenance target is not an exact parked candidate retry")
        return {"status": "checked" if check_only else "restored", "base_commit": saved["base_commit"], **result}
