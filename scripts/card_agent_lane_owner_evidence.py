"""One explicit, unchanged-tree review for missing timing-policy evidence."""

from contextlib import closing
import json
from pathlib import Path

import card_agent_lanes as lanes
import card_agent_policy_evidence as policy
import card_agent_store as store
from card_agent_epoch_checkpoint import artifact
from card_agent_epoch_repair import pending, require_quiescent_jobs
from card_agent_review import POLICY, digest, parse_job, parse_result
from card_agent_profiles import trusted_role_execution

EVENT = "epoch-owner-evidence-authorized"


def ticket(db, epoch_id):
    row = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch' AND entity_id=? AND event_type=? "
                     "ORDER BY id DESC LIMIT 1", (epoch_id, EVENT)).fetchone()
    return json.loads(row[0]) if row else None


def review_ids(db, epoch_id):
    return sorted(row[0] for row in db.execute("SELECT id FROM jobs WHERE kind='semantic-review' "
        "AND json_extract(job_json,'$.lineage_id')=?", (f"epoch-{epoch_id[:70]}",)))


def boundary(db, epoch_id, review_id, scope, *, paused=False, build_id=None, purpose="policy"):
    if purpose not in {"policy", "runtime-performance"}:
        raise ValueError("unknown unchanged-boundary evidence purpose")
    saved = lanes.require_lane(db, **scope, epoch_id=epoch_id, include_paused=paused)
    if paused and not (saved["pause_reason"] or store.leasing_paused(db)):
        raise ValueError("owner evidence authorization requires a paused lane")
    allowed_phases = {"validating", "repairing"} if purpose == "runtime-performance" else {"validating"}
    if (saved["phase"] not in allowed_phases or paused and lanes.live_lane_leases(db, scope["lane_id"])
            or pending(db, epoch_id)):
        raise ValueError("owner evidence requires a quiescent validating lane without pending repair")
    epoch = db.execute("SELECT * FROM epochs WHERE id=?", (epoch_id,)).fetchone()
    build = db.execute("SELECT * FROM epoch_builds WHERE epoch_id=? AND (? IS NULL OR id=?) "
                       "ORDER BY build_number DESC LIMIT 1", (epoch_id, build_id, build_id)).fetchone()
    expected = f"semantic review {review_id} requires owner action (needs_review)"
    if (epoch["status"] != "frozen" or epoch["base_commit"] != saved["base_commit"] or not build
            or build["status"] != "failed" or build["failure_reason"] != expected):
        raise ValueError("owner evidence requires the exact failed semantic-review build")
    if db.execute("SELECT 1 FROM events e JOIN epoch_builds b ON b.id=e.entity_id WHERE b.epoch_id=? "
                  "AND e.event_type='publication-intended'", (epoch_id,)).fetchone():
        raise ValueError("owner evidence cannot change a publication intent")
    retained = db.execute("SELECT id,payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
        "AND event_type='review-boundary-retained' ORDER BY id DESC LIMIT 1", (epoch_id,)).fetchone()
    if not retained:
        raise ValueError("owner evidence requires a retained checkpoint")
    checksum = json.loads(retained["payload_json"])["digest"]
    checkpoint = json.loads(artifact(db, checksum).read_text())
    report = json.loads(artifact(db, build["report_digest"]).read_text())
    if (report.get("build_id") != build["id"] or report.get("epoch_id") != epoch_id
            or report.get("status") != "failed" or report.get("reason") != expected):
        raise ValueError("owner evidence failed-build report differs from its retained boundary")
    selected = [dict(row) for row in db.execute("SELECT * FROM epoch_candidates WHERE epoch_id=? "
                                               "AND disposition='selected' ORDER BY position", (epoch_id,))]
    if purpose == "runtime-performance" and saved["phase"] == "repairing":
        from card_agent_epoch_repair import event
        applied = event(db, epoch_id, "epoch-repair-applied")
        admitted = event(db, epoch_id, "epoch-repair-admitted")
        if not applied or not admitted or not admitted["id"] < applied["id"] < retained["id"]:
            raise ValueError("performance evidence requires completed repair before its retained review")
        repaired = json.loads(applied["payload_json"])
        admission = json.loads(admitted["payload_json"])
        if (any(repaired.get(k) != admission.get(k) for k in ("manifest_digest", "review_id", "failed_build_id"))
                or not repaired.get("replacements")
                or not {r["new"] for r in repaired["replacements"]} <= {r["candidate_id"] for r in selected}):
            raise ValueError("performance evidence lost completed repair selection")
        artifact(db, repaired["manifest_digest"])
    if (checkpoint["epoch_id"] != epoch_id or checkpoint["candidate_ids"] != [r["candidate_id"] for r in selected]
            or checkpoint["stages"] != report["stages"] or not checkpoint["stages"]
            or any(stage.get("status") != "passed" for stage in checkpoint["stages"])):
        raise ValueError("owner evidence changed its frozen selection or passed stages")
    row = db.execute("SELECT * FROM jobs WHERE id=?", (review_id,)).fetchone()
    lanes.require_job_membership(db, review_id, **scope, include_paused=paused)
    job = parse_job(json.loads(row["job_json"]))
    receipt = json.loads(row["result_json"] or "{}")
    result = parse_result(receipt.get("result"), job)
    finished = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? "
        "AND event_type='semantic-review-finished' ORDER BY id DESC LIMIT 1", (review_id,)).fetchone()
    if not finished:
        raise ValueError("owner evidence requires the retained finished review receipt")
    completion = json.loads(finished[0])
    receipt_digest = completion["artifact_digest"]
    if (row["status"] != "needs_review" or result["decision"] != ("owner-review" if purpose == "policy" else "repair")
            or job["lineage_id"] != f"epoch-{epoch_id[:70]}" or job["base_ref"] != checkpoint["target"]
            or receipt.get("policy") != POLICY or receipt.get("job_digest") != digest(job)
            or (receipt.get("commit"), receipt.get("tree")) != (checkpoint["target"], checkpoint["tree"])
            or not trusted_role_execution(job["execution_profile"], receipt.get("execution"))
            or completion.get("receipt_digest") != digest(receipt)
            or json.loads(artifact(db, receipt_digest).read_text()) != receipt):
        raise ValueError("owner evidence differs from the exact owner-review receipt")
    blocking = [finding for finding in result["findings"] if finding["severity"] == "blocking"]
    if not blocking or purpose == "policy" and any(finding["owner"] not in policy.FILES for finding in blocking):
        raise ValueError("owner evidence cannot discharge non-policy findings")
    if purpose == "policy" and any(value["label"] == policy.LABEL for value in job["evidence"]):
        raise ValueError("review already received the approved policy evidence")
    candidates, jobs, claims = [], [], []
    for selection in selected:
        candidate = db.execute("SELECT * FROM candidates WHERE id=?", (selection["candidate_id"],)).fetchone()
        owned = db.execute("SELECT * FROM jobs WHERE id=?", (candidate["job_id"],)).fetchone()
        lanes.require_job_lane(db, owned["id"], **scope, include_paused=paused)
        require_quiescent_jobs(db, [owned["id"], review_id])
        if candidate["status"] != "verified" or owned["status"] != "verified-candidate":
            raise ValueError("owner evidence requires unchanged verified candidates")
        from card_agent_draft_queue import candidate_claims
        claims.extend(candidate_claims(db, json.loads(owned["job_json"])))
        candidates.append(dict(candidate))
        jobs.append(dict(owned))
    return {"scope": dict(scope), "epoch": dict(epoch), "build": dict(build), "review": dict(row),
            "review_receipt_digest": receipt_digest, "boundary_digest": checksum, "checkpoint": checkpoint,
            "selected": selected, "candidates": candidates, "jobs": jobs, "claims": claims,
            "lane": {key: saved[key] for key in ("id", "generation", "authority", "base_commit", "source_digests", "active_epoch_id", "phase")}}


def authorize(database, epoch_id, review_id, repo, *, authority, lane_id, generation, approved_by, reason):
    from card_agent_contract import bounded_text
    from card_agent_review_evidence import binding
    from card_agent_semantic_gate import review_job
    for name, value, maximum in (("approved_by", approved_by, 200), ("reason", reason, 1500)):
        bounded_text(value, name, maximum)
        if not value.strip():
            raise ValueError("owner evidence requires a named approver and reason")
    scope = {"authority": authority, "lane_id": lane_id, "generation": generation}
    with closing(store.connect(database)) as db:
        old = ticket(db, epoch_id)
        state = boundary(db, epoch_id, review_id, scope, paused=True,
                         build_id=old["state"]["build"]["id"] if old else None)
        if old:
            if old["state"] != state or old["approved_by"] != approved_by or old["reason"] != reason:
                raise ValueError("this lane boundary already has a different owner-evidence authorization")
            return {"status": "authorized", "review_id": old["next_review"]["job_id"], "ticket_digest": digest(old)}
        original = json.loads(state["review"]["job_json"])
        checkpoint = state["checkpoint"]
        target_scope = binding(Path(repo), checkpoint["publication_base"], checkpoint["target"])
        if target_scope["target_tree"] != checkpoint["tree"]:
            raise ValueError("owner evidence target tree changed")
        evidence = policy.items(db, Path(repo), target_scope)
        if len(evidence) != 1:
            raise ValueError("owner evidence requires an applied approved timing migration")
        integration = json.loads(original["evidence"][0]["content"])
        next_review = review_job(Path(repo), target_scope["base_commit"], checkpoint["target"],
            original["subject"], original["lineage_id"], integration["checks"],
            retained_evidence=[*original["evidence"][1:], *evidence])
        prepared = {"state": state, "prior_review_ids": review_ids(db, epoch_id), "approved_by": approved_by,
                    "reason": reason, "next_review": next_review, "policy_evidence": evidence,
                    "historical_policy_approval": policy.historical_approval(db)}
        with db:
            db.execute("BEGIN IMMEDIATE")
            if (ticket(db, epoch_id) or boundary(db, epoch_id, review_id, scope, paused=True) != state
                    or review_ids(db, epoch_id) != prepared["prior_review_ids"]):
                raise ValueError("owner evidence boundary changed during preparation")
            store.record_event(db, "epoch", epoch_id, EVENT, prepared)
    return {"status": "authorized", "review_id": next_review["job_id"], "ticket_digest": digest(prepared)}


def checked(db, value):
    state = value["state"]
    if boundary(db, state["epoch"]["id"], state["review"]["id"], state["scope"], build_id=state["build"]["id"]) != state:
        raise ValueError("owner evidence lost its unchanged lane boundary")
    if review_ids(db, state["epoch"]["id"]) != value["prior_review_ids"]:
        raise ValueError("owner evidence review allowance is already consumed")


def can_resume(db, epoch_id, build_id):
    from card_agent_lane_resume import can_resume as retained_evidence_can_resume
    return retained_evidence_can_resume(db, epoch_id, build_id, ticket=ticket, checked=checked)


def review_authorization(db, job):
    value = ticket(db, job["lineage_id"][6:]) if job["lineage_id"].startswith("epoch-") else None
    if value is None or value["next_review"]["job_id"] != job["job_id"]:
        return None
    checked(db, value)
    if value["next_review"] != job:
        raise ValueError("owner evidence changed its exact next review")
    return {"approved_by": value["approved_by"], "prior_review_ids": value["prior_review_ids"],
            "reason": value["reason"] + " [owner-evidence " + digest(value) + "]"}


def require_enqueue(db, job, authorization, checksum, scope):
    value = ticket(db, job["lineage_id"][6:])
    if (value is None or digest(value) != checksum or value["state"]["scope"] != scope
            or review_authorization(db, job) != authorization):
        raise ValueError("owner evidence enqueue requires its exact one-use lane ticket")
