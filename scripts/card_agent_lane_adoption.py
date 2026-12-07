"""Prepare explicit lane membership from a stopped, quiescent legacy parent.

Preparation never resumes leasing, publishes, resets a counter or changes a
legacy receipt. Plan and apply are separate: the whole SQLite snapshot is the
compare-and-swap boundary, and the exact selection remains a durable event.
"""

from contextlib import closing
import hashlib
import json
from pathlib import Path
import re
import sqlite3

import card_agent_lanes as lanes
import card_agent_store as store
from card_agent_epoch_checkpoint import artifact

CONTRACT = "card-lane-adoption-v1"
ROLES = {"work", "review", "source", "history"}
DISPATCHABLE = {"queued", "blocked-base", "candidate-unverified", "verification-failed", "verified-candidate"}
IMPLEMENTATIONS = {"parsed-consumer", "compiler-cluster", "typed-foundation"}


def _open(database, *, readonly=False):
    database = Path(database).resolve()
    if not database.is_file():
        raise ValueError("adoption requires an existing queue database")
    db = sqlite3.connect(database.as_uri() + "?mode=ro", uri=True, timeout=30) if readonly else store.connect(database)
    db.row_factory = sqlite3.Row
    if not db.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='pipeline_lanes'").fetchone():
        db.close()
        raise ValueError("initialize the paused queue with the current schema before planning adoption")
    return db


def snapshot(db):
    """Hash schema and every retained row; no timestamp-only freshness shortcut."""
    checksum = hashlib.sha256()
    for row in db.execute("SELECT type,name,tbl_name,sql FROM sqlite_master WHERE name NOT LIKE 'sqlite_%' ORDER BY type,name"):
        checksum.update(store.canonical_json(dict(row)).encode())
    tables = db.execute("SELECT name,sql FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name").fetchall()
    for table in tables:
        checksum.update(store.canonical_json(dict(table)).encode())
        name = '"' + table["name"].replace('"', '""') + '"'
        columns = [row[1] for row in db.execute("PRAGMA table_info(" + name + ")")]
        order = ",".join('"' + column.replace('"', '""') + '"' for column in columns)
        for row in db.execute("SELECT * FROM " + name + " ORDER BY " + order):
            values = [{"bytes_hex": value.hex()} if isinstance(value, bytes) else value for value in row]
            checksum.update(store.canonical_json(values).encode())
            checksum.update(b"\n")
    return checksum.hexdigest()


def _selection(value):
    if not isinstance(value, dict) or set(value) != {"legacy_canary_id", "parent_id", "reason", "lanes"}:
        raise ValueError("adoption selection needs legacy_canary_id, parent_id, reason and lanes")
    for key in ("legacy_canary_id", "parent_id"):
        if not isinstance(value[key], str) or not re.fullmatch(r"[A-Za-z0-9._:-]{1,100}", value[key]):
            raise ValueError("invalid adoption parent identifier")
    if value["legacy_canary_id"] == value["parent_id"] or not isinstance(value["reason"], str) or not 1 <= len(value["reason"].strip()) <= 2000:
        raise ValueError("adoption requires a new parent and bounded explicit reason")
    if not isinstance(value["lanes"], list) or len(value["lanes"]) != 2:
        raise ValueError("initial adoption requires exactly two explicit lanes")
    jobs, identifiers, epochs = {}, set(), set()
    for item in value["lanes"]:
        if not isinstance(item, dict) or set(item) != {"id", "base_commit", "source_digests", "epoch_id", "pause_reason", "jobs"}:
            raise ValueError("lane adoption needs exact identity, base, source pins, epoch, pause reason and job roles")
        if not isinstance(item["id"], str) or not re.fullmatch(r"[A-Za-z0-9._:-]{1,100}", item["id"]) or item["id"] in identifiers:
            raise ValueError("adoption lane identities must be distinct")
        identifiers.add(item["id"])
        if not isinstance(item["pause_reason"], str) or len(item["pause_reason"]) > 2000:
            raise ValueError("invalid retained lane pause reason")
        if item["epoch_id"] is not None:
            if not isinstance(item["epoch_id"], str) or not item["epoch_id"] or item["epoch_id"] in epochs:
                raise ValueError("each frozen epoch must have one lane")
            epochs.add(item["epoch_id"])
        if not isinstance(item["jobs"], dict) or set(item["jobs"]) != ROLES:
            raise ValueError("explicit work, review, source and history lists are required")
        for role, selected in item["jobs"].items():
            if not isinstance(selected, list) or any(not isinstance(key, str) or not key for key in selected):
                raise ValueError("job role selections must be explicit identifier lists")
            for key in selected:
                if key in jobs:
                    raise ValueError("a retained job cannot be assigned twice")
                jobs[key] = (item["id"], role)
    return jobs, epochs


def _quiescent(db):
    control = db.execute("SELECT * FROM queue_control WHERE singleton=1").fetchone()
    if not control or not control["leasing_paused"] or control["lease_authority"] is not None:
        raise ValueError("adoption requires globally paused leasing and released authority")
    if store.live_lease_count(db) or db.execute("SELECT 1 FROM canary_runs WHERE status='running'").fetchone():
        raise ValueError("adoption requires stopped parents and no live jobs, attempts, validators or refreshes")
    if db.execute("SELECT 1 FROM epoch_builds WHERE status='building'").fetchone() or db.execute(
            "SELECT 1 FROM lane_publications WHERE status='leased'").fetchone():
        raise ValueError("adoption cannot infer death of a retained build or publisher")
    if db.execute("SELECT 1 FROM events i WHERE i.event_type='publication-intended' AND NOT EXISTS ("
            "SELECT 1 FROM events c WHERE c.entity_type=i.entity_type AND c.entity_id=i.entity_id "
            "AND c.event_type='publication-completed' AND c.id>i.id)").fetchone():
        raise ValueError("resolve retained publication intent before adoption")
    if db.execute("SELECT 1 FROM pipeline_lanes").fetchone():
        raise ValueError("adoption requires an unassigned legacy queue")


def _epoch_closure(db, epoch_id):
    required = {row[0] for row in db.execute("SELECT c.job_id FROM epoch_candidates ec JOIN candidates c "
                                           "ON c.id=ec.candidate_id WHERE ec.epoch_id=?", (epoch_id,))}
    required.update(row[0] for row in db.execute("SELECT id FROM jobs WHERE kind IN ('supervisor','semantic-review') "
        "AND json_extract(job_json,'$.lineage_id')=?", (f"epoch-{epoch_id[:70]}",)))
    replaced, pending, current = set(), False, set()
    applied = db.execute("SELECT COALESCE(MAX(id),0) FROM events WHERE entity_type='epoch' AND entity_id=? "
                         "AND event_type='epoch-repair-applied'", (epoch_id,)).fetchone()[0]
    admissions = db.execute("SELECT * FROM events WHERE entity_type='epoch' AND entity_id=? "
                           "AND event_type='epoch-repair-admitted' ORDER BY id", (epoch_id,)).fetchall()
    for event in admissions:
        payload = json.loads(event["payload_json"])
        manifest = json.loads(artifact(db, payload["manifest_digest"]).read_text())
        if manifest["epoch_id"] != epoch_id:
            raise ValueError("retained repair manifest belongs to another epoch")
        required.add(manifest["review_id"])
        if payload.get("supervisor"):
            required.add(payload["supervisor"]["job_id"])
        if event["id"] > applied:
            current = {item["job"]["job_id"] for item in manifest["replacements"]}
        for item in manifest["replacements"]:
            source = db.execute("SELECT job_id FROM candidates WHERE id=?", (item["candidate_id"],)).fetchone()
            if not source:
                raise ValueError("retained repair source candidate is missing")
            required.update((source[0], item["job"]["job_id"]))
            if event["id"] > applied:
                replaced.add(source[0])
        pending |= event["id"] > applied
    return required, replaced, pending, current


def _checked(db, selection):
    jobs, epochs = _selection(selection)
    _quiescent(db)
    legacy = db.execute("SELECT * FROM canary_runs WHERE id=?", (selection["legacy_canary_id"],)).fetchone()
    if not legacy or legacy["status"] == "running" or not legacy["finished_at"]:
        raise ValueError("legacy parent must be explicitly stopped with retained history")
    if db.execute("SELECT 1 FROM canary_runs WHERE id=?", (selection["parent_id"],)).fetchone():
        raise ValueError("new parent identifier is already in use")
    config = json.loads(legacy["config_json"])
    if (not config.get("workflow_versions") or not config.get("workflow_commit")
            or not 2 <= config.get("workers", 12) <= 12 or not 1 <= config.get("validators", 2) <= 3
            or not 1 <= config.get("max_cards", 12) <= 24):
        raise ValueError("legacy config needs pinned workflows and supported shared resource bounds")
    frozen = {row[0] for row in db.execute("SELECT id FROM epochs WHERE status='frozen'")}
    if frozen != epochs:
        raise ValueError("explicitly account for every retained frozen epoch")
    covered = {row["id"] for row in db.execute("SELECT id,status FROM jobs") if row["status"] in DISPATCHABLE}
    if not covered <= jobs.keys():
        raise ValueError("explicitly assign every dispatchable or candidate-bearing job: " + ", ".join(sorted(covered - jobs.keys())))
    replaced, phases = set(), {}
    for item in selection["lanes"]:
        lanes._accepted_base(db, dict(legacy), item["base_commit"])
        lanes._sources(db, item["source_digests"])
        phases[item["id"]] = "editing" if item["jobs"]["work"] else "planning"
        if item["epoch_id"]:
            epoch = db.execute("SELECT * FROM epochs WHERE id=?", (item["epoch_id"],)).fetchone()
            if (epoch["base_commit"] != item["base_commit"] or json.loads(epoch["workflow_versions_json"]) != config["workflow_versions"]
                    or any(json.loads(epoch["source_digests_json"]).get(code) != checksum for code, checksum in item["source_digests"].items())):
                raise ValueError("legacy epoch baseline, source pins or workflow boundary changed")
            closure, sources, pending, current = _epoch_closure(db, item["epoch_id"])
            if any(jobs.get(key, (None,))[0] != item["id"] for key in closure):
                raise ValueError("frozen epoch requires its complete candidate, repair and review closure in one lane")
            if any(jobs[key][1] != "work" for key in current):
                raise ValueError("current pending repair replacements require work membership")
            for key in closure:
                row = db.execute("SELECT kind FROM jobs WHERE id=?", (key,)).fetchone()
                if row and row[0] in {"supervisor", "semantic-review"} and jobs[key][1] != "review":
                    raise ValueError("retained epoch reviews require review membership")
            replaced.update(sources)
            phases[item["id"]] = "repairing" if pending else "validating"
            selected = db.execute("SELECT c.job_id FROM epoch_candidates ec JOIN candidates c ON c.id=ec.candidate_id "
                                  "WHERE ec.epoch_id=? AND ec.disposition='selected'", (item["epoch_id"],)).fetchall()
            if any(jobs[row[0]][1] != "work" and row[0] not in sources for row in selected):
                raise ValueError("selected ready candidates need executable membership unless a retained repair replaces them")
    for entry in db.execute("SELECT * FROM card_worksets"):
        closure = {entry[key] for key in ("source_id", "review_job_id", "implementation_job_id") if entry[key]}
        assigned = {jobs[key][0] for key in closure if key in jobs}
        if assigned and (len(assigned) != 1 or not closure <= jobs.keys()):
            raise ValueError("workset source, review and implementation must stay together")
    for key, (lane_id, role) in jobs.items():
        row = db.execute("SELECT * FROM jobs WHERE id=?", (key,)).fetchone()
        if not row:
            raise ValueError("selected retained job is missing: " + key)
        if row["status"] in DISPATCHABLE and role not in {"work", "review"} and key not in replaced:
            raise ValueError("dispatchable or ready work cannot be silently converted to history")
        if role == "review" and row["kind"] not in {"semantic-review", "supervisor"}:
            raise ValueError("review membership requires a retained review job")
        if role == "source" and row["status"] not in lanes.TERMINAL_JOBS:
            raise ValueError("source membership requires terminal receipt history")
        if role == "work":
            if row["kind"] not in IMPLEMENTATIONS:
                raise ValueError("work membership requires an implementation job")
            selected = next(item for item in selection["lanes"] if item["id"] == lane_id)
            job = lanes._job_scope(db, {"base_commit": selected["base_commit"], "source_digests": selected["source_digests"]}, row)
            from card_agent_draft_queue import candidate_claims
            candidate_claims(db, job)
    lanes._card_horizon(db, [key for key, (_, role) in jobs.items() if role == "work"])
    policy = db.execute("SELECT * FROM planner_policy WHERE singleton=1").fetchone()
    if not policy:
        raise ValueError("adoption requires the retained global card-horizon policy")
    reserved = covered | {key for key, (_, role) in jobs.items() if role == "work"}
    reserved.update(row[0] for row in db.execute("SELECT source_id FROM card_worksets WHERE implementation_job_id IS NULL "
        "AND status IN ('reviewing','ready','owner-conflict','capacity')"))
    cards = set()
    for key in reserved:
        job = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (key,)).fetchone()[0])
        cards.update(card["oracle_id"] for card in job.get("cards", []))
    if len(cards) > min(24, 2 * policy["epoch_candidate_limit"], policy["horizon_epochs"] * policy["epoch_candidate_limit"]):
        raise ValueError("adoption exceeds the retained shared card horizon")
    return legacy, config, jobs, phases


def plan(database, selection):
    with closing(_open(database, readonly=True)) as db:
        db.execute("BEGIN")
        _, _, jobs, phases = _checked(db, selection)
        return {"contract": CONTRACT, "selection": selection, "snapshot_sha256": snapshot(db),
                "summary": {"jobs": len(jobs), "phases": phases, "leasing_paused": True}}


def prepare(database, manifest):
    if not isinstance(manifest, dict) or set(manifest) != {"contract", "selection", "snapshot_sha256", "summary"} or manifest["contract"] != CONTRACT:
        raise ValueError("invalid lane adoption manifest")
    digest = hashlib.sha256(store.canonical_json(manifest).encode()).hexdigest()
    selection = manifest["selection"]
    _selection(selection)
    with closing(_open(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        old = db.execute("SELECT payload_json FROM events WHERE entity_type='canary' AND entity_id=? "
                         "AND event_type='lane-adoption-prepared' ORDER BY id DESC LIMIT 1", (selection["parent_id"],)).fetchone()
        if old:
            if json.loads(old[0])["manifest_sha256"] != digest:
                raise ValueError("parent already prepared with a different adoption selection")
            return {"status": "already-prepared", "parent_id": selection["parent_id"], "lanes": lanes.list_lanes(db, selection["parent_id"])}
        if snapshot(db) != manifest["snapshot_sha256"]:
            raise ValueError("queue snapshot changed after adoption planning")
        legacy, config, jobs, phases = _checked(db, selection)
        stamp = store.now()
        config = {**config, "independent_lanes": {"version": 1, "legacy_parent": legacy["id"], "manifest_sha256": digest}}
        db.execute("INSERT INTO canary_runs(id,status,review_id,initial_base,current_base,target_epochs,config_json,started_at,updated_at) "
            "VALUES(?,'running',?,?,?,?,?,?,?)", (selection["parent_id"], legacy["review_id"], legacy["initial_base"],
            legacy["current_base"], legacy["target_epochs"], store.canonical_json(config), stamp, stamp))
        store.acquire_lease_authority(db, selection["parent_id"])
        for item in selection["lanes"]:
            lanes.create_lane(db, item["id"], selection["parent_id"], item["base_commit"], item["source_digests"])
            lanes.adopt_legacy(db, item["id"], 1, [key for key, (owner, _) in jobs.items() if owner == item["id"]],
                               [item["epoch_id"]] if item["epoch_id"] else [], selection["parent_id"])
            db.execute("UPDATE pipeline_lanes SET active_epoch_id=?,phase=?,pause_reason=? WHERE id=?",
                       (item["epoch_id"], phases[item["id"]], item["pause_reason"].strip(), item["id"]))
        for key, (lane_id, role) in jobs.items():
            db.execute("UPDATE lane_jobs SET role=? WHERE job_id=? AND lane_id=? AND generation=1", (role, key, lane_id))
        for key, (lane_id, role) in jobs.items():
            if role == "work":
                job = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (key,)).fetchone()[0])
                lanes.require_dependencies(db, lane_id, 1, job)
        store.record_event(db, "canary", selection["parent_id"], "lane-adoption-prepared", {
            "manifest_sha256": digest, "manifest": manifest, "queue_remains_paused": True})
        return {"status": "prepared", "parent_id": selection["parent_id"], "leasing_paused": True,
                "lanes": lanes.list_lanes(db, selection["parent_id"])}
