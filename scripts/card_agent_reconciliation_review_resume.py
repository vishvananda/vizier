"""Resume one failed review assembly after completed reconciliation validation.

This retains the exact checkpoint and consumes neither another patch nor a
validation attempt. The ordinary final review and production gate still run.
"""

import json
from pathlib import Path

import card_agent_epoch_checkpoint as checkpoints
import card_agent_reconciliation_patch as patch
import card_agent_reconciliation_patch_retry as validation
import card_agent_review as review
import card_agent_store as store

EVENT = "reconciliation-review-assembly-reserved"
POLICY = "reconciliation-characterization-assembly-v1"
DIAGNOSTIC = "characterization proof is stale for the current source tree"


def _failure(db, value, build_id, boundary_id=None):
    saved, checksum = value["subject"], review.digest(value)
    epoch_id = saved["state"]["epoch"]["id"]
    row = db.execute("SELECT * FROM epoch_builds WHERE id=?", (build_id,)).fetchone()
    continued = patch.event(db, epoch_id, validation.EVENT)
    if (row is None or row["epoch_id"] != epoch_id or row["status"] != "failed"
            or row["failure_reason"] != DIAGNOSTIC or not row["finished_at"]
            or not continued or continued.get("build_id") != build_id
            or continued.get("ticket_digest") != checksum):
        raise ValueError("review assembly requires its exact failed validation continuation")
    boundary = db.execute("SELECT * FROM events WHERE entity_type='epoch' AND entity_id=? "
        "AND event_type='review-boundary-retained' AND (? IS NULL OR id=?) ORDER BY id DESC LIMIT 1",
        (epoch_id, boundary_id, boundary_id)).fetchone()
    if boundary is None:
        raise ValueError("review assembly lost its completed checkpoint")
    checkpoint_digest = json.loads(boundary["payload_json"])["digest"]
    checkpoint = json.loads(checkpoints.artifact(db, checkpoint_digest).read_text())
    report = json.loads(checkpoints.artifact(db, row["report_digest"]).read_text())
    original = saved["checkpoint"]
    expected = {"contract": "card-agent-epoch-build-report-v1", "schema_version": 1,
        "build_id": build_id, "epoch_id": epoch_id, "status": "failed", "reason": DIAGNOSTIC,
        "candidate_ids": saved["state"]["candidate_ids"], "frozen_base": saved["state"]["epoch"]["base_commit"],
        "publication_base": original["publication_base"], "rebase_count": 1,
        "semantic_reviews": original["semantic_reviews"], "delivery_commit": "", "delivery_tree": ""}
    if (any(report.get(key) != item for key, item in expected.items())
            or row["publication_base"] != original["publication_base"] or row["rebase_count"] != 1
            or row["delivery_commit"] or row["delivery_tree"] or report.get("operational_failure")
            or report.get("delivery_bundle") or report.get("bisect") != {"status": "not-needed", "gates": 0, "suspects": []}
            or any(checkpoint.get(key) != original[key] for key in
                ("epoch_id", "candidate_ids", "publication_base", "rebase_count", "semantic_reviews", "primary_tree", "alternate_tree"))):
        raise ValueError("review assembly changed its completed validation or attempted later work")
    prefix = original["stages"] + [patch.event(db, epoch_id, patch.APPLIED)]
    tail = ["reconciliation-required-tests",
        *("reconciliation-focused:" + item for item in expected["candidate_ids"]),
        "reconciliation-consolidation", "reconciliation-publication", "reconciliation-test-inventory",
        "reconciliation-required-test-inventory", "reconciliation-test-budget-policy", "reconciliation-characterization"]
    stages = report.get("stages", [])
    if (not stages or stages != checkpoint.get("stages") or stages[:len(prefix)] != prefix
            or [s.get("stage") for s in stages[len(prefix):]] != tail
            or any(s.get("status") != "passed" or s.get("failure_kind") for s in stages)
            or any(s.get("gate_report") for s in stages[len(prefix):])):
        raise ValueError("review assembly requires all exact completed reconciliation stages")
    descriptions = stages[-1].get("characterization_artifacts", [])
    records = [item for item in descriptions if Path(item["path"]).name == "characterization-refresh.json"]
    if len(records) != 1:
        raise ValueError("review assembly requires its final characterization artifact")
    for item in descriptions:
        patch.publisher.describe_registered(db, item)
    record = json.loads(checkpoints.artifact(db, records[0]["sha256"]).read_text())
    if (record.get("contract") != "card-characterization-refresh-v1" or record.get("status") != "proven"
            or record.get("base_commit") != checkpoint["publication_base"]
            or record.get("source_commit") != checkpoint.get("target") or record.get("changed_state_hashes") != 0
            or record.get("proof") not in descriptions):
        raise ValueError("review assembly characterization differs from its completed target")
    # Full semantic proof verification remains in ordinary review assembly.
    checkpoints.artifact(db, checkpoint["bundle_digest"])
    checkpoints.artifact(db, report.get("log_sha256"))
    events = patch.rows(db, "SELECT * FROM events WHERE entity_type='epoch-build' AND entity_id=? "
                        "ORDER BY id", build_id)
    started = [e for e in events if e["event_type"] == "epoch-build-started"]
    finished = [e for e in events if e["event_type"] == "epoch-build-failed"]
    steps = [e for e in events if e["event_type"] in {"epoch-build-step-started", "epoch-build-step-finished"}
             and json.loads(e["payload_json"]).get("step") == "semantic-review"]
    if (len(started) != 1 or len(finished) != 1 or len(steps) != 2
            or not started[0]["id"] < boundary["id"] < steps[0]["id"] < steps[1]["id"] < finished[0]["id"]
            or not row["started_at"] <= boundary["created_at"] <= row["finished_at"]
            or json.loads(finished[0]["payload_json"]) != {"report_digest": row["report_digest"], "delivery_commit": ""}):
        raise ValueError("review assembly checkpoint is outside its interrupted build step")
    first, last = (json.loads(e["payload_json"]) for e in steps)
    if (steps[0]["event_type"] != "epoch-build-step-started" or steps[1]["event_type"] != "epoch-build-step-finished"
            or first != {"mode": "review", "status": "running", "step": "semantic-review", "step_id": first.get("step_id")}
            or not first.get("step_id") or last != {**first, "status": "interrupted"}):
        raise ValueError("review assembly lacks its exact interrupted review step")
    return {"failed_build": patch.compact(row), "checkpoint_event": dict(boundary),
            "checkpoint_digest": checkpoint_digest, "log_digest": report["log_sha256"],
            "build_events": [patch.compact(e) for e in [*started, *steps, *finished]],
            "validation_continuation": continued}


def proof(db, value, failed_build_id):
    epoch_id = value["subject"]["state"]["epoch"]["id"]
    latest = db.execute("SELECT id,status FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch_id,)).fetchone()
    if (patch.event(db, epoch_id, EVENT) or patch.event(db, epoch_id, patch.REVIEW)
            or latest is None or tuple(latest) != (failed_build_id, "failed")
            or patch.history(db, epoch_id) != value["subject"]["prior_review_ids"]
            or len(value["subject"]["prior_review_ids"]) >= patch.supervisor.AUTHORITY["max_epoch_reviews"]):
        return None
    try:
        return _failure(db, value, failed_build_id)
    except (ValueError, KeyError, TypeError):
        return None


def prepared(db, value, checkpoint):
    epoch_id = value["subject"]["state"]["epoch"]["id"]
    latest = db.execute("SELECT id FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch_id,)).fetchone()
    evidence = proof(db, value, latest[0]) if latest else None
    if evidence is None:
        return None
    if checkpoint != json.loads(checkpoints.artifact(db, evidence["checkpoint_digest"]).read_text()):
        raise ValueError("review assembly changed its exact completed checkpoint")
    patch._corrected_boundary(db, value, checkpoint)
    return {"checkpoint": checkpoint, "apply": False, "resume_review_assembly": True, "ticket": value}


def reserve(db, epoch_id, new_build_id):
    value = patch.ticket(db, epoch_id)
    if not db.in_transaction or value is None:
        raise ValueError("review assembly requires its retained ticket and writer transaction")
    patch.checked(db, value)
    latest = db.execute("SELECT id FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch_id,)).fetchone()
    evidence = proof(db, value, latest[0]) if latest else None
    if evidence is None or new_build_id != f"{epoch_id}:build-{evidence['failed_build']['build_number'] + 1}":
        raise ValueError("review assembly allowance is spent, stale or not its exact next build")
    scope = value["subject"]["state"]["scope"]
    patch.lanes.require_lane(db, **scope, epoch_id=epoch_id)
    patch._quiescent(db, scope["lane_id"])
    store.record_event(db, "epoch", epoch_id, EVENT, {"policy": POLICY, "ticket_digest": review.digest(value),
        "build_id": new_build_id, "evidence": evidence})


def check_reserved(db, value):
    epoch_id = value["subject"]["state"]["epoch"]["id"]
    records = patch.rows(db, "SELECT payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
                         "AND event_type=?", epoch_id, EVENT)
    if not records:
        return
    retained = json.loads(records[0]["payload_json"])
    evidence = retained.get("evidence", {})
    failed = evidence.get("failed_build", {})
    if (len(records) != 1 or retained.get("policy") != POLICY or retained.get("ticket_digest") != review.digest(value)
            or retained.get("build_id") != f"{epoch_id}:build-{failed.get('build_number', -2) + 1}"
            or _failure(db, value, failed.get("id"), evidence.get("checkpoint_event", {}).get("id")) != evidence):
        raise ValueError("review assembly changed its immutable reservation or failed evidence")
