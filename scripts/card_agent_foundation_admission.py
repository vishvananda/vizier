"""Admit an exact retained foundation plan through the shared supersession gate."""

import json
from pathlib import Path

import card_agent_foundation_intake as fresh
import card_agent_foundation_intake_contract as contract
import card_agent_lanes as lanes
import card_agent_store as store
import card_agent_worksets as intake
from card_agent_epoch_checkpoint import artifact
from card_agent_review import digest
from card_agent_profiles import trusted_role_execution

CONTRACT = "card-foundation-admission-v1"
ADMITTED = "foundation-admitted"


def _receipt(plan, collected, manifest_digest, job):
    header, snapshot = contract.context(plan)
    return {"contract": CONTRACT, "authority": contract.AUTHORITY, "lane": header["lane"],
        "review_job_id": plan["job_id"], "review_job_digest": digest(plan),
        "review_receipt_digest": collected["receipt_digest"], "decision": "planned",
        "source_id": header["source_id"], "review_source_digest": header["source_digest"],
        "supersession_source_digest": digest({key: snapshot[key] for key in ("job", "claims", "candidates")}),
        "admission_digest": manifest_digest, "implementation_job_id": job["job_id"],
        "implementation_job_digest": digest(job), "implementation_authorized": True}


def proof(db, entry, row, admitted):
    """Bind the extra authority to the original planned decision, never rewrite it."""
    plan_row = db.execute("SELECT job_json,result_json FROM jobs WHERE id=?", (entry["review_job_id"],)).fetchone()
    plan = contract.parse_job(json.loads(plan_row["job_json"]))
    header, snapshot = contract.context(plan)
    enqueued = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                          (plan["job_id"], fresh.ENQUEUED)).fetchone()
    collected = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                           (plan["job_id"], fresh.COLLECTED)).fetchone()
    event = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                       (row["id"], ADMITTED)).fetchone()
    if not enqueued or not collected or not event:
        return False
    collected = json.loads(collected[0])
    receipt = json.loads(artifact(db, collected["receipt_digest"]).read_text())
    if "recovery" in receipt:
        from card_agent_foundation_output_recovery import require_retained
        require_retained(db, plan, receipt, collected["receipt_digest"])
    result = contract.parse_result(receipt["result"], plan)
    if result["decision"] != "planned":
        return False
    job = contract.proposal(plan, result)
    member = lanes.job_membership(db, row["id"])
    expected = _receipt(plan, collected, admitted["admission_digest"], job)
    retained = json.loads(artifact(db, json.loads(event[0])["receipt_digest"]).read_text())
    return (retained == expected and member is not None
        and (member["lane_id"], member["generation"]) == (header["lane"]["id"], header["lane"]["generation"])
        and entry["source_id"] == header["source_id"] and entry["base_commit"] == plan["base_ref"]
        and entry["source_digest"] == expected["supersession_source_digest"]
        and json.loads(artifact(db, header["source_digest"]).read_text()) == snapshot
        and json.loads(enqueued[0])["job_digest"] == digest(plan)
        and receipt == json.loads(plan_row["result_json"])
        and receipt["policy"] == contract.POLICY and receipt["job_digest"] == digest(plan)
        and receipt["commit"] == plan["base_ref"] and receipt["tree"] == header["tree_binding"]["target_tree"]
        and receipt["workflow_commit"] == header["workflow_commit"]
        and trusted_role_execution(plan["execution_profile"], receipt["execution"])
        and collected["decision"] == "planned" and collected["proposal_digest"] == digest(job)
        and job == json.loads(row["job_json"]))


def admit(database, plan_id, repo, directory, *, authority, lane_id, generation):
    from card_agent_workset_admission import admit_reviewed
    from card_agent_workset_batch import lane_cohort
    # The potentially slow Git/source/artifact preparation precedes the writer.
    from contextlib import closing
    with closing(store.connect(database)) as db:
        lanes.require_job_lane(db, plan_id, lane_id, generation, authority)
        old = db.execute("SELECT * FROM card_worksets WHERE review_job_id=?", (plan_id,)).fetchone()
        if old and old["implementation_job_id"]:
            lanes.require_job_lane(db, old["implementation_job_id"], lane_id, generation, authority)
            from card_agent_workset_claim import proof as workset_proof
            row = db.execute("SELECT * FROM jobs WHERE id=?", (old["implementation_job_id"],)).fetchone()
            if not workset_proof(db, old, row):
                raise ValueError("retained foundation admission proof changed")
            return {"status": "already-admitted", "job_id": row["id"]}
    scope = dict(authority=authority, lane_id=lane_id, generation=generation)
    prepared = fresh.prepare_collect(database, plan_id, repo, **scope)
    with intake.transaction(database) as db:
        lane = lanes.require_job_lane(db, plan_id, lane_id, generation, authority)
        cohort = lane_cohort(db, lane_id, generation)
        if lane["active_epoch_id"] is not None or cohort["status"] == "cohort-exhausted":
            raise ValueError("foundation admission cannot enter a frozen or exhausted cohort")
        parent = lanes._parent(db, authority)
        if parent["completed_epochs"] >= parent["target_epochs"]:
            raise ValueError("parent epoch target is exhausted")
        checked = fresh.commit_collect(db, prepared, **scope)
        if checked["status"] != "reassessed" or checked["decision"] != "planned":
            return checked
        plan = prepared["plan"]
        header, snapshot = contract.context(plan)
        saved = {key: snapshot[key] for key in ("job", "claims", "candidates")}
        job = checked["proposal"]
        workset = {"source_id": header["source_id"], "review_job_id": plan_id,
                   "base_commit": plan["base_ref"], "source_digest": digest(saved)}
        outcome = admit_reviewed(db, workset, (plan, prepared["result"], saved, job),
            repo, directory, owner=authority, lane_id=lane_id, generation=generation)
        if outcome["status"] != "admitted":
            return outcome
        # Admission cannot replenish either retry counter from the source.
        db.execute("UPDATE jobs SET automatic_validation_retries=? WHERE id=?",
                   (saved["job"]["automatic_validation_retries"], job["job_id"]))
        event = db.execute("SELECT payload_json FROM events WHERE entity_type='workset' AND entity_id=? "
            "AND event_type='workset-admitted' ORDER BY id DESC LIMIT 1", (header["source_id"],)).fetchone()
        receipt = _receipt(plan, checked, json.loads(event[0])["admission_digest"], job)
        content = store.canonical_json(receipt)
        path = Path(directory) / (digest(receipt) + "-foundation-admission.json")
        if path.exists() and path.read_text() != content:
            raise ValueError("retained foundation admission receipt changed")
        if not path.exists():
            with path.open("x") as stream:
                stream.write(content)
        checksum = store.register_artifact(db, path, "application/json")
        store.record_event(db, "job", job["job_id"], ADMITTED, {"receipt_digest": checksum})
        return {**outcome, "receipt_digest": checksum}
