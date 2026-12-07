"""A durable publication turn spans one lane's reconciliation and final gate.

This is not an execution lease: peers can edit and validate, and elapsed time
never abandons its owner. Only completed publication or a retained, drained
failed build settles a turn. Existing reconciliation allowances remain intact.
"""

from contextlib import closing
import json

import card_agent_lanes as lanes
import card_agent_store as store
from card_agent_epoch_checkpoint import artifact
from card_agent_review import digest

CONTRACT = "card-agent-lane-publication-turn-v1"
ACQUIRED = "lane-publication-turn-acquired"
RELEASED = "lane-publication-turn-released"


def active(db):
    rows = []
    for row in db.execute("SELECT * FROM events WHERE entity_type='lane' AND event_type=? ORDER BY id", (ACQUIRED,)):
        releases = db.execute("SELECT * FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=? "
            "AND json_extract(payload_json,'$.turn_id')=? ORDER BY id", (row["entity_id"], RELEASED, row["id"])).fetchall()
        if releases:
            try:
                value, closed = json.loads(row["payload_json"]), json.loads(releases[0]["payload_json"])
                if (len(releases) != 1 or releases[0]["id"] <= row["id"] or set(closed) != {
                        "turn_id", "scope_digest", "proof", "proof_digest"}
                        or value["contract"] != CONTRACT or digest(value["scope"]) != value["scope_digest"]
                        or closed["scope_digest"] != value["scope_digest"] or digest(closed["proof"]) != closed["proof_digest"]
                        or closed["proof"]["status"] not in {"published", "failed"}):
                    raise ValueError("publication turn settlement receipt changed")
            except (KeyError, TypeError) as error:
                raise ValueError("invalid publication turn settlement receipt") from error
        else:
            rows.append(row)
    if len(rows) > 1:
        raise ValueError("multiple unsettled publication turns")
    if not rows:
        return None
    row = rows[0]
    try:
        value = json.loads(row["payload_json"])
        scope = value["scope"]
        member = lanes.epoch_membership(db, scope["epoch_id"])
        saved = lanes.lane(db, row["entity_id"])
        if (set(value) != {"contract", "scope", "scope_digest"} or value["contract"] != CONTRACT
                or digest(scope) != value["scope_digest"] or set(scope) != {
                    "lane_id", "generation", "authority", "epoch_id", "base_commit", "build_id", "ready_proof_digest"}
                or not member or (member["lane_id"], member["generation"]) != (scope["lane_id"], scope["generation"])
                or (saved["id"], saved["generation"], saved["authority"], saved["active_epoch_id"], saved["base_commit"]) != (
                    scope["lane_id"], scope["generation"], scope["authority"], scope["epoch_id"], scope["base_commit"])
                or row["entity_id"] != scope["lane_id"]):
            raise ValueError("publication turn differs from its immutable lane boundary")
    except (KeyError, TypeError) as error:
        raise ValueError("invalid publication turn receipt") from error
    return {"turn_id": row["id"], **value}


def owns(turn, saved):
    return turn is not None and all(turn["scope"][key] == saved[field] for key, field in (
        ("lane_id", "id"), ("generation", "generation"), ("authority", "authority"), ("epoch_id", "active_epoch_id")))


def next_lane(db):
    """The oldest current ready receipt wins; rebuilt owners retain their turn."""
    row = db.execute("SELECT l.id FROM pipeline_lanes l JOIN events e ON e.entity_type='lane' "
        "AND e.entity_id=l.id AND e.event_type='lane-publication-ready' "
        "AND json_extract(e.payload_json,'$.generation')=l.generation "
        "AND json_extract(e.payload_json,'$.build_id')=l.ready_build_id "
        "WHERE l.phase='ready' AND l.pause_reason='' ORDER BY e.id,l.id LIMIT 1").fetchone()
    return row[0] if row else None


def available(db, saved):
    turn = active(db)
    publisher = db.execute("SELECT lane_id,generation FROM lane_publications WHERE status='leased'").fetchone()
    if publisher:
        # Expiry alone cannot settle a retained publisher; its exact owner must
        # recover ahead of peers even though publishing is not a ready phase.
        return tuple(publisher) == (saved["id"], saved["generation"]) and (turn is None or owns(turn, saved))
    return owns(turn, saved) if turn else next_lane(db) in {None, saved["id"]}


def acquire(db, saved):
    """Called inside the observation/reconciliation writer transaction."""
    turn = active(db)
    if turn:
        if not owns(turn, saved):
            raise ValueError("another lane owns the reconciliation publication turn")
        return turn
    if not available(db, saved):
        raise ValueError("an earlier ready lane has the next publication turn")
    publisher = db.execute("SELECT lane_id,generation FROM lane_publications WHERE status='leased'").fetchone()
    if publisher and tuple(publisher) != (saved["id"], saved["generation"]):
        raise ValueError("publication turn waits for the retained publisher")
    from card_agent_lane_publication import _ready_proof
    proof = _ready_proof(db, saved, saved["ready_build_id"])
    if saved["phase"] != "ready" or store.canonical_json(proof) != saved["ready_proof_json"]:
        raise ValueError("publication turn requires the exact ready proof")
    scope = {"lane_id": saved["id"], "generation": saved["generation"], "authority": saved["authority"],
        "epoch_id": saved["active_epoch_id"], "base_commit": saved["base_commit"],
        "build_id": saved["ready_build_id"], "ready_proof_digest": digest(proof)}
    store.record_event(db, "lane", saved["id"], ACQUIRED,
                       {"contract": CONTRACT, "scope": scope, "scope_digest": digest(scope)})
    return active(db)


def require_owner(db, saved=None):
    turn = active(db)
    if turn and (saved is None or not owns(turn, saved)):
        raise ValueError("publication waits for the reconciliation publication turn")
    return turn


def _release(db, turn, proof):
    store.record_event(db, "lane", turn["scope"]["lane_id"], RELEASED,
        {"turn_id": turn["turn_id"], "scope_digest": turn["scope_digest"], "proof": proof, "proof_digest": digest(proof)})


def completed(db, saved, receipt_digest):
    turn = require_owner(db, saved)
    if turn is None:
        return  # Retained pre-turn publications remain compatible.
    row = db.execute("SELECT p.* FROM lane_publications p JOIN epoch_builds b ON b.id=p.build_id "
        "WHERE p.lane_id=? AND p.generation=? AND b.epoch_id=? AND p.status='published' AND p.receipt_digest=?",
        (saved["id"], saved["generation"], saved["active_epoch_id"], receipt_digest)).fetchone()
    if not row or saved["phase"] != "published":
        raise ValueError("publication turn needs its completed publisher receipt")
    _release(db, turn, {"status": "published", "token": row["token"], "receipt_digest": receipt_digest})


def _failure_boundary(db, turn):
    """DB-only drain/CAS dependencies; peer progress never invalidates these."""
    scope = turn["scope"]
    lane_id, epoch_id = scope["lane_id"], scope["epoch_id"]
    if (lanes.live_lane_leases(db, lane_id)
            or db.execute("SELECT 1 FROM jobs j JOIN lane_jobs m ON m.job_id=j.id WHERE m.lane_id=? "
                          "AND m.generation=? AND j.status='queued'", (lane_id, scope["generation"])).fetchone()
            or db.execute("SELECT 1 FROM epoch_builds WHERE epoch_id=? AND status='building'", (epoch_id,)).fetchone()
            or db.execute("SELECT 1 FROM lane_publications WHERE lane_id=? AND status='leased'", (lane_id,)).fetchone()
            or db.execute("SELECT 1 FROM refresh_requests r JOIN lane_jobs m ON m.job_id=r.job_id "
                          "WHERE m.lane_id=? AND m.generation=? AND r.status IN ('pending','leased')",
                          (lane_id, scope["generation"])).fetchone()
            or db.execute("SELECT 1 FROM events i WHERE i.event_type='publication-intended' AND NOT EXISTS("
                "SELECT 1 FROM events c WHERE c.entity_type=i.entity_type AND c.entity_id=i.entity_id "
                "AND c.event_type='publication-completed' AND c.id>i.id)").fetchone()):
        return None
    build = db.execute("SELECT * FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch_id,)).fetchone()
    event = db.execute("SELECT * FROM events WHERE entity_type='epoch-build' AND entity_id=? "
        "AND event_type='epoch-build-failed' AND id>? ORDER BY id DESC LIMIT 1",
        (build["id"] if build else None, turn["turn_id"])).fetchone()
    if not build or build["status"] != "failed" or not build["finished_at"] or not event:
        return None  # Pauses, abandoned processes and pending reviews are not terminal failure proof.
    if _continuation_pending(db, build, scope, event["id"]):
        return None
    if json.loads(event["payload_json"]) != {"report_digest": build["report_digest"], "delivery_commit": build["delivery_commit"] or ""}:
        raise ValueError("failed publication turn lost its exact build completion event")
    return {"build": dict(build), "event": dict(event)}


def _continuation_pending(db, build, scope, failed_event):
    """Keep already-issued work, not hypothetical future repair eligibility."""
    import card_agent_epoch_repair as repair
    import card_agent_epoch_quarantine as quarantine
    import card_agent_lane_owner_evidence as owner
    import card_agent_epoch_performance as performance
    import card_agent_lane_correction as correction
    import card_agent_reconciliation_patch as reconciliation
    import card_agent_integration_maintenance as maintenance
    epoch_id, build_id = build["epoch_id"], build["id"]
    if repair.pending(db, epoch_id):
        return True
    patch = maintenance.pending_status(db, epoch_id)
    policy = maintenance if patch else reconciliation
    patch = patch or reconciliation.pending_status(db, epoch_id)
    if patch and patch["status"] != "integration-approval-blocked":
        if patch["status"] != "integration-approval-ready":
            return True
        row = db.execute("SELECT * FROM jobs WHERE id=?", (patch["job_id"],)).fetchone()
        job = policy.parse_job(json.loads(row["job_json"]))
        checked = policy._flow.checked_review(db, job, row)
        if checked["result"]["decision"] != "refused":
            return True
    # The latest maintenance ticket takes precedence over older continuation
    # formats, exactly as in LaneEpoch; do not reinterpret historical receipts.
    if maintenance.ticket(db, epoch_id):
        if maintenance.can_resume(db, epoch_id, build_id):
            return True
    elif any(check(db, epoch_id, build_id) for check in (repair.can_resume, quarantine.can_resume,
             owner.can_resume, performance.can_resume, correction.can_resume, reconciliation.can_resume)):
        return True
    # A returned, approved supervisor proposal is issued authority even during
    # the brief handoff before the admission transaction creates its work job.
    return db.execute("SELECT 1 FROM jobs j JOIN lane_jobs m ON m.job_id=j.id JOIN events e "
        "ON e.entity_type='job' AND e.entity_id=j.id AND e.event_type='supervisor-finished' "
        "WHERE m.lane_id=? AND m.generation=? AND e.id>? AND j.kind='supervisor' AND j.status='investigated' "
        "AND json_extract(j.result_json,'$.result.decision') IN ('repair','quarantine','approve','planned')",
        (scope["lane_id"], scope["generation"], failed_event)).fetchone() is not None


def settle_failure(database):
    """Caller holds publisher locks and has checked the unresolved Git ledger.

    Read the retained artifact outside the writer, then compare only the exact
    turn and DB completion/drain boundary. No retry or candidate state changes.
    """
    with closing(store.connect(database)) as db:
        turn = active(db)
        boundary = _failure_boundary(db, turn) if turn else None
        if boundary is None:
            return None
        build = boundary["build"]
        report = json.loads(artifact(db, build["report_digest"]).read_text())
        if (report.get("contract") != "card-agent-epoch-build-report-v1" or report.get("build_id") != build["id"]
                or any(report.get(key) != build[key] for key in ("epoch_id", "status", "frozen_base", "publication_base", "rebase_count"))
                or report.get("reason") != build["failure_reason"] or build["frozen_base"] != turn["scope"]["base_commit"]):
            raise ValueError("failed publication turn report differs from its retained build")
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        if active(db) != turn or _failure_boundary(db, turn) != boundary:
            return None  # A resumed owner is a wait, not a failure of its peer.
        proof = {"status": "failed", "build_id": build["id"], "report_digest": build["report_digest"],
                 "failure_event_id": boundary["event"]["id"]}
        _release(db, turn, proof)
        return proof
