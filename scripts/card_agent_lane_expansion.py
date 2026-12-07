"""Authorize exactly one third-lane bootstrap, not another parent or allowance.

Generation zero in the manifest is prospective only: no such lane row exists.
The transaction creates generation one and charges it before inserting work.
Existing lanes, policies, attempts and publication identities are never adopted.
"""

from contextlib import closing
import json
from pathlib import Path
import re

from card_agent_lane_admission import SETTLED as settled, PACKET as packets
import card_agent_lane_upgrade as upgrade
sources, lanes, store, continuation = packets.sources, packets.lanes, packets.store, packets.continuation
from card_agent_publish import git, require_completed_receipt
from card_agent_workset_batch import card_capacity
from card_agent_paths import ROOT

CONTRACT = "card-lane-expansion-bootstrap-v1"
EVENT = "lane-expansion-bootstrapped"


def workflow(db, parent, *, check_checkout=True):
    config = json.loads(parent["config_json"])
    chain = upgrade.receipt_chain(db, parent["id"], config)
    if check_checkout and (git(ROOT, "rev-parse", "HEAD") != config["workflow_commit"]
            or git(ROOT, "status", "--porcelain")):
        raise ValueError("lane expansion requires its clean exact executing workflow checkout")
    return {"commit": config["workflow_commit"], "authority_sha256": chain["manifest_sha256"], "checkout": str(ROOT)}


def boundary(db, lane_id, authority):
    parent = lanes._parent(db, authority)
    if not isinstance(lane_id, str) or not re.fullmatch(r"[A-Za-z0-9._:-]{1,100}", lane_id):
        raise ValueError("invalid new lane identifier")
    peers = [{"id": r["id"], "authority": r["authority"]} for r in lanes.list_lanes(db)]
    policy = db.execute("SELECT * FROM pipeline_lane_policy WHERE authority=?", (authority,)).fetchone()
    if (not policy or policy["lane_limit"] != 2 or len(peers) != 2
            or any(r["authority"] != authority or r["id"] == lane_id for r in peers)
            or db.execute("SELECT 1 FROM events WHERE entity_type='lane' AND entity_id=?", (lane_id,)).fetchone()):
        raise ValueError("lane expansion requires exactly two existing lanes and a new identity")
    config = json.loads(parent["config_json"])
    if (parent["target_epochs"] != 24 or config.get("workers") != 6 or config.get("validators") != 2
            or config.get("max_cards") != 12):
        raise ValueError("lane expansion requires the unchanged 24-cohort, six-worker, two-validator bounds")
    remaining = continuation.budget(db, authority)
    if remaining["budget_event_id"] is None:
        raise ValueError("lane expansion requires the already retained parent cohort allowance")
    if not remaining["remaining_epochs"]:
        raise packets.Held("parent-budget", "parent cohort allowance is exhausted")
    lanes._accepted_base(db, parent, parent["current_base"])
    published = sources._rows(db, "SELECT p.*,b.epoch_id,b.delivery_commit FROM lane_publications p "
        "JOIN epoch_builds b ON b.id=p.build_id WHERE p.status='published' AND b.delivery_commit=? ORDER BY p.token",
        (parent["current_base"],))
    return {"lane": {"id": lane_id, "authority": authority, "generation": 0, "source_digests": {}},
        "parent": {key: parent[key] for key in ("id", "initial_base", "current_base", "config_json", "target_epochs")},
        "peers": peers, "lane_policy": dict(policy), "planner_policy": sources._rows(db, "SELECT * FROM planner_policy"),
        "budget_event_id": remaining["budget_event_id"], "base_publications": published}


def plan(database, repo, snapshot, *, lane_id, authority, approval, catalog_id, donor_lane):
    packets._approval(approval)
    if approval["max_cards"] > 8:
        raise ValueError("third-lane bootstrap permits at most eight explicitly approved cards")
    with closing(sources.adoption._open(database, readonly=True)) as db:
        db.execute("BEGIN")
        checked = boundary(db, lane_id, authority)
        executor = workflow(db, checked["parent"])
        approved = settled.source_authority(db, database, checked, catalog_id, donor_lane, approval["sets"])
        catalog_proof = settled.catalog.accepted_proof(database, catalog_id, repo)
        if (catalog_proof["delivery_commit"] != approved["published"]["delivery_commit"]
                or catalog_proof["acceptance_digest"] != approved["published"]["acceptance_digest"]):
            raise ValueError("bootstrap catalog lost its exact accepted publication")
        base = checked["parent"]["current_base"]
        if checked["base_publications"]:
            if len(checked["base_publications"]) != 1:
                raise ValueError("bootstrap has ambiguous accepted publication")
            prior = checked["base_publications"][0]
            require_completed_receipt(db, Path(database), prior["epoch_id"], base, prior["receipt_digest"], repo)
        elif base != approved["published"]["delivery_commit"]:
            raise ValueError("bootstrap baseline lacks its actual completed publication")
        selected = packets.select_packets(db, repo, snapshot, base, approval, min(approval["max_cards"], card_capacity(db)))
        if any(pin != selected["inputs"]["source_digest"] for pin in approved["source_digests"].values()):
            raise ValueError("bootstrap snapshot differs from approved inventory")
        return {"contract": CONTRACT, "database": str(Path(database).resolve()), "repo": str(Path(repo).resolve()),
            "snapshot": str(Path(snapshot).resolve()), "approval": approval, "boundary": checked, "workflow": executor,
            "lane_limit": {"from": 2, "to": 3}, "source_authority": approved,
            "publication": {"scope": "bootstrap-base-only", "catalog": catalog_proof,
                            "card_receipts": checked["base_publications"]}, **selected}


def reservation(manifest):
    checked = manifest["boundary"]
    return {"authority": checked["parent"]["id"], "lane_id": checked["lane"]["id"], "generation": 1,
        "previous_generation": 0, "base_commit": checked["parent"]["current_base"],
        "source_digests": manifest["source_authority"]["source_digests"], "budget_event_id": checked["budget_event_id"],
        "expansion_contract": CONTRACT, "expansion_sha256": sources.digest(manifest),
        "discovered_sources": [job["job_id"] for job in manifest["inputs"]["jobs"]]}


def require_receipt(db, database, row):
    value = json.loads(row["payload_json"])
    manifest = value["manifest"]
    checked = manifest["boundary"]
    ids = [job["job_id"] for job in manifest["inputs"]["jobs"]]
    if (row["event_type"] != EVENT or row["entity_type"] != "lane" or row["entity_id"] != checked["lane"]["id"]
            or manifest["contract"] != CONTRACT or manifest["database"] != str(Path(database).resolve())
            or manifest["lane_limit"] != {"from": 2, "to": 3} or sources.digest(manifest) != value["manifest_sha256"]
            or value != {"manifest": manifest, "manifest_sha256": sources.digest(manifest), "generation": 1,
                         "card_count": sum(len(j["cards"]) for j in manifest["inputs"]["jobs"]), "job_ids": ids,
                         "publication_credit": False, "retry_authorized": False}):
        raise ValueError("third-lane bootstrap receipt changed")
    lane = lanes.lane(db, row["entity_id"])
    policy = db.execute("SELECT lane_limit FROM pipeline_lane_policy WHERE authority=?", (lane["authority"],)).fetchone()
    if not policy or policy[0] != 3 or lane["authority"] != checked["parent"]["id"]:
        raise ValueError("third-lane bootstrap lost its parent limit authority")
    retained = sources._rows(db, "SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
        "AND event_type=? AND json_extract(payload_json,'$.generation')=1", (lane["id"], continuation.RESERVED))
    if len(retained) != 1 or json.loads(retained[0]["payload_json"]) != reservation(manifest):
        raise ValueError("third-lane bootstrap lost its original cohort charge")
    approved = manifest["source_authority"]
    current = settled.source_authority(db, database, checked, approved["catalog_id"], approved["donor_lane"],
                                       manifest["approval"]["sets"])
    # Publication updates inventory progress, not its original source authority.
    def retained_source(value):
        return {**value, "inventory": [{k: v for k, v in row.items() if k not in {"implemented_cards", "updated_at"}}
                                      for row in value["inventory"]]}
    if retained_source(current) != retained_source(approved):
        raise ValueError("third-lane bootstrap source approval history changed")
    for job in manifest["inputs"]["jobs"]:
        stored = db.execute("SELECT job_json FROM jobs WHERE id=?", (job["job_id"],)).fetchone()
        member = lanes.job_membership(db, job["job_id"])
        if (not stored or json.loads(stored[0]) != job or not member or member["role"] != "work"
                or (member["lane_id"], member["generation"]) != (lane["id"], 1)):
            raise ValueError("third-lane bootstrap job or original membership changed")
    return value


def previous(db, database, lane_id, checksum):
    rows = db.execute("SELECT * FROM events WHERE entity_type='lane' AND entity_id=? AND event_type=?",
                      (lane_id, EVENT)).fetchall()
    if not rows:
        return None
    if len(rows) != 1:
        raise ValueError("third-lane bootstrap has duplicate expansion receipts")
    value = require_receipt(db, database, rows[0])
    lanes._parent(db, value["manifest"]["boundary"]["parent"]["id"], include_paused=True)
    if value["manifest_sha256"] != checksum:
        raise ValueError("third-lane identity already has a different bootstrap")
    return {"status": "already-admitted", **value}


def apply(database, manifest):
    if (not isinstance(manifest, dict) or manifest.get("contract") != CONTRACT
            or manifest.get("database") != str(Path(database).resolve())):
        raise ValueError("lane expansion manifest belongs to another contract or database")
    checked, approved = manifest["boundary"], manifest["source_authority"]
    lane_id, authority = checked["lane"]["id"], checked["parent"]["id"]
    checksum = sources.digest(manifest)
    with closing(sources.adoption._open(database)) as db:
        if old := previous(db, database, lane_id, checksum):
            return old
        current = plan(database, Path(manifest["repo"]), Path(manifest["snapshot"]), lane_id=lane_id, authority=authority,
            approval=manifest["approval"], catalog_id=approved["catalog_id"], donor_lane=approved["donor_lane"])
        if current["boundary"]["parent"]["current_base"] != checked["parent"]["current_base"]:
            if {**current["boundary"]["parent"], "current_base": checked["parent"]["current_base"]} != checked["parent"]:
                raise ValueError("lane expansion parent authority changed")
            lanes.require_published_descendant(db, checked["parent"]["current_base"], current["boundary"]["parent"]["current_base"])
            raise packets.Held("accepted-base-changed", "peer published; prepare the bootstrap on its accepted descendant")
        packets.require_same_plan(db, manifest, current)
        with db:
            db.execute("BEGIN IMMEDIATE")
            if old := previous(db, database, lane_id, checksum):
                return old
            actual = boundary(db, lane_id, authority)
            if actual["parent"]["current_base"] != checked["parent"]["current_base"]:
                if {**actual["parent"], "current_base": checked["parent"]["current_base"]} != checked["parent"]:
                    raise ValueError("lane expansion parent authority changed before apply")
                lanes.require_published_descendant(db, checked["parent"]["current_base"], actual["parent"]["current_base"])
                raise packets.Held("accepted-base-changed", "peer published before bootstrap; prepare again")
            if actual != checked or workflow(db, actual["parent"], check_checkout=False) != manifest["workflow"]:
                raise ValueError("lane expansion boundary or workflow changed before apply")
            if settled.source_authority(db, database, actual, approved["catalog_id"], approved["donor_lane"],
                                         manifest["approval"]["sets"]) != approved:
                raise ValueError("lane expansion source approval changed before apply")
            if packets.excluded_oracles(db, manifest["approval"]["sets"]) != manifest["excluded_oracles"]:
                raise packets.Held("oracle-history-changed", "peer consumed fresh inventory before bootstrap")
            jobs = manifest["inputs"]["jobs"]
            if any(packets.ownership_conflicts(db, job) for job in jobs):
                raise packets.Held("claims", "bootstrap ownership changed before apply")
            sources._eligible(db, jobs)
            if sum(len(j["cards"]) for j in jobs) > card_capacity(db):
                raise packets.Held("capacity", "shared card horizon changed before bootstrap")
            if db.execute("UPDATE pipeline_lane_policy SET lane_limit=3 WHERE authority=? AND lane_limit=2", (authority,)).rowcount != 1:
                raise ValueError("lane expansion lost its exact two-to-three compare-and-swap")
            lanes.create_lane(db, lane_id, authority, checked["parent"]["current_base"], approved["source_digests"], lane_limit=3)
            store.record_event(db, "lane", lane_id, continuation.RESERVED, reservation(manifest))
            packets.insert_packets(db, manifest, 1)
            value = {"manifest": manifest, "manifest_sha256": checksum, "generation": 1,
                "card_count": sum(len(j["cards"]) for j in jobs), "job_ids": [j["job_id"] for j in jobs],
                "publication_credit": False, "retry_authorized": False}
            sources.seal_packet(db, lane_id, 1, checksum, value["job_ids"])
            store.record_event(db, "lane", lane_id, EVENT, value)
            return {"status": "admitted", **value}
