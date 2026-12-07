"""Permanently park completed candidate-free work without renewing its budget.

This is a coordinator disposition, not a replacement model verdict. The exact
terminal upload proves that the editor has returned; infrastructure failures,
candidate histories and unfinished epoch work cannot use this path.
"""

from contextlib import closing
import json
from pathlib import Path

import card_agent_contract as card
import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_workset_claim as claims
from card_agent_epoch_repair import require_quiescent_jobs
from card_agent_review import digest

CONTRACT = "card-workset-terminal-settlement-v1"
EVENT = "workset-permanently-parked"
TERMINAL = frozenset({"needs_review", "needs_foundation", "refused"})


def rows(db, sql, args=()):
    return [dict(row) for row in db.execute(sql, args)]


def compact(row):
    return {key: {"sha256": digest(value)} if key.endswith("_json") and value is not None else value
            for key, value in dict(row).items()}


def boundary(db, source_id, *, owner, base, lane_id, generation, released=False):
    saved = lanes.require_lane(db, lane_id, generation, owner, base_commit=base, include_paused=True)
    if saved["active_epoch_id"] is not None or saved["phase"] not in {"planning", "admitting", "editing"}:
        raise ValueError("candidate-free settlement requires an unfinished, unfrozen intake cohort")
    entry = db.execute("SELECT * FROM card_worksets WHERE source_id=?", (source_id,)).fetchone()
    if not entry or entry["status"] != "parked" or not entry["implementation_job_id"] or entry["base_commit"] != base:
        raise ValueError("settlement requires an exact parked admitted workset")
    ids = [source_id, entry["review_job_id"], entry["implementation_job_id"]]
    for identity in ids:
        lanes.require_job_membership(db, identity, lane_id, generation, owner, include_paused=True)
    lanes.require_job_lane(db, ids[-1], lane_id, generation, owner, include_paused=True)
    require_quiescent_jobs(db, ids)
    marks = ",".join("?" for _ in ids)
    jobs = rows(db, f"SELECT * FROM jobs WHERE id IN ({marks}) ORDER BY id", ids)
    row = next(job for job in jobs if job["id"] == ids[-1])
    if (row["status"] not in TERMINAL or row["candidate_json"] is not None
            or any(job[key] is not None for job in jobs for key in
                   ("worker", "lease_expires_at", "validation_worker", "validation_lease_expires_at"))
            or db.execute(f"SELECT 1 FROM candidates WHERE job_id IN ({marks})", ids).fetchone()
            or db.execute(f"SELECT 1 FROM dependencies WHERE dependency_id IN ({marks}) AND job_id NOT IN ({marks})", ids + ids).fetchone()
            or db.execute(f"SELECT 1 FROM refresh_requests WHERE job_id IN ({marks}) AND status IN ('pending','queued','leased')", ids).fetchone()
            or db.execute(f"SELECT 1 FROM owner_reservations WHERE owner IN ({marks})", ids).fetchone()):
        raise ValueError("settlement cannot abandon a candidate, dependent or active ownership")
    job = card.parse_job(json.loads(row["job_json"]))
    result = card.parse_result(json.loads(row["result_json"] or "null"), job)
    attempts = rows(db, f"SELECT * FROM attempts WHERE job_id IN ({marks}) ORDER BY job_id,attempt_number", ids)
    latest = next((attempt for attempt in reversed(attempts) if attempt["job_id"] == row["id"]), None)
    finished = db.execute("SELECT * FROM events WHERE entity_type='job' AND entity_id=? AND event_type='job-finished' "
                          "ORDER BY id DESC LIMIT 1", (row["id"],)).fetchone()
    if (not latest or not latest["finished_at"] or latest["stage"] != row["status"]
            or latest["stage"] not in store.TERMINAL_ATTEMPT_STATES or latest["base_commit"] != base
            or job["base_ref"] != base or result["decision"] != row["status"]
            or json.loads(latest["state_json"]).get("result") != result or not finished
            or json.loads(finished["payload_json"]) != {"attempt_id": latest["id"], "candidate_id": None, "status": row["status"]}):
        raise ValueError("settlement requires the exact terminal editor result and completed upload")
    owned = rows(db, f"SELECT * FROM claims WHERE job_id IN ({marks}) ORDER BY claim_key", ids)
    required = set(store.job_requirement_rows(job))
    expected = {item for item in required if item[1] == "oracle"} if released else required
    if (not expected or any(claim["job_id"] != row["id"] for claim in owned)
            or {(claim["claim_key"], claim["claim_kind"]) for claim in owned} != expected):
        raise ValueError("settlement claim ownership or retained Oracle tombstones changed")
    receipts = rows(db, f"SELECT * FROM events WHERE entity_id IN ({marks}) AND event_type IN "
        "('job-superseded','workset-admitted','foundation-admitted','foundation-reassessment-enqueued',"
        "'foundation-reassessment-collected','supervisor-finished','foundation-output-recovered','workset-parked') ORDER BY id", ids)
    return {"lane": {key: saved[key] for key in ("id", "authority", "generation", "base_commit", "source_digests")},
        "workset": dict(entry), "jobs": [compact(item) for item in jobs],
        "attempts": [compact(item) for item in attempts], "finished": dict(finished), "claims": owned,
        "members": rows(db, f"SELECT * FROM lane_jobs WHERE job_id IN ({marks}) ORDER BY job_id", ids),
        "supersessions": rows(db, f"SELECT * FROM job_supersessions WHERE job_id IN ({marks}) ORDER BY job_id", ids),
        "receipts": receipts}


def retained(db, source_id, *, owner, base, lane_id, generation):
    events = rows(db, "SELECT payload_json FROM events WHERE entity_type='workset' AND entity_id=? AND event_type=?",
                  (source_id, EVENT))
    if not events:
        return None
    if len(events) != 1:
        raise ValueError("workset has ambiguous permanent settlement receipts")
    payload = json.loads(events[0]["payload_json"])
    audit = payload["audit"]
    if (payload["sha256"] != digest(audit) or audit["contract"] != CONTRACT
            or audit["disposition"] != "permanent-park" or audit["retry_authorized"] is not False):
        raise ValueError("workset permanent settlement receipt changed")
    current = boundary(db, source_id, owner=owner, base=base, lane_id=lane_id, generation=generation, released=True)
    expected = {**audit["boundary"], "claims": [item for item in audit["boundary"]["claims"] if item["claim_kind"] == "oracle"]}
    if current != expected:
        raise ValueError("permanently parked workset differs from its retained terminal boundary")
    entry = claims.workset(db, current["workset"]["implementation_job_id"])
    row = db.execute("SELECT * FROM jobs WHERE id=?", (entry["implementation_job_id"],)).fetchone()
    if not claims.proof(db, entry, row):
        raise ValueError("permanently parked workset lost its original admission proof")
    return payload


def prepare(database, source_id, **scope):
    with closing(store.connect(database)) as db:
        db.execute("BEGIN")
        old = retained(db, source_id, **scope)
        if old:
            return old
        saved = boundary(db, source_id, **scope)
        entry = db.execute("SELECT * FROM card_worksets WHERE source_id=?", (source_id,)).fetchone()
        row = db.execute("SELECT * FROM jobs WHERE id=?", (entry["implementation_job_id"],)).fetchone()
        if not claims.proof(db, entry, row):
            raise ValueError("settlement requires the retained checked workset admission")
        audit = {"contract": CONTRACT, "database": str(Path(database).resolve()), "disposition": "permanent-park",
                 "retry_authorized": False, "boundary": saved}
        return {"sha256": digest(audit), "audit": audit}


def apply(database, prepared):
    audit = prepared["audit"]
    if (prepared["sha256"] != digest(audit) or audit["contract"] != CONTRACT
            or audit["database"] != str(Path(database).resolve())):
        raise ValueError("settlement preparation digest changed")
    saved = audit["boundary"]["lane"]
    source_id = audit["boundary"]["workset"]["source_id"]
    scope = dict(owner=saved["authority"], base=saved["base_commit"], lane_id=saved["id"], generation=saved["generation"])
    # Artifact reads and proof parsing precede the shared writer transaction.
    if prepare(database, source_id, **scope) != prepared:
        raise ValueError("settlement boundary changed since preparation")
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        existing = db.execute("SELECT payload_json FROM events WHERE entity_type='workset' AND entity_id=? AND event_type=?",
                              (source_id, EVENT)).fetchone()
        if existing:
            if json.loads(existing[0]) != prepared:
                raise ValueError("workset has a different permanent settlement")
            expected = {**audit["boundary"], "claims": [item for item in audit["boundary"]["claims"] if item["claim_kind"] == "oracle"]}
            if boundary(db, source_id, **scope, released=True) != expected:
                raise ValueError("settlement boundary changed during preparation")
            return {"status": "already-settled", "source_id": source_id, "sha256": prepared["sha256"]}
        if boundary(db, source_id, **scope) != audit["boundary"]:
            raise ValueError("settlement boundary changed during preparation")
        released = [item for item in audit["boundary"]["claims"] if item["claim_kind"] != "oracle"]
        for claim in released:
            if db.execute("DELETE FROM claims WHERE claim_key=? AND claim_kind=? AND job_id=?",
                          (claim["claim_key"], claim["claim_kind"], claim["job_id"])).rowcount != 1:
                raise ValueError("settlement claim owner changed")
        store.record_event(db, "workset", source_id, EVENT, prepared)
        return {"status": "settled", "source_id": source_id, "sha256": prepared["sha256"], "released_claims": len(released)}


def cycle(database, base, *, owner, lane_id, generation):
    """Recover old parks and settle new terminal uploads, without model work."""
    with closing(store.connect(database)) as db:
        lanes.require_lane(db, lane_id, generation, owner, base_commit=base)
        sources = [row[0] for row in db.execute("SELECT w.source_id FROM card_worksets w JOIN jobs j ON j.id=w.implementation_job_id "
            "JOIN lane_jobs m ON m.job_id=j.id WHERE m.lane_id=? AND m.generation=? AND w.status='parked' "
            "AND j.status IN ('needs_review','needs_foundation','refused') AND j.candidate_json IS NULL "
            "AND NOT EXISTS(SELECT 1 FROM events e WHERE e.entity_type='workset' AND e.entity_id=w.source_id AND e.event_type=?)",
            (lane_id, generation, EVENT))]
    for source_id in sources:
        try:
            apply(database, prepare(database, source_id, owner=owner, base=base, lane_id=lane_id, generation=generation))
        except ValueError as error:
            payload = {"generation": generation, "reason": str(error)[:2000]}
            with closing(store.connect(database)) as db, db:
                lanes.require_lane(db, lane_id, generation, owner, base_commit=base)
                if not db.execute("SELECT 1 FROM events WHERE entity_type='workset' AND entity_id=? "
                    "AND event_type='workset-settlement-blocked' AND payload_json=?", (source_id, store.canonical_json(payload))).fetchone():
                    store.record_event(db, "workset", source_id, "workset-settlement-blocked", payload)
