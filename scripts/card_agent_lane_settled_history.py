"""Retained terminal evidence for a new cohort, never a retry or claim release."""

import json

import card_agent_foundation_intake as foundation
from card_agent_lane_admission import EMPTY as empty, SOURCE
import card_agent_lane_retirement as retirement
import card_agent_lane_retirement_cohort as retired_cohort
import card_agent_workset_settlement as settlement
continuation, lanes, store = SOURCE.continuation, SOURCE.lanes, SOURCE.store
from card_agent_workset_batch import cohort_pending, lane_cohort


def rows(db, sql, args=()):
    return [dict(row) for row in db.execute(sql, args)]


def history(db, lane_id, generation):
    """Compare only this lane's retained generations; peer heartbeats may move."""
    members = rows(db, "SELECT * FROM lane_jobs WHERE lane_id=? AND generation<=? ORDER BY job_id", (lane_id, generation))
    ids = store.canonical_json([row["job_id"] for row in members])
    def owned(table, field="job_id"):
        return rows(db, f"SELECT * FROM {table} WHERE {field} IN (SELECT value FROM json_each(?)) ORDER BY rowid", (ids,))
    epochs = rows(db, "SELECT * FROM lane_epochs WHERE lane_id=? AND generation<=? ORDER BY epoch_id", (lane_id, generation))
    epoch_ids = store.canonical_json([row["epoch_id"] for row in epochs])
    def epoch_rows(table):
        return rows(db, f"SELECT * FROM {table} WHERE epoch_id IN (SELECT value FROM json_each(?)) ORDER BY rowid", (epoch_ids,))
    candidates, attempts, builds = owned("candidates"), owned("attempts"), epoch_rows("epoch_builds")
    candidate_ids = store.canonical_json([r["id"] for r in candidates])
    def candidate_rows(table):
        return rows(db, f"SELECT * FROM {table} WHERE candidate_id IN (SELECT value FROM json_each(?)) ORDER BY rowid", (candidate_ids,))
    event_ids = store.canonical_json([row["job_id"] for row in members] + [r["id"] for r in attempts + builds + candidates]
                                   + [r["epoch_id"] for r in epochs])
    return {"members": members, "jobs": owned("jobs", "id"), "attempts": attempts,
        "cards": owned("job_cards"), "sets": owned("job_sets"), "dependencies": owned("dependencies"),
        "dependency_jobs": rows(db, "SELECT id,kind,status,job_json,result_json FROM jobs WHERE id IN "
            "(SELECT dependency_id FROM dependencies WHERE job_id IN (SELECT value FROM json_each(?))) ORDER BY id", (ids,)),
        "claims": owned("claims"), "reservations": owned("owner_reservations", "owner"),
        "refreshes": owned("refresh_requests"), "supersessions": owned("job_supersessions"),
        "worksets": rows(db, "SELECT * FROM card_worksets WHERE source_id IN (SELECT value FROM json_each(?)) "
            "OR review_job_id IN (SELECT value FROM json_each(?)) OR implementation_job_id IN "
            "(SELECT value FROM json_each(?)) ORDER BY source_id", (ids, ids, ids)),
        "candidates": candidates, "validations": rows(db, "SELECT * FROM validations WHERE candidate_id IN "
            "(SELECT value FROM json_each(?)) ORDER BY id", (candidate_ids,)),
        **{table: candidate_rows(table) for table in ("candidate_lifecycle", "candidate_dependencies", "candidate_sources",
                                                     "candidate_paths", "candidate_replays")},
        "epoch_members": epochs, "epochs": rows(db, "SELECT * FROM epochs WHERE id IN "
            "(SELECT value FROM json_each(?)) ORDER BY id", (epoch_ids,)),
        "selections": epoch_rows("epoch_candidates"), "builds": builds,
        "publications": rows(db, "SELECT * FROM lane_publications WHERE lane_id=? AND generation<=? ORDER BY rowid", (lane_id, generation)),
        "events": rows(db, "SELECT * FROM events WHERE entity_type IN ('job','attempt','workset','epoch','epoch-build','candidate') "
            "AND entity_id IN (SELECT value FROM json_each(?)) ORDER BY id", (event_ids,)),
        "lane_events": rows(db, "SELECT * FROM events WHERE entity_type='lane' AND entity_id=? AND "
            "(json_extract(payload_json,'$.generation')<=? OR event_type='lane-created') ORDER BY id", (lane_id, generation))}


def boundary(db, lane_id, generation, authority):
    saved = lanes.require_lane(db, lane_id, generation, authority)
    parent = lanes._parent(db, authority)
    if (saved["phase"] != "planning" or any(saved[key] is not None for key in
            ("active_epoch_id", "ready_build_id", "ready_proof_json")) or lanes.live_lane_leases(db, lane_id)
            or cohort_pending(db, lane_id, generation)):
        raise ValueError("settled admission requires a drained planning cohort without pending work")
    remaining = continuation.budget(db, authority)
    if not remaining["remaining_epochs"]:
        raise ValueError("parent cohort budget is exhausted")
    retired = rows(db, "SELECT * FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=? ORDER BY id",
                   (lane_id, retirement.APPLIED))
    if len(retired) != 1:
        raise ValueError("settled admission requires one exact retained retirement lineage")
    opening = retired_cohort.require_reserved_generation(db, lane_id, generation, retired[0])
    audit = retirement.retained_audit(db, opening["retirement_digest"])
    admitted = db.execute("SELECT * FROM events WHERE id=?", (audit["admission_event_id"],)).fetchone()
    abandoned = db.execute("SELECT * FROM events WHERE entity_type='epoch' AND entity_id=? AND event_type=? ORDER BY id DESC LIMIT 1",
                           (audit["epoch_id"], retirement.ABANDONED)).fetchone()
    if not admitted or not retirement.closes_admission(db, audit["epoch_id"], admitted, abandoned):
        raise ValueError("settled admission lost its exact retired candidate closure")
    snapshot = history(db, lane_id, generation)
    retired_ids = {r["job_id"] for r in snapshot["members"] if r["generation"] == audit["generation"]}
    if not retired_cohort._retained_claims(sorted((r for r in snapshot["claims"] if r["job_id"] in retired_ids), key=lambda r: r["claim_key"]),
                                          snapshot["members"], audit):
        raise ValueError("retirement lost its retained Oracle tombstones")
    current = {m["job_id"] for m in snapshot["members"] if m["generation"] == generation}
    if (not current or any(r["job_id"] in current for r in snapshot["candidates"])
            or any(r["owner"] in current for r in snapshot["reservations"])
            or any(r["generation"] == generation for r in snapshot["epoch_members"] + snapshot["publications"])
            or any(r["job_id"] in current and r["status"] in {"pending", "queued", "leased"} for r in snapshot["refreshes"])):
        raise ValueError("settled cohort retains candidate, epoch, refresh or active ownership")
    for row in snapshot["jobs"]:
        if row["id"] in current and (row["status"] not in lanes.TERMINAL_JOBS | {"reviewed"}
                or row["candidate_json"] is not None or any(row[k] is not None for k in
                    ("worker", "lease_expires_at", "validation_worker", "validation_lease_expires_at"))):
            raise ValueError("settled cohort cannot abandon an unfinished job")
    if any(r["job_id"] in current and (not r["finished_at"] or r["stage"] in store.LIVE_ATTEMPT_STATES)
           for r in snapshot["attempts"]):
        raise ValueError("settled cohort cannot abandon an ambiguous attempt")
    encoded = store.canonical_json(sorted(current))
    if db.execute("SELECT 1 FROM dependencies WHERE dependency_id IN (SELECT value FROM json_each(?)) "
                  "AND job_id NOT IN (SELECT value FROM json_each(?))", (encoded, encoded)).fetchone():
        raise ValueError("settled cohort has incoming dependent work")
    charges = [r for r in snapshot["lane_events"] if r["event_type"] == continuation.RESERVED
               and json.loads(r["payload_json"]).get("generation") == generation]
    if len(charges) != 1:
        raise ValueError("settled cohort lost its original reservation")
    lanes._sources(db, saved["source_digests"])
    lanes._accepted_base(db, parent, parent["current_base"])
    lanes.require_published_descendant(db, saved["base_commit"], parent["current_base"])
    return {"lane": {k: v for k, v in saved.items() if k != "updated_at"},
        "parent": {k: parent[k] for k in ("id", "initial_base", "current_base", "config_json", "target_epochs")},
        "history": snapshot, "charge": charges[0], "retirement": retired[0], "opening": opening,
        "cohort": lane_cohort(db, lane_id, generation), "policy": rows(db, "SELECT * FROM planner_policy")}


def terminal_evidence(db, checked, repo):
    """Artifact/Git checks outside the writer; no replacement model verdict."""
    saved, old = checked["lane"], checked["history"]
    scope = dict(owner=saved["authority"], base=saved["base_commit"], lane_id=saved["id"], generation=saved["generation"])
    members = {r["job_id"]: r for r in old["members"] if r["generation"] == saved["generation"]}
    audit = retirement.retained_audit(db, checked["opening"]["retirement_digest"])
    plan = json.loads(next(r["job_json"] for r in old["jobs"] if r["id"] == audit["job_id"]))
    _, original = retirement.contract.context(plan)
    original_ids = {r["id"] for r in original["jobs"]}
    if sorted((retirement.compact(r) for r in old["attempts"] if r["job_id"] in original_ids), key=lambda r: r["id"]) != original["attempts"]:
        raise ValueError("retirement changed its retained execution history")
    if any(expected not in old["candidate_lifecycle"] for expected in original["candidate_lifecycle"]):
        raise ValueError("retirement changed its retained candidate lifetime")
    covered, proofs = set(), []
    for workset in old["worksets"]:
        if workset["source_id"] not in members:
            continue
        if workset["status"] != "parked":
            raise ValueError("settled cohort contains an unconsumed workset decision")
        ids = {workset["source_id"], workset["review_job_id"]}
        if workset["implementation_job_id"]:
            proof = settlement.retained(db, workset["source_id"], **scope)
            if not proof:
                raise ValueError("admitted work needs its exact permanent settlement")
            ids.add(workset["implementation_job_id"])
            proofs.append({"source_id": workset["source_id"], "settlement_sha256": proof["sha256"]})
        else:
            plan, result, source = foundation.intake.reviewed(db, workset, repo)
            if result["decision"] != "park":
                raise ValueError("settled workset lacks a genuine retained park decision")
            attempts = [r for r in old["attempts"] if r["job_id"] == workset["review_job_id"]]
            if (len(attempts) != 1 or not attempts[0]["finished_at"] or attempts[0]["stage"] != "investigated"
                    or attempts[0]["base_commit"] != workset["base_commit"]):
                raise ValueError("settled workset lacks its terminal review execution")
            proofs.append({"source_id": workset["source_id"], "park_sha256": foundation.digest([plan, result, source])})
        if not ids <= members.keys():
            raise ValueError("settled workset crosses its exact generation")
        covered.update(ids)
    for identity, member in members.items():
        if identity in covered:
            continue
        row = next(r for r in old["jobs"] if r["id"] == identity)
        if member["role"] == "review" and row["status"] == "superseded":
            batched = [r for r in old["events"] if r["event_type"] == "workset-review-batched"
                       and json.loads(r["payload_json"]).get("previous_review_job_id") == identity
                       and json.loads(r["payload_json"]).get("review_job_id") in covered]
            if len(batched) != 1 or any(r["job_id"] == identity for r in old["attempts"]):
                raise ValueError("settled review lacks its exact unexecuted batch supersession")
            covered.add(identity)
        elif member["role"] == "review":
            _, plan = foundation.retained_packet(db, identity, repo, authority=saved["authority"],
                lane_id=saved["id"], generation=saved["generation"], historical=True)
            empty._terminal_review(db, row, [a for a in old["attempts"] if a["job_id"] == identity])
            header, _ = foundation.contract.context(plan)
            covered.update({identity, header["source_id"]})
            proofs.append({"review_id": identity, "job_digest": foundation.digest(plan)})
    if covered != members.keys():
        raise ValueError("settled cohort has an undisposed source or implementation")
    return proofs
