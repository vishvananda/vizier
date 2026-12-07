"""Recover retained foundation output after a coordinator contract-bound bug.

The original model bytes and spent attempt stay intact. Full source, transcript
and proposal checks precede a scoped compare-and-swap; recovery grants no edit
authority and never resets retries. Ordinary foundation admission still follows.
"""

from contextlib import closing
from datetime import datetime
import json
from pathlib import Path
import re

import card_agent_foundation_intake as fresh
import card_agent_foundation_intake_contract as contract
import card_agent_lane_adoption as adoption
import card_agent_lane_upgrade as upgrade
import card_agent_lanes as lanes
import card_agent_scope_output_recovery as retained
import card_agent_store as store
from card_agent_review import digest
from card_agent_profiles import lane_receipt
from card_agent_paths import ROOT

CONTRACT = "card-foundation-output-recovery-v1"
EVENT = "foundation-output-recovered"
FILES = ("result.json", "executor.log", "state.json", "result-correction.json")
def _failure(db, job_id, attempt_id):
    row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    attempt = db.execute("SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number DESC LIMIT 1", (job_id,)).fetchone()
    failed = db.execute("SELECT * FROM events WHERE entity_type='job' AND entity_id=? "
        "AND event_type='job-failed' ORDER BY id DESC LIMIT 1", (job_id,)).fetchone()
    if (not row or row["kind"] != "supervisor" or row["status"] != "failed" or row["result_json"] is not None
            or not attempt or attempt["id"] != attempt_id or attempt["attempt_number"] != 1
            or attempt["stage"] != "executor-failed" or not attempt["finished_at"] or not failed
            or db.execute("SELECT 1 FROM candidates WHERE job_id=?", (job_id,)).fetchone()
            or db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?", (job_id, EVENT)).fetchone()):
        raise ValueError("recovery requires the original failed foundation attempt, not a retry")
    state = json.loads(attempt["state_json"])
    reason = row["failure_reason"]
    if (not isinstance(reason, str) or not reason.startswith("executor exited 2; retained /")
            or not reason.endswith("/" + attempt_id) or state.get("reason") != reason
            or json.loads(failed["payload_json"]) != {"worker": attempt["worker"], "attempt_id": attempt_id, "reason": reason}
            or state.get("model") != "gpt-6-astra" or state.get("reasoning_effort") not in {"low", "xhigh"}
            or state.get("profile") != "astra-supervise" or state.get("placement") != "local"):
        raise ValueError("retained failure and model provenance differ")
    return {"job": dict(row), "attempt": dict(attempt), "failure_event": dict(failed)}


def _executor(db, header, repo):
    config = json.loads(lanes._parent(db, header["lane"]["authority"], include_paused=True)["config_json"])
    chain = upgrade.receipt_chain(db, header["lane"]["authority"], config)
    current = config["workflow_commit"]
    if (Path(repo).resolve() != ROOT or upgrade.activation.ROOT != ROOT
            or header["workflow_commit"] not in chain["commits"][:-1]):
        raise ValueError("recovery requires an exact recorded upgrade and clean current validator")
    upgrade.activation._checkout(header["workflow_commit"], current)
    return {"model_workflow_commit": header["workflow_commit"], "validator_workflow_commit": current,
            "upgrade_manifest_sha256": chain["manifest_sha256"]}


def _boundary(db, plan, failure):
    from card_agent_lane_retirement import require_not_retired
    from card_agent_workset_batch import card_capacity, cohort_pending, lane_cohort
    header, snapshot = contract.context(plan)
    lane = header["lane"]
    saved = lanes.require_job_lane(db, plan["job_id"], lane["id"], lane["generation"], lane["authority"], include_paused=True)
    require_not_retired(db, lane["id"], lane["generation"])
    cohort = lane_cohort(db, lane["id"], lane["generation"])
    if (saved["active_epoch_id"] is not None or cohort["status"] == "cohort-exhausted"
            or lanes.live_lane_leases(db, lane["id"]) or cohort_pending(db, lane["id"], lane["generation"])
            or card_capacity(db, lane_id=lane["id"], generation=lane["generation"], exclude_source=header["source_id"])
                < len(json.loads(snapshot["job"]["job_json"])["cards"])):
        raise ValueError("recovery requires a drained unfrozen lane with retained cohort capacity")
    # CLI manifests roundtrip through JSON; SQLite tuples must not change CAS.
    return json.loads(store.canonical_json({"failure": failure, "source": fresh.preparation_boundary(db, plan),
        "pause": {"reason": saved["pause_reason"], "leasing_paused": store.leasing_paused(db)}}))


def plan(database, job_id, attempt_id, artifacts, repo, hashes):
    if not isinstance(hashes, dict) or set(hashes) != set(FILES):
        raise ValueError("independently checked hashes are required for all four original artifacts")
    # Validate identities before resolving any artifact paths.
    if any(not isinstance(value, str) or not re.fullmatch(r"[A-Za-z0-9._-]{1,160}", value) for value in (job_id, attempt_id)):
        raise ValueError("recovery needs exact job and attempt identities")
    with closing(adoption._open(database, readonly=True)) as db:
        db.execute("BEGIN")
        failure = _failure(db, job_id, attempt_id)
        packet = contract.parse_job(json.loads(failure["job"]["job_json"]))
        header, _ = contract.context(packet)
        scope = {"authority": header["lane"]["authority"], "lane_id": header["lane"]["id"], "generation": header["lane"]["generation"]}
        _, checked = fresh.retained_packet(db, job_id, repo, historical=True, include_paused=True, **scope)
        executor = _executor(db, header, repo)
        if checked != packet or failure["attempt"]["base_commit"] != packet["base_ref"]:
            raise ValueError("retained attempt differs from the original source packet")
        data = {name: retained.uploaded(artifacts, attempt_id, name, hashes[name])[1] for name in FILES}
        original = json.loads(data["result.json"])
        state = json.loads(data["state.json"])
        terminal = json.loads(failure["attempt"]["state_json"])
        if state != {key: value for key, value in terminal.items() if key not in {"schema_version", "reason", "stage"}} | {"stage": "editing"}:
            raise ValueError("uploaded model state differs from the retained failed attempt")
        proof = retained.transcript_proof(data["executor.log"], packet, attempt_id, state, original)
        correction = json.loads(data["result-correction.json"])
        if (correction.get("contract") != "card-intake-plan-correction-v1"
                or correction.get("error") != "implementation job needs a bounded typed contract"
                or correction.get("thread_id") != state["usage"]["thread_id"]
                or correction.get("original_timeout_seconds") != state["timeout_seconds"]
                or type(correction.get("remaining_seconds")) not in {int, float}
                or not 0 < correction["remaining_seconds"] < state["timeout_seconds"]
                or correction.get("correction_timeout_seconds") != correction["remaining_seconds"]):
            raise ValueError("original correction does not prove the coordinator contract-bound failure")
        result = contract.preflight(original, packet, repo)
        job = contract.proposal(packet, result) if result["decision"] == "planned" else None
        if (result != original or not job or len(job["contract_spec"]) <= 4000
                or not 1 <= len(original["assignment"]["contract_spec"]) <= 4000):
            raise ValueError("recovery cannot change output or repair an authored overlength contract")
        from card_agent_foundation_authority import normalize
        normalized = {**original, "compatibility": normalize(original["compatibility"])}
        return {"contract": CONTRACT, "database": str(Path(database).resolve()), "repo": str(Path(repo).resolve()),
            "artifacts": str(Path(artifacts).resolve()), "job_id": job_id, "attempt_id": attempt_id,
            "hashes": hashes, "packet_digest": digest(packet), "source_digest": header["source_digest"],
            "boundary": _boundary(db, packet, failure), "executor": executor, "transcript": proof,
            "proposal_digest": digest(job), "original_result_digest": digest(original),
            "normalized_result_digest": digest(normalized)}


def require_retained(db, packet, receipt, checksum):
    """Retain raw output, failure and normalization proof after ordinary admission."""
    rows = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                      (packet["job_id"], EVENT)).fetchall()
    if len(rows) != 1:
        raise ValueError("recovered foundation receipt requires its exact recovery event")
    event = json.loads(rows[0][0])
    manifest = json.loads(fresh.artifact(db, event["manifest_digest"]).read_text())
    header, _ = contract.context(packet)
    if checksum != event["receipt_digest"] or receipt != json.loads(fresh.artifact(db, checksum).read_text()):
        raise ValueError("recovered foundation receipt changed")
    if (manifest["contract"] != CONTRACT or manifest["packet_digest"] != digest(packet)
            or manifest["source_digest"] != header["source_digest"] or manifest["job_id"] != packet["job_id"]
            or event["attempt_id"] != manifest["attempt_id"] or event["new_model_execution"] is not False
            or receipt.get("recovery") != {"contract": CONTRACT, "manifest_digest": event["manifest_digest"], "new_model_execution": False}):
        raise ValueError("recovered foundation source or authority changed")
    saved = manifest["boundary"]["failure"]
    attempt = db.execute("SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number DESC LIMIT 1", (packet["job_id"],)).fetchone()
    failed = db.execute("SELECT * FROM events WHERE id=?", (saved["failure_event"]["id"],)).fetchone()
    row = db.execute("SELECT * FROM jobs WHERE id=?", (packet["job_id"],)).fetchone()
    if (not attempt or dict(attempt) != saved["attempt"] or not failed or dict(failed) != saved["failure_event"]
            or not row or any(row[key] != value for key, value in saved["job"].items()
                if key not in {"status", "result_json", "updated_at"})):
        raise ValueError("recovered foundation failed attempt or counters changed")
    original = json.loads(fresh.artifact(db, manifest["hashes"]["result.json"]).read_text())
    state = json.loads(fresh.artifact(db, manifest["hashes"]["state.json"]).read_text())
    proof = retained.transcript_proof(fresh.artifact(db, manifest["hashes"]["executor.log"]).read_bytes(),
                                     packet, manifest["attempt_id"], state, original)
    fresh.artifact(db, manifest["hashes"]["result-correction.json"])
    from card_agent_foundation_authority import normalize
    normalized = {**original, "compatibility": normalize(original["compatibility"])}
    if (receipt["result"] != original or digest(original) != manifest["original_result_digest"]
            or digest(normalized) != manifest["normalized_result_digest"] or proof != manifest["transcript"]
            or digest(contract.proposal(packet, original)) != manifest["proposal_digest"]):
        raise ValueError("recovered foundation output or derived proposal changed")
    return manifest


def authorized(db, packet, current):
    """Only this recovered receipt may cross its recorded executor upgrade."""
    row = db.execute("SELECT * FROM jobs WHERE id=?", (packet["job_id"],)).fetchone()
    if row is None or row["status"] != "investigated" or not row["result_json"]:
        return False
    receipt, checksum = fresh.checked_receipt(db, row, packet)
    if "recovery" not in receipt:
        return False
    manifest = require_retained(db, packet, receipt, checksum)
    header, _ = contract.context(packet)
    executor = manifest["executor"]
    config = json.loads(lanes._parent(db, header["lane"]["authority"], include_paused=True)["config_json"])
    chain = upgrade.receipt_chain(db, header["lane"]["authority"], config)
    return (executor["model_workflow_commit"] == header["workflow_commit"]
        and executor["validator_workflow_commit"] == current == config["workflow_commit"]
        and executor["upgrade_manifest_sha256"] == chain["manifest_sha256"]
        and header["workflow_commit"] in chain["commits"][:-1])


def apply(database, manifest, output):
    if not isinstance(manifest, dict) or manifest.get("contract") != CONTRACT or manifest.get("database") != str(Path(database).resolve()):
        raise ValueError("recovery manifest belongs to another database or contract")
    checked = plan(database, manifest["job_id"], manifest["attempt_id"], manifest["artifacts"], manifest["repo"], manifest["hashes"])
    if checked != manifest:
        raise ValueError("recovery boundary or original evidence changed")
    failure = manifest["boundary"]["failure"]
    packet = contract.parse_job(json.loads(failure["job"]["job_json"]))
    header, _ = contract.context(packet)
    paths = {name: retained.uploaded(manifest["artifacts"], manifest["attempt_id"], name, manifest["hashes"][name]) for name in FILES}
    elapsed = (datetime.fromisoformat(failure["attempt"]["finished_at"]) - datetime.fromisoformat(failure["attempt"]["started_at"])).total_seconds()
    if elapsed < 0:
        raise ValueError("invalid retained attempt timestamps")
    receipt = {"policy": contract.POLICY, "job_digest": digest(packet), "commit": packet["base_ref"],
        "tree": header["tree_binding"]["target_tree"], "workflow_commit": header["workflow_commit"],
        "execution": lane_receipt(packet["execution_profile"]),
        "wall_seconds": elapsed, "result": json.loads(paths["result.json"][1])}
    # Hash/materialize before beginning any writer transaction. Registration
    # alone may leave an unreferenced immutable artifact if the later CAS fails.
    with closing(adoption._open(database)) as db:
        with db:
            checksum = retained.immutable_json(db, output, "foundation-recovery", manifest)
        for name, (path, _) in paths.items():
            with db:
                if store.register_artifact(db, path, "text/plain" if name.endswith(".log") else "application/json") != manifest["hashes"][name]:
                    raise ValueError("original uploaded artifact changed before recovery")
        receipt["recovery"] = {"contract": CONTRACT, "manifest_digest": checksum, "new_model_execution": False}
        with db:
            receipt_digest = retained.immutable_json(db, output, "foundation-recovered-review", receipt)
    with closing(adoption._open(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        if _boundary(db, packet, _failure(db, packet["job_id"], manifest["attempt_id"])) != manifest["boundary"]:
            raise ValueError("recovery source changed during proposal checks")
        # No Git reads or child processes while the shared writer is held.
        config = json.loads(lanes._parent(db, header["lane"]["authority"], include_paused=True)["config_json"])
        if (config["workflow_commit"] != manifest["executor"]["validator_workflow_commit"]
                or upgrade.receipt_chain(db, header["lane"]["authority"], config)["manifest_sha256"] != manifest["executor"]["upgrade_manifest_sha256"]):
            raise ValueError("recovery validator authority changed")
        event = {"manifest_digest": checksum, "receipt_digest": receipt_digest, "attempt_id": manifest["attempt_id"], "new_model_execution": False}
        store.record_event(db, "job", packet["job_id"], EVENT, event)
        db.execute("UPDATE jobs SET status='investigated',result_json=?,updated_at=? WHERE id=?",
                   (store.canonical_json(receipt), store.now(), packet["job_id"]))
        store.record_event(db, "job", packet["job_id"], "supervisor-finished", {"from": "failed", "to": "investigated",
            "artifact_digest": receipt_digest, "receipt_digest": digest(receipt), "recovery_policy": CONTRACT, "attempt_id": manifest["attempt_id"]})
        return {"status": "recovered", **event}


def main():
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    prepare = commands.add_parser("plan")
    prepare.add_argument("database", type=Path)
    prepare.add_argument("job_id")
    prepare.add_argument("attempt_id")
    for name in ("artifacts", "repo", "hashes", "output"):
        prepare.add_argument("--" + name, required=True, type=Path)
    commit = commands.add_parser("apply")
    commit.add_argument("database", type=Path)
    commit.add_argument("manifest", type=Path)
    commit.add_argument("--output", required=True, type=Path)
    args = parser.parse_args()
    if args.command == "plan":
        value = plan(args.database, args.job_id, args.attempt_id, args.artifacts, args.repo, json.loads(args.hashes.read_text()))
        with args.output.open("x") as stream:
            json.dump(value, stream, indent=2)
        print(json.dumps({"status": "planned", "manifest_digest": digest(value), "new_model_execution": False}))
    else:
        print(json.dumps(apply(args.database, json.loads(args.manifest.read_text()), args.output)))


if __name__ == "__main__":
    main()
