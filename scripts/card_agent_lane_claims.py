"""Explicit lane selection and immutable lease receipts for shared workers."""

import json

import card_agent_lanes as lanes
import card_agent_store as store


def selection(db, authority, lane_id=None, generation=None):
    if (lane_id is None) != (generation is None):
        raise ValueError("lane selection requires both identity and generation")
    if lane_id is not None:
        # A stop arriving after process launch is an empty claim, not an
        # operational worker failure. Identity/generation still must match.
        lanes.require_lane(db, lane_id, generation, authority, include_paused=True)


def context(db, job_id, *, include_paused=False):
    row = db.execute("SELECT id,kind,job_json FROM jobs WHERE id=?", (job_id,)).fetchone()
    if row and row["kind"] == "semantic-review" and job_id.startswith("catalog-review-"):
        from card_agent_catalog_publication import review_context
        authority = db.execute("SELECT lease_authority FROM queue_control WHERE singleton=1").fetchone()[0]
        return review_context(db, row, authority, historical=include_paused)
    member = lanes.job_membership(db, job_id)
    if member is None:
        return None
    authority = db.execute("SELECT lease_authority FROM queue_control WHERE singleton=1").fetchone()[0]
    if not include_paused:
        import card_agent_reconciliation_dispatch as reconciliation
        row = db.execute("SELECT job_json FROM jobs WHERE id=?", (job_id,)).fetchone()
        if row and reconciliation.selected(row):
            return reconciliation.context(db, job_id, authority)
    saved = lanes.require_job_lane(db, job_id, member["lane_id"], member["generation"], authority,
                                  include_paused=include_paused)
    return {"id": saved["id"], "generation": saved["generation"], "authority": authority,
            "base_commit": saved["base_commit"]}


def ready(db, row, authority, *, lane_id=None, generation=None):
    from card_agent_optimistic_transfer import blocked_job
    if blocked_job(db,row['id']):
        return False
    if row["kind"] == "semantic-review" and row["id"].startswith("catalog-review-"):
        if lane_id is not None:
            return False
        from card_agent_catalog_publication import review_context
        from card_agent_workset_claim import background_astra_available
        try:
            review_context(db, row, authority)
            return background_astra_available(db)
        except ValueError:
            return False
    import card_agent_reconciliation_dispatch as reconciliation
    if reconciliation.selected(row):
        return reconciliation.ready(db, row, authority, lane_id=lane_id, generation=generation)
    member = lanes.job_membership(db, row["id"])
    if member is None:
        epoch=db.execute('SELECT COALESCE(MAX(epoch_number),0) FROM epochs').fetchone()[0]
        if db.execute('SELECT 1 FROM job_requirements q JOIN owner_reservations r ON r.claim_key=q.claim_key '
                'WHERE q.job_id=? AND r.owner<>? AND (r.expires_epoch IS NULL OR r.expires_epoch>=?) LIMIT 1',
                (row['id'],row['id'],epoch)).fetchone():
            return False
        return lane_id is None and not lanes.list_lanes(db, authority)
    if lane_id is not None and (member["lane_id"], member["generation"]) != (lane_id, generation):
        return False
    try:
        saved = lanes.require_job_lane(db, row["id"], member["lane_id"], member["generation"], authority)
    except ValueError:
        return False
    if saved["phase"] in {"ready", "publishing", "published"}:
        return False
    job = json.loads(row["job_json"])
    if member["role"] == "work" and job["base_ref"] != saved["base_commit"]:
        return False
    try:
        if member["role"] == "work":
            lanes._job_scope(db, saved, row)
            from card_agent_store import job_requirement_rows
            epoch = db.execute("SELECT COALESCE(MAX(epoch_number),0) FROM epochs").fetchone()[0]
            for key, _ in job_requirement_rows(job):
                owned = db.execute("SELECT job_id FROM claims WHERE claim_key=?", (key,)).fetchone()
                reserved = db.execute("SELECT owner FROM owner_reservations WHERE claim_key=? "
                    "AND (expires_epoch IS NULL OR expires_epoch>=?)", (key, epoch)).fetchone()
                if not owned or owned[0] != row["id"] or reserved and reserved[0] != row["id"]:
                    return False
        lanes.require_dependencies(db, member["lane_id"], member["generation"], job)
    except ValueError:
        return False
    return True


def capacity(db, authority, profile):
    """Shared limits are rechecked inside every lane's lease transaction."""
    import card_agent_fleet_resources as fleet
    resources = {'model': 1, **({'astra': 1} if profile.startswith('astra-') else {})}
    if not fleet.available(db, resources, authority=authority):
        return False
    if not lanes.list_lanes(db, authority):
        return True
    from card_agent_resources import MODEL_SLOTS, ASTRA_SLOTS
    parent = db.execute("SELECT config_json FROM canary_runs WHERE id=?", (authority,)).fetchone()
    config = json.loads(parent[0])
    limit = min(MODEL_SLOTS, int(config.get("workers", MODEL_SLOTS)))
    active = db.execute("SELECT job_json FROM jobs WHERE status='leased'").fetchall()
    if len(active) >= limit:
        return False
    return not profile.startswith("astra-") or sum(
        json.loads(row[0]).get("execution_profile", "luna-edit").startswith("astra-") for row in active) < ASTRA_SLOTS


def validation_capacity(db, authority):
    import card_agent_fleet_resources as fleet
    if not fleet.available(db, {'validator': 1}, authority=authority):
        return False
    if not lanes.list_lanes(db, authority):
        return True
    config = json.loads(db.execute("SELECT config_json FROM canary_runs WHERE id=?", (authority,)).fetchone()[0])
    limit = min(3, int(config.get("validators", 2)))
    return db.execute("SELECT COUNT(*) FROM jobs WHERE status='validating'").fetchone()[0] < limit


def receipt(db, entity_type, entity_id, kind):
    row = db.execute("SELECT payload_json FROM events WHERE entity_type=? AND entity_id=? "
                     "AND event_type=? ORDER BY id DESC LIMIT 1", (entity_type, entity_id, kind)).fetchone()
    return json.loads(row[0]).get("lane") if row else None


def start_context(db, job_id):
    current = context(db, job_id, include_paused=True)
    if receipt(db, "job", job_id, "job-leased") != current:
        raise ValueError("job lease belongs to another lane generation")
    return current


def require_attempt(db, job_id, attempt_id):
    current = context(db, job_id, include_paused=True)
    if receipt(db, "attempt", attempt_id, "attempt-started") != current:
        raise ValueError("attempt belongs to another lane generation")


def require_validation(db, job_id, worker, validation_id=None, *, at=None):
    """Fence the exact validation attempt, including retries by a reused worker."""
    row = require_validation_identity(db, job_id, worker, validation_id)
    job = db.execute("SELECT validation_lease_expires_at FROM jobs WHERE id=?", (job_id,)).fetchone()
    stamp = at or store.now()
    if not job[0] or job[0] <= stamp:
        raise ValueError("validation worker does not own an unexpired job lease")
    if row is not None and (not row["lease_expires_at"] or row["lease_expires_at"] <= stamp):
        raise ValueError("validation does not own this exact unexpired candidate lease")
    return row


def require_validation_identity(db, job_id, worker, validation_id=None):
    """Fence identity for stopped-owner cleanup; this grants no live lease."""
    current = context(db, job_id, include_paused=True)
    if current is not None and validation_id is None:
        raise ValueError("lane validation requires its exact validation identity")
    job = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    if not job or job["status"] != "validating" or job["validation_worker"] != worker:
        raise ValueError("validation worker does not own an unexpired job lease")
    row = db.execute("SELECT v.*,c.job_id,c.commit_hash,c.bundle_digest,c.base_commit FROM validations v "
        "JOIN candidates c ON c.id=v.candidate_id WHERE c.job_id=? AND "
        "(? IS NULL OR v.id=?) AND v.worker=? AND v.status='leased' "
        "ORDER BY c.generation DESC,v.validation_number DESC LIMIT 1",
        (job_id, validation_id, validation_id, worker)).fetchone()
    latest = store.latest_candidate(db, job_id)
    if row is None and latest is None and current is None and validation_id is None:
        return None  # Legacy imports can have no durable candidate/validation row.
    candidate = json.loads(job["candidate_json"] or "{}")
    if (not row or not latest or row["candidate_id"] != latest["id"]
            or (row["commit_hash"], row["bundle_digest"], row["base_commit"]) != (
                candidate.get("commit"), candidate.get("bundle_sha256"), candidate.get("base_commit"))):
        raise ValueError("validation does not own this exact unexpired candidate lease")
    retained = receipt(db, "validation", row["id"], "validation-leased")
    if current != retained:
        raise ValueError("validation belongs to another lane generation")
    return row
