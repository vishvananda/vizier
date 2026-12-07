"""Open fresh cohorts after trusted publication without recycling old lineages."""

from contextlib import closing
import json
from pathlib import Path

import card_agent_lanes as lanes
import card_agent_lane_publication as publication
import card_agent_store as store
from card_agent_epoch_checkpoint import artifact

BUDGET = "lane-cohort-budget-started"
RESERVED = "lane-cohort-reserved"
EXHAUSTED = "lane-fresh-sources-exhausted"
STOPPED = "lane-parent-target-reached"
BUDGET_STOPPED = "lane-parent-cohort-budget-exhausted"


def budget(db, authority, *, initialize=False):
    """Reserve every opened cohort once, including retained paused generations.

    A failed or empty cohort does not replenish this parent's allowance. The
    target bounds attempted cohorts as well as successful publications; unused
    adopted cohorts are counted conservatively rather than silently discarded.
    """
    parent = lanes._parent(db, authority)
    target, completed = parent["target_epochs"], parent["completed_epochs"]
    if type(target) is not int or type(completed) is not int or not 0 <= completed <= target or target < 1:
        raise ValueError("next cohort requires the retained bounded parent epoch target")
    event = db.execute("SELECT * FROM events WHERE entity_type='canary' AND entity_id=? AND event_type=? "
                       "ORDER BY id LIMIT 1", (authority, BUDGET)).fetchone()
    if event is None:
        value = {"target_epochs": target, "completed_epochs": completed, "generations": [
            {"lane_id": row["id"], "generation": row["generation"]}
            for row in lanes.list_lanes(db, authority) if row["phase"] != "published"]}
        if initialize:
            if not db.in_transaction:
                raise ValueError("cohort budget initialization requires a transaction")
            event_id = store.record_event(db, "canary", authority, BUDGET, value)
        else:
            event_id = None
    else:
        event_id, value = event["id"], json.loads(event["payload_json"])
        if value["target_epochs"] != target or completed < value["completed_epochs"]:
            raise ValueError("parent cohort target or completed history changed")
    reservations = [json.loads(row[0]) for row in db.execute("SELECT payload_json FROM events "
        "WHERE event_type=? AND json_extract(payload_json,'$.authority')=? ORDER BY id", (RESERVED, authority))]
    identities = {(item["lane_id"], item["generation"]) for item in value["generations"]}
    for item in reservations:
        key = (item["lane_id"], item["generation"])
        if item["budget_event_id"] != event_id or key in identities:
            raise ValueError("cohort reservation differs from the retained parent allowance")
        identities.add(key)
    allocated = value["completed_epochs"] + len(identities)
    if completed > allocated:
        raise ValueError("parent publications exceed their retained cohort reservations")
    return {"target_epochs": target, "completed_epochs": completed, "allocated_epochs": allocated,
            "remaining_epochs": max(0, target - allocated), "budget_event_id": event_id}


def initialize_budget(database, authority):
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        return budget(db, authority, initialize=True)


def settled(db, saved):
    """No current-generation work may disappear behind a generation fence."""
    scope = (saved["id"], saved["generation"])
    if saved["phase"] != "published" or lanes.live_lane_leases(db, saved["id"]):
        raise ValueError("next cohort requires a published, fully settled lane")
    if db.execute("SELECT 1 FROM jobs j JOIN lane_jobs m ON m.job_id=j.id WHERE m.lane_id=? AND m.generation=? "
            "AND m.role IN ('work','review') AND j.status IN "
            "('proposed','queued','blocked-base','leased','candidate-unverified','verification-failed','validating','verified-candidate') LIMIT 1",
            scope).fetchone():
        raise ValueError("next cohort cannot abandon queued or unsettled lane work")
    from card_agent_workset_batch import cohort_pending
    if cohort_pending(db, *scope):
        raise ValueError("next cohort cannot abandon unresolved lane intake")
    if db.execute("SELECT 1 FROM refresh_requests r JOIN candidates c ON c.id=r.candidate_id "
            "JOIN lane_jobs m ON m.job_id=c.job_id WHERE m.lane_id=? AND m.generation=? "
            "AND r.status IN ('pending','queued','leased') LIMIT 1", scope).fetchone():
        raise ValueError("next cohort cannot abandon pending candidate refresh")
    if db.execute("SELECT 1 FROM epoch_builds b JOIN lane_epochs m ON m.epoch_id=b.epoch_id "
            "WHERE m.lane_id=? AND m.generation=? AND (b.status='building' OR "
            "(b.status IN ('waiting-review','ready') AND b.build_number=(SELECT MAX(newer.build_number) "
            "FROM epoch_builds newer WHERE newer.epoch_id=b.epoch_id))) LIMIT 1",
            scope).fetchone() or db.execute("SELECT 1 FROM lane_publications WHERE lane_id=? AND generation=? "
                                          "AND status='leased'", scope).fetchone():
        raise ValueError("next cohort still has an owned build, review or publisher")
    from card_agent_epoch_repair import pending
    if pending(db, saved["active_epoch_id"]):
        raise ValueError("next cohort cannot abandon pending epoch repair")


def _published(db, database, saved, repo):
    build = publication._ready_proof(db, saved, saved["ready_build_id"])
    if saved["ready_proof_json"] != store.canonical_json(build):
        raise ValueError("published cohort's retained proof changed")
    rows = db.execute("SELECT * FROM lane_publications WHERE lane_id=? AND generation=? AND build_id=? "
                      "AND status='published'", (saved["id"], saved["generation"], build["id"])).fetchall()
    if len(rows) != 1:
        raise ValueError("next cohort needs its exact published lane receipt")
    published = dict(rows[0])
    event = db.execute("SELECT * FROM events WHERE entity_type='lane' AND entity_id=? AND event_type='lane-published' "
        "AND json_extract(payload_json,'$.token')=?", (saved["id"], published["token"])).fetchone()
    if not event or json.loads(event["payload_json"]) != {
            "token": published["token"], "generation": saved["generation"],
            "delivery_commit": build["delivery_commit"], "receipt_digest": published["receipt_digest"]}:
        raise ValueError("next cohort lost its publication completion event")
    from card_agent_publish import require_completed_receipt
    require_completed_receipt(db, Path(database), build["epoch_id"], build["delivery_commit"],
                              published["receipt_digest"], repo)
    return {"publication_token": published["token"], "publication_event_id": event["id"],
            "receipt_digest": published["receipt_digest"], "build_id": build["id"], "epoch_id": build["epoch_id"],
            "delivery_commit": build["delivery_commit"]}


def advance(database, lane_id, generation, authority, repo):
    """Read immutable proof/discovery, then CAS one generation in a short write.

    Source discovery is advisory: the ordinary batch transaction still owns
    admission and all current claim, source, model and card-capacity checks.
    """
    from card_agent_foundation_intake import discover
    from card_agent_workset_refill import closure_boundary
    with closing(store.connect(database)) as db:
        db.execute("BEGIN")
        saved = lanes.require_lane(db, lane_id, generation, authority)
        from card_agent_lane_drain import held
        stopped=held(db,lane_id,generation,authority)
        if stopped:
            return stopped
        settled(db, saved)
        remaining = budget(db, authority)
        if not remaining["remaining_epochs"]:
            return {"status": "target-reserved", **remaining}
        old = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
            "AND event_type=? AND json_extract(payload_json,'$.generation')=?",
            (lane_id, EXHAUSTED, generation)).fetchone()
        if old:
            return {"status": "source-pool-exhausted", **json.loads(old[0])}
        parent = lanes._parent(db, authority)
        base = parent["current_base"]
        config = json.loads(parent["config_json"])
        limit = config.get("max_cards", 12)
        if type(limit) is not int or not 1 <= limit <= 24:
            raise ValueError("next cohort requires a bounded configured card limit")
        proof = _published(db, database, saved, repo)
        lanes.require_published_descendant(db, proof["delivery_commit"], base)
        lanes._accepted_base(db, parent, base)
        lanes._sources(db, saved["source_digests"])
        found = discover(db, base, repo, lane_id=lane_id, generation=generation)
        fresh = [item for item in found if item["status"] in {"reviewable", "owner-conflict"}
            and 0 < len(item.get("cards", [])) <= limit
            and lanes.job_membership(db, item["source_id"]) is None
            and not db.execute("SELECT 1 FROM card_worksets WHERE source_id=? OR implementation_job_id=?",
                               (item["source_id"], item["source_id"])).fetchone()]
        ready = [item["source_id"] for item in fresh if item["status"] == "reviewable"]
        source_boundary = closure_boundary(db, base, lane_id, generation)
        db.rollback()
        with db:
            db.execute("BEGIN IMMEDIATE")
            current = lanes.require_lane(db, lane_id, generation, authority)
            settled(db, current)
            parent = lanes._parent(db, authority)
            if parent["current_base"] != base:
                return {"status": "waiting-next-cohort", "reason": "accepted parent base changed during source checks"}
            keys = ("phase", "base_commit", "source_digests", "active_epoch_id", "ready_build_id", "ready_proof_json")
            if any(current[key] != saved[key] for key in keys):
                raise ValueError("published lane boundary changed during source checks")
            receipt = db.execute("SELECT * FROM lane_publications WHERE token=?", (proof["publication_token"],)).fetchone()
            event = db.execute("SELECT * FROM events WHERE id=?", (proof["publication_event_id"],)).fetchone()
            if not receipt or any(receipt[key] != value for key, value in {
                    "lane_id": lane_id, "generation": generation, "build_id": proof["build_id"],
                    "status": "published", "receipt_digest": proof["receipt_digest"]}.items()) or not event or json.loads(event["payload_json"]) != {
                        "token": proof["publication_token"], "generation": generation,
                        "delivery_commit": proof["delivery_commit"], "receipt_digest": proof["receipt_digest"]}:
                raise ValueError("published receipt changed during source checks")
            remaining = budget(db, authority, initialize=True)
            if not remaining["remaining_epochs"]:
                return {"status": "target-reserved", **remaining}
            if closure_boundary(db, base, lane_id, generation) != source_boundary:
                return {"status": "waiting-next-cohort", "reason": "source eligibility changed during discovery"}
            if fresh and not ready:
                return {"status": "waiting-next-cohort", "reason": "fresh sources still have current owner conflicts"}
            boundary = {"authority": authority, "lane_id": lane_id, "previous_generation": generation,
                        "base_commit": base, "previous_base": saved["base_commit"], **proof}
            if not ready:
                value = {**boundary, "generation": generation,
                         "reason": "no fresh unassigned source fits the retained admission rules"}
                store.record_event(db, "lane", lane_id, EXHAUSTED, value)
                return {"status": "source-pool-exhausted", **value}
            # No old membership, retry, source, claim or budget row is rewritten.
            result = publication.advance_base(db, lane_id, generation, base, saved["source_digests"], authority)
            store.record_event(db, "lane", lane_id, RESERVED, {**boundary, "generation": result["generation"],
                "budget_event_id": remaining["budget_event_id"], "discovered_sources": ready,
                "source_digests": saved["source_digests"]})
            return {"status": "next-cohort", "lane": result, **budget(db, authority)}


def terminal_status(db, authority, remaining):
    if remaining["completed_epochs"] >= remaining["target_epochs"]:
        return "target-complete"
    if remaining["remaining_epochs"]:
        return None
    for saved in lanes.list_lanes(db, authority):
        if saved["pause_reason"] or saved["phase"] == "parked":
            continue
        try:
            settled(db, saved)
        except ValueError:
            return None
    return "cohort-budget-exhausted"


def stop_at_target(database, authority):
    """Hold authority and paused lanes intact at the durable terminal boundary."""
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        parent = lanes._parent(db, authority)
        remaining = budget(db, authority)
        status = terminal_status(db, authority, remaining)
        if not status:
            return False
        if store.live_lease_count(db) or db.execute("SELECT 1 FROM epoch_builds WHERE status='building'").fetchone() or db.execute(
                "SELECT 1 FROM lane_publications WHERE status='leased'").fetchone():
            return False
        stamp = store.now()
        db.execute("UPDATE queue_control SET leasing_paused=1,reason=?,updated_at=? WHERE singleton=1",
                   ("Lane parent reached its retained epoch target" if status == "target-complete" else
                    "Lane parent exhausted its retained cohort budget; paused lanes retained", stamp))
        store.record_event(db, "canary", authority, STOPPED if status == "target-complete" else BUDGET_STOPPED, {
            "target_epochs": parent["target_epochs"], "completed_epochs": parent["completed_epochs"],
            "allocated_epochs": remaining["allocated_epochs"],
            "retained_authority": True, "retained_lane_pauses": True})
        return True
