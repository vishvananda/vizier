"""One bounded pass of intake; terminal failures park without hiding peers."""

from contextlib import closing
import json

import card_agent_store as store
import card_agent_worksets as intake
from card_agent_workset_admission import admit

LUNA_READY_TARGET = 4
KIND_ORDER = {"parsed-consumer": 0, "compiler-cluster": 1, "typed-foundation": 2}


def closure_boundary(db, base, lane_id, generation, *, source_ids=None):
    """DB-only inputs to this lane's empty-intake decision, without heartbeats.

    Discovery still verifies Git and immutable artifacts outside the writer
    transaction. This comparison retains the rows that can change its source
    eligibility, ownership or admission budget; unrelated events are not inputs.
    """
    import card_agent_lanes as lanes
    from card_agent_workset_batch import card_capacity, lane_cohort, pending

    def rows(sql, parameters=()):
        return [tuple(row) for row in db.execute(sql, parameters)]

    def checked(check, *args):
        try:
            check(db, *args)
        except ValueError as error:
            return str(error)
        return None

    saved = lanes.lane(db, lane_id)
    scope = (lane_id, generation)
    # Reviewed baseline eligibility depends on these retained receipts, not on
    # every subsequently published peer epoch or its progress events.
    reviews = rows("SELECT r.id,r.review_digest,x.report_digest,x.rebased_commit,a.uri,z.uri "
        "FROM workflow_reviews r JOIN workflow_reconciliations x ON x.review_id=r.id "
        "LEFT JOIN artifacts a ON a.digest=r.review_digest LEFT JOIN artifacts z ON z.digest=x.report_digest "
        "WHERE r.status='frozen' ORDER BY r.id")
    reviews = [row for row in reviews if checked(intake.require_accepted_descendant, row[3], base) is None]
    sources = []
    pool = rows("SELECT j.id FROM jobs j LEFT JOIN lane_jobs m ON m.job_id=j.id "
        "WHERE j.kind IN ('parsed-consumer','compiler-cluster','typed-foundation') "
        "AND j.status IN ('failed','needs_foundation','needs_review','refused','split') "
        "AND (m.job_id IS NULL OR (m.lane_id=? AND m.generation=?)) ORDER BY j.id", scope)
    for (source_id,) in pool:
        if source_ids is not None and source_id not in source_ids:
            continue
        if checked(intake.require_source_pins, source_id, lane_id, generation) is not None:
            continue
        source = db.execute("SELECT id,wave_id,kind,status,job_json,result_json,candidate_json,failure_reason,"
            "automatic_edit_retries,automatic_validation_retries FROM jobs WHERE id=?", (source_id,)).fetchone()
        # Invalid envelopes stay bound by their exact JSON; valid discovery
        # already rejects them, without inventing a second contract parser.
        try:
            job = intake.card.parse_job(json.loads(source["job_json"]))
            keys = store.canonical_json([key for key, _ in store.job_requirement_rows(job)])
            oracles = store.canonical_json([card["oracle_id"] for card in job["cards"]])
            dependencies = job["dependencies"]
        except (KeyError, TypeError, ValueError):
            job, keys, oracles, dependencies = {}, "[]", "[]", []
        deps = [(dependency,
                 rows("SELECT kind,status,job_json FROM jobs WHERE id=?", (dependency,)),
                 checked(lanes.require_completed_dependency, dependency, base)) for dependency in dependencies]
        sources.append({
            "job": tuple(source), "dependencies": deps,
            "dependency_edges": rows("SELECT dependency_id FROM dependencies WHERE job_id=? ORDER BY dependency_id", (source_id,)),
            "member": rows("SELECT lane_id,generation,role FROM lane_jobs WHERE job_id=?", (source_id,)),
            "sets": rows("SELECT set_code FROM job_sets WHERE job_id=? ORDER BY set_code", (source_id,)),
            "cards": rows("SELECT oracle_id,set_code FROM job_cards WHERE job_id=? ORDER BY oracle_id,set_code", (source_id,)),
            "wave": rows("SELECT base_commit,green_base FROM waves WHERE id=?", (source["wave_id"],)),
            "worksets": rows("SELECT source_id,status,reason,review_job_id,implementation_job_id,base_commit "
                "FROM card_worksets WHERE source_id=? OR implementation_job_id=? ORDER BY source_id", (source_id, source_id)),
            "claims": rows("SELECT claim_key,job_id FROM claims WHERE claim_key IN (SELECT value FROM json_each(?)) ORDER BY claim_key", (keys,)),
            "reservations": rows("SELECT claim_key,owner,expires_epoch FROM owner_reservations "
                "WHERE claim_key IN (SELECT value FROM json_each(?)) AND (expires_epoch IS NULL OR expires_epoch>="
                "(SELECT COALESCE(MAX(epoch_number),0) FROM epochs)) ORDER BY claim_key", (keys,)),
            "identities": rows("SELECT oracle_id,implementation_status FROM card_identities "
                "WHERE oracle_id IN (SELECT value FROM json_each(?)) ORDER BY oracle_id", (oracles,)),
            "card_owners": rows("SELECT j.id,j.kind,j.status,jc.oracle_id FROM jobs j JOIN job_cards jc ON jc.job_id=j.id "
                "WHERE jc.oracle_id IN (SELECT value FROM json_each(?)) ORDER BY j.id,jc.oracle_id", (oracles,)),
            "frozen": rows("SELECT c.id,e.id FROM candidates c JOIN epoch_candidates ec ON ec.candidate_id=c.id "
                "JOIN epochs e ON e.id=ec.epoch_id WHERE c.job_id=? AND ec.disposition='selected' AND e.status='frozen' "
                "ORDER BY c.id,e.id", (source_id,)),
            "refresh": rows("SELECT r.id,r.status FROM refresh_requests r JOIN candidates c ON c.id=r.candidate_id "
                "WHERE c.job_id=? AND r.status IN ('pending','queued','leased') ORDER BY r.id", (source_id,)),
            "live_source": rows("SELECT id,stage FROM attempts WHERE job_id=? AND stage IN "
                "(SELECT value FROM json_each(?)) ORDER BY id", (source_id, store.canonical_json(sorted(store.LIVE_ATTEMPT_STATES)))),
            "live_validation": rows("SELECT v.id FROM validations v JOIN candidates c ON c.id=v.candidate_id "
                "WHERE c.job_id=? AND v.status='leased' ORDER BY v.id", (source_id,)),
            "accepted_base": checked(intake.require_accepted_descendant, job.get("base_ref"), base),
        })
    return {"lane": {key: saved[key] for key in ("generation", "phase", "base_commit", "source_digests", "active_epoch_id")},
        "pins": rows("SELECT DISTINCT digest FROM sources WHERE digest IN (SELECT value FROM json_each(?)) ORDER BY digest",
                     (store.canonical_json(list(saved["source_digests"].values())),)),
        "cohort": lane_cohort(db, lane_id, generation), "pending": pending(db, lane_id=lane_id, generation=generation),
        "members": rows("SELECT job_id,role FROM lane_jobs WHERE lane_id=? AND generation=? ORDER BY job_id", scope),
        "capacity": card_capacity(db, lane_id=lane_id, generation=generation),
        "policy": rows("SELECT epoch_candidate_limit,horizon_epochs FROM planner_policy WHERE singleton=1"),
        "parent": rows("SELECT target_epochs,completed_epochs>=target_epochs,config_json FROM canary_runs WHERE id=?", (saved["authority"],)),
        "retained": rows("SELECT w.source_id,w.status,w.review_job_id,w.implementation_job_id FROM card_worksets w "
            "JOIN lane_jobs m ON m.job_id=w.source_id WHERE m.lane_id=? AND m.generation=? ORDER BY w.source_id", scope),
        "reviews": reviews, "sources": sources}


def park(database, source_id, reason, *, owner, base, lane_id=None, generation=None):
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        intake.authority(db, owner, base, lane_id=lane_id, generation=generation)
        intake.require_membership(db, source_id, lane_id, generation, owner)
        db.execute("UPDATE card_worksets SET status='parked',reason=?,updated_at=? WHERE source_id=?",
                   (reason[:2000], store.now(), source_id))
        store.record_event(db, "workset", source_id, "workset-parked", {"reason": reason[:2000]})


def refill_lane(database, base, repo, *, owner, lane_id, generation):
    """Reserve one initial cohort; an exhausted card budget never refills itself."""
    from card_agent_workset_batch import card_capacity, enqueue, lane_cohort, pending
    from card_agent_workset_batch_contract import MAX_ITEMS
    import card_agent_foundation_intake as foundation
    scope = {"lane_id": lane_id, "generation": generation}
    with closing(store.connect(database)) as db:
        db.execute("BEGIN")
        intake.authority(db, owner, base, **scope)
        cohort = lane_cohort(db, lane_id, generation)
        if cohort["status"] != "admitting":
            return cohort
        if pending(db, **scope):
            return {**cohort, "status": "waiting-intake-review"}
        found = foundation.discover(db, base, repo, **scope)
        decisions = foundation.records(db, **scope)
        try:
            foundation.require_new_decision(db, lane_id, generation, owner, repo)
        except ValueError:
            found = [item for item in found if item.get("intake_kind") != "foundation"]
        attempted = foundation.attempted_cards(db, lane_id, generation)
        found = [item for item in found if item.get("intake_kind") != "foundation" or not attempted.intersection(
            row[0] for row in db.execute("SELECT oracle_id FROM job_cards WHERE job_id=?", (item["source_id"],)))]
        found.sort(key=lambda item: (KIND_ORDER.get(item.get("job_kind"), 3),
                                    len(item.get("cards", [])), item.get("path_count", 0), item["source_id"]))
        capacity = card_capacity(db, **scope)
        available = cohort["max_cards"] - cohort["reserved_cards"]
        selected = []
        for item in found:
            if (item.get("intake_kind") != "foundation" and item["status"] == "reviewable"
                    and len(item["cards"]) <= capacity and len(selected) < MAX_ITEMS):
                selected.append(item["source_id"])
                capacity -= len(item["cards"])
        foundation_source = next((item["source_id"] for item in found if item.get("intake_kind") == "foundation"
            and item["status"] == "reviewable" and len(item["cards"]) <= capacity), None) if not selected else None
        if foundation_source:
            selected = [foundation_source]
        if not selected:
            retained = db.execute("SELECT 1 FROM card_worksets w JOIN lane_jobs m ON m.job_id=w.source_id "
                "WHERE m.lane_id=? AND m.generation=? AND w.implementation_job_id IS NULL "
                "AND w.status IN ('reviewing','ready','owner-conflict','capacity') LIMIT 1", (lane_id, generation)).fetchone()
            def fits(item):
                if item["status"] not in {"owner-conflict", "reviewable"}:
                    return False
                cards = len(item["cards"]) if "cards" in item else db.execute(
                    "SELECT COUNT(DISTINCT oracle_id) FROM job_cards WHERE job_id=?", (item["source_id"],)).fetchone()[0]
                return 0 < cards <= available
            possible = any(fits(item) for item in found)
            if retained or possible or any(row["outstanding"] for row in decisions):
                return {**cohort, "status": "waiting-intake-capacity"}
            boundary = closure_boundary(db, base, lane_id, generation)
            # Source receipt/Git reads must not hold the shared writer lock.
            # Compare only the intake dependencies after releasing the read view.
            db.rollback()
            with db:
                db.execute("BEGIN IMMEDIATE")
                intake.authority(db, owner, base, **scope)
                if closure_boundary(db, base, lane_id, generation) != boundary:
                    return {**cohort, "status": "waiting-intake-capacity"}
                store.record_event(db, "lane", lane_id, "lane-admission-closed", {
                    "generation": generation, "reason": "no remaining source fits the initial cohort",
                    "reserved_cards": cohort["reserved_cards"], "max_cards": cohort["max_cards"]})
                return lane_cohort(db, lane_id, generation)
        if pending(db) >= intake.MAX_PENDING_REVIEWS:
            return {**cohort, "status": "waiting-intake-capacity"}
    try:
        if foundation_source:
            from pathlib import Path
            plan = foundation.enqueue(database, foundation_source, repo, Path(database).parent / "foundation-intake",
                                      authority=owner, **scope)
        else:
            plan = enqueue(database, selected, base, repo, owner=owner, **scope)
    except ValueError as error:
        # The enqueue transaction rechecks membership, freeze and both budgets.
        # A competing lane may have reserved one of these exact sources.
        # Retain one diagnostic for each exact failure so repeated preparation
        # errors cannot look like an empty, healthy parent poll indefinitely.
        payload = {"generation": generation, "base_commit": base, "source_ids": selected, "reason": str(error)[:2000]}
        with closing(store.connect(database)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            intake.authority(db, owner, base, **scope)
            if not db.execute("SELECT 1 FROM events WHERE entity_type='lane' AND entity_id=? "
                    "AND event_type='lane-intake-enqueue-blocked' AND payload_json=?",
                    (lane_id, store.canonical_json(payload))).fetchone():
                store.record_event(db, "lane", lane_id, "lane-intake-enqueue-blocked", payload)
        return {**cohort, "status": "waiting-intake-capacity", "reason": str(error)}
    with closing(store.connect(database)) as db:
        return {**lane_cohort(db, lane_id, generation), "review_job_id": plan["job_id"]}


def cycle(database, base, repo, directory, *, owner, lane_id=None, generation=None):
    scope = {"lane_id": lane_id, "generation": generation}
    with closing(store.connect(database)) as db:
        intake.authority(db, owner, base, **scope)
        if store.leasing_paused(db):
            return
        from card_agent_candidate_upgrade import PIN_FAILURE
        entries = [dict(row) for row in db.execute("SELECT * FROM card_worksets WHERE base_commit=? "
            "AND (status IN ('reviewing','ready','owner-conflict','capacity','admitted') OR "
            "(status='parked' AND implementation_job_id IS NOT NULL AND "
            "(reason=? OR reason LIKE 'operational:claim-prepare:%')))", (base, PIN_FAILURE))]
        if lane_id is not None:
            from card_agent_lanes import job_membership
            entries = [entry for entry in entries if (member := job_membership(db, entry["source_id"]))
                       and member["lane_id"] == lane_id and member["generation"] == generation]
        else:
            unbound = []
            for entry in entries:
                try:
                    intake.require_membership(db, entry["source_id"], None, None, owner)
                except ValueError:
                    continue
                unbound.append(entry)
            entries = unbound
    for entry in entries:
        source_id = entry["source_id"]
        if entry["status"] == "parked":
            # Materialize only a retained preparation rebind. A semantic park
            # remains parked; polling must not renew its retry or emit receipts.
            from card_agent_workset_retry_recovery import restore_in_transaction
            try:
                with closing(store.connect(database)) as db, db:
                    db.execute("BEGIN IMMEDIATE")
                    recovered = restore_in_transaction(db, entry["implementation_job_id"], owner=owner, **scope)
                if not recovered:
                    continue
                entry["status"] = "admitted"
            except (ValueError, KeyError, TypeError):
                continue
        try:
            if entry["implementation_job_id"] is None:
                from card_agent_workset_delivery import redeliver
                try:
                    redeliver(database, source_id, base, owner=owner,
                              **scope,
                              reason="Coordinator cancelled the intake lease before executor start; deliver once more")
                    continue
                except ValueError:
                    pass  # Normal reviews and spent retries follow existing collection/parking.
            with closing(store.connect(database)) as db, db:
                db.execute("BEGIN IMMEDIATE")
                if lane_id is not None:
                    intake.authority(db, owner, base, **scope)
                    intake.require_membership(db, source_id, lane_id, generation, owner)
                retried = db.execute("SELECT id FROM jobs WHERE id=? AND status IN ('queued','blocked-base') "
                                     "AND EXISTS(SELECT 1 FROM attempts WHERE attempts.job_id=jobs.id)",
                                     (entry["implementation_job_id"] or entry["review_job_id"],)).fetchone()
                from card_agent_workset_retry import retry_authorized
                if retried and retry_authorized(db, retried[0]):
                    retried = None
                if retried:
                    db.execute("UPDATE jobs SET status='needs_review',failure_reason=?,updated_at=? WHERE id=?",
                               ("Workset attempt already consumed; retained for review", store.now(), retried[0]))
            if retried:
                park(database, source_id, "Workset attempt already consumed; no automatic redispatch", owner=owner, base=base, **scope)
                continue
            if entry["status"] == "admitted":
                with closing(store.connect(database)) as db:
                    row = db.execute("SELECT status,failure_reason FROM jobs WHERE id=?", (entry["implementation_job_id"],)).fetchone()
                if row["status"] in intake.supersession.TERMINAL:
                    park(database, source_id, row["failure_reason"] or "Informed recovery finished without a candidate",
                         owner=owner, base=base, **scope)
                continue
            current = intake.collect(database, source_id, repo, owner=owner, **scope)
            if current["status"] in {"ready", "owner-conflict", "capacity"}:
                admit(database, source_id, repo, directory, owner=owner, **scope)
        except (ValueError, KeyError) as error:
            # Source/receipt failures are local to this workset. SQLite, I/O
            # and process failures still stop the coordinator with evidence.
            park(database, source_id, str(error), owner=owner, base=base, **scope)
    if lane_id is not None:
        from card_agent_workset_settlement import cycle as settle_parked
        settle_parked(database, base, owner=owner, **scope)
        from card_agent_foundation_intake import cycle as foundation_cycle
        foundation_cycle(database, base, repo, directory, owner=owner, **scope)
        return refill_lane(database, base, repo, owner=owner, **scope)
    with closing(store.connect(database)) as db:
        intake.authority(db, owner, base, **scope)
        found = intake.scan(db, base, repo, **scope)
        from card_agent_workset_batch import pending as pending_reviews
        pending = pending_reviews(db)
        policy = db.execute("SELECT * FROM planner_policy WHERE singleton=1").fetchone()
        occupied = db.execute("SELECT COALESCE(SUM(json_array_length(job_json,'$.cards')),0) FROM jobs "
            "WHERE kind IN ('parsed-consumer','compiler-cluster','typed-foundation') "
            "AND status IN ('queued','leased','candidate-unverified','validating','verified-candidate')").fetchone()[0]
        luna_ready = db.execute("SELECT COUNT(*) FROM jobs WHERE status IN ('queued','leased') "
            "AND kind IN ('parsed-consumer','compiler-cluster','typed-foundation') "
            "AND COALESCE(json_extract(job_json,'$.execution_profile'),'luna-edit')='luna-edit'").fetchone()[0]
    if not policy or occupied >= min(2, policy["horizon_epochs"]) * policy["epoch_candidate_limit"]:
        return
    if luna_ready >= 2 * LUNA_READY_TARGET:
        return  # Four editors plus a ready next batch; the card horizon also applies.
    found.sort(key=lambda item: (KIND_ORDER.get(item.get("job_kind"), 3),
                                len(item.get("cards", [])), item.get("path_count", 0), item["source_id"]))
    from card_agent_workset_batch import enqueue as enqueue_batch, card_capacity
    from card_agent_workset_batch_contract import MAX_ITEMS
    with closing(store.connect(database)) as db:
        capacity = card_capacity(db, **scope)
    selected = []
    for item in found:
        if pending >= intake.MAX_PENDING_REVIEWS:
            break
        if item["status"] != "reviewable":
            continue
        if len(item["cards"]) > capacity:
            continue
        selected.append(item["source_id"])
        capacity -= len(item["cards"])
        if len(selected) < MAX_ITEMS and item is not found[-1]:
            continue
        try:
            enqueue_batch(database, selected, base, repo, owner=owner, **scope)
            pending += 1
        except ValueError:
            # Ownership can legitimately move between scan and admission.
            # The next bounded pass re-evaluates it; no retry counter changes.
            pass
        selected = []
    if selected and pending < intake.MAX_PENDING_REVIEWS:
        try:
            enqueue_batch(database, selected, base, repo, owner=owner, **scope)
        except ValueError:
            pass
