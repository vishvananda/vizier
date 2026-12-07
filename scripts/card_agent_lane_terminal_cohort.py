"""Spend one fresh-packet allowance after a sealed cohort produced no output.

This is neither publication nor retry. Terminal jobs, claims and all previous
generation history remain immutable; only disjoint new Oracle work is admitted.
"""

from contextlib import closing
import json
from pathlib import Path

from card_agent_lane_admission import PACKET as packets
import card_agent_lane_settled_history as retained
adoption, continuation, lanes, sources, store = (packets.adoption, packets.continuation,
                                                  packets.lanes, packets.sources, packets.store)
from card_agent_workset_batch import card_capacity, cohort_pending, lane_cohort

CONTRACT = "card-lane-terminal-packet-admission-v1"
CLOSED = "lane-terminal-cohort-closed"
ENABLED = "lane-terminal-refill-enabled"


def enabled(db, database, lane_id, authority):
    from card_agent_lane_packet_policy import active
    rows = retained.rows(db, "SELECT * FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=? ORDER BY id",
                         (lane_id, ENABLED))
    if not rows:
        return None
    value = json.loads(rows[0]["payload_json"])
    policy = active(db, database, lane_id, authority)
    manifest = value["manifest"]
    if (len(rows) != 1 or sources.digest(manifest) != value["sha256"] or manifest.get("contract") != CONTRACT
            or set(manifest) != {"contract", "authority", "lane_id", "generation", "policy", "source_digests", "approved_by", "reason"}
            or type(manifest["generation"]) is not int or manifest["generation"] < 1
            or any(not isinstance(manifest[k], str) or not 1 <= len(manifest[k].strip()) <= 2000 for k in ("approved_by", "reason"))
            or not policy or manifest["policy"] != {k: policy[k] for k in ("event_id", "policy_sha256")}
            or manifest["authority"] != authority or manifest["lane_id"] != lane_id
            or manifest["source_digests"] != policy["manifest"]["source_digests"]):
        raise ValueError("terminal refill enablement changed its exact standing authority")
    return {"event_id": rows[0]["id"], **value}


def enable(database, *, lane_id, generation, authority, approved_by, reason):
    """Explicitly extend the permitted boundary, never the old policy allowance."""
    if any(not isinstance(v, str) or not 1 <= len(v.strip()) <= 2000 for v in (approved_by, reason)):
        raise ValueError("terminal refill requires a named bounded approval")
    from card_agent_lane_packet_policy import active, _pins
    with closing(adoption._open(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        saved = lanes.require_lane(db, lane_id, generation, authority)
        policy = active(db, database, lane_id, authority)
        if not policy:
            raise ValueError("terminal refill requires an existing standing packet policy")
        _pins(db, database, saved, policy["manifest"])
        old = enabled(db, database, lane_id, authority)
        if old:
            if (old["manifest"]["approved_by"], old["manifest"]["reason"]) != (approved_by, reason):
                raise ValueError("terminal refill already enabled; cannot renew its approval")
            return {"status": "already-enabled", **old}
        manifest = {"contract": CONTRACT, "authority": authority, "lane_id": lane_id, "generation": generation,
            "policy": {k: policy[k] for k in ("event_id", "policy_sha256")},
            "source_digests": policy["manifest"]["source_digests"], "approved_by": approved_by, "reason": reason}
        value = {"manifest": manifest, "sha256": sources.digest(manifest)}
        event_id = store.record_event(db, "lane", lane_id, ENABLED, value)
        return {"status": "enabled", "event_id": event_id, **value}


def terminal_jobs(snapshot, generation, base):
    members = [m for m in snapshot["members"] if m["generation"] == generation]
    ids = {m["job_id"] for m in members}
    if not ids or any(m["role"] != "work" for m in members):
        raise ValueError("terminal packet requires only direct implementation members")
    jobs = [j for j in snapshot["jobs"] if j["id"] in ids]
    attempts = [a for a in snapshot["attempts"] if a["job_id"] in ids]
    attempt_ids = {a["id"] for a in attempts}
    if (any(c["job_id"] in ids for c in snapshot["candidates"])
            or any(r["owner"] in ids for r in snapshot["reservations"])
            or any(r["job_id"] in ids and r["status"] in {"pending", "queued", "leased"} for r in snapshot["refreshes"])
            or any(r["generation"] == generation for r in snapshot["epoch_members"] + snapshot["publications"])
            or any(ids.intersection(r.get(k) for k in ("source_id", "review_job_id", "implementation_job_id"))
                   for r in snapshot["worksets"])
            or any(e["entity_id"] in ids | attempt_ids and e["event_type"] in
                   {"draft-continuation-issued", "candidate-retry-authorized", "terminal-retry-authorized"}
                   for e in snapshot["events"])):
        raise ValueError("terminal packet retains candidate, draft, decision or owned work")
    if any(not a["finished_at"] or a["stage"] not in store.TERMINAL_ATTEMPT_STATES for a in attempts):
        raise ValueError("terminal packet has an unfinished attempt")
    proofs = []
    for row in jobs:
        job = sources.contract.parse_job(json.loads(row["job_json"]))
        if (row["kind"] != "parsed-consumer" or row["status"] not in {"needs_review", "needs_foundation", "refused"}
                or job["base_ref"] != base or row["candidate_json"] is not None
                or any(row[k] is not None for k in ("worker", "lease_expires_at", "validation_worker", "validation_lease_expires_at"))):
            raise ValueError("terminal packet requires a candidate-free returned editor result")
        result = sources.contract.parse_result(json.loads(row["result_json"] or "null"), job)
        own = sorted((a for a in attempts if a["job_id"] == row["id"]), key=lambda a: a["attempt_number"])
        finished = [e for e in snapshot["events"] if e["entity_type"] == "job" and e["entity_id"] == row["id"]
                    and e["event_type"] == "job-finished"]
        if (not own or not finished or own[-1]["stage"] != row["status"] or own[-1]["base_commit"] != base
                or result["decision"] != row["status"] or json.loads(own[-1]["state_json"]).get("result") != result
                or json.loads(own[-1]["state_json"]).get("worktree_retained") is not False
                or json.loads(finished[-1]["payload_json"]) != {
                    "attempt_id": own[-1]["id"], "candidate_id": None, "status": row["status"]}):
            raise ValueError("terminal packet lacks exact finished-attempt and upload evidence")
        claims = {(r["claim_key"], r["claim_kind"]) for r in snapshot["claims"] if r["job_id"] == row["id"]}
        dependencies = {r["dependency_id"] for r in snapshot["dependencies"] if r["job_id"] == row["id"]}
        cards = {r["oracle_id"] for r in snapshot["cards"] if r["job_id"] == row["id"]}
        if (claims != set(store.job_requirement_rows(job)) or dependencies != set(job["dependencies"])
                or cards != {c["oracle_id"] for c in job["cards"]}):
            raise ValueError("terminal packet changed its retained claims, cards or dependencies")
        proofs.append({"job_id": row["id"], "attempt_id": own[-1]["id"], "result_sha256": sources.digest(result),
                       "finished": finished[-1]})
        from card_agent_draft import job_binding
        draft = json.loads(own[-1]["state_json"]).get("draft_checkpoint")
        archived = [e for e in snapshot["events"] if e["entity_id"] == own[-1]["id"] and e["event_type"] == "draft-retained"]
        if draft is not None:
            expected = {"job_id": row["id"], "attempt_id": own[-1]["id"], "digest": draft["sha256"],
                        "binding": job_binding(job), "verification": "unverified", "decision": result["decision"]}
            if len(archived) != 1 or json.loads(archived[0]["payload_json"]) != expected:
                raise ValueError("terminal archival draft lost its exact retained receipt")
            proofs[-1]["draft_digest"] = draft["sha256"]
        elif archived:
            raise ValueError("terminal packet lost its archival draft metadata")
    return proofs


def require_no_dependents(db, ids):
    encoded = store.canonical_json(ids)
    if db.execute("SELECT 1 FROM dependencies WHERE dependency_id IN (SELECT value FROM json_each(?)) "
                  "AND job_id NOT IN (SELECT value FROM json_each(?))", (encoded, encoded)).fetchone():
        raise ValueError("terminal packet has incoming dependent work")


def boundary(db, lane_id, generation, authority):
    saved = lanes.require_lane(db, lane_id, generation, authority)
    parent = lanes._parent(db, authority)
    if (saved["phase"] not in {"planning", "editing"} or any(saved[k] is not None for k in
            ("active_epoch_id", "ready_build_id", "ready_proof_json")) or lanes.live_lane_leases(db, lane_id)
            or cohort_pending(db, lane_id, generation)):
        raise ValueError("terminal packet requires a drained, unfrozen lane")
    snapshot = retained.history(db, lane_id, generation)
    proofs = terminal_jobs(snapshot, generation, saved["base_commit"])
    ids = sorted(p["job_id"] for p in proofs)
    require_no_dependents(db, ids)
    seals = [e for e in snapshot["lane_events"] if e["event_type"] == "lane-admission-closed"
             and json.loads(e["payload_json"]).get("generation") == generation]
    charges = [e for e in snapshot["lane_events"] if e["event_type"] == continuation.RESERVED
               and json.loads(e["payload_json"]).get("generation") == generation]
    if (len(seals) != 1 or len(charges) != 1 or sorted(json.loads(seals[0]["payload_json"]).get("job_ids", [])) != ids
            or sorted(json.loads(charges[0]["payload_json"]).get("discovered_sources", [])) != ids):
        raise ValueError("terminal packet lost its exact admission seal or cohort charge")
    charge = json.loads(charges[0]["payload_json"])
    if any(charge.get(k) != v for k, v in {"authority": authority, "lane_id": lane_id, "generation": generation,
            "base_commit": saved["base_commit"], "source_digests": saved["source_digests"],
            "budget_event_id": continuation.budget(db, authority)["budget_event_id"]}.items()):
        raise ValueError("terminal packet changed its original charged boundary")
    lanes._sources(db, saved["source_digests"])
    lanes._accepted_base(db, parent, parent["current_base"])
    lanes.require_published_descendant(db, saved["base_commit"], parent["current_base"])
    return {"lane": {k: v for k, v in saved.items() if k != "updated_at"},
        "parent": {k: parent[k] for k in ("id", "initial_base", "current_base", "config_json", "target_epochs")},
        "history_sha256": sources.digest(snapshot), "terminal_jobs": proofs, "seal": seals[0], "charge": charges[0],
        "archives": archive_rows(db, proofs),
        "cohort": lane_cohort(db, lane_id, generation)}


def archive_rows(db, proofs):
    rows = []
    for proof in proofs:
        if "draft_digest" in proof:
            row = db.execute("SELECT * FROM artifacts WHERE digest=?", (proof["draft_digest"],)).fetchone()
            if not row:
                raise ValueError("terminal archival draft is not registered")
            rows.append(dict(row))
    return rows


def plan(database, repo, snapshot, *, lane_id, generation, authority, approval, policy):
    from card_agent_lane_packet_policy import require_binding
    with closing(adoption._open(database, readonly=True)) as db:
        db.execute("BEGIN")
        if not continuation.budget(db, authority)["remaining_epochs"]:
            raise packets.Held("parent-budget", "parent cohort budget is exhausted")
        checked = boundary(db, lane_id, generation, authority)
        saved = checked["lane"]
        require_binding(db, database, saved, approval, policy)
        permission = enabled(db, database, lane_id, authority)
        if not permission or permission["manifest"]["generation"] > generation:
            raise packets.Held("terminal-refill-disabled", "terminal cohort boundary needs explicit standing-policy enablement")
        # Archival unverified bytes are not pending work or permission to retry.
        from card_agent_epoch_checkpoint import artifact
        from card_agent_draft import read_bounded, validate_checkpoint
        for proof in checked["terminal_jobs"]:
            attempt = db.execute("SELECT state_json FROM attempts WHERE id=?", (proof["attempt_id"],)).fetchone()
            draft = json.loads(attempt[0]).get("draft_checkpoint")
            if draft:
                job = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (proof["job_id"],)).fetchone()[0])
                checkpoint = json.loads(read_bounded(artifact(db, draft["sha256"])))
                validate_checkpoint(checkpoint, job, proof["attempt_id"])
        limit = min(approval["max_cards"], checked["cohort"]["max_cards"], card_capacity(db))
        selected = packets.select_packets(db, repo, snapshot, checked["parent"]["current_base"], approval, limit)
        if any(saved["source_digests"][s] != selected["inputs"]["source_digest"] for s in approval["sets"]):
            raise ValueError("terminal packet source pins differ from accepted catalog")
        return {"contract": CONTRACT, "database": str(Path(database).resolve()), "repo": str(Path(repo).resolve()),
            "snapshot": str(Path(snapshot).resolve()), "boundary": checked, "approval": approval, "policy": policy,
            "source_receipts": packets._source_receipts(db, database, saved, approval["sets"]),
            "terminal_policy": {k: permission[k] for k in ("event_id", "sha256")},
            "publication": {"accepted_base": checked["parent"]["current_base"], "terminal_cohort": True}, **selected}


def reservation(manifest):
    saved = manifest["boundary"]["lane"]
    return {"authority": saved["authority"], "lane_id": saved["id"], "previous_generation": saved["generation"],
        "generation": saved["generation"] + 1, "previous_base": saved["base_commit"],
        "base_commit": manifest["boundary"]["parent"]["current_base"], "source_digests": saved["source_digests"],
        "budget_event_id": json.loads(manifest["boundary"]["charge"]["payload_json"])["budget_event_id"],
        "terminal_cohort_contract": CONTRACT, "packet_admission_sha256": sources.digest(manifest),
        "packet_policy": manifest["policy"], "discovered_sources": [j["job_id"] for j in manifest["inputs"]["jobs"]]}


def closure(manifest):
    value = reservation(manifest)
    return {"contract": CONTRACT, "manifest_sha256": sources.digest(manifest),
        "previous_generation": value["previous_generation"], "generation": value["generation"],
        "history_sha256": manifest["boundary"]["history_sha256"], "retry_authorized": False, "published": False}


def previous(db, lane_id, authority, checksum):
    receipt = packets._previous(db, lane_id, authority, checksum)
    if receipt:
        manifest = receipt["manifest"]
        old = manifest["boundary"]
        if (manifest.get("contract") != CONTRACT
                or sources.digest(retained.history(db, lane_id, old["lane"]["generation"])) != old["history_sha256"]
                or archive_rows(db, old["terminal_jobs"]) != old["archives"]):
            raise ValueError("terminal packet replay changed its retained history")
    return receipt


def apply(database, manifest):
    from card_agent_lane_packet_policy import require_binding
    if manifest.get("contract") != CONTRACT or manifest.get("database") != str(Path(database).resolve()):
        raise ValueError("terminal packet manifest belongs to another contract or database")
    saved = manifest["boundary"]["lane"]
    lane_id, generation, authority = saved["id"], saved["generation"], saved["authority"]
    checksum = sources.digest(manifest)
    with closing(adoption._open(database)) as db:
        old = previous(db, lane_id, authority, checksum)
        if old:
            return old
        checked = plan(database, Path(manifest["repo"]), Path(manifest["snapshot"]), lane_id=lane_id,
            generation=generation, authority=authority, approval=manifest["approval"], policy=manifest["policy"])
        if checked["boundary"]["parent"]["current_base"] != manifest["boundary"]["parent"]["current_base"]:
            raise packets.Held("accepted-base-changed", "accepted parent base advanced during packet preparation")
        packets.require_same_plan(db, manifest, checked)
        with db:
            db.execute("BEGIN IMMEDIATE")
            old = previous(db, lane_id, authority, checksum)
            if old:
                return old
            parent = lanes._parent(db, authority)
            if parent["current_base"] != manifest["boundary"]["parent"]["current_base"]:
                raise packets.Held("accepted-base-changed", "accepted parent base advanced before packet admission")
            if boundary(db, lane_id, generation, authority) != manifest["boundary"]:
                raise ValueError("terminal packet changed before admission")
            if packets.excluded_oracles(db, manifest["approval"]["sets"]) != manifest["excluded_oracles"]:
                raise packets.Held("oracle-history-changed", "another packet consumed fresh Oracle inventory before admission")
            require_binding(db, database, saved, manifest["approval"], manifest["policy"])
            permission = enabled(db, database, lane_id, authority)
            if not permission or manifest["terminal_policy"] != {k: permission[k] for k in ("event_id", "sha256")}:
                raise ValueError("terminal refill permission changed before admission")
            if not continuation.budget(db, authority)["remaining_epochs"]:
                raise packets.Held("parent-budget", "parent cohort budget is exhausted")
            jobs = manifest["inputs"]["jobs"]
            if any(packets.ownership_conflicts(db, j) for j in jobs):
                raise packets.Held("claims", "fresh packet acquired a global ownership conflict")
            sources._eligible(db, jobs)
            value = reservation(manifest)
            receipt = {"manifest_sha256": checksum, "manifest": manifest, "generation": generation + 1,
                "card_count": sum(len(j["cards"]) for j in jobs), "job_ids": value["discovered_sources"]}
            store.record_event(db, "lane", lane_id, CLOSED, closure(manifest))
            store.record_event(db, "lane", lane_id, continuation.RESERVED, value)
            store.record_event(db, "lane", lane_id, packets.EVENT, receipt)
            db.execute("UPDATE pipeline_lanes SET generation=generation+1,phase='planning',base_commit=?,updated_at=? "
                       "WHERE id=? AND generation=?", (value["base_commit"], store.now(), lane_id, generation))
            store.record_event(db, "lane", lane_id, "lane-base-advanced", {k: value[k] for k in
                ("previous_generation", "generation", "previous_base", "base_commit")})
            packets.insert_packets(db, manifest, generation + 1)
            sources.seal_packet(db, lane_id, generation + 1, checksum, receipt["job_ids"])
            return {"status": "admitted", **receipt}


def require_transition(db, database, authority, saved, current, value):
    """Check retained closure without reclassifying or touching old attempts."""
    receipt = packets._previous(db, saved["id"], authority, value.get("packet_admission_sha256"))
    manifest = receipt["manifest"] if receipt else None
    if (not manifest or manifest.get("contract") != CONTRACT or reservation(manifest) != value
            or manifest["database"] != str(Path(database).resolve())
            or any(manifest["boundary"]["lane"][k] != saved[k] for k in
                   ("id", "authority", "generation", "base_commit", "source_digests"))
            or any(current[k] != value[k] for k in ("generation", "base_commit", "source_digests"))
            or receipt["job_ids"] != value["discovered_sources"] or receipt["generation"] != value["generation"]
            or receipt["card_count"] != sum(len(j["cards"]) for j in manifest["inputs"]["jobs"])):
        raise ValueError("terminal generation lacks its exact packet admission")
    closed = retained.rows(db, "SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
        "AND event_type=? AND json_extract(payload_json,'$.generation')=?", (saved["id"], CLOSED, current["generation"]))
    if (len(closed) != 1 or json.loads(closed[0]["payload_json"]) != closure(manifest)
            or sources.digest(retained.history(db, saved["id"], saved["generation"])) != manifest["boundary"]["history_sha256"]
            or archive_rows(db, manifest["boundary"]["terminal_jobs"]) != manifest["boundary"]["archives"]):
        raise ValueError("terminal generation changed its retained history or closure")
    from card_agent_lane_packet_policy import active, _pins
    policy = active(db, database, saved["id"], authority)
    if not policy or manifest["policy"] != {k: policy[k] for k in ("event_id", "policy_sha256")}:
        raise ValueError("terminal generation changed its standing authority")
    _pins(db, database, current, policy["manifest"])
    permission = enabled(db, database, saved["id"], authority)
    if not permission or manifest["terminal_policy"] != {k: permission[k] for k in ("event_id", "sha256")}:
        raise ValueError("terminal generation changed its explicit boundary permission")
    require_no_dependents(db, [p["job_id"] for p in manifest["boundary"]["terminal_jobs"]])
    lanes.require_published_descendant(db, saved["base_commit"], current["base_commit"])
    return manifest
