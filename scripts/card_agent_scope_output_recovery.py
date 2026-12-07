"""Recollect one uploaded scope result after the exact compatibility omission.

This is host normalization of a retained failed execution, not a model retry.
The failed attempt and its counters stay immutable; a separate receipt records
the original output, transcript, failure and deterministic normalization.
"""

from contextlib import closing
import copy
from datetime import datetime
import hashlib
import json
from pathlib import Path
import re
import sqlite3
import stat

import card_agent_store as store
import card_agent_supervisor as supervisor
import card_agent_supervisor_contract as contract
import card_agent_repair_scope_proposal as scope
from card_agent_review import digest
from card_agent_profiles import lane_receipt
from card_agent_semantic_gate import git

VERSION = "card-scope-output-recovery-v1"
EVENT = "scope-output-recovered"
FAILURE = ("review output rejected: supervisor format correction failed after scope amendment cannot "
           "change the approved compatibility decision: scope amendment must retain the original contract verbatim")


def uploaded(artifacts, attempt_id, name, expected):
    if not isinstance(expected, str) or re.fullmatch(r"[0-9a-f]{64}", expected) is None:
        raise ValueError("recollection requires the independently checked original SHA256")
    root = Path(artifacts).resolve()
    path = root / attempt_id / name
    if (not path.is_file() or path.is_symlink() or path.resolve() != path
            or not stat.S_ISREG(path.stat().st_mode) or path.stat().st_size > 64 * 1024 * 1024):
        raise ValueError("recollection requires the immutable uploaded attempt artifact")
    data = path.read_bytes()
    if hashlib.sha256(data).hexdigest() != expected:
        raise ValueError("uploaded artifact differs from the independently checked original")
    return path, data


def transcript_proof(data, plan, attempt_id, state, original):
    text = data.decode("utf-8")
    parts = text.split("\n--------\n", 2)
    if len(parts) != 3 or not parts[0].startswith("OpenAI Codex v"):
        raise ValueError("original executor transcript header is missing")
    entries = [line.split(": ", 1) for line in parts[1].splitlines()]
    if any(len(entry) != 2 for entry in entries) or len(dict(entries)) != len(entries):
        raise ValueError("ambiguous executor transcript metadata")
    meta = dict(entries)
    if (meta.get("model") != "gpt-6-astra" or meta.get("reasoning effort") not in {"low", "xhigh"}
            or meta.get("sandbox") != "read-only" or meta.get("approval") != "never"
            or meta.get("provider") != "openai"
            or not meta.get("workdir", "").endswith(f"/{attempt_id}/review/source")
            or not isinstance(state.get("usage", {}).get("thread_id"), str)
            or re.fullmatch(r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}", meta.get("session id", "")) is None
            or meta["session id"] != state["usage"]["thread_id"]):
        raise ValueError("executor transcript differs from the retained attempt/model/session")
    decoder = json.JSONDecoder()
    if "\nTASK\n" not in parts[2] or "\ncodex\n" not in parts[2]:
        raise ValueError("executor transcript has no exact task or terminal output")
    task, _ = decoder.raw_decode(parts[2].split("\nTASK\n", 1)[1].lstrip())
    if {k: v for k, v in task.items() if k != "evidence"} != {k: v for k, v in plan.items() if k != "evidence"}:
        raise ValueError("executor transcript belongs to another retained task")
    expected = [{"label": item["label"], "sha256": item["sha256"],
                 "path": str(Path(meta["workdir"]).parent / "evidence" / f"{i}.txt")}
                for i, item in enumerate(plan["evidence"])]
    from card_agent_review_evidence import decode_attachment
    for i, item in enumerate(plan["evidence"]):
        decoded = decode_attachment(item)
        if decoded:
            name, content = decoded
            expected[i]["attachment"] = {
                "path": str(Path(meta["workdir"]).parent / "evidence" / f"{i}-{name}"),
                "sha256": hashlib.sha256(content).hexdigest(), "size_bytes": len(content)}
    if task.get("evidence") != expected:
        raise ValueError("executor transcript differs from the immutable task evidence")
    tail = parts[2].rsplit("\ncodex\n", 1)[1].lstrip()
    result, end = decoder.raw_decode(tail)
    rest = tail[end:].strip()
    tokens = re.match(r"tokens used\n([0-9][0-9,]*)\n", rest)
    if result != original or not tokens or json.loads(rest[tokens.end():]) != original:
        raise ValueError("uploaded result is not the original terminal model output")
    return {"session_id": meta["session id"], "model": meta["model"],
            "reasoning_effort": meta["reasoning effort"], "sandbox": meta["sandbox"],
            "terminal_output_matches": True, "task_and_evidence_match": True}


def immutable_json(db, directory, label, value):
    path = Path(directory).resolve() / f"{label}-{digest(value)}.json"
    content = store.canonical_json(value)
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists() and path.read_text() != content:
        raise ValueError("immutable recollection artifact changed")
    if not path.exists():
        with path.open("x") as stream:
            stream.write(content)
    return store.register_artifact(db, path, "application/json")


def recover(database, job_id, attempt_id, artifacts, output, repo, *, result_sha256, executor_log_sha256,
            check_only=False):
    if not all(isinstance(value, str) and re.fullmatch(r"[A-Za-z0-9._-]{1,160}", value)
               for value in (job_id, attempt_id)):
        raise ValueError("recollection requires exact job and attempt identities")
    db = sqlite3.connect(Path(database).resolve().as_uri() + "?mode=ro", uri=True) if check_only else store.connect(database)
    db.row_factory = sqlite3.Row
    with closing(db), db:
        if check_only:
            db.execute("PRAGMA query_only=ON")
        db.execute("BEGIN" if check_only else "BEGIN IMMEDIATE")
        store.require_lease_authority(db, None)
        if (not store.leasing_paused(db) or store.live_lease_count(db)
                or db.execute("SELECT 1 FROM canary_runs WHERE status='running'").fetchone()):
            raise ValueError("scope recollection requires a paused, quiescent queue")
        if db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                      (job_id, EVENT)).fetchone():
            raise ValueError("scope output recollection already consumed")
        row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
        attempt = db.execute("SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number DESC LIMIT 1",
                             (job_id,)).fetchone()
        failed = db.execute("SELECT * FROM events WHERE entity_type='job' AND entity_id=? "
                            "AND event_type='job-failed' ORDER BY id DESC LIMIT 1", (job_id,)).fetchone()
        if (not row or row["kind"] != "supervisor" or row["status"] != "failed" or row["result_json"] is not None
                or row["failure_reason"] != FAILURE or not attempt or attempt["id"] != attempt_id
                or attempt["stage"] != "executor-failed" or attempt["attempt_number"] != 1
                or not attempt["finished_at"] or not failed
                or db.execute("SELECT 1 FROM candidates WHERE job_id=?", (job_id,)).fetchone()):
            raise ValueError("recollection requires the exact original failed scope attempt")
        failure = json.loads(failed["payload_json"])
        state = json.loads(attempt["state_json"])
        if (failure != {"worker": attempt["worker"], "attempt_id": attempt_id, "reason": FAILURE}
                or state.get("reason") != FAILURE or state.get("model") != "gpt-6-astra"
                or state.get("reasoning_effort") not in {"low", "xhigh"} or state.get("profile") != "astra-supervise"
                or state.get("placement") != "local"):
            raise ValueError("retained failure or Astra execution provenance differs")
        plan = contract.parse_job(json.loads(row["job_json"]))
        header, _ = contract.context(plan)
        if "scope_amendment" not in header or attempt["base_commit"] != plan["base_ref"]:
            raise ValueError("recollection is limited to the exact scope amendment tree")
        current, _ = scope.packet(db, header["epoch_id"])
        event = scope.repair.event(db, header["epoch_id"], scope.EVENT)
        if (plan != current or not event or json.loads(event["payload_json"])["job_id"] != job_id
                or json.loads(event["payload_json"])["job_digest"] != digest(plan)):
            raise ValueError("scope proposal input or original admission changed")
        result_path, data = uploaded(artifacts, attempt_id, "result.json", result_sha256)
        log_path, log = uploaded(artifacts, attempt_id, "executor.log", executor_log_sha256)
        original = json.loads(data)
        if not isinstance(original, dict) or "compatibility" in original or original.get("decision") != "repair":
            raise ValueError("recollection only fills an omitted compatibility decision")
        proof = transcript_proof(log, plan, attempt_id, state, original)
        normalized = contract.parse_result(copy.deepcopy(original), plan)
        expected = {**original, "compatibility": header["scope_amendment"]["compatibility"]}
        if normalized != expected:
            raise ValueError("recollection cannot change any original model assignment")
        manifest = contract.manifest(plan, normalized, repo, authority=header["authority"])
        tree = git(repo, "rev-parse", plan["base_ref"] + "^{tree}")
        elapsed = (datetime.fromisoformat(attempt["finished_at"]) - datetime.fromisoformat(attempt["started_at"])).total_seconds()
        if elapsed < 0:
            raise ValueError("retained attempt timestamps are invalid")
        if check_only:
            return {"status": "checked", "job_id": job_id, "attempt_id": attempt_id,
                    "original_result_digest": result_sha256, "executor_log_digest": executor_log_sha256,
                    "normalized_result_digest": digest(normalized), "new_model_execution": False, **proof}
        failure_digest = immutable_json(db, output, "scope-original-failure", {
            "contract": VERSION, "kind": "retained-database-failure-snapshot", "job": dict(row),
            "attempt": dict(attempt), "failure_event": dict(failed)})
        for path, expected_hash in ((result_path, result_sha256), (log_path, executor_log_sha256)):
            if store.register_artifact(db, path, "application/json" if path == result_path else "text/plain") != expected_hash:
                raise ValueError("uploaded artifact changed during recollection")
        provenance = {"contract": VERSION, "job_id": job_id, "attempt_id": attempt_id,
            "job_digest": digest(plan), "original_result_digest": result_sha256,
            "executor_log_digest": executor_log_sha256, "failure_snapshot_digest": failure_digest,
            "failure_event_id": failed["id"], "normalized_result_digest": digest(normalized),
            "normalization": "copy omitted compatibility from immutable admitted decision only",
            "new_model_execution": False, "artifact_registration": "registered now from original immutable uploads",
            "independent_digest_check": "caller supplied matching original Mac artifact SHA256 values", **proof}
        provenance_digest = immutable_json(db, output, "scope-recollection", provenance)
        receipt = {"policy": contract.POLICY, "job_digest": digest(plan), "commit": plan["base_ref"],
            "tree": tree, "execution": lane_receipt(plan["execution_profile"]),
            "wall_seconds": elapsed, "wall_seconds_basis": "retained attempt including rejected correction",
            "result": normalized, "recovery": {"policy": VERSION, "provenance_digest": provenance_digest,
                                               "original_attempt_id": attempt_id, "new_model_execution": False}}
        receipt_digest = immutable_json(db, output, "scope-recovered-review", receipt)
        store.record_event(db, "job", job_id, EVENT, {**provenance, "provenance_digest": provenance_digest,
            "receipt_digest": receipt_digest, "prior_status": row["status"], "new_status": "investigated"})
        db.execute("UPDATE jobs SET status='investigated',result_json=?,updated_at=? WHERE id=?",
                   (store.canonical_json(receipt), store.now(), job_id))
        store.record_event(db, "job", job_id, "supervisor-finished", {"from": "failed", "to": "investigated",
            "receipt_digest": digest(receipt), "artifact_digest": receipt_digest,
            "recovery_policy": VERSION, "attempt_id": attempt_id, "provenance_digest": provenance_digest})
        checked, _ = supervisor.authorized_manifest(db, job_id, repo)
        if checked != manifest:
            raise ValueError("recovered receipt does not authorize the exact original assignment")
        return {"status": "recovered", "job_id": job_id, "attempt_id": attempt_id,
                "receipt_digest": receipt_digest, "provenance_digest": provenance_digest}


def main():
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("job_id")
    parser.add_argument("attempt_id")
    parser.add_argument("--artifacts", type=Path, required=True)
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--result-sha256", required=True)
    parser.add_argument("--executor-log-sha256", required=True)
    parser.add_argument("--check", action="store_true", help="Validate with a read-only database; create no artifacts or events")
    args = parser.parse_args()
    print(json.dumps(recover(args.database, args.job_id, args.attempt_id, args.artifacts, args.output, args.repo,
                            result_sha256=args.result_sha256, executor_log_sha256=args.executor_log_sha256,
                            check_only=args.check)))


if __name__ == "__main__":
    main()
