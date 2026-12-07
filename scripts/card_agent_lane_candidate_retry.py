"""One automatic edit of an unchanged, retained lane repair candidate."""

from contextlib import closing
import json
from pathlib import Path

import card_agent_draft_queue as drafts
import card_agent_epoch_repair as repair
import card_agent_lanes as lanes
import card_agent_store as store
from card_agent_epoch_checkpoint import artifact
from card_agent_repair_approval import require_retained

VERSION = "card-lane-candidate-retry-v1"
MAX_EDIT_RETRIES = 1
WAITING = {"queued", "blocked-base", "leased", "candidate-unverified", "validating"}
LANE_BOUNDARY_FIELDS = ("id", "authority", "generation", "base_commit", "source_digests", "active_epoch_id", "phase")
REASON = (
    "Correct the retained candidate's independent validation failure within the unchanged assignment and grant. "
    "Restore the complete candidate, inspect the retained verification log, preserve all behavioral witnesses, "
    "and rerun the required checks. This is the single automatic edit retry, not a scope amendment or validation approval."
)


def boundary(db, job_id, scope):
    """A peer's leases, heartbeats and publications are not this lane's boundary."""
    if set(scope) != {"epoch_id", "lane_id", "generation", "authority"}:
        raise ValueError("automatic candidate retry requires exact lane and epoch authority")
    epoch_id = scope["epoch_id"]
    lane_scope = {key: scope[key] for key in ("lane_id", "generation", "authority")}
    saved = repair.require_lane_epoch(db, epoch_id, **lane_scope)
    lanes.require_job_lane(db, job_id, **lane_scope)
    epoch = db.execute("SELECT * FROM epochs WHERE id=?", (epoch_id,)).fetchone()
    admitted = repair.pending(db, epoch_id)
    if saved["phase"] != "repairing" or epoch["status"] != "frozen" or not admitted:
        raise ValueError("automatic candidate retry requires its pending frozen lane repair")
    payload = json.loads(admitted["payload_json"])
    manifest = repair.read_manifest(artifact(db, payload["manifest_digest"]))
    row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    item = next((item for item in manifest["replacements"] if item["job"]["job_id"] == job_id), None)
    if (item is None or item["job"] != json.loads(row["job_json"])
            or item["job"]["base_ref"] != saved["base_commit"]
            or payload.get("lane_id") != scope["lane_id"]
            or payload.get("lane_generation") != scope["generation"]):
        raise ValueError("automatic candidate retry differs from the retained repair assignment")
    latest = db.execute("SELECT id,status FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1",
                        (epoch_id,)).fetchone()
    if not latest or latest["id"] != manifest["failed_build_id"] or latest["status"] != "failed":
        raise ValueError("automatic candidate retry lost its exact failed build boundary")
    repair.reviewed_failure(db, manifest, check_budget=False)
    require_retained(db, manifest, payload)
    repair.require_lane_jobs(db, **lane_scope, job_ids=[manifest["review_id"]], executable=False)
    lanes.require_dependencies(db, scope["lane_id"], scope["generation"], item["job"])
    parent = db.execute("SELECT config_json FROM canary_runs WHERE id=?", (scope["authority"],)).fetchone()
    workflow = json.loads(parent[0]).get("workflow_commit")
    if not isinstance(workflow, str) or len(workflow) != 40:
        raise ValueError("automatic candidate retry requires the parent's exact workflow pin")
    return {"version": VERSION, "scope": dict(scope), "admission": dict(admitted),
            "epoch": dict(epoch), "lane": lane_boundary(saved), "workflow_commit": workflow,
            "membership": lanes.job_membership(db, job_id)}


def lane_boundary(saved):
    """Pausing changes eligibility, not the retained repair's identity."""
    return {key: saved[key] for key in LANE_BOUNDARY_FIELDS}


def require_retry_authority(db, job_id, scope):
    proof = boundary(db, job_id, scope)
    repair.require_quiescent_jobs(db, [job_id])
    row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    if row["status"] != "verification-failed":
        raise ValueError("automatic candidate retry requires a failed independent validation")
    if any(row[key] is not None for key in ("worker", "lease_expires_at", "validation_worker", "validation_lease_expires_at")):
        raise ValueError("automatic candidate retry requires released job leases")
    if row["automatic_edit_retries"] != 0 or db.execute(
            "SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? "
            "AND event_type='candidate-retry-authorized'", (job_id,)).fetchone():
        raise ValueError("retained candidate automatic edit retry budget exhausted")
    return proof


def require_continuation_authority(db, job_id, approval):
    proof = approval["automatic_retry"]
    # Initial v1 receipts retained the complete lane row. Compare their stable
    # boundary without rewriting those receipts or relaxing current pause guards.
    retained = {**proof, "lane": lane_boundary(proof["lane"])}
    if retained != boundary(db, job_id, proof["scope"]):
        raise ValueError("automatic candidate continuation lost its lane repair boundary")
    expected = {"automatic_edit_retries": approval["prior_job"]["automatic_edit_retries"] + 1,
                "automatic_validation_retries": approval["prior_job"]["automatic_validation_retries"]}
    if approval.get("continuation_counters") != expected or expected["automatic_edit_retries"] != MAX_EDIT_RETRIES:
        raise ValueError("automatic candidate continuation changed its one-use budget")


def retry_failed(database, epoch_id, job_id, repo, directory, *, lane_id, generation, authority):
    """Prepare outside the writer lock; atomically spend one exact retry via CAS."""
    scope = {"epoch_id": epoch_id, "lane_id": lane_id, "generation": generation, "authority": authority}
    with closing(store.connect(database)) as db:
        boundary(db, job_id, scope)
        row = db.execute("SELECT status FROM jobs WHERE id=?", (job_id,)).fetchone()
        if row["status"] in WAITING:
            return {"status": "waiting", "job_id": job_id, "job_status": row["status"]}
        candidate = store.latest_candidate(db, job_id)
        if candidate is None:
            raise ValueError("automatic candidate retry requires a retained candidate")
        failed = db.execute("SELECT id FROM validations WHERE candidate_id=? AND status!='expired' "
                            "ORDER BY validation_number DESC LIMIT 1", (candidate["id"],)).fetchone()
        if failed is None:
            raise ValueError("automatic candidate retry requires a retained failed validation")
        prepared = drafts.prepare_candidate_retry(db, job_id, candidate["id"], failed["id"], REASON,
                                                  Path(repo), Path(directory), automatic_scope=scope)
        with db:
            db.execute("BEGIN IMMEDIATE")
            drafts.authorize_candidate_retry(db, job_id, prepared, Path(repo), automatic_scope=scope)
            changed = db.execute("UPDATE jobs SET status='queued',worker=NULL,lease_expires_at=NULL,result_json=NULL,"
                "candidate_json=NULL,failure_reason=NULL,validation_worker=NULL,validation_lease_expires_at=NULL,"
                "verification_json=NULL,automatic_edit_retries=automatic_edit_retries+1,updated_at=? "
                "WHERE id=? AND status='verification-failed' AND automatic_edit_retries<?",
                (store.now(), job_id, MAX_EDIT_RETRIES)).rowcount
            if changed != 1:
                raise ValueError("retained candidate retry boundary or budget changed")
            store.record_event(db, "job", job_id, "job-retried", {"target": "queued", "automatic": True,
                "automatic_limit": MAX_EDIT_RETRIES, "candidate_id": candidate["id"],
                "validation_id": failed["id"], "lane": scope, "policy": VERSION})
    return {"status": "retried", "job_id": job_id, "candidate_id": candidate["id"], "validation_id": failed["id"]}
