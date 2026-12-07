"""Bind delegated Astra decisions to exact repair manifests and receipts."""

import json

import card_agent_store as store
import card_agent_supervisor_contract as contract
from card_agent_epoch_checkpoint import artifact
from card_agent_foundation_authority import VERSION, LEGACY_VERSION, delegated
from card_agent_review import digest
from card_agent_profiles import trusted_role_execution


def matches_manifest(plan, result, manifest):
    header, sources = contract.context(plan)
    selected = {item["candidate_id"]: item for item in sources}
    replacements = [{"candidate_id": item["candidate_id"], "commit": selected[item["candidate_id"]]["commit"],
                     "job": contract.replacement_job(plan, selected[item["candidate_id"]], item["assignment"], result.get("compatibility"))}
                    for item in result["replacements"]]
    return (delegated(header["authority"]) and result["decision"] == "repair"
            and manifest["replacements"] == replacements
            and all(manifest[key] == header[key] for key in ("epoch_id", "failed_build_id", "review_id"))
            and manifest["reviewed_by"] == f"supervisor:{plan['job_id']}"
            and manifest["reason"] == result["summary"])


def authorize(db, path, manifest, ticket):
    from card_agent_supervisor import authorized_result
    from card_agent_repair_approval import boundaries
    plan, header, result, checked = authorized_result(db, ticket["job_id"])
    version = header["authority"]["version"]
    if (ticket.get("delegation_policy") != version or not matches_manifest(plan, result, manifest)
            or any(ticket.get(key) != value for key, value in checked.items())
            or ticket.get("compatibility") != result.get("compatibility")):
        raise ValueError("delegated approval does not match the checked Astra repair")
    review = db.execute("SELECT result_json FROM jobs WHERE id=?", (manifest["review_id"],)).fetchone()
    return {"approval_kind": version, "approved_by": f"astra:{plan['job_id']}",
            "manifest_sha256": store.sha256(path), "serialized_boundaries": boundaries(manifest),
            "supervisor_job_id": plan["job_id"], "supervisor_receipt_digest": checked["receipt_digest"],
            "compatibility_decision": result.get("compatibility"),
            "review_receipt_digest": digest(json.loads(review[0])), "approved_at": store.now()}


def require_retained(db, manifest, payload):
    from card_agent_repair_approval import boundaries
    approval = payload["owner_approval"]
    if (approval["approval_kind"] not in {LEGACY_VERSION, VERSION} or approval["manifest_sha256"] != payload["manifest_digest"]
            or approval["approved_by"] != f"astra:{approval['supervisor_job_id']}"
            or approval["serialized_boundaries"] != boundaries(manifest)):
        raise ValueError("retained delegated approval differs from repair")
    if not db.execute("SELECT 1 FROM events WHERE entity_type='epoch' AND entity_id=? "
                      "AND event_type='epoch-repair-owner-authorized' AND payload_json=?",
                      (manifest["epoch_id"], store.canonical_json(approval))).fetchone():
        raise ValueError("delegated approval event is missing")
    row = db.execute("SELECT job_json,result_json FROM jobs WHERE id=?", (approval["supervisor_job_id"],)).fetchone()
    if not row:
        raise ValueError("delegated approval has no planner")
    plan = contract.parse_job(json.loads(row["job_json"]))
    receipt = json.loads(artifact(db, approval["supervisor_receipt_digest"]).read_text())
    result = contract.parse_result(receipt["result"], plan)
    review = db.execute("SELECT result_json FROM jobs WHERE id=?", (manifest["review_id"],)).fetchone()
    finished = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? "
                          "AND event_type='supervisor-finished' ORDER BY id DESC LIMIT 1",
                          (plan["job_id"],)).fetchone()
    if (receipt != json.loads(row["result_json"]) or receipt.get("policy") != contract.POLICY
            or approval["approval_kind"] != contract.context(plan)[0]["authority"]["version"]
            or receipt.get("job_digest") != digest(plan) or receipt.get("commit") != plan["base_ref"]
            or not trusted_role_execution(plan["execution_profile"], receipt.get("execution"))
            or not finished or json.loads(finished[0]).get("artifact_digest") != approval["supervisor_receipt_digest"]
            or result.get("compatibility") != approval["compatibility_decision"]
            or not matches_manifest(plan, result, manifest)
            or review is None or digest(json.loads(review[0])) != approval["review_receipt_digest"]
            or receipt.get("tree") != json.loads(review[0])["tree"]):
        raise ValueError("delegated approval lost its exact decision or review binding")
