"""Recover one exact read-only approval rejected for equivalent paths formatting.

The spent failed attempt and original output remain intact. A separate receipt
permits ordinary patch admission; it grants no model retry or publication.
"""

from contextlib import closing
from datetime import datetime
import json
from pathlib import Path
import re

import card_agent_epoch_checkpoint as checkpoints
import card_agent_lane_adoption as adoption
import card_agent_lanes as lanes
import card_agent_reconciliation_patch as patch
import card_agent_scope_output_recovery as retained
import card_agent_store as store
from card_agent_review import digest
from card_agent_profiles import lane_receipt

CONTRACT = "card-reconciliation-output-recovery-v1"
EVENT = "reconciliation-output-recovered"
FORMAT_ERROR = "reconciliation approval cannot alter the exact patch, grant, tests or compatibility"
FAILURE = ("review output rejected: supervisor format correction failed after " + FORMAT_ERROR
           + ": reconciliation format correction changed its substantive disposition")
FILES = ("result.json", "result-invalid.json", "result-corrected.json", "executor.log",
         "failure.json", "result-correction.json")


def _failure(db, job_id, attempt_id):
    row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    attempts = patch.rows(db, "SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number", job_id)
    failed = db.execute("SELECT * FROM events WHERE entity_type='job' AND entity_id=? "
        "AND event_type='job-failed' ORDER BY id DESC LIMIT 1", (job_id,)).fetchone()
    if (not row or row["kind"] != "supervisor" or row["status"] != "failed" or row["result_json"] is not None
            or row["failure_reason"] != FAILURE or len(attempts) != 1 or attempts[0]["id"] != attempt_id
            or attempts[0]["stage"] != "executor-failed" or attempts[0]["attempt_number"] != 1
            or not attempts[0]["finished_at"] or not failed or row["worker"] or row["validation_worker"]
            or db.execute("SELECT 1 FROM candidates WHERE job_id=?", (job_id,)).fetchone()
            or db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                          (job_id, EVENT)).fetchone()):
        raise ValueError("recovery requires the one original terminal failed reconciliation attempt")
    attempt = attempts[0]
    state = json.loads(attempt["state_json"])
    if (json.loads(failed["payload_json"]) != {"worker": attempt["worker"], "attempt_id": attempt_id, "reason": FAILURE}
            or state.get("reason") != FAILURE or state.get("stage") != "executor-failed"
            or state.get("model") != "gpt-6-astra" or state.get("reasoning_effort") not in {"low", "xhigh"}
            or state.get("profile") != "astra-supervise" or state.get("placement") != "local"
            or state.get("timeout_seconds") != 900):
        raise ValueError("reconciliation recovery failure or Astra execution provenance changed")
    return {"job": dict(row), "attempt": attempt, "failure_event": dict(failed)}


def _boundary(db, job, attempt_id):
    """Short DB-only CAS for this exact lane; no Git, artifacts or peer clocks."""
    header, saved = patch.context(job)
    scope, epoch = saved["state"]["scope"], saved["state"]["epoch"]["id"]
    lane = lanes.require_job_membership(db, job["job_id"], **scope, include_paused=True)
    if lanes.job_membership(db, job["job_id"])["role"] != "review":
        raise ValueError("reconciliation recovery requires its exact review membership")
    patch._quiescent(db, scope["lane_id"])
    patch._claims(db, header["patch"], job["job_id"])
    jobs = patch.rows(db, "SELECT j.* FROM jobs j JOIN lane_jobs m ON m.job_id=j.id "
        "WHERE m.lane_id=? AND m.generation=? ORDER BY j.id", scope["lane_id"], scope["generation"])
    return {"failure": _failure(db, job["job_id"], attempt_id), "state": patch._state(db, epoch, scope),
        "lane": {key: lane[key] for key in ("phase", "pause_reason")},
        "config": lanes._parent(db, scope["authority"], include_paused=True)["config_json"],
        "jobs": jobs, "attempts": [row for item in jobs for row in
            patch.rows(db, "SELECT * FROM attempts WHERE job_id=? ORDER BY id", item["id"])],
        "builds": patch.rows(db, "SELECT * FROM epoch_builds WHERE epoch_id=? ORDER BY id", epoch),
        "events": patch.rows(db, "SELECT * FROM events WHERE (entity_type='epoch' AND entity_id=?) "
            "OR (entity_type='lane' AND entity_id=?) OR (entity_type='job' AND entity_id IN "
            "(SELECT job_id FROM lane_jobs WHERE lane_id=? AND generation=?)) ORDER BY id",
            epoch, scope["lane_id"], scope["lane_id"], scope["generation"]),
        "reservations": [dict(db.execute("SELECT * FROM owner_reservations WHERE claim_key=?",
            ("path:" + name,)).fetchone()) for name in sorted(header["patch"]["files"])]}


def _evidence(job, failure, data):
    original = json.loads(data["result.json"])
    header, _ = patch.context(job)
    if (data["result.json"] != data["result-invalid.json"] or not isinstance(original, dict)
            or not isinstance(original.get("paths"), dict) or original["paths"] != header["patch"]["files"]):
        raise ValueError("recovery requires the unchanged original exact paths proof map")
    result = patch.parse_result(original, job)
    corrected = json.loads(data["result-corrected.json"])
    if (result["decision"] != "approve" or corrected != result or patch.parse_result(corrected, job) != result):
        raise ValueError("recovery cannot change the original approval or corrected disposition")
    state = json.loads(failure["attempt"]["state_json"])
    proof = retained.transcript_proof(data["executor.log"], job, failure["attempt"]["id"], state, original)
    diagnostic = json.loads(data["failure.json"])
    correction = json.loads(data["result-correction.json"])
    if diagnostic != {"contract": "card-review-failure-v1", "kind": "invalid-result",
                      "job_digest": digest(job), "reason": FAILURE.removeprefix("review output rejected: ")}:
        raise ValueError("original failure artifact does not prove the paths formatting rejection")
    if (correction.get("contract") != "card-supervisor-format-correction-v1"
            or correction.get("error") != FORMAT_ERROR or correction.get("thread_id") != proof["session_id"]
            or correction.get("usage_before", {}).get("thread_id") != proof["session_id"]
            or correction.get("original_timeout_seconds") != state["timeout_seconds"]
            or type(correction.get("remaining_seconds")) not in {int, float}
            or not 0 < correction["remaining_seconds"] < state["timeout_seconds"]
            or correction.get("correction_timeout_seconds") != min(180, correction["remaining_seconds"])):
        raise ValueError("original bounded same-thread correction evidence changed")
    return result, proof


def recover(database, job_id, attempt_id, artifacts, output, repo, *, hashes, check_only=False):
    if (not all(isinstance(value, str) and re.fullmatch(r"[A-Za-z0-9._-]{1,160}", value)
                for value in (job_id, attempt_id)) or not isinstance(hashes, dict) or set(hashes) != set(FILES)):
        raise ValueError("recovery needs exact job/attempt identities and all six independently checked hashes")
    paths = {name: retained.uploaded(artifacts, attempt_id, name, hashes[name]) for name in FILES}
    data = {name: value[1] for name, value in paths.items()}
    with closing(adoption._open(database, readonly=True)) as db:
        db.execute("BEGIN")
        failure = _failure(db, job_id, attempt_id)
        job = patch.parse_job(json.loads(failure["job"]["job_json"]))
        header, saved = patch.context(job)
        if (patch.retained_packet(db, job_id, repo, **saved["state"]["scope"])[0] != job
                or failure["attempt"]["base_commit"] != job["base_ref"]
                or patch.patch_proof(repo, saved, job["base_ref"], header["patch"]["tests"]) != header["patch"]):
            raise ValueError("recovery changed its retained subject, attempt base or exact patch")
        result, proof = _evidence(job, failure, data)
        boundary = _boundary(db, job, attempt_id)
    elapsed = (datetime.fromisoformat(failure["attempt"]["finished_at"])
               - datetime.fromisoformat(failure["attempt"]["started_at"])).total_seconds()
    if elapsed < 0:
        raise ValueError("retained reconciliation attempt timestamps are invalid")
    manifest = {"contract": CONTRACT, "job_id": job_id, "attempt_id": attempt_id,
        "job_digest": digest(job), "subject_digest": header["subject_digest"], "patch_digest": digest(header["patch"]),
        "failure": failure, "hashes": hashes, "transcript": proof, "normalized_result_digest": digest(result)}
    report = {"status": "checked", "job_id": job_id, "attempt_id": attempt_id,
              "normalized_result_digest": digest(result), "new_model_execution": False}
    if check_only:
        return report
    # Materialize immutable bytes and register them before the short writer CAS.
    with closing(adoption._open(database)) as db, db:
        for name, (path, _) in paths.items():
            if store.register_artifact(db, path, "text/plain" if name.endswith(".log") else "application/json") != hashes[name]:
                raise ValueError("original artifact changed before recovery registration")
        checksum = retained.immutable_json(db, output, "reconciliation-original-approval", manifest)
        marker = {"contract": CONTRACT, "manifest_digest": checksum, "new_model_execution": False}
        receipt = {"policy": patch.POLICY, "job_digest": digest(job), "commit": job["base_ref"],
            "tree": header["patch"]["tree"], "execution": lane_receipt(job["execution_profile"]),
            "wall_seconds": elapsed,
            "result": json.loads(data["result.json"]), "recovery": marker}
        receipt_digest = retained.immutable_json(db, output, "reconciliation-recovered-review", receipt)
    with closing(adoption._open(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        if _boundary(db, job, attempt_id) != boundary:
            raise ValueError("reconciliation subject or failed attempt changed during recovery")
        event = {**marker, "receipt_digest": receipt_digest, "attempt_id": attempt_id}
        store.record_event(db, "job", job_id, EVENT, event)
        db.execute("UPDATE jobs SET status='investigated',result_json=?,updated_at=? WHERE id=?",
                   (store.canonical_json(receipt), store.now(), job_id))
    return {**report, "status": "recovered", **event}


def require_retained(db, job, row):
    """Prove a recovered approval without inventing a successful model attempt."""
    records = patch.rows(db, "SELECT * FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                         job["job_id"], EVENT)
    if len(records) != 1 or row["status"] != "investigated":
        raise ValueError("reconciliation recovery requires its exact dedicated event")
    event = json.loads(records[0]["payload_json"])
    marker = {"contract": CONTRACT, "manifest_digest": event.get("manifest_digest"), "new_model_execution": False}
    if set(event) != {*marker, "receipt_digest", "attempt_id"} or any(event[key] != value for key, value in marker.items()):
        raise ValueError("reconciliation recovery event changed")
    manifest = json.loads(checkpoints.artifact(db, marker["manifest_digest"]).read_text())
    receipt = json.loads(row["result_json"] or "{}")
    if receipt != json.loads(checkpoints.artifact(db, event["receipt_digest"]).read_text()) or receipt.get("recovery") != marker:
        raise ValueError("reconciliation recovered receipt changed")
    header, _ = patch.context(job)
    if (manifest.get("contract") != CONTRACT or manifest["job_id"] != job["job_id"]
            or manifest["job_digest"] != digest(job) or manifest["subject_digest"] != header["subject_digest"]
            or manifest["patch_digest"] != digest(header["patch"]) or manifest["attempt_id"] != event["attempt_id"]
            or set(manifest["hashes"]) != set(FILES)):
        raise ValueError("reconciliation recovery task, subject or patch changed")
    failure = manifest["failure"]
    attempts = patch.rows(db, "SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number", job["job_id"])
    failed = db.execute("SELECT * FROM events WHERE id=?", (failure["failure_event"]["id"],)).fetchone()
    if (attempts != [failure["attempt"]] or not failed or dict(failed) != failure["failure_event"]
            or any(row[key] != value for key, value in failure["job"].items()
                   if key not in {"status", "result_json", "updated_at"})):
        raise ValueError("reconciliation recovery failed attempt or counters changed")
    data = {name: checkpoints.artifact(db, checksum).read_bytes() for name, checksum in manifest["hashes"].items()}
    result, proof = _evidence(job, failure, data)
    if (manifest["normalized_result_digest"] != digest(result) or manifest["transcript"] != proof
            or receipt.get("result") != json.loads(data["result.json"]) or receipt.get("policy") != patch.POLICY
            or receipt.get("job_digest") != digest(job) or receipt.get("commit") != job["base_ref"]
            or receipt.get("tree") != header["patch"]["tree"]
            or receipt.get("execution") != lane_receipt(job["execution_profile"])):
        raise ValueError("reconciliation recovery original approval or execution changed")
    return {"job": patch.compact(row), "attempt": patch.compact(attempts[0]),
            "receipt_digest": event["receipt_digest"], "result": result, "recovery": marker}


def main():
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("job_id")
    parser.add_argument("attempt_id")
    for name in ("artifacts", "output", "repo", "hashes"):
        parser.add_argument("--" + name, required=True, type=Path)
    parser.add_argument("--check-only", action="store_true")
    args = parser.parse_args()
    print(json.dumps(recover(args.database, args.job_id, args.attempt_id, args.artifacts, args.output, args.repo,
                             hashes=json.loads(args.hashes.read_text()), check_only=args.check_only), sort_keys=True))


if __name__ == "__main__":
    main()
