"""Exact owner decisions for repairs outside the automatic supervisor grant."""

import json
from pathlib import Path
import subprocess

import card_agent_contract as contract
import card_agent_store as store
from card_agent_epoch_checkpoint import artifact
from card_agent_review import digest
from card_agent_profiles import trusted_role_execution


def boundaries(manifest):
    return sorted({b for item in manifest["replacements"]
                   for b in item["job"]["claims"]["serialized_boundaries"]})


def authorize(db, path, manifest, approval, *, active, supervisor=None):
    required = boundaries(manifest)
    if supervisor and supervisor.get("delegation_policy"):
        if approval is not None:
            raise ValueError("repair cannot combine operator and delegated approval")
        from card_agent_foundation_approval import authorize as astra_authorize
        return astra_authorize(db, path, manifest, supervisor)
    if approval is None:
        if required:
            raise ValueError("serialized contract changes require a separate owner decision")
        return None
    if active:
        raise ValueError("owner approval requires operator admission on a paused queue")
    if not isinstance(approval, dict) or set(approval) - {"workflow_evidence"} != {
        "manifest_sha256", "approved_by", "reason", "supervisor_job_id",
        "serialized_boundaries", "compatibility_decision",
    }:
        raise ValueError("invalid owner repair approval")
    for key in ("approved_by", "reason", "supervisor_job_id", "compatibility_decision"):
        contract.bounded_text(approval[key], key, 4000)
        if not approval[key].strip():
            raise ValueError(f"owner approval requires {key}")
    if approval["manifest_sha256"] != store.sha256(path) or approval["serialized_boundaries"] != required:
        raise ValueError("owner approval differs from exact manifest or serialized boundaries")
    for item in manifest["replacements"]:
        job = item["job"]
        paths = job["path_grant"]["exact"]
        if ("version-migration" in job["claims"]["serialized_boundaries"]
                and "crates/vizier-content-magic/src/artifact.rs" in paths
                and "policy/version-migrations.json" not in paths):
            raise ValueError("artifact version repair must grant policy/version-migrations.json before execution")
    row = db.execute("SELECT * FROM jobs WHERE id=?", (approval["supervisor_job_id"],)).fetchone()
    if not row or row["kind"] != "supervisor" or row["status"] != "needs_review":
        raise ValueError("owner approval requires a completed owner-review supervisor")
    from card_agent_supervisor import packet
    from card_agent_supervisor_contract import context, POLICY
    job = json.loads(row["job_json"])
    current, _ = packet(db, manifest["epoch_id"])
    header, _ = context(job)
    receipt = json.loads(row["result_json"])
    finished = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? "
                          "AND event_type='supervisor-finished' ORDER BY id DESC LIMIT 1", (row["id"],)).fetchone()
    receipt_digest = json.loads(finished[0]).get("artifact_digest") if finished else None
    review = json.loads(db.execute("SELECT result_json FROM jobs WHERE id=?", (manifest["review_id"],)).fetchone()[0])
    if (digest(job) != digest(current) or header["review_id"] != manifest["review_id"]
            or header["failed_build_id"] != manifest["failed_build_id"]
            or receipt.get("result", {}).get("decision") != "owner-review"
            or receipt.get("job_digest") != digest(job) or receipt.get("policy") != POLICY
            or receipt.get("commit") != job["base_ref"] or receipt.get("tree") != review["tree"]
            or not trusted_role_execution(job["execution_profile"], receipt.get("execution"))
            or not receipt_digest or json.loads(artifact(db, receipt_digest).read_text()) != receipt):
        raise ValueError("owner approval requires the retained exact supervisor refusal boundary")
    workflow_evidence(db, approval, review)
    return {**approval, "supervisor_receipt_digest": receipt_digest,
            "review_receipt_digest": digest(review), "approved_at": store.now()}


def workflow_evidence(db, approval, review):
    """An explicit owner may route a proof-delivery defect to trusted tools.

    This does not permit a model to edit protected baselines. The next exact
    tree still needs independent validation and semantic approval.
    """
    entries = approval.get("workflow_evidence", [])
    if not isinstance(entries, list) or len(entries) > 4:
        raise ValueError("invalid workflow evidence dispositions")
    findings = {digest(f): f for f in review["result"]["findings"] if f["severity"] == "blocking"}
    seen = set()
    for item in entries:
        if not isinstance(item, dict) or set(item) != {
            "finding_digest", "workflow_commit", "artifact_digests", "reason",
        }:
            raise ValueError("invalid workflow evidence disposition")
        key = item["finding_digest"]
        if key not in findings or key in seen:
            raise ValueError("workflow disposition must name a distinct exact blocking finding")
        seen.add(key)
        contract.bounded_text(item["reason"], "workflow evidence reason", 2000)
        if not item["reason"].strip():
            raise ValueError("workflow evidence requires an owner reason")
        installed = subprocess.check_output(
            ["git", "rev-parse", "HEAD"], cwd=Path(__file__).resolve().parents[1], text=True,
        ).strip()
        if item["workflow_commit"] != installed:
            raise ValueError("workflow evidence must bind the installed executor revision")
        proofs = item["artifact_digests"]
        if not isinstance(proofs, list) or not 1 <= len(proofs) <= 16 or len(set(proofs)) != len(proofs):
            raise ValueError("workflow evidence requires bounded distinct retained artifacts")
        for proof in proofs:
            artifact(db, proof)
    return seen


def require_retained(db, manifest, payload):
    approval = payload.get("owner_approval")
    if not approval:
        if boundaries(manifest):
            raise ValueError("serialized repair has no retained owner approval")
        return
    if approval.get("approval_kind"):
        from card_agent_foundation_approval import require_retained as require_astra
        return require_astra(db, manifest, payload)
    if (approval["manifest_sha256"] != payload["manifest_digest"]
            or approval["serialized_boundaries"] != boundaries(manifest)):
        raise ValueError("retained owner approval differs from repair")
    row = db.execute("SELECT 1 FROM events WHERE entity_type='epoch' AND entity_id=? "
                     "AND event_type='epoch-repair-owner-authorized' AND payload_json=?",
                     (manifest["epoch_id"], store.canonical_json(approval))).fetchone()
    if not row:
        raise ValueError("owner approval event is missing")
    artifact(db, approval["supervisor_receipt_digest"])
    review = db.execute("SELECT result_json FROM jobs WHERE id=?", (manifest["review_id"],)).fetchone()
    if review is None or digest(json.loads(review[0])) != approval["review_receipt_digest"]:
        raise ValueError("retained owner approval review receipt changed")
    # workflow_commit records the exact executor at admission, not a mandate
    # to run that old revision forever. Later reviews independently regenerate
    # and deliver proofs; historical approvals remain bounded to their manifest.
    for entry in approval.get("workflow_evidence", []):
        for proof in entry["artifact_digests"]:
            artifact(db, proof)


def terminal_claim(db, key, job_id):
    """Only a stopped editor with no candidate may hand off an exact file claim."""
    row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    if (not key.startswith("path:") or row["kind"] not in contract.IMPLEMENTATION_KINDS
            or row["status"] not in {"needs_foundation", "needs_review", "failed", "refused"}
            or db.execute("SELECT 1 FROM candidates WHERE job_id=?", (job_id,)).fetchone()):
        return None
    return {"claim_key": key, "job_id": job_id, "status": row["status"],
            "job_digest": digest(json.loads(row["job_json"])),
            "result_digest": digest(json.loads(row["result_json"] or "null"))}
