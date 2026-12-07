"""Upgrade an activated lane parent's executor while retaining its paused state."""

from contextlib import closing
import json
from pathlib import Path
import re

import card_agent_lane_activation as activation
import card_agent_lane_adoption as adoption
import card_agent_lanes as lanes
import card_agent_store as store
from card_agent_paths import ROOT
from card_agent_process import canary_lock

CONTRACT = "card-lane-workflow-upgrade-v1"
EVENT = "lane-workflow-upgraded"


def _receipt(row, contract):
    if row is None:
        raise ValueError("lane upgrade requires retained adoption and activation receipts")
    value = json.loads(row["payload_json"])
    manifest = value["manifest"]
    if manifest["contract"] != contract or activation._digest(manifest) != value["manifest_sha256"]:
        raise ValueError("lane workflow authority receipt changed")
    return value


def _pending_retry(db, old):
    """Never strand an unissued next attempt on its exact old executor pin."""
    for row in db.execute("SELECT id FROM jobs WHERE status IN ('queued','blocked-base') ORDER BY id"):
        event = db.execute("SELECT * FROM events WHERE entity_type='job' AND entity_id=? "
            "AND event_type IN ('candidate-retry-authorized','terminal-retry-authorized') ORDER BY id DESC LIMIT 1",
            (row["id"],)).fetchone()
        if event is None or event["event_type"] != "candidate-retry-authorized":
            continue
        value = json.loads(event["payload_json"])
        if value["executor_commit"] != old:
            continue
        expected = value.get("next_attempt_number", value["parent_attempt"]["attempt_number"] + 1)
        latest = db.execute("SELECT COALESCE(MAX(attempt_number),0) FROM attempts WHERE job_id=?", (row["id"],)).fetchone()[0]
        issued = db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? "
            "AND event_type='draft-continuation-issued' AND json_extract(payload_json,'$.authorization.event_id')=?",
            (row["id"], event["id"])).fetchone()
        if type(expected) is not int or expected > latest and not issued:
            raise ValueError("finish the unused candidate retry on its pinned executor before upgrade: " + row["id"])


def receipt_chain(db, parent_id, config):
    """Read exact executor authority without imposing a new global drain."""
    adopted = _receipt(db.execute("SELECT * FROM events WHERE entity_type='canary' AND entity_id=? "
        "AND event_type='lane-adoption-prepared' ORDER BY id DESC LIMIT 1", (parent_id,)).fetchone(), adoption.CONTRACT)
    activated = _receipt(db.execute("SELECT * FROM events WHERE entity_type='canary' AND entity_id=? "
        "AND event_type='lane-activation-completed' ORDER BY id DESC LIMIT 1", (parent_id,)).fetchone(), activation.CONTRACT)
    marker = config.get("independent_lanes", {})
    initial = activated["manifest"]
    if (adopted["manifest"]["selection"]["parent_id"] != parent_id or initial["parent_id"] != parent_id
            or marker.get("manifest_sha256") != adopted["manifest_sha256"]
            or initial["adoption_manifest_sha256"] != adopted["manifest_sha256"]
            or activation._digest({**config, "workflow_commit": initial["old_commit"]}) != initial["prior_config_sha256"]):
        raise ValueError("current parent configuration differs from its exact activation authority")
    pin = initial["new_commit"]
    previous = activated["manifest_sha256"]
    commits = [pin]
    for event in db.execute("SELECT * FROM events WHERE entity_type='canary' AND entity_id=? "
                            "AND event_type=? ORDER BY id", (parent_id, EVENT)):
        receipt = _receipt(event, CONTRACT)
        manifest = receipt["manifest"]
        if (manifest["parent_id"] != parent_id or manifest["old_commit"] != pin
                or manifest["previous_manifest_sha256"] != previous
                or activation._digest({**config, "workflow_commit": pin}) != manifest["prior_config_sha256"]):
            raise ValueError("lane executor upgrade receipt chain changed")
        pin, previous = manifest["new_commit"], receipt["manifest_sha256"]
        commits.append(pin)
    if config["workflow_commit"] != pin:
        raise ValueError("current lane executor lacks its exact recorded authority")
    return {"commits": commits, "manifest_sha256": previous}


def _state(db, parent_id):
    parent = lanes._parent(db, parent_id, include_paused=True)
    if not store.leasing_paused(db) or store.live_lease_count(db):
        raise ValueError("lane upgrade requires globally paused leasing and no live executions")
    if db.execute("SELECT 1 FROM canary_runs WHERE status='running' AND id<>?", (parent_id,)).fetchone():
        raise ValueError("lane upgrade requires exactly the current parent authority")
    if db.execute("SELECT 1 FROM epoch_builds WHERE status='building'").fetchone() or db.execute(
            "SELECT 1 FROM lane_publications WHERE status='leased'").fetchone():
        raise ValueError("lane upgrade cannot infer death of a retained build or publisher")
    if db.execute("SELECT 1 FROM events i WHERE i.event_type='publication-intended' AND NOT EXISTS ("
            "SELECT 1 FROM events c WHERE c.entity_type=i.entity_type AND c.entity_id=i.entity_id "
            "AND c.event_type='publication-completed' AND c.id>i.id)").fetchone():
        raise ValueError("resolve retained publication intent before lane upgrade")
    config = json.loads(parent["config_json"])
    chain = receipt_chain(db, parent_id, config)
    saved = lanes.list_lanes(db)
    if not saved or any(row["authority"] != parent_id for row in saved):
        raise ValueError("lane membership belongs to another parent authority")
    _pending_retry(db, config["workflow_commit"])
    return parent, config, chain["manifest_sha256"]


def _proof(db, database, parent_id, new_commit, upgrade_id, approved_by, reason):
    if not isinstance(upgrade_id, str) or not re.fullmatch(r"[A-Za-z0-9._:-]{1,100}", upgrade_id):
        raise ValueError("lane upgrade requires a bounded explicit upgrade identifier")
    for key, value in (("approved_by", approved_by), ("reason", reason)):
        if not isinstance(value, str) or not 1 <= len(value.strip()) <= 2000:
            raise ValueError("lane upgrade requires bounded explicit " + key)
    _, config, previous = _state(db, parent_id)
    if ROOT != activation.ROOT:
        raise ValueError("invoke the upgrade helper from its actual activation checkout")
    paths = activation._checkout(config["workflow_commit"], new_commit)
    activation._git("ls-files", "--error-unmatch", "scripts/card_agent_lane_upgrade.py", "scripts/card-agent-lane-upgrade.py")
    return {"contract": CONTRACT, "upgrade_id": upgrade_id, "parent_id": parent_id,
        "database": str(Path(database).resolve()), "checkout": str(ROOT), "old_commit": config["workflow_commit"],
        "new_commit": new_commit, "changed_paths": paths, "previous_manifest_sha256": previous,
        "prior_config_sha256": activation._digest(config), "approved_by": approved_by.strip(), "reason": reason.strip()}


def plan(database, parent_id, new_commit, upgrade_id, approved_by, reason):
    with closing(adoption._open(database, readonly=True)) as db:
        db.execute("BEGIN")
        proof = _proof(db, database, parent_id, new_commit, upgrade_id, approved_by, reason)
        return {**proof, "snapshot_sha256": adoption.snapshot(db)}


def apply(database, manifest):
    """CAS one workflow-only upgrade; leave global and lane-local pauses alone."""
    keys = {"contract", "upgrade_id", "parent_id", "database", "checkout", "old_commit", "new_commit",
            "changed_paths", "previous_manifest_sha256", "prior_config_sha256", "approved_by", "reason", "snapshot_sha256"}
    if not isinstance(manifest, dict) or set(manifest) != keys or manifest["contract"] != CONTRACT:
        raise ValueError("invalid lane workflow upgrade manifest")
    if manifest["database"] != str(Path(database).resolve()) or manifest["checkout"] != str(ROOT):
        raise ValueError("lane upgrade belongs to another database or actual checkout")
    checksum = activation._digest(manifest)
    with canary_lock(Path(database)), closing(adoption._open(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        previous = db.execute("SELECT * FROM events WHERE entity_type='canary' AND entity_id=? AND event_type=? "
            "AND json_extract(payload_json,'$.manifest.upgrade_id')=? ORDER BY id DESC LIMIT 1",
            (manifest["parent_id"], EVENT, manifest["upgrade_id"])).fetchone()
        if previous:
            if _receipt(previous, CONTRACT)["manifest_sha256"] != checksum:
                raise ValueError("upgrade identifier already records a different manifest")
            _state(db, manifest["parent_id"])
            activation._checkout(manifest["old_commit"], manifest["new_commit"])
            return {"status": "already-upgraded", "parent_id": manifest["parent_id"], "leasing_paused": True}
        if adoption.snapshot(db) != manifest["snapshot_sha256"]:
            raise ValueError("queue snapshot changed after lane upgrade planning")
        proof = _proof(db, database, manifest["parent_id"], manifest["new_commit"], manifest["upgrade_id"],
                       manifest["approved_by"], manifest["reason"])
        if proof != {key: value for key, value in manifest.items() if key != "snapshot_sha256"}:
            raise ValueError("lane upgrade proof differs from its retained authority")
        parent = db.execute("SELECT config_json FROM canary_runs WHERE id=?", (manifest["parent_id"],)).fetchone()
        config = {**json.loads(parent[0]), "workflow_commit": manifest["new_commit"]}
        db.execute("UPDATE canary_runs SET config_json=?,updated_at=? WHERE id=?",
                   (store.canonical_json(config), store.now(), manifest["parent_id"]))
        store.record_event(db, "canary", manifest["parent_id"], EVENT,
            {"manifest_sha256": checksum, "manifest": manifest, "leasing_remains_paused": True, "publication_authorized": False})
        return {"status": "upgraded", "parent_id": manifest["parent_id"], "workflow_commit": manifest["new_commit"],
                "leasing_paused": True}
