"""Retain one fresh-source Astra decision for the shared checked admission path."""

from contextlib import closing
import json
from pathlib import Path

import card_agent_foundation_intake_contract as contract
import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_worksets as intake
from card_agent_epoch_checkpoint import artifact
from card_agent_review import canonical_bytes, digest
from card_agent_review_evidence import attachment, binding
from card_agent_semantic_gate import git
from card_agent_supervisor import evidence
from card_agent_profiles import trusted_role_execution

ENQUEUED = "foundation-reassessment-enqueued"
COLLECTED = "foundation-reassessment-collected"
BLOCKED = "foundation-reassessment-blocked"


def records(db, *, lane_id=None, generation=None):
    """Retained decisions reserve their source once; no retry is manufactured."""
    result = []
    rows = db.execute("SELECT j.id,j.status,m.lane_id,m.generation,e.payload_json FROM jobs j "
        "JOIN lane_jobs m ON m.job_id=j.id JOIN events e ON e.entity_type='job' AND e.entity_id=j.id "
        "AND e.event_type=? WHERE (? IS NULL OR (m.lane_id=? AND m.generation=?)) ORDER BY e.id",
        (ENQUEUED, lane_id, lane_id, generation)).fetchall()
    for row in rows:
        source_id = json.loads(row["payload_json"])["source_id"]
        workset = db.execute("SELECT implementation_job_id FROM card_worksets WHERE source_id=? AND review_job_id=?",
                             (source_id, row["id"])).fetchone()
        disposition = db.execute("SELECT event_type,payload_json FROM events WHERE entity_type='job' AND entity_id=? "
            "AND event_type IN (?,?) ORDER BY id DESC LIMIT 1", (row["id"], COLLECTED, BLOCKED)).fetchone()
        decision = json.loads(disposition["payload_json"]).get("decision") if disposition else None
        outstanding = (not (workset and workset[0]) and row["status"] in {"queued", "leased", "investigated"}
            and not (disposition and (disposition["event_type"] == BLOCKED or decision in {"park", "refused"})))
        result.append({"job_id": row["id"], "source_id": source_id, "lane_id": row["lane_id"],
                       "generation": row["generation"], "status": row["status"], "outstanding": outstanding})
    return result


def reserved_cards(db, *, lane_id=None, generation=None, exclude_source=None, outstanding_only=False):
    sources = {row["source_id"] for row in records(db, lane_id=lane_id, generation=generation)
               if row["source_id"] != exclude_source and (row["outstanding"] or not outstanding_only)}
    return {row[0] for source_id in sources for row in db.execute(
        "SELECT oracle_id FROM job_cards WHERE job_id=?", (source_id,))}


def attempted_cards(db, lane_id, generation):
    """A new source cannot spend a second decision on an attempted cohort card."""
    return reserved_cards(db, lane_id=lane_id, generation=generation) | {row[0] for row in db.execute(
        "SELECT jc.oracle_id FROM job_cards jc JOIN lane_jobs m ON m.job_id=jc.job_id "
        "WHERE m.lane_id=? AND m.generation=? AND (m.role='work' "
        "OR EXISTS(SELECT 1 FROM card_worksets w WHERE w.source_id=jc.job_id))", (lane_id, generation))}


def require_new_decision(db, lane_id, generation, authority, repo):
    """Checked terminal dispositions permit a distinct source, never a retry."""
    from card_agent_workset_batch import lane_cohort
    previous = records(db, lane_id=lane_id, generation=generation)
    if len(previous) >= lane_cohort(db, lane_id, generation)["max_cards"]:
        raise ValueError("lane generation consumed its bounded foundation decisions")
    for item in previous:
        if item["status"] == "failed":
            from card_agent_foundation_failure import require_terminal
            row, plan = retained_packet(db, item["job_id"], repo, authority=authority, lane_id=lane_id,
                                        generation=generation, historical=True)
            require_terminal(db, row, plan)
            continue  # Execution failed; no model park, plan or replacement verdict exists.
        from card_agent_workset_settlement import retained
        saved = lanes.require_lane(db, lane_id, generation, authority)
        if retained(db, item["source_id"], owner=authority, base=saved["base_commit"],
                    lane_id=lane_id, generation=generation):
            continue  # Original planned verdict stays planned; only this implementation is permanently parked.
        if (item["status"] != "investigated" or item["outstanding"]
                or db.execute("SELECT 1 FROM card_worksets WHERE review_job_id=?", (item["job_id"],)).fetchone()
                or db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                              (item["job_id"], BLOCKED)).fetchone()):
            raise ValueError("prior foundation decision is not a retained terminal park or refusal")
        row, plan = retained_packet(db, item["job_id"], repo, authority=authority, lane_id=lane_id,
                                    generation=generation, historical=True)
        receipt, checksum = checked_receipt(db, row, plan)
        result = contract.parse_result(receipt["result"], plan)
        expected = {"job_id": plan["job_id"], "receipt_digest": checksum, "job_digest": digest(plan),
            "decision": result["decision"], "proposal_digest": None, "implementation_authorized": False}
        collected = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                               (plan["job_id"], COLLECTED)).fetchall()
        if (result["decision"] not in {"park", "refused"} or len(collected) != 1
                or json.loads(collected[0][0]) != expected):
            raise ValueError("prior foundation decision is not a retained terminal park or refusal")


def discover(db, base, repo, *, lane_id, generation):
    """Extend ordinary discovery with disjoint, unreviewed terminal foundations."""
    found = intake.scan(db, base, repo, lane_id=lane_id, generation=generation)
    spent = {row["source_id"] for row in records(db)}
    for item in found:
        if item["status"] != "ineligible" or item["source_id"] in spent:
            continue
        member = lanes.job_membership(db, item["source_id"])
        if member and member["role"] != "source":
            continue
        try:
            saved = source_snapshot(db, item["source_id"], base, repo)
            job = json.loads(saved["job"]["job_json"])
            waiting = intake.blockers(db, job, item["source_id"], promoted_only=True, base_commit=base)
            item.update(status="owner-conflict" if waiting else "reviewable", reason="; ".join(waiting),
                        intake_kind="foundation", cards=[card["name"] for card in job["cards"]],
                        job_kind=job["job_kind"], path_count=len(job["path_grant"]["exact"]))
        except ValueError:
            pass  # Ordinary discovery retains the terminal ineligibility reason.
    return found


def source_snapshot(db, source_id, base, repo):
    saved, job = intake.source(db, source_id, base, repo, foundation_decision=True)
    if job["job_kind"] != "typed-foundation" or not job["claims"]["serialized_boundaries"]:
        raise ValueError("foundation reassessment requires a terminal serialized foundation")
    if db.execute("SELECT 1 FROM card_worksets WHERE source_id=?", (source_id,)).fetchone():
        raise ValueError("existing workset review budget cannot become a fresh foundation decision")
    if db.execute("SELECT 1 FROM job_supersessions WHERE job_id=?", (source_id,)).fetchone():
        raise ValueError("superseded sources cannot receive fresh foundation decisions")
    attempts = [dict(row) for row in db.execute("SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number", (source_id,))]
    validations = [dict(row) for row in db.execute("SELECT v.* FROM validations v JOIN candidates c ON c.id=v.candidate_id "
        "WHERE c.job_id=? ORDER BY c.generation,v.validation_number", (source_id,))]
    if any(row["stage"] in store.LIVE_ATTEMPT_STATES for row in attempts) or any(row["status"] == "leased" for row in validations):
        raise ValueError("foundation source still has a live execution")
    dependencies = [dict(row) for row in db.execute("SELECT j.id,j.kind,j.status,j.job_json,j.result_json FROM dependencies d "
        "JOIN jobs j ON j.id=d.dependency_id WHERE d.job_id=? ORDER BY j.id", (source_id,))]
    if {row["id"] for row in dependencies} != set(job["dependencies"]):
        raise ValueError("source dependency receipts differ from its immutable assignment")
    for dependency in job["dependencies"]:
        lanes.require_completed_dependency(db, dependency, base)
    return {**saved, "attempts": attempts, "validations": validations, "dependencies": dependencies}


def owners(db, job):
    """Retain applicable owners; proposed additions get current checks at collect."""
    keys = {key for key, _ in store.job_requirement_rows(job)}
    return {"claims": [dict(row) for row in db.execute("SELECT * FROM claims ORDER BY claim_key") if row["claim_key"] in keys],
            "reservations": [dict(row) for row in db.execute("SELECT * FROM owner_reservations ORDER BY claim_key") if row["claim_key"] in keys]}


def packet(db, source_id, lane_id, generation, authority, repo):
    """Prepare a read-only packet at an accepted, open lane admission boundary."""
    from card_agent_workset_batch import card_capacity, lane_cohort
    saved = lanes.require_lane(db, lane_id, generation, authority)
    member = lanes.job_membership(db, source_id)
    if member and (member["lane_id"], member["generation"], member["role"]) != (lane_id, generation, "source"):
        raise ValueError("foundation source belongs to another lane, generation or role")
    intake.require_source_pins(db, source_id, lane_id, generation)
    cohort = lane_cohort(db, lane_id, generation)
    if cohort["status"] != "admitting":
        raise ValueError("foundation reassessment requires an open admission boundary")
    require_new_decision(db, lane_id, generation, authority, repo)
    parent = lanes._parent(db, authority)
    lanes._accepted_base(db, parent, saved["base_commit"])
    config = json.loads(parent["config_json"])
    if parent["completed_epochs"] >= parent["target_epochs"]:
        raise ValueError("parent epoch target is exhausted")
    if config.get("workflow_commit") != git(repo, "rev-parse", "HEAD"):
        raise ValueError("foundation reassessment requires the parent's exact executor")
    snapshot = source_snapshot(db, source_id, saved["base_commit"], repo)
    original = json.loads(snapshot["job"]["job_json"])
    if {card["oracle_id"] for card in original["cards"]} & attempted_cards(db, lane_id, generation):
        raise ValueError("foundation source repeats an attempted cohort card")
    available_cards = card_capacity(db, lane_id=lane_id, generation=generation)
    if len(original["cards"]) > available_cards:
        raise ValueError("foundation source exceeds the remaining cohort card budget")
    current_owners = owners(db, original)
    tree_binding = binding(repo, original["base_ref"], saved["base_commit"])
    header = {"authority": contract.AUTHORITY, "source_id": source_id, "source_digest": digest(snapshot),
        "owners_digest": digest(current_owners), "workflow_commit": config["workflow_commit"], "tree_binding": tree_binding,
        "lane": {key: saved[key] for key in ("id", "generation", "authority", "base_commit", "source_digests")},
        "budget": {"reviews_per_source": 1, "reviews_per_lane_generation": cohort["max_cards"],
            "pending_reviews": intake.MAX_PENDING_REVIEWS, "max_cards": cohort["max_cards"],
            "reserved_cards": cohort["reserved_cards"], "available_cards": available_cards,
            "target_epochs": parent["target_epochs"],
            "completed_epochs": parent["completed_epochs"], "edit_retries": snapshot["job"]["automatic_edit_retries"],
            "validation_retries": snapshot["job"]["automatic_validation_retries"]},
        "implementation_authorized": False}
    return contract.parse_job({"contract": contract.CONTRACT,
        "job_id": "foundation-review-" + digest(source_id)[:24], "base_ref": saved["base_commit"],
        "execution_profile": "astra-supervise", "job_kind": "supervisor",
        "subject": "Reassess foundation: " + ", ".join(card["name"] for card in original["cards"]),
        "scope": original["path_grant"]["exact"][:32],
        "questions": ["Propose the complete foundation assignment and compatibility proof, or park it. Do not implement."],
        "evidence": [evidence("foundation-context", header),
            attachment("terminal-source", "terminal-source.json", store.canonical_json(snapshot).encode(), tree_binding),
            attachment("existing-owners", "existing-owners.json", store.canonical_json(current_owners).encode(), tree_binding)],
        "lineage_id": "foundation-source-" + digest(source_id)[:24], "failure_fingerprint": digest(snapshot)})


def enqueue(database, source_id, repo, directory, *, authority, lane_id, generation):
    """Queue one existing-profile read-only review; preserve source and retry state."""
    from card_agent_workset_batch import pending
    with closing(store.connect(database)) as db:
        db.execute("BEGIN")
        plan_id = "foundation-review-" + digest(source_id)[:24]
        old = db.execute("SELECT job_json FROM jobs WHERE id=?", (plan_id,)).fetchone()
        if old:
            _, plan = retained_packet(db, plan_id, repo, authority=authority, lane_id=lane_id, generation=generation)
            return plan
        if pending(db) >= intake.MAX_PENDING_REVIEWS or pending(db, lane_id=lane_id, generation=generation):
            raise ValueError("shared pending intake review capacity is full")
        plan = packet(db, source_id, lane_id, generation, authority, repo)
        header, snapshot = contract.context(plan)
        boundary = preparation_boundary(db, plan)
        directory = Path(directory)
        directory.mkdir(parents=True, exist_ok=True)
        # The packet digest uses ASCII-escaped JSON, not store.canonical_json's
        # UTF-8 spelling. Leave any older unregistered staging file untouched.
        path = directory / (header["source_digest"] + "-foundation-source-canonical.json")
        content = canonical_bytes(snapshot)
        if path.exists() and path.read_bytes() != content:
            raise ValueError("retained foundation source receipt changed")
        if not path.exists():
            with path.open("xb") as stream:
                stream.write(content)
        db.rollback()
    with intake.transaction(database) as db:
        lanes.require_lane(db, lane_id, generation, authority)
        if preparation_boundary(db, plan) != boundary:
            raise ValueError("foundation admission boundary changed during source preparation")
        if pending(db) >= intake.MAX_PENDING_REVIEWS or pending(db, lane_id=lane_id, generation=generation):
            raise ValueError("shared pending intake review capacity is full")
        checksum = store.register_artifact(db, path, "application/json")
        if checksum != header["source_digest"]:
            raise ValueError("foundation source receipt differs from packet")
        stamp = store.now()
        db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
            "VALUES(?,?,'supervisor','D',1,'queued',?,?,?)", (plan["job_id"], snapshot["job"]["wave_id"],
                store.canonical_json(plan), stamp, stamp))
        lanes.bind_jobs(db, lane_id, generation, [source_id], authority, role="source")
        lanes.bind_jobs(db, lane_id, generation, [plan["job_id"]], authority, role="review")
        payload = {"job_id": plan["job_id"], "job_digest": digest(plan), "source_id": source_id,
            "source_digest": checksum, "generation": generation, "implementation_authorized": False}
        store.record_event(db, "lane", lane_id, ENQUEUED, payload)
        store.record_event(db, "job", plan["job_id"], ENQUEUED, payload)
        return plan


def retained_packet(db, plan_id, repo, *, authority, lane_id, generation, historical=False, include_paused=False):
    lanes.require_job_lane(db, plan_id, lane_id, generation, authority, include_paused=include_paused)
    row = db.execute("SELECT * FROM jobs WHERE id=?", (plan_id,)).fetchone()
    plan = contract.parse_job(json.loads(row["job_json"]))
    header, snapshot = contract.context(plan)
    lanes.require_job_membership(db, header["source_id"], lane_id, generation, authority, include_paused=include_paused)
    event = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                       (plan_id, ENQUEUED)).fetchone()
    expected = {"job_id": plan_id, "job_digest": digest(plan), "source_id": header["source_id"],
        "source_digest": header["source_digest"], "generation": generation, "implementation_authorized": False}
    saved = lanes.require_lane(db, lane_id, generation, authority, include_paused=include_paused)
    parent = lanes._parent(db, authority, include_paused=include_paused)
    config = json.loads(parent["config_json"])
    lanes._accepted_base(db, parent, saved["base_commit"])
    intake.require_source_pins(db, header["source_id"], lane_id, generation)
    current = git(repo, "rev-parse", "HEAD") if not historical else None
    executor_matches = config.get("workflow_commit") == header["workflow_commit"] == current
    if not historical and not executor_matches:
        from card_agent_foundation_output_recovery import authorized
        executor_matches = current == config.get("workflow_commit") and authorized(db, plan, current)
    # Owners and remaining capacity are reviewed context, not locks on unrelated
    # lanes. Their current values are reported at collect; they cannot authorize
    # implementation. Source history and the accepted execution boundary stay exact.
    if (not event or json.loads(event[0]) != expected
            or {key: saved[key] for key in header["lane"]} != header["lane"]
            or (not historical and not executor_matches)
            or binding(repo, header["tree_binding"]["base_commit"], plan["base_ref"]) != header["tree_binding"]
            or json.loads(artifact(db, header["source_digest"]).read_text()) != snapshot
            or source_snapshot(db, header["source_id"], plan["base_ref"], repo) != snapshot):
        raise ValueError("foundation decision packet is stale or lacks its retained source receipt")
    return row, plan


def preparation_boundary(db, plan, *, _prior=True):
    """Reuse intake's scoped CAS, adding only this decision's retained history."""
    from card_agent_workset_refill import closure_boundary
    from card_agent_foundation_failure import execution_boundary
    header, _ = contract.context(plan)
    source_id = header["source_id"]
    def rows(sql, args):
        return [tuple(row) for row in db.execute(sql, args)]
    events = rows("SELECT event_type,payload_json FROM events WHERE entity_type='job' AND entity_id=? "
        "AND event_type IN (?,?,?,'supervisor-finished','foundation-output-recovered') ORDER BY id",
        (plan["job_id"], ENQUEUED, COLLECTED, BLOCKED))
    checksums = {header["source_digest"]} | {json.loads(payload).get("artifact_digest")
                                           for kind, payload in events if kind == "supervisor-finished"}
    checksums.update(json.loads(payload).get("manifest_digest") for kind, payload in events
                     if kind == "foundation-output-recovered")
    prior = [preparation_boundary(db, json.loads(row[0]), _prior=False) for row in db.execute(
        "SELECT j.job_json FROM jobs j JOIN lane_jobs m ON m.job_id=j.id "
        "WHERE m.lane_id=? AND m.generation=? AND j.id<>? AND EXISTS(SELECT 1 FROM events e "
        "WHERE e.entity_type='job' AND e.entity_id=j.id AND e.event_type=?) ORDER BY j.id",
        (header["lane"]["id"], header["lane"]["generation"], plan["job_id"], ENQUEUED))] if _prior else []
    return {"prior_decisions": prior, "intake": closure_boundary(db, plan["base_ref"], header["lane"]["id"],
                header["lane"]["generation"], source_ids={source_id}),
        "source": intake.supersession.snapshot(db, source_id),
        "attempts": rows("SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number", (source_id,)),
        "validations": rows("SELECT v.* FROM validations v JOIN candidates c ON c.id=v.candidate_id "
            "WHERE c.job_id=? ORDER BY c.generation,v.validation_number", (source_id,)),
        "dependencies": rows("SELECT j.id,j.kind,j.status,j.job_json,j.result_json FROM dependencies d "
            "JOIN jobs j ON j.id=d.dependency_id WHERE d.job_id=? ORDER BY j.id", (source_id,)),
        "review": rows("SELECT job_json,status,result_json FROM jobs WHERE id=?", (plan["job_id"],)),
        "failed_execution": execution_boundary(db, plan["job_id"]) if db.execute(
            "SELECT 1 FROM jobs WHERE id=? AND status='failed'", (plan["job_id"],)).fetchone() else None,
        "artifacts": rows("SELECT digest,uri FROM artifacts WHERE digest IN (SELECT value FROM json_each(?)) ORDER BY digest",
                          (store.canonical_json(sorted(value for value in checksums if value)),)),
        "events": events}


def checked_receipt(db, row, plan):
    """Check a decision against its retained executor, including historical parks."""
    receipt = json.loads(row["result_json"])
    header, _ = contract.context(plan)
    finished = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? "
        "AND event_type='supervisor-finished' ORDER BY id DESC LIMIT 1", (plan["job_id"],)).fetchone()
    checksum = json.loads(finished[0]).get("artifact_digest") if finished else None
    if (not checksum or json.loads(artifact(db, checksum).read_text()) != receipt
            or receipt.get("policy") != contract.POLICY or receipt.get("job_digest") != digest(plan)
            or receipt.get("commit") != plan["base_ref"] or receipt.get("tree") != header["tree_binding"]["target_tree"]
            or receipt.get("workflow_commit") != header["workflow_commit"]
            or not trusted_role_execution(plan["execution_profile"], receipt.get("execution"))):
        raise ValueError("foundation receipt changed its exact packet, tree, workflow or lane contract")
    return receipt, checksum


def prepare_collect(database, plan_id, repo, *, authority, lane_id, generation):
    """Read Git, source history and review artifacts without the shared writer."""
    with closing(store.connect(database)) as db:
        db.execute("BEGIN")
        row, plan = retained_packet(db, plan_id, repo, authority=authority, lane_id=lane_id, generation=generation)
        if row["status"] in {"queued", "leased"}:
            return {"outcome": {"status": "waiting", "job_id": plan_id, "implementation_authorized": False}}
        if row["status"] != "investigated":
            return {"outcome": {"status": "blocked", "job_id": plan_id, "reason": "retained reviewer did not complete; no retry authorized",
                    "implementation_authorized": False}}
        receipt, checksum = checked_receipt(db, row, plan)
        header, _ = contract.context(plan)
        result = contract.preflight(receipt["result"], plan, repo)
        proposal = contract.proposal(plan, result) if result["decision"] == "planned" else None
        conflicts = intake.blockers(db, proposal, header["source_id"], promoted_only=True) if proposal else []
        from card_agent_workset_batch import card_capacity, lane_cohort
        cohort = lane_cohort(db, lane_id, generation)
        parent = lanes._parent(db, authority)
        current = {"conflicts": conflicts, "cohort": cohort,
            "available_cards": card_capacity(db, lane_id=lane_id, generation=generation),
            "remaining_epochs": max(0, parent["target_epochs"] - parent["completed_epochs"])}
        payload = {"job_id": plan_id, "receipt_digest": checksum, "job_digest": digest(plan),
            "decision": result["decision"], "proposal_digest": digest(proposal) if proposal else None,
            "implementation_authorized": False}
        old = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                         (plan_id, COLLECTED)).fetchone()
        if old and json.loads(old[0]) != payload:
            raise ValueError("retained foundation decision cannot be replaced")
        return {"plan": plan, "result": result, "boundary": preparation_boundary(db, plan),
                "outcome": {"status": "reassessed", **payload, "proposal": proposal, "current": current}}


def commit_collect(db, prepared, *, authority, lane_id, generation):
    outcome = prepared["outcome"]
    if "plan" not in prepared:
        return outcome
    plan = prepared["plan"]
    lanes.require_job_lane(db, plan["job_id"], lane_id, generation, authority)
    if preparation_boundary(db, plan) != prepared["boundary"]:
        return {"status": "waiting", "job_id": plan["job_id"], "reason": "foundation boundary changed during source checks",
                "implementation_authorized": False}
    if not db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                      (plan["job_id"], COLLECTED)).fetchone():
        payload = {key: outcome[key] for key in ("job_id", "receipt_digest", "job_digest", "decision",
                                                "proposal_digest", "implementation_authorized")}
        store.record_event(db, "job", plan["job_id"], COLLECTED, payload)
    return outcome


def collect(database, plan_id, repo, *, authority, lane_id, generation):
    """Validate and retain the exact decision, without creating an implementation."""
    scope = dict(authority=authority, lane_id=lane_id, generation=generation)
    prepared = prepare_collect(database, plan_id, repo, **scope)
    with intake.transaction(database) as db:
        return commit_collect(db, prepared, **scope)


def cycle(database, base, repo, directory, *, owner, lane_id, generation):
    """Collect retained decisions before new intake or an epoch can freeze."""
    from card_agent_foundation_admission import admit
    with closing(store.connect(database)) as db:
        saved = records(db, lane_id=lane_id, generation=generation)
    for row in saved:
        if not row["outstanding"] or row["status"] in {"queued", "leased"}:
            continue
        try:
            admit(database, row["job_id"], repo, directory, authority=owner, lane_id=lane_id, generation=generation)
        except (ValueError, KeyError) as error:
            with closing(store.connect(database)) as db, db:
                db.execute("BEGIN IMMEDIATE")
                intake.authority(db, owner, base, lane_id=lane_id, generation=generation)
                lanes.require_job_lane(db, row["job_id"], lane_id, generation, owner)
                if not db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                                  (row["job_id"], BLOCKED)).fetchone():
                    store.record_event(db, "job", row["job_id"], BLOCKED, {"reason": str(error)[:2000]})
