"""Activate a prepared parent with an exact workflow-only executor upgrade.

The executing checkout is the authority, not a caller-supplied repository.
Activation changes no lane baseline, membership, review or budget and provides
no acceptance or publication approval. Main may have advanced independently.
"""

from contextlib import closing
import hashlib
import json
from pathlib import Path
import re
import subprocess

import card_agent_lane_adoption as adoption
import card_agent_lanes as lanes
import card_agent_store as store
from card_agent_paths import ROOT
from card_agent_process import canary_lock

CONTRACT = "card-lane-activation-v1"


def _digest(value):
    return hashlib.sha256(store.canonical_json(value).encode()).hexdigest()


def _git(*args):
    result = subprocess.run(("git", *args), cwd=ROOT, text=True, capture_output=True)
    if result.returncode:
        raise ValueError("cannot verify executor checkout: " + result.stderr.strip())
    return result.stdout


def _checkout(old, new):
    if any(not isinstance(pin, str) or re.fullmatch(r"[0-9a-f]{40}", pin) is None for pin in (old, new)) or old == new:
        raise ValueError("activation requires different exact old and new executor commits")
    if Path(_git("rev-parse", "--show-toplevel").strip()).resolve() != ROOT:
        raise ValueError("invoke activation from its actual executor checkout")
    if _git("rev-parse", "--verify", "HEAD^{commit}").strip() != new:
        raise ValueError("activation checkout HEAD is not the exact new executor commit")
    _git("ls-files", "--error-unmatch", "scripts/card_agent_lane_activation.py", "scripts/card-agent-lane-activate.py")
    if _git("status", "--porcelain=v1", "--untracked-files=all").strip():
        raise ValueError("activation executor checkout is not clean")
    _git("merge-base", "--is-ancestor", old, new)
    paths = _git("diff", "--no-renames", "--name-only", "-z", old, new, "--").rstrip("\0").split("\0")
    if not paths[0] or any(not path.startswith(("scripts/", "design/")) for path in paths):
        raise ValueError("workflow-only activation cannot change engine, cards or source pins")
    return paths


def _prepared(db, parent_id):
    parent = lanes._parent(db, parent_id, include_paused=True)
    if not store.leasing_paused(db) or store.live_lease_count(db):
        raise ValueError("activation requires paused leasing and no live jobs, attempts, validators or refreshes")
    if db.execute("SELECT 1 FROM canary_runs WHERE status='running' AND id<>?", (parent_id,)).fetchone():
        raise ValueError("activation requires exactly the prepared running parent")
    if db.execute("SELECT 1 FROM epoch_builds WHERE status='building'").fetchone() or db.execute(
            "SELECT 1 FROM lane_publications WHERE status='leased'").fetchone():
        raise ValueError("activation cannot infer death of a retained build or publisher")
    if db.execute("SELECT 1 FROM events i WHERE i.event_type='publication-intended' AND NOT EXISTS ("
            "SELECT 1 FROM events c WHERE c.entity_type=i.entity_type AND c.entity_id=i.entity_id "
            "AND c.event_type='publication-completed' AND c.id>i.id)").fetchone():
        raise ValueError("resolve retained publication intent before activation")
    event = db.execute("SELECT payload_json FROM events WHERE entity_type='canary' AND entity_id=? "
                       "AND event_type='lane-adoption-prepared' ORDER BY id DESC LIMIT 1", (parent_id,)).fetchone()
    if not event:
        raise ValueError("activation requires the exact retained adoption preparation receipt")
    receipt = json.loads(event[0])
    manifest = receipt["manifest"]
    if manifest["contract"] != adoption.CONTRACT or _digest(manifest) != receipt["manifest_sha256"]:
        raise ValueError("adoption preparation receipt changed")
    selection = manifest["selection"]
    jobs, epochs = adoption._selection(selection)
    if selection["parent_id"] != parent_id:
        raise ValueError("adoption preparation belongs to another parent")
    legacy = db.execute("SELECT * FROM canary_runs WHERE id=?", (selection["legacy_canary_id"],)).fetchone()
    config = json.loads(parent["config_json"])
    if not legacy or legacy["status"] == "running" or not legacy["finished_at"]:
        raise ValueError("retained legacy parent is not stopped")
    expected_config = {**json.loads(legacy["config_json"]), "independent_lanes": {
        "version": 1, "legacy_parent": legacy["id"], "manifest_sha256": receipt["manifest_sha256"]}}
    if config != expected_config or parent["completed_epochs"] or parent["finished_at"] or any(
            parent[key] != legacy[key] for key in ("initial_base", "current_base", "review_id", "target_epochs")):
        raise ValueError("prepared parent configuration or retained source boundary changed")
    saved = lanes.list_lanes(db)
    if {row["id"] for row in saved} != {item["id"] for item in selection["lanes"]}:
        raise ValueError("activation cannot resume lanes outside the exact prepared parent")
    for item in selection["lanes"]:
        row = lanes.require_lane(db, item["id"], 1, parent_id, include_paused=True)
        if (row["base_commit"] != item["base_commit"] or row["source_digests"] != item["source_digests"]
                or row["active_epoch_id"] != item["epoch_id"] or row["pause_reason"] != item["pause_reason"].strip()
                or row["phase"] != manifest["summary"]["phases"][item["id"]]
                or row["ready_build_id"] is not None or row["ready_proof_json"] is not None):
            raise ValueError("prepared lane baseline, phase, pause or source pins changed")
    actual_jobs = {row["job_id"]: (row["lane_id"], row["role"]) for row in db.execute("SELECT * FROM lane_jobs")}
    actual_epochs = {row["epoch_id"]: row["lane_id"] for row in db.execute("SELECT * FROM lane_epochs")}
    if (actual_jobs != jobs or actual_epochs != {item["epoch_id"]: item["id"] for item in selection["lanes"] if item["epoch_id"]}
            or any(row[0] != 1 for row in db.execute("SELECT generation FROM lane_jobs UNION ALL SELECT generation FROM lane_epochs"))):
        raise ValueError("exact prepared job or epoch membership changed")
    if {row[0] for row in db.execute("SELECT id FROM epochs WHERE status='frozen'")} != epochs:
        raise ValueError("prepared frozen epoch closure changed")
    active = {row["id"] for row in db.execute("SELECT id,status FROM jobs") if row["status"] in adoption.DISPATCHABLE}
    if not active <= jobs.keys():
        raise ValueError("unassigned dispatchable work appeared after preparation")
    from card_agent_draft_queue import candidate_claims
    for key, (lane_id, role) in jobs.items():
        if role == "work":
            row = db.execute("SELECT * FROM jobs WHERE id=?", (key,)).fetchone()
            job = lanes._job_scope(db, lanes.lane(db, lane_id), row)
            candidate_claims(db, job)
            lanes.require_dependencies(db, lane_id, 1, job)
    return parent, config, receipt["manifest_sha256"], saved


def _proof(db, database, parent_id, new_commit, approved_by, reason):
    for key, value in (("approved_by", approved_by), ("reason", reason)):
        if not isinstance(value, str) or not 1 <= len(value.strip()) <= 2000:
            raise ValueError("activation requires bounded explicit " + key)
    _, config, adoption_digest, saved = _prepared(db, parent_id)
    paths = _checkout(config["workflow_commit"], new_commit)
    return {"contract": CONTRACT, "database": str(Path(database).resolve()), "parent_id": parent_id,
            "adoption_manifest_sha256": adoption_digest, "prior_config_sha256": _digest(config),
            "old_commit": config["workflow_commit"], "new_commit": new_commit, "checkout": str(ROOT),
            "changed_paths": paths, "approved_by": approved_by.strip(), "reason": reason.strip(),
            "lanes": [{key: row[key] for key in ("id", "generation", "base_commit", "source_digests", "pause_reason")} for row in saved]}


def plan(database, parent_id, new_commit, approved_by, reason):
    """Read a consistent queue snapshot and prove the actual clean checkout."""
    with closing(adoption._open(database, readonly=True)) as db:
        db.execute("BEGIN")
        proof = _proof(db, database, parent_id, new_commit, approved_by, reason)
        return {**proof, "snapshot_sha256": adoption.snapshot(db)}


def activate(database, manifest):
    """Authorize this executor and lift only the prepared parent's global pause.

    A matching repeat is read-only: it cannot clear a later emergency pause.
    Lane-local pauses are never cleared, and no process is started here.
    """
    required = {"contract", "database", "parent_id", "adoption_manifest_sha256", "prior_config_sha256",
                "old_commit", "new_commit", "checkout", "changed_paths", "approved_by", "reason", "lanes", "snapshot_sha256"}
    if not isinstance(manifest, dict) or set(manifest) != required or manifest["contract"] != CONTRACT:
        raise ValueError("invalid lane activation manifest")
    if manifest["database"] != str(Path(database).resolve()) or manifest["checkout"] != str(ROOT):
        raise ValueError("activation manifest belongs to another database or executor checkout")
    checksum = _digest(manifest)
    with canary_lock(Path(database)), closing(adoption._open(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        parent = lanes._parent(db, manifest["parent_id"], include_paused=True)
        config = json.loads(parent["config_json"])
        previous = db.execute("SELECT payload_json FROM events WHERE entity_type='canary' AND entity_id=? "
            "AND event_type='lane-activation-completed' ORDER BY id DESC LIMIT 1", (manifest["parent_id"],)).fetchone()
        if previous:
            if json.loads(previous[0])["manifest_sha256"] != checksum or config["workflow_commit"] != manifest["new_commit"]:
                raise ValueError("parent already activated with a different executor proof")
            _checkout(manifest["old_commit"], manifest["new_commit"])
            return {"status": "already-activated", "parent_id": parent["id"], "leasing_paused": store.leasing_paused(db)}
        if adoption.snapshot(db) != manifest["snapshot_sha256"]:
            raise ValueError("queue snapshot changed after activation planning")
        proof = _proof(db, database, parent["id"], manifest["new_commit"], manifest["approved_by"], manifest["reason"])
        if proof != {key: value for key, value in manifest.items() if key != "snapshot_sha256"}:
            raise ValueError("activation proof no longer matches the prepared boundary")
        stamp = store.now()
        config["workflow_commit"] = manifest["new_commit"]
        db.execute("UPDATE canary_runs SET config_json=?,updated_at=? WHERE id=?", (store.canonical_json(config), stamp, parent["id"]))
        db.execute("UPDATE queue_control SET leasing_paused=0,reason='',updated_at=? WHERE singleton=1", (stamp,))
        store.record_event(db, "canary", parent["id"], "lane-activation-completed", {
            "manifest_sha256": checksum, "manifest": manifest,
            "publication_authorized": False, "retained_lane_pauses": True})
        return {"status": "activated", "parent_id": parent["id"], "workflow_commit": manifest["new_commit"],
                "leasing_paused": False, "lanes": lanes.list_lanes(db, parent["id"])}
