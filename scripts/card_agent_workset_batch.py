"""Prepare one bounded intake batch without granting or rebasing an editor."""

import json

import card_agent_store as store
import card_agent_worksets as intake
import card_agent_workset_batch_contract as contract


class CohortPending(ValueError):
    """The lane received work before the atomic freeze boundary closed."""


def cohort_pending(db, lane_id, generation):
    row = db.execute("SELECT j.id,j.status FROM jobs j JOIN lane_jobs m ON m.job_id=j.id "
        "WHERE m.lane_id=? AND m.generation=? AND m.role IN ('work','review') "
        "AND j.status IN ('queued','leased','candidate-unverified','validating') ORDER BY j.id LIMIT 1",
        (lane_id, generation)).fetchone()
    if row is None:
        row = db.execute("SELECT w.review_job_id AS id,w.status FROM card_worksets w JOIN lane_jobs m ON m.job_id=w.source_id "
            "WHERE m.lane_id=? AND m.generation=? AND w.implementation_job_id IS NULL "
            "AND w.status IN ('reviewing','ready','owner-conflict','capacity') ORDER BY w.source_id LIMIT 1",
            (lane_id, generation)).fetchone()
    if row:
        return dict(row)
    from card_agent_foundation_intake import records
    return next(({"id": item["job_id"], "status": "foundation-decision-pending"}
                 for item in records(db, lane_id=lane_id, generation=generation) if item["outstanding"]), None)


def pending(db, *, lane_id=None, generation=None):
    from card_agent_foundation_intake_contract import CONTRACT
    return db.execute("SELECT COUNT(DISTINCT j.id) FROM jobs j LEFT JOIN lane_jobs m ON m.job_id=j.id "
        "WHERE j.status IN ('queued','leased') AND (EXISTS(SELECT 1 FROM card_worksets w WHERE w.review_job_id=j.id) "
        "OR json_extract(j.job_json,'$.contract')=?) AND (? IS NULL OR (m.lane_id=? AND m.generation=?))",
        (CONTRACT, lane_id, lane_id, generation)).fetchone()[0]


def lane_cohort(db, lane_id, generation, *, exclude_source=None):
    """One generation reserves its attempted cards even after a local failure."""
    from card_agent_lanes import lane
    saved = lane(db, lane_id)
    if saved["generation"] != generation:
        raise ValueError("stale lane admission generation")
    config = json.loads(db.execute("SELECT config_json FROM canary_runs WHERE id=?", (saved["authority"],)).fetchone()[0])
    limit = config.get("max_cards", 12)
    if type(limit) is not int or not 1 <= limit <= 24:
        raise ValueError("lane cohort requires a bounded configured max_cards")
    reserved = {row[0] for row in db.execute("SELECT jc.oracle_id FROM job_cards jc JOIN lane_jobs m ON m.job_id=jc.job_id "
        "WHERE m.lane_id=? AND m.generation=? AND jc.job_id<>COALESCE(?,'') "
        "AND (m.role='work' OR EXISTS(SELECT 1 FROM card_worksets w WHERE w.source_id=jc.job_id))",
        (lane_id, generation, exclude_source))}
    from card_agent_foundation_intake import reserved_cards
    reserved.update(reserved_cards(db, lane_id=lane_id, generation=generation, exclude_source=exclude_source))
    exhausted = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
        "AND event_type='lane-admission-closed' AND json_extract(payload_json,'$.generation')=? ORDER BY id DESC LIMIT 1",
        (lane_id, generation)).fetchone()
    reason = ("frozen epoch" if saved["active_epoch_id"] is not None else
              json.loads(exhausted[0])["reason"] if exhausted else
              "cohort card budget reserved" if len(reserved) >= limit else "")
    return {"status": "admission-closed" if saved["active_epoch_id"] is not None else
            "cohort-exhausted" if exhausted else "admission-closed" if reason else "admitting",
            "reason": reason, "lane_id": lane_id, "generation": generation,
            "reserved_cards": len(reserved), "max_cards": limit, "epoch_id": saved["active_epoch_id"]}


def require_new_intake(db, lane_id, generation):
    if lane_id is not None:
        cohort = lane_cohort(db, lane_id, generation)
        if cohort["status"] != "admitting":
            raise ValueError("lane admission closed: " + cohort["reason"])


def card_capacity(db, *, lane_id=None, generation=None, exclude_source=None):
    policy = db.execute("SELECT * FROM planner_policy WHERE singleton=1").fetchone()
    if not policy:
        return 0
    if lane_id is not None:
        rows = db.execute("SELECT jc.oracle_id,jc.job_id FROM job_cards jc WHERE jc.job_id IN ("
            "SELECT id FROM jobs WHERE kind IN ('parsed-consumer','compiler-cluster','typed-foundation') "
            "AND status IN ('blocked-base','queued','leased','candidate-unverified','validating','verified-candidate') "
            "UNION SELECT source_id FROM card_worksets WHERE implementation_job_id IS NULL "
            "AND status IN ('reviewing','ready','owner-conflict','capacity'))").fetchall()
        global_cards = set()
        for row in rows:
            if row["job_id"] == exclude_source:
                continue
            global_cards.add(row["oracle_id"])
        from card_agent_foundation_intake import reserved_cards
        global_cards.update(reserved_cards(db, exclude_source=exclude_source, outstanding_only=True))
        cohort = lane_cohort(db, lane_id, generation, exclude_source=exclude_source)
        horizon = min(2, policy["horizon_epochs"]) * policy["epoch_candidate_limit"]
        return max(0, min(min(24, horizon) - len(global_cards), cohort["max_cards"] - cohort["reserved_cards"]))
    occupied = {row[0] for row in db.execute("SELECT DISTINCT oracle_id FROM job_cards WHERE job_id IN ("
        "SELECT id FROM jobs WHERE kind IN ('parsed-consumer','compiler-cluster','typed-foundation') "
        "AND status IN ('blocked-base','queued','leased','candidate-unverified','validating','verified-candidate') "
        "UNION SELECT source_id FROM card_worksets WHERE implementation_job_id IS NULL "
        "AND status IN ('reviewing','ready','owner-conflict','capacity'))")}
    from card_agent_foundation_intake import reserved_cards
    occupied.update(reserved_cards(db, outstanding_only=True))
    return max(0, min(2, policy["horizon_epochs"]) * policy["epoch_candidate_limit"] - len(occupied))


def enqueue(database, source_ids, base, repo, *, owner=None, replan_reason=None, lane_id=None, generation=None):
    if not isinstance(source_ids, list) or not 1 <= len(source_ids) <= contract.MAX_ITEMS or len(set(source_ids)) != len(source_ids):
        raise ValueError("intake batch requires one to four distinct sources")
    with intake.transaction(database) as db:
        intake.authority(db, owner, base, lane_id=lane_id, generation=generation)
        require_new_intake(db, lane_id, generation)
        if pending(db) >= intake.MAX_PENDING_REVIEWS:
            raise ValueError("workset review capacity reserved for publication")
        if lane_id is not None and pending(db, lane_id=lane_id, generation=generation):
            raise ValueError("lane already has its pending intake review")
        capacity = card_capacity(db, lane_id=lane_id, generation=generation)
        source_cards, already_counted = set(), set()
        for source_id in source_ids:
            existing = db.execute("SELECT * FROM card_worksets WHERE source_id=?", (source_id,)).fetchone()
            if existing and replan_reason is None:
                raise ValueError("batch must not replace an existing review or its retry budget")
            _, job = intake.source(db, source_id, base, repo)
            identities = {card["oracle_id"] for card in job["cards"]}
            if source_cards & identities:
                raise ValueError("batch sources overlap in card identity")
            source_cards.update(identities)
            if existing and existing["status"] in {"reviewing", "ready", "owner-conflict", "capacity"}:
                already_counted.update(identities)
        if len(source_cards - already_counted) > capacity:
            raise ValueError("two-epoch card horizon is full")
        plans = [intake.enqueue(database, source_id, base, owner=owner, repo=repo, _transaction=db, _batch=True,
                    lane_id=lane_id, generation=generation,
                    reopen_reason=replan_reason, _policy_revision=replan_reason is not None)
                 for source_id in source_ids]
        if len(plans) == 1:
            return plans[0]
        plan = contract.make(plans, repo)
        stamp = store.now()
        wave = db.execute("SELECT wave_id FROM jobs WHERE id=?", (plans[0]["job_id"],)).fetchone()[0]
        db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                   "VALUES(?,?,'supervisor','D',1,'queued',?,?,?)",
                   (plan["job_id"], wave, store.canonical_json(plan), stamp, stamp))
        if lane_id is not None:
            from card_agent_lanes import bind_jobs
            bind_jobs(db, lane_id, generation, [plan["job_id"]], owner, role="review")
        for child in plans:
            source_id = intake.contract.context(child)[0]["source_id"]
            db.execute("UPDATE jobs SET status='superseded',updated_at=? WHERE id=? AND status='queued'",
                       (stamp, child["job_id"]))
            db.execute("UPDATE card_worksets SET review_job_id=?,updated_at=? WHERE source_id=?",
                       (plan["job_id"], stamp, source_id))
            store.record_event(db, "workset", source_id, "workset-review-batched", {
                "previous_review_job_id": child["job_id"], "review_job_id": plan["job_id"],
                "policy": contract.POLICY, "source_digest": intake.contract.context(child)[0]["source_digest"]})
        return plan
