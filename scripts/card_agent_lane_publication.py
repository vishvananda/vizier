"""Exact accepted lane delivery and one durable publisher ownership lease.

These helpers only retain and fence SQLite publication state. The existing
trusted publisher verifies the artifact bytes, remote ref and Git push receipt.
"""

from datetime import datetime, timedelta
import importlib
import json
from pathlib import Path
import re
import uuid

import card_agent_store as store
from card_agent_lanes import (
    _accepted_base, _parent, _sources, _transaction, epoch_membership, lane,
    live_lane_leases, require_lane, require_published_descendant,
)


def _ready_proof(db, saved, build_id):
    build = db.execute("SELECT * FROM epoch_builds WHERE id=?", (build_id,)).fetchone()
    if not build or build["status"] != "accepted" or build["failure_reason"] or not build["report_digest"]:
        raise ValueError("lane publication requires an accepted build with retained proof")
    member = epoch_membership(db, build["epoch_id"])
    if (not member or (member["lane_id"], member["generation"]) != (saved["id"], saved["generation"])
            or saved["active_epoch_id"] != build["epoch_id"]):
        raise ValueError("publication build is outside the active lane epoch")
    epoch = db.execute("SELECT * FROM epochs WHERE id=?", (build["epoch_id"],)).fetchone()
    completed = epoch["status"] == "completed"
    if (epoch["status"] not in {"frozen", "completed"} or completed and (
            epoch["delivery_commit"] != build["delivery_commit"] or epoch["integration_head"] != build["delivery_commit"]
            or not publication_receipt(db, build_id)) or epoch["base_commit"] != saved["base_commit"]
            or build["frozen_base"] != saved["base_commit"] or any(not isinstance(build[k], str)
                or not re.fullmatch(r"[0-9a-f]{40}", build[k]) for k in ("publication_base", "delivery_commit", "delivery_tree"))):
        raise ValueError("accepted build differs from the lane delivery boundary")
    if db.execute("SELECT 1 FROM epoch_builds WHERE epoch_id=? AND build_number>?",
                  (build["epoch_id"], build["build_number"])).fetchone():
        raise ValueError("publication build was superseded by a later build")
    pins = json.loads(epoch["source_digests_json"])
    if any(pins.get(code) != checksum for code, checksum in saved["source_digests"].items()):
        raise ValueError("ready epoch source pins changed")
    selected = db.execute("SELECT c.id,c.status,j.status AS job_status,m.lane_id,m.generation,m.role FROM epoch_candidates ec "
        "JOIN candidates c ON c.id=ec.candidate_id JOIN jobs j ON j.id=c.job_id "
        "LEFT JOIN lane_jobs m ON m.job_id=j.id "
        "WHERE ec.epoch_id=? AND ec.disposition='selected' ORDER BY ec.position", (build["epoch_id"],)).fetchall()
    statuses = ("promoted", "promoted") if completed else ("verified", "verified-candidate")
    if not selected or any((r["status"], r["job_status"]) != statuses or
            (r["lane_id"], r["generation"], r["role"]) != (saved["id"], saved["generation"], "work") for r in selected):
        raise ValueError("lane delivery selection is not independently verified or published")
    return {**{key: build[key] for key in ("id", "epoch_id", "frozen_base", "publication_base",
                                         "delivery_commit", "delivery_tree", "report_digest")},
            "candidate_ids": [row["id"] for row in selected]}


def publication_receipt(db, build_id):
    row = db.execute("SELECT a.digest FROM events e JOIN artifacts a ON a.digest=json_extract(e.payload_json,'$.digest') "
        "WHERE e.entity_type='epoch-build' AND e.entity_id=? AND e.event_type='publication-completed' "
        "ORDER BY e.id DESC LIMIT 1", (build_id,)).fetchone()
    return row[0] if row else None


def adopt_published_history(db, lane_id, generation, epoch_id):
    """Associate a legacy trusted push receipt; never manufacture acceptance."""
    builds = db.execute("SELECT b.* FROM epoch_builds b JOIN epochs e ON e.id=b.epoch_id "
        "WHERE b.epoch_id=? AND b.status='accepted' AND e.status='completed' "
        "AND b.delivery_commit=e.delivery_commit", (epoch_id,)).fetchall()
    for build in builds:
        receipt = publication_receipt(db, build["id"])
        if not receipt:
            continue
        existing = db.execute("SELECT lane_id,generation,receipt_digest FROM lane_publications WHERE build_id=? AND status='published'",
                              (build["id"],)).fetchone()
        if existing:
            if tuple(existing) != (lane_id, generation, receipt):
                raise ValueError("legacy publication receipt belongs to another lane")
            continue
        if not build["publication_base"]:
            raise ValueError("legacy publication receipt has no exact expected main")
        stamp = store.now()
        db.execute("INSERT INTO lane_publications(token,lane_id,generation,build_id,owner,expected_main,status,"
                   "lease_expires_at,receipt_digest,created_at,updated_at) VALUES(?,?,?,?,'legacy-receipt',?,'published',?,?,?,?)",
                   ("legacy:" + build["id"], lane_id, generation, build["id"], build["publication_base"], stamp, receipt, stamp, stamp))


def mark_ready(db, lane_id, generation, build_id, authority):
    """Pin the accepted DB proof; the existing publisher verifies artifact bytes."""
    with _transaction(db):
        saved = require_lane(db, lane_id, generation, authority)
        boundary = _ready_proof(db, saved, build_id)
        reconciliation = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
            "AND event_type='lane-reconciliation-started' AND json_extract(payload_json,'$.generation')=?",
            (lane_id, generation)).fetchone()
        if reconciliation and boundary["publication_base"] != json.loads(reconciliation[0])["expected_main"]:
            raise ValueError("reconciled delivery differs from its recorded expected main")
        proof = store.canonical_json(boundary)
        if live_lane_leases(db, lane_id) or saved["phase"] in {"publishing", "published"}:
            raise ValueError("lane is still executing or already publishing")
        if saved["phase"] == "ready" and saved["ready_proof_json"] == proof:
            return saved
        db.execute("UPDATE pipeline_lanes SET ready_build_id=?,ready_proof_json=?,phase='ready',updated_at=? WHERE id=?",
                   (build_id, proof, store.now(), lane_id))
        store.record_event(db, "lane", lane_id, "lane-publication-ready", {"generation": generation, "build_id": build_id})
        return lane(db, lane_id)


def acquire_publisher(db, lane_id, generation, authority, owner, expected_main, *, lease_seconds=300, at=None,
                      observation_digest=None):
    if not owner or not 60 <= lease_seconds <= 7200 or not re.fullmatch(r"[0-9a-f]{40}", expected_main):
        raise ValueError("invalid publisher owner, lease or expected main")
    stamp = at or store.now()
    expires = (datetime.fromisoformat(stamp) + timedelta(seconds=lease_seconds)).isoformat()
    with _transaction(db):
        saved = require_lane(db, lane_id, generation, authority)
        from card_agent_lane_publication_turn import require_owner
        require_owner(db, saved)
        active = db.execute("SELECT * FROM lane_publications WHERE status='leased'").fetchone()
        if active and active["lease_expires_at"] > stamp:
            if (active["lane_id"], active["generation"], active["owner"], active["expected_main"]) == (
                    lane_id, generation, owner, expected_main):
                return require_publisher(db, active["token"], owner, expected_main, at=stamp)
            raise ValueError("single publisher is already leased")
        if active:
            db.execute("UPDATE lane_publications SET status='expired',updated_at=? WHERE token=?", (stamp, active["token"]))
            db.execute("UPDATE pipeline_lanes SET phase='ready',updated_at=? WHERE id=? AND generation=? AND phase='publishing'",
                       (stamp, active["lane_id"], active["generation"]))
            store.record_event(db, "lane", active["lane_id"], "lane-publication-expired", {"token": active["token"]})
            saved = lane(db, lane_id)
        if saved["phase"] != "ready":
            raise ValueError("lane has no ready publication")
        build = _ready_proof(db, saved, saved["ready_build_id"])
        if saved["ready_proof_json"] != store.canonical_json(build):
            raise ValueError("ready publication proof changed")
        if build["publication_base"] != expected_main:
            raise ValueError("expected main requires a reconciled accepted delivery")
        if observation_digest is not None:
            from card_agent_lane_observation import require_observation
            require_observation(db, observation_digest, saved, expected_main)
        elif _parent(db, authority)["current_base"] != expected_main:
            raise ValueError("external main requires a trusted lane observation before publisher acquisition")
        token = uuid.uuid4().hex
        db.execute("INSERT INTO lane_publications(token,lane_id,generation,build_id,owner,expected_main,status,"
                   "lease_expires_at,created_at,updated_at) VALUES(?,?,?,?,?,?,'leased',?,?,?)",
                   (token, lane_id, generation, build["id"], owner, expected_main, expires, stamp, stamp))
        db.execute("UPDATE pipeline_lanes SET phase='publishing',updated_at=? WHERE id=?", (stamp, lane_id))
        store.record_event(db, "lane", lane_id, "lane-publisher-acquired", {"token": token, "generation": generation,
            "build_id": build["id"], "expected_main": expected_main, "owner": owner,
            **({"observation_digest": observation_digest} if observation_digest else {})})
        return dict(db.execute("SELECT * FROM lane_publications WHERE token=?", (token,)).fetchone())


def require_publisher(db, token, owner, expected_main, *, at=None, include_paused=False):
    row = db.execute("SELECT * FROM lane_publications WHERE token=?", (token,)).fetchone()
    if (not row or row["status"] != "leased" or row["owner"] != owner
            or row["expected_main"] != expected_main or row["lease_expires_at"] <= (at or store.now())):
        raise ValueError("stale publisher lease or expected-main compare-and-swap")
    saved = lane(db, row["lane_id"])
    require_lane(db, row["lane_id"], row["generation"], saved["authority"], include_paused=include_paused)
    from card_agent_lane_publication_turn import require_owner
    require_owner(db, saved)
    if saved["phase"] != "publishing" or saved["ready_build_id"] != row["build_id"]:
        raise ValueError("publication no longer owns the ready lane delivery")
    proof = _ready_proof(db, saved, row["build_id"])
    if saved["ready_proof_json"] != store.canonical_json(proof) or proof["publication_base"] != expected_main:
        raise ValueError("ready publication proof changed")
    observed = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
        "AND event_type='lane-publisher-acquired' AND json_extract(payload_json,'$.token')=?", (saved["id"], token)).fetchone()
    checksum = json.loads(observed[0]).get("observation_digest") if observed else None
    if checksum:
        from card_agent_lane_observation import require_observation
        require_observation(db, checksum, saved, expected_main)
    return dict(row)


def _complete_epoch(db, epoch_id, delivery, receipt_digest, repo):
    database = Path(db.execute("PRAGMA database_list").fetchone()[2])
    epoch = importlib.import_module("card_agent_epoch")
    return epoch.complete_epoch(database, epoch_id, delivery, Path(repo),
                                _transaction=db, publication_receipt_digest=receipt_digest)


def finish_publication(db, token, owner, expected_main, observed_main, receipt_digest, *, repo, at=None):
    """Promote and release claims atomically only after the trusted push receipt."""
    with _transaction(db):
        old = db.execute("SELECT p.*,b.delivery_commit FROM lane_publications p JOIN epoch_builds b ON b.id=p.build_id "
                         "WHERE p.token=? AND p.status='published'", (token,)).fetchone()
        if old:
            if (old["owner"], old["expected_main"], old["delivery_commit"], old["receipt_digest"]) != (
                    owner, expected_main, observed_main, receipt_digest):
                raise ValueError("publication completion differs from its retained receipt")
            return
        value = require_publisher(db, token, owner, expected_main, at=at)
        build = db.execute("SELECT * FROM epoch_builds WHERE id=?", (value["build_id"],)).fetchone()
        if observed_main != build["delivery_commit"] or publication_receipt(db, build["id"]) != receipt_digest:
            raise ValueError("publication requires the exact delivered main and registered receipt")
        _complete_epoch(db, build["epoch_id"], observed_main, receipt_digest, repo)
        db.execute("UPDATE lane_publications SET status='published',receipt_digest=?,updated_at=? WHERE token=?",
                   (receipt_digest, store.now(), token))
        db.execute("UPDATE pipeline_lanes SET phase='published',updated_at=? WHERE id=?", (store.now(), value["lane_id"]))
        store.record_event(db, "lane", value["lane_id"], "lane-published", {"token": token,
            "generation": value["generation"], "delivery_commit": observed_main, "receipt_digest": receipt_digest})
        from card_agent_lane_publication_turn import completed
        completed(db, lane(db, value["lane_id"]), receipt_digest)


def release_publisher(db, token, owner, expected_main, reason, *, at=None):
    with _transaction(db):
        value = require_publisher(db, token, owner, expected_main, at=at, include_paused=True)
        if not reason:
            raise ValueError("publication release requires its stale or retry reason")
        db.execute("UPDATE lane_publications SET status='released',reason=?,updated_at=? WHERE token=?",
                   (reason, store.now(), token))
        db.execute("UPDATE pipeline_lanes SET phase='ready',updated_at=? WHERE id=?", (store.now(), value["lane_id"]))
        store.record_event(db, "lane", value["lane_id"], "lane-publication-released", {"token": token, "reason": reason})


def advance_base(db, lane_id, generation, base_commit, source_digests, authority):
    """Advance only the published lane at its next admission boundary."""
    with _transaction(db):
        saved = require_lane(db, lane_id, generation, authority)
        from card_agent_lane_drain import require_generation
        require_generation(db,lane_id,generation+1,authority)
        if saved["phase"] != "published" or live_lane_leases(db, lane_id):
            raise ValueError("baseline advance requires a published, drained lane")
        parent = _parent(db, authority)
        _accepted_base(db, parent, base_commit)
        delivered = db.execute("SELECT b.delivery_commit FROM lane_publications p JOIN epoch_builds b ON b.id=p.build_id "
            "WHERE p.lane_id=? AND p.generation=? AND p.status='published'", (lane_id, generation)).fetchone()
        if not delivered:
            raise ValueError("baseline advance requires this lane's publication receipt")
        require_published_descendant(db, delivered[0], base_commit)
        pins = _sources(db, source_digests)
        db.execute("UPDATE pipeline_lanes SET base_commit=?,source_digests_json=?,generation=generation+1,"
                   "phase='planning',active_epoch_id=NULL,ready_build_id=NULL,ready_proof_json=NULL,updated_at=? WHERE id=?",
                   (base_commit, pins, store.now(), lane_id))
        store.record_event(db, "lane", lane_id, "lane-base-advanced", {"previous_base": saved["base_commit"],
            "base_commit": base_commit, "previous_generation": generation, "generation": generation + 1})
        return lane(db, lane_id)


def begin_reconciliation(db, lane_id, generation, expected_main, authority, *, observation_digest=None):
    """Reserve the cohort's one reconciliation; repeat polling never resets it."""
    if not isinstance(expected_main, str) or not re.fullmatch(r"[0-9a-f]{40}", expected_main):
        raise ValueError("reconciliation requires an exact expected main SHA")
    with _transaction(db):
        saved = require_lane(db, lane_id, generation, authority)
        old = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
            "AND event_type='lane-reconciliation-started' AND json_extract(payload_json,'$.generation')=?",
            (lane_id, generation)).fetchone()
        if old:
            retained = json.loads(old[0])
            if retained["expected_main"] != expected_main:
                raise ValueError("cohort reconciliation allowance exhausted")
            return retained
        if saved["phase"] != "ready" or not saved["ready_proof_json"] or live_lane_leases(db, lane_id):
            raise ValueError("reconciliation requires a ready, drained cohort")
        if db.execute("SELECT 1 FROM events e JOIN epoch_builds b ON b.id=e.entity_id "
            "WHERE e.entity_type='epoch-build' AND e.event_type='publication-intended' AND b.epoch_id=?",
            (saved["active_epoch_id"],)).fetchone():
            raise ValueError("publication intent must be resolved before reconciliation")
        proof = json.loads(saved["ready_proof_json"])
        if proof["publication_base"] == expected_main:
            raise ValueError("ready delivery already targets this expected main")
        if observation_digest is not None:
            from card_agent_lane_observation import require_observation
            require_observation(db, observation_digest, saved, expected_main)
        from card_agent_lane_publication_turn import acquire
        acquire(db, saved)
        retained = {"generation": generation, "expected_main": expected_main, "previous_proof": proof,
                    **({"observation_digest": observation_digest} if observation_digest else {})}
        store.record_event(db, "lane", lane_id, "lane-reconciliation-started", retained)
        db.execute("UPDATE pipeline_lanes SET phase='validating',updated_at=? WHERE id=?", (store.now(), lane_id))
        return retained
