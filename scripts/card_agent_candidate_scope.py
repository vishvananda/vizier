"""One explicit test-only scope addition to a failed candidate continuation."""

import copy
import hashlib
import json
from pathlib import Path
import re

import card_agent_contract as contract
import card_agent_store as store
from card_agent_draft import read_bounded, relative_path
from card_agent_epoch_checkpoint import artifact
from card_agent_review import digest

CONTRACT = "card-candidate-test-scope-v1"
EVENT = "candidate-test-scope-amended"
NATIVE = {"compiler_tests", "roundtrip_tests", "runtime_tests"}


def amended_job(document, original, candidate, validation_id):
    if not isinstance(document, dict) or set(document) != {
        "contract", "job_id", "job_sha256", "candidate_id", "candidate_commit",
        "candidate_bundle_sha256", "validation_id", "approved_by", "reason",
        "added_paths", "added_evidence",
    } or document["contract"] != CONTRACT:
        raise ValueError("invalid candidate test-scope amendment")
    expected = {"job_id": original["job_id"], "job_sha256": digest(original),
                "candidate_id": candidate["id"], "candidate_commit": candidate["commit_hash"],
                "candidate_bundle_sha256": candidate["bundle_digest"], "validation_id": validation_id}
    if any(document[key] != value for key, value in expected.items()):
        raise ValueError("scope amendment differs from exact failed job/candidate/validation")
    for key, limit in (("approved_by", 200), ("reason", 2000)):
        contract.bounded_text(document[key], key, limit)
        if not document[key].strip():
            raise ValueError("scope amendment requires an explicit owner and reason")
    paths = document["added_paths"]
    if not isinstance(paths, list) or not 1 <= len(paths) <= 4:
        raise ValueError("scope amendment requires 1–4 existing Rust test-owner paths")
    for path in paths:
        relative_path(path)
        if not re.fullmatch(r"crates/[a-z0-9-]+/src/(?:[^/]+/)*(?:[^/]+_tests\.rs|tests\.rs|tests/[^/]+\.rs)", path):
            raise ValueError("scope amendment may add only Rust test-owner paths")
    if len(set(paths)) != len(paths) or set(paths) & set(original["path_grant"]["exact"]):
        raise ValueError("scope amendment requires distinct newly granted paths")
    evidence = document["added_evidence"]
    if not isinstance(evidence, dict) or set(evidence) != NATIVE:
        raise ValueError("scope amendment may add only native test evidence")
    for key, values in evidence.items():
        contract.validate_strings(values, key, maximum=16)
    if not 1 <= sum(map(len, evidence.values())) <= 16:
        raise ValueError("scope amendment requires 1–16 added exact tests")
    packages = {path.split('/')[1] for path in paths}
    from card_agent_rust_test import parse
    if {parse(value).package for values in evidence.values() for value in values} != packages:
        raise ValueError("every added test-owner package requires exact evidence")
    result = copy.deepcopy(original)
    for key in ("exact", "required"):
        result["path_grant"][key] = sorted(set(result["path_grant"][key]) | set(paths))
    result["path_grant"]["max_changed_files"] += len(paths)
    for key, values in evidence.items():
        result["evidence"][key] = sorted(set(result["evidence"][key]) | set(values))
    contract.parse_job(result)
    return result


def prepare(db, path, state, repo):
    from card_agent_provenance import git
    original = json.loads(state["prior_job"]["job_json"])
    if db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                  (original["job_id"], EVENT)).fetchone():
        raise ValueError("candidate test-scope amendment already spent")
    if db.execute("SELECT 1 FROM epoch_builds WHERE status IN ('building','ready')").fetchone():
        raise ValueError("scope amendment requires no active epoch build")
    path = Path(path).absolute()
    data = read_bounded(path, 64 * 1024)
    document = json.loads(data)
    job = amended_job(document, original, state["candidate"], state["validation"]["id"])
    epoch = db.execute("SELECT COALESCE(MAX(epoch_number),0) FROM epochs").fetchone()[0]
    ownership = []
    for relative in document["added_paths"]:
        for commit in (original["base_ref"], state["candidate"]["commit_hash"]):
            entry = git(repo, *("ls-tree", commit, "--", relative)).split()
            if len(entry) != 4 or entry[0] != "100644" or entry[1] != "blob" or entry[3] != relative:
                raise ValueError("scope amendment requires an existing regular test file at base and candidate")
        key = "path:" + relative
        claim = db.execute("SELECT * FROM claims WHERE claim_key=?", (key,)).fetchone()
        reservation = db.execute("SELECT * FROM owner_reservations WHERE claim_key=? "
                                 "AND (expires_epoch IS NULL OR expires_epoch>=?)", (key, epoch)).fetchone()
        if ((claim and (claim["job_id"] != original["job_id"] or claim["claim_kind"] != "path"))
                or (reservation and reservation["owner"] != original["job_id"])):
            raise ValueError("scope amendment conflicts with current test ownership/reservation")
        ownership.append({"path": relative, "claim": dict(claim) if claim else None,
                          "reservation": dict(reservation) if reservation else None})
    # An immutable epoch manifest is never rewritten. Retain its exact binding
    # so completion can verify this additional owner decision separately.
    from card_agent_epoch_repair import pending, read_manifest, reviewed_failure
    from card_agent_repair_approval import require_retained
    boundary = None
    for row in db.execute("SELECT id FROM epochs WHERE status='frozen'"):
        event = pending(db, row["id"])
        if event is None:
            continue
        payload = json.loads(event["payload_json"])
        manifest = read_manifest(artifact(db, payload["manifest_digest"]))
        matches = [item for item in manifest["replacements"] if item["job"]["job_id"] == original["job_id"]]
        if matches:
            if boundary is not None or matches[0]["job"] != original:
                raise ValueError("scope amendment differs from the pending repair assignment")
            require_retained(db, manifest, payload)
            reviewed_failure(db, manifest)
            boundary = {"epoch_id": row["id"], "manifest_digest": payload["manifest_digest"]}
    return {"path": str(path), "sha256": hashlib.sha256(data).hexdigest(), "document": document,
            "prior_job": original, "job": job, "ownership": ownership, "epoch_repair": boundary}


def apply(db, scope):
    if store.register_artifact(db, Path(scope["path"]), "application/json") != scope["sha256"]:
        raise ValueError("scope amendment artifact changed during registration")
    job = scope["job"]
    db.execute("UPDATE jobs SET job_json=? WHERE id=?", (store.canonical_json(job), job["job_id"]))
    for path in scope["document"]["added_paths"]:
        db.execute("INSERT OR IGNORE INTO claims(claim_key,job_id,claim_kind) VALUES(?,?,'path')",
                   ("path:" + path, job["job_id"]))
    store.record_job_metadata(db, job)
    store.record_event(db, "job", job["job_id"], EVENT, scope)


def require_receipt(db, scope):
    data = read_bounded(artifact(db, scope["sha256"]), 64 * 1024)
    if json.loads(data) != scope["document"]:
        raise ValueError("retained scope amendment artifact differs")
    row = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                     (scope["job"]["job_id"], EVENT)).fetchone()
    if row is None or json.loads(row[0]) != scope:
        raise ValueError("retained scope amendment event differs")


def require_repair_assignment(db, original, current, epoch_id, manifest_digest):
    if original == current:
        return
    row = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? AND event_type=?",
                     (original["job_id"], EVENT)).fetchone()
    scope = json.loads(row[0]) if row else None
    if (not scope or scope["prior_job"] != original or scope["job"] != current
            or scope["epoch_repair"] != {"epoch_id": epoch_id, "manifest_digest": manifest_digest}):
        raise ValueError("repair job changed after admission without its exact test-scope amendment")
    require_receipt(db, scope)
    approval = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? "
                          "AND event_type='candidate-retry-authorized' AND json_extract(payload_json,'$.scope_amendment.sha256')=?",
                          (original["job_id"], scope["sha256"])).fetchone()
    if approval is None or json.loads(approval[0]).get("scope_amendment") != scope:
        raise ValueError("repair scope has no exact candidate retry authorization")
