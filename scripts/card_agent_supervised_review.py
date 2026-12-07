"""Authorize one exact-tree review after a verified supervisor disposition."""

import json

from card_agent_epoch_checkpoint import artifact
from card_agent_epoch_repair import event
from card_agent_review import digest
import card_agent_supervisor_contract as contract
from card_agent_profiles import trusted_role_execution


def resumable_enqueue(db, epoch_id, build_id):
    """Recover a retained boundary rejected by the legacy two-review limit."""
    build = db.execute("SELECT * FROM epoch_builds WHERE id=? AND epoch_id=?", (build_id, epoch_id)).fetchone()
    if (not build or build["status"] != "failed"
            or build["failure_reason"] != "lineage review budget exhausted; integration owner must decide"):
        return False
    row = event(db, epoch_id, "review-boundary-retained")
    if not row:
        return False
    boundary = json.loads(artifact(db, json.loads(row["payload_json"])["digest"]).read_text())
    if not boundary.get("stages") or any(s.get("status") != "passed" for s in boundary["stages"]):
        return False
    lineage = f"epoch-{epoch_id[:70]}"
    previous = db.execute("SELECT id,job_json FROM jobs WHERE kind='semantic-review' "
                          "AND json_extract(job_json,'$.lineage_id')=?", (lineage,)).fetchall()
    if any(json.loads(r["job_json"])["base_ref"] == boundary["target"] for r in previous):
        return False
    return authorization(db, {"lineage_id": lineage, "base_ref": boundary["target"]}, sorted(r["id"] for r in previous)) is not None


def authorization(db, job, prior_ids):
    if not job["lineage_id"].startswith("epoch-"):
        return None
    if len(prior_ids) >= contract.AUTHORITY["max_epoch_reviews"]:
        return None
    epoch_id = job["lineage_id"][6:]
    epoch = db.execute("SELECT status FROM epochs WHERE id=?", (epoch_id,)).fetchone()
    if not epoch or epoch[0] != "frozen":
        return None
    changes = [e for kind in ("epoch-repair-applied", "epoch-quarantine-applied")
               if (e := event(db, epoch_id, kind))]
    if not changes:
        return None
    applied = max(changes, key=lambda e: e["id"])
    payload = json.loads(applied["payload_json"])
    if "supervisor" not in payload:
        return None
    # A disposition buys one new review, not a fresh retry budget on restart.
    if db.execute("SELECT 1 FROM events e JOIN jobs j ON j.id=e.entity_id "
                  "WHERE e.entity_type='job' AND e.event_type='review-enqueued' "
                  "AND e.id>? AND json_extract(j.job_json,'$.lineage_id')=?",
                  (applied["id"], job["lineage_id"])).fetchone():
        return None
    ticket = payload["supervisor"]
    row = db.execute("SELECT job_json,result_json FROM jobs WHERE id=?", (ticket["job_id"],)).fetchone()
    if not row:
        raise ValueError("supervised review has no retained planner")
    plan = contract.parse_job(json.loads(row["job_json"]))
    receipt = json.loads(artifact(db, ticket["receipt_digest"]).read_text())
    header, sources = contract.context(plan)
    result = contract.parse_result(receipt["result"], plan)
    if (receipt != json.loads(row["result_json"]) or ticket["policy"] != contract.POLICY
            or receipt.get("policy") != contract.POLICY or receipt.get("job_digest") != digest(plan)
            or receipt.get("commit") != plan["base_ref"]
            or not trusted_role_execution(plan["execution_profile"], receipt.get("execution"))
            or header["epoch_id"] != epoch_id or header["review_id"] not in prior_ids
            or payload["review_id"] != header["review_id"]):
        raise ValueError("supervised review receipt does not match the retained disposition")
    expected = [s["candidate_id"] for s in sources]
    if result["decision"] == "repair":
        manifest = json.loads(artifact(db, payload["manifest_digest"]).read_text())
        if manifest["review_id"] != header["review_id"]:
            raise ValueError("supervised review repair manifest changed")
        replacements = {r["old"]: r["new"] for r in payload["replacements"]}
        if set(replacements) != {r["candidate_id"] for r in result["replacements"]}:
            raise ValueError("supervised review repair selection changed")
        expected = [replacements.get(c, c) for c in expected]
    elif result["decision"] == "quarantine":
        removed = {r["candidate_id"] for r in result["quarantines"]}
        expected = [c for c in expected if c not in removed]
    else:
        return None
    boundary_event = event(db, epoch_id, "review-boundary-retained")
    if not boundary_event or boundary_event["id"] <= applied["id"]:
        return None
    boundary = json.loads(artifact(db, json.loads(boundary_event["payload_json"])["digest"]).read_text())
    selected = [r[0] for r in db.execute("SELECT candidate_id FROM epoch_candidates "
                "WHERE epoch_id=? AND disposition='selected' ORDER BY position", (epoch_id,))]
    if (boundary["epoch_id"] != epoch_id or boundary["target"] != job["base_ref"]
            or boundary["candidate_ids"] != expected or selected != expected):
        raise ValueError("supervised review differs from the verified disposition")
    return {"approved_by": ticket["job_id"], "prior_review_ids": prior_ids,
            "reason": f"Review verified supervisor disposition {ticket['receipt_digest']} once; no gate waiver."}
