"""Durable, bounded intake reviews, independent of the publication queue."""

from contextlib import closing, contextmanager
import json
from pathlib import Path

import card_agent_contract as card
import card_agent_store as store
import card_agent_supersession as supersession
import card_agent_workset_contract as contract
from card_agent_epoch_checkpoint import artifact
from card_agent_review import digest
from card_agent_supervisor import evidence
from card_agent_profiles import trusted_role_execution

EDIT_KINDS = {"parsed-consumer", "compiler-cluster", "typed-foundation"}
MAX_PENDING_REVIEWS = 2  # Leave one local Astra slot for the publication path.


@contextmanager
def transaction(database, existing=None):
    if existing is not None:
        yield existing
    else:
        with closing(store.connect(database)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            yield db


def authority(db, owner, base, *, lane_id=None, generation=None):
    if lane_id is not None:
        from card_agent_lanes import require_lane
        return require_lane(db, lane_id, generation, owner, base_commit=base)
    if generation is not None:
        raise ValueError("workset generation requires a lane")
    store.require_lease_authority(db, owner)
    if owner is None:
        if not store.leasing_paused(db) or store.live_lease_count(db):
            raise ValueError("offline workset admission requires a paused, quiescent queue")
    elif not db.execute("SELECT 1 FROM canary_runs WHERE id=? AND status='running' AND current_base=?",
                        (owner, base)).fetchone():
        raise ValueError("workset authority is not running on this base")


def require_membership(db, job_id, lane_id, generation, owner):
    if lane_id is not None:
        from card_agent_lanes import require_job_membership
        require_job_membership(db, job_id, lane_id, generation, owner)
    elif db.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='lane_jobs'").fetchone():
        if db.execute("SELECT 1 FROM lane_jobs WHERE job_id=?", (job_id,)).fetchone():
            raise ValueError("lane-owned workset requires an explicit lane scope")


def require_source_pins(db, source_id, lane_id, generation):
    if lane_id is None:
        return
    from card_agent_lanes import lane
    saved = lane(db, lane_id)
    sets = {row[0] for row in db.execute("SELECT set_code FROM job_sets WHERE job_id=?", (source_id,))}
    if saved["generation"] != generation or not sets or not sets <= saved["source_digests"].keys():
        raise ValueError("workset source is outside the lane's scoped source pins")
    for code in sets:
        if not db.execute("SELECT 1 FROM sources WHERE digest=?", (saved["source_digests"][code],)).fetchone():
            raise ValueError("workset lane source pin is no longer registered")


def source(db, source_id, base, repo=None, *, foundation_decision=False):
    saved = supersession.snapshot(db, source_id)
    row = saved["job"]
    if row["kind"] not in EDIT_KINDS or row["status"] not in supersession.TERMINAL:
        raise ValueError("workset source must be a terminal implementation")
    job = card.parse_job(json.loads(row["job_json"]))
    if job["claims"]["serialized_boundaries"] and not foundation_decision:
        raise ValueError("serialized changes require owner review")
    if db.execute("SELECT 1 FROM card_worksets WHERE implementation_job_id=?", (source_id,)).fetchone():
        raise ValueError("workset recovery budget exhausted; park this lineage")
    if not db.execute("SELECT 1 FROM waves WHERE id=? AND base_commit=? AND green_base=1",
                      (row["wave_id"], job["base_ref"])).fetchone():
        raise ValueError("workset requires a green source wave")
    if db.execute("SELECT 1 FROM candidates c JOIN epoch_candidates ec ON ec.candidate_id=c.id "
                  "JOIN epochs e ON e.id=ec.epoch_id WHERE c.job_id=? AND ec.disposition='selected' "
                  "AND e.status='frozen'", (source_id,)).fetchone():
        raise ValueError("source belongs to the frozen publication batch")
    if db.execute("SELECT 1 FROM refresh_requests r JOIN candidates c ON c.id=r.candidate_id "
                  "WHERE c.job_id=? AND r.status IN ('pending','queued','leased')", (source_id,)).fetchone():
        raise ValueError("source has an outstanding refresh")
    for entry in job["cards"]:
        identity = db.execute("SELECT implementation_status FROM card_identities WHERE oracle_id=?",
                              (entry["oracle_id"],)).fetchone()
        if not identity or identity[0] == "verified":
            raise ValueError("card identity is missing or already implemented")
        owner = db.execute("SELECT job_id FROM claims WHERE claim_key=?", ("oracle:" + entry["oracle_id"],)).fetchone()
        if owner and owner[0] != source_id:
            raise ValueError("card already belongs to another workset")
        if db.execute("SELECT 1 FROM job_cards jc JOIN jobs j ON j.id=jc.job_id "
                      "WHERE jc.oracle_id=? AND j.id<>? AND j.kind<>'investigation' "
                      "AND j.status NOT IN ('failed','needs_foundation','needs_review','refused','split','superseded')",
                      (entry["oracle_id"], source_id)).fetchone():
            raise ValueError("card has another active implementation")
    from card_agent_workset_base import require_review_base
    require_review_base(db, job["base_ref"], base, repo)
    return saved, job


def require_accepted_descendant(db, original, base):
    """Only published green edges authorize review on a newer execution base."""
    edges = db.execute("SELECT e.base_commit,e.delivery_commit FROM epochs e JOIN epoch_builds b "
                       "ON b.epoch_id=e.id AND b.delivery_commit=e.delivery_commit "
                       "WHERE e.status='completed' AND b.status='accepted'").fetchall()
    from card_agent_catalog_publication import published_edges
    edges = [*edges, *((edge[0], edge[2]) for edge in published_edges(db))]
    reachable = {original}
    for _ in range(len(edges)):
        reachable.update(row[1] for row in edges if row[0] in reachable)
    if base not in reachable:
        raise ValueError("source needs an accepted base reconciliation chain")


def blockers(db, job, owner, *, promoted_only=False, base_commit=None):
    """Lane intake requires completed evidence or a published implementation."""
    reasons = []
    for dependency in job["dependencies"]:
        if promoted_only:
            from card_agent_lanes import require_completed_dependency
            try:
                require_completed_dependency(db, dependency, base_commit or job["base_ref"])
            except ValueError as error:
                reasons.append(f"unpublished dependency: {dependency}: {error}")
        else:
            row = db.execute("SELECT status FROM jobs WHERE id=?", (dependency,)).fetchone()
            if not row or row[0] not in {"promoted", "investigated"}:
                reasons.append(f"unpublished dependency: {dependency}")
    for key, _ in store.job_requirement_rows(job):
        claimed = db.execute("SELECT job_id FROM claims WHERE claim_key=?", (key,)).fetchone()
        reserved = db.execute("SELECT owner FROM owner_reservations WHERE claim_key=? "
                              "AND (expires_epoch IS NULL OR expires_epoch >= "
                              "(SELECT COALESCE(MAX(epoch_number),0) FROM epochs))", (key,)).fetchone()
        if claimed and claimed[0] != owner:
            reasons.append(f"owner conflict: {key} ({claimed[0]})")
        if reserved and reserved[0] != owner:
            reasons.append(f"reserved owner: {key} ({reserved[0]})")
    return reasons


def scan(db, base, repo=None, *, lane_id=None, generation=None):
    """Read-only discovery. A rejected or overlapping source never hides peers."""
    rows = db.execute("SELECT id FROM jobs WHERE kind IN ('parsed-consumer','compiler-cluster','typed-foundation') "
                      "AND status IN ('failed','needs_foundation','needs_review','refused','split') "
                      "ORDER BY created_at,id").fetchall()
    found = []
    for row in rows:
        if lane_id is None:
            try:
                require_membership(db, row["id"], None, None, None)
            except ValueError:
                continue
        if lane_id is not None:
            try:
                require_source_pins(db, row["id"], lane_id, generation)
            except ValueError:
                continue
            from card_agent_lanes import job_membership
            member = job_membership(db, row["id"])
            if member and (member["lane_id"] != lane_id or member["generation"] != generation):
                continue
            if db.execute("SELECT 1 FROM card_worksets WHERE implementation_job_id=?", (row["id"],)).fetchone():
                found.append({"source_id": row["id"], "status": "ineligible",
                              "reason": "initial lane cohort already consumed this workset intake"})
                continue
        recorded = db.execute("SELECT status,reason FROM card_worksets WHERE source_id=?", (row["id"],)).fetchone()
        if recorded:
            found.append({"source_id": row["id"], **dict(recorded)})
            continue
        try:
            _, job = source(db, row["id"], base, repo)
            waiting = blockers(db, job, row["id"], promoted_only=lane_id is not None, base_commit=base)
            found.append({"source_id": row["id"], "status": "owner-conflict" if waiting else "reviewable",
                          "reason": "; ".join(waiting), "cards": [c["name"] for c in job["cards"]],
                          "job_kind": job["job_kind"], "path_count": len(job["path_grant"]["exact"])})
        except ValueError as error:
            found.append({"source_id": row["id"], "status": "ineligible", "reason": str(error)})
    return found


def enqueue(database, source_id, base, *, owner=None, repo=None, reopen_reason=None,
            lane_id=None, generation=None, _transaction=None, _batch=False, _policy_revision=False):
    with transaction(database, _transaction) as db:
        authority(db, owner, base, lane_id=lane_id, generation=generation)
        old = db.execute("SELECT * FROM card_worksets WHERE source_id=?", (source_id,)).fetchone()
        if lane_id is None:
            require_membership(db, source_id, lane_id, generation, owner)
        if lane_id is not None:
            from card_agent_lanes import job_membership, bind_jobs
            member = job_membership(db, source_id)
            if member or old:
                require_membership(db, source_id, lane_id, generation, owner)
            if old:
                require_membership(db, old["review_job_id"], lane_id, generation, owner)
        require_source_pins(db, source_id, lane_id, generation)
        if old and reopen_reason is None:
            if old["base_commit"] != base:
                raise ValueError("workset review budget cannot reset across bases")
            return json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (old["review_job_id"],)).fetchone()[0])
        if lane_id is not None and not _batch:
            from card_agent_workset_batch import require_new_intake
            require_new_intake(db, lane_id, generation)
        if lane_id is not None and db.execute("SELECT 1 FROM card_worksets WHERE implementation_job_id=?", (source_id,)).fetchone():
            raise ValueError("initial lane cohort already consumed this workset intake")
        if reopen_reason is not None:
            if not isinstance(reopen_reason, str) or not 1 <= len(reopen_reason.strip()) <= 500:
                raise ValueError("reopening needs a bounded concrete reason")
            revisable = {"parked", "ready", "owner-conflict", "capacity"} if _policy_revision else {"parked"}
            if not old or old["status"] not in revisable or old["implementation_job_id"]:
                raise ValueError("only a parked, never-admitted workset can reopen")
            event_type = "workset-intake-policy-revised" if _policy_revision else "workset-review-reopened"
            if db.execute("SELECT 1 FROM events WHERE entity_type='workset' AND entity_id=? "
                          "AND event_type=?", (source_id, event_type)).fetchone():
                raise ValueError("workset reopening budget exhausted")
            if _policy_revision:
                if owner is not None:
                    raise ValueError("intake policy revision needs an explicit paused handoff")
                prior, prior_result, _ = reviewed(db, old, repo)
                if contract.context(prior)[0].get("routing_policy") is not None or prior_result["decision"] != "admit":
                    raise ValueError("policy revision only covers an old-policy unadmitted assignment")
        from card_agent_workset_batch import pending as pending_reviews
        count = pending_reviews(db)
        if count >= MAX_PENDING_REVIEWS and not (_batch and _transaction is not None):
            raise ValueError("workset review capacity reserved for publication")
        if lane_id is not None and not _batch:
            if pending_reviews(db, lane_id=lane_id, generation=generation):
                raise ValueError("lane already has its pending intake review")
        saved, original = source(db, source_id, base, repo)
        pending = blockers(db, original, source_id, promoted_only=lane_id is not None, base_commit=base)
        if pending:
            raise ValueError("; ".join(pending))
        if lane_id is not None and not _batch:
            from card_agent_workset_batch import card_capacity
            if card_capacity(db, lane_id=lane_id, generation=generation, exclude_source=source_id) < len(original["cards"]):
                raise ValueError("two-epoch card horizon is full")
        source_digest = digest(saved)
        identifier = "workset-review-" + digest(source_id)[:24]
        if old:
            if source_digest != old["source_digest"]:
                raise ValueError("parked source changed; reopening cannot reinterpret its history")
            identifier += "-p3" if _policy_revision else "-r2"
        plan = contract.parse_job({
            "contract": contract.CONTRACT, "job_id": identifier, "base_ref": base,
            "job_kind": "supervisor", "execution_profile": "astra-supervise",
            "subject": "Review workset: " + ", ".join(c["name"] for c in original["cards"]),
            "scope": original["path_grant"]["exact"][:32],
            "questions": ["Can this exact workset be repaired using existing owners within one bounded attempt?"],
            "evidence": [
                evidence("workset-context", {"source_id": source_id, "source_digest": source_digest,
                    "source_base": original["base_ref"], "execution_base": base,
                    "authority": contract.AUTHORITY, "routing_policy": contract.routing.POLICY,
                    "status": saved["job"]["status"], "failure_reason": saved["job"]["failure_reason"],
                    "automatic_edit_retries": saved["job"]["automatic_edit_retries"]}),
                evidence("workset-assignment", original),
                evidence("retained-result", json.loads(saved["job"]["result_json"] or "{}")),
                evidence("retained-verification", json.loads(saved["job"]["verification_json"] or "{}")),
                __import__("card_agent_workset_evidence").executor(),
                __import__("card_agent_workset_evidence").concurrent_owners(db),
                evidence("base-reassessment", __import__("card_agent_workset_base").require_review_base(
                    db, original["base_ref"], base, repo)),
                __import__("card_agent_workset_evidence").retained(
                    db, original, base, repo or Path(__file__).resolve().parents[1]),
            ],
            "lineage_id": "workset-" + digest(source_id)[:24], "failure_fingerprint": source_digest,
        })
        if old:
            from card_agent_workset_evidence import VERSION
            previous = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (old["review_job_id"],)).fetchone()[0])
            tooling = next((json.loads(item["content"]) for item in previous["evidence"]
                            if item["label"] == "execution-tooling"), {})
            if contract.context(previous)[0]["authority"] == contract.AUTHORITY and tooling.get("version") == VERSION:
                raise ValueError("reopening needs changed intake policy or tooling evidence")
            plan["evidence"].append(evidence("prior-intake", {
                "review_job_id": old["review_job_id"], "reason": old["reason"],
                "reopen_reason": reopen_reason, "review_budget": "one policy correction; no editor retry reset"
                    if _policy_revision else "second and final intake; no editor retry reset",
                **({"retained_proposal": prior_result} if _policy_revision else {})}))
            contract.parse_job(plan)
        stamp = store.now()
        db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                   "VALUES(?,?,'supervisor','D',1,'queued',?,?,?)",
                   (identifier, saved["job"]["wave_id"], store.canonical_json(plan), stamp, stamp))
        if lane_id is not None:
            if not member:
                bind_jobs(db, lane_id, generation, [source_id], owner, role="source")
            bind_jobs(db, lane_id, generation, [identifier], owner, role="review")
        if old:
            db.execute("UPDATE card_worksets SET review_job_id=?,base_commit=?,status='reviewing',reason='',updated_at=? "
                       "WHERE source_id=?", (identifier, base, stamp, source_id))
            store.record_event(db, "workset", source_id,
                "workset-intake-policy-revised" if _policy_revision else "workset-review-reopened", {
                "previous_review_job_id": old["review_job_id"], "review_job_id": identifier,
                "source_digest": source_digest, "reason": reopen_reason})
        else:
            db.execute("INSERT INTO card_worksets(source_id,review_job_id,base_commit,source_digest,status,reason,created_at,updated_at) "
                       "VALUES(?,?,?,?,'reviewing','',?,?)", (source_id, identifier, base, source_digest, stamp, stamp))
        store.record_event(db, "workset", source_id, "workset-review-enqueued", {"review_job_id": identifier, "source_digest": source_digest})
    return plan




def reviewed(db, workset, repo):
    source_id = workset["source_id"]
    row = db.execute("SELECT * FROM jobs WHERE id=?", (workset["review_job_id"],)).fetchone()
    saved, _ = source(db, source_id, workset["base_commit"], repo)
    if digest(saved) != workset["source_digest"]:
        raise ValueError("source changed during intake review")
    from card_agent_workset_batch_contract import CONTRACT as BATCH, POLICY as BATCH_POLICY, parse_job as parse_batch, select
    raw = json.loads(row["job_json"])
    batched = raw.get("contract") == BATCH
    plan = parse_batch(raw) if batched else contract.parse_job(raw)
    event = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? "
                       "AND event_type='supervisor-finished' ORDER BY id DESC LIMIT 1", (row["id"],)).fetchone()
    if not event:
        detail = row["failure_reason"] or "intake worker did not retain a review receipt"
        raise ValueError(detail[:4000])
    receipt = json.loads(artifact(db, json.loads(event[0])["artifact_digest"]).read_text())
    from card_agent_semantic_gate import git
    if (receipt != json.loads(row["result_json"]) or receipt.get("policy") != (BATCH_POLICY if batched else contract.POLICY)
            or receipt.get("job_digest") != digest(plan) or receipt.get("commit") != plan["base_ref"]
            or receipt.get("tree") != git(repo, "rev-parse", plan["base_ref"] + "^{tree}")
            or not trusted_role_execution(plan["execution_profile"], receipt.get("execution"))):
        raise ValueError("intake receipt does not match the exact source/tree/lane contract")
    if batched:
        plan, result = select(plan, receipt["result"], source_id)
    else:
        result = contract.parse_result(receipt["result"], plan)
    return plan, result, saved

def collect(database, source_id, repo, *, owner=None, lane_id=None, generation=None):
    """Retain checked assignments. This does not grant an editor lease."""
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        workset = db.execute("SELECT * FROM card_worksets WHERE source_id=?", (source_id,)).fetchone()
        if not workset:
            raise ValueError("unknown workset")
        authority(db, owner, workset["base_commit"], lane_id=lane_id, generation=generation)
        require_membership(db, source_id, lane_id, generation, owner)
        require_membership(db, workset["review_job_id"], lane_id, generation, owner)
        require_source_pins(db, source_id, lane_id, generation)
        if workset["status"] != "reviewing":
            return dict(workset)
        row = db.execute("SELECT * FROM jobs WHERE id=?", (workset["review_job_id"],)).fetchone()
        if row["status"] in {"queued", "leased"}:
            return dict(workset)
        try:
            plan, result, _ = reviewed(db, workset, repo)
            if result["decision"] != "admit":
                status, reason = "parked", result["summary"]
            else:
                assignment = contract.checked_assignment(plan, result, repo)
                waiting = blockers(db, assignment, source_id, promoted_only=lane_id is not None)
                status, reason = "owner-conflict" if waiting else "ready", "; ".join(waiting)
        except (OSError, ValueError, KeyError) as error:
            status, reason = "parked", str(error)
        db.execute("UPDATE card_worksets SET status=?,reason=?,updated_at=? WHERE source_id=?",
                   (status, reason, store.now(), source_id))
        store.record_event(db, "workset", source_id, "workset-reviewed", {"status": status, "reason": reason})
        return dict(db.execute("SELECT * FROM card_worksets WHERE source_id=?", (source_id,)).fetchone())
