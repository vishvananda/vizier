"""Trusted external-main observations, never accepted admission baselines.

Only the publication subprocess calls prepare(). Network/object reads hold the
existing Git/ledger lock, not a SQLite write transaction or the parent poll.
The final accepted delivery still needs the ordinary exact-tree gate and CAS.
"""

from contextlib import closing
import hashlib
import json
from pathlib import Path
import subprocess
import uuid

import card_agent_lanes as lanes
import card_agent_lane_publication as publication
import card_agent_lane_publication_turn as turn
import card_agent_publish as publisher
import card_agent_store as store
from card_agent_epoch_checkpoint import artifact

CONTRACT = "card-agent-lane-main-observation-v1"


def require_observation(db, checksum, saved, expected_main):
    value = publisher.read_json(artifact(db, checksum))
    event = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
        "AND event_type='lane-main-observed' AND json_extract(payload_json,'$.digest')=?",
        (saved["id"], checksum)).fetchone()
    if (not event or json.loads(event[0]) != {"digest": checksum, "generation": saved["generation"]}
            or value.get("contract") != CONTRACT or value.get("database") != str(Path(db.execute("PRAGMA database_list").fetchone()[2]).resolve())
            or (value.get("lane_id"), value.get("generation"), value.get("authority"), value.get("frozen_base")) != (
                saved["id"], saved["generation"], saved["authority"], saved["base_commit"])
            or value.get("build_id") != saved["ready_build_id"]
            or value.get("ready_proof_digest") != publisher.digest(json.loads(saved["ready_proof_json"]))
            or value.get("observed_main") != expected_main or value.get("branch") != publisher.BRANCH):
        raise ValueError("external main observation differs from the exact lane publication boundary")
    return value


def require_observed_remote(db, lease, remote_digest):
    row = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
        "AND event_type='lane-publisher-acquired' AND json_extract(payload_json,'$.token')=?",
        (lease["lane_id"], lease["token"])).fetchone()
    checksum = json.loads(row[0]).get("observation_digest") if row else None
    if not checksum:
        saved = lanes.lane(db, lease["lane_id"])
        if lanes._parent(db, saved["authority"], include_paused=True)["current_base"] != lease["expected_main"]:
            raise ValueError("external main requires a trusted lane observation before push")
        return None  # Existing exact accepted-parent publication.
    value = require_observation(db, checksum, lanes.lane(db, lease["lane_id"]), lease["expected_main"])
    if value["remote_url_sha256"] != remote_digest:
        raise ValueError("publication remote differs from its trusted observation")
    return value


def publication_parent_base(db, lease, receipt):
    """The accepted parent may lag an observed external head; never adopt that head."""
    value = require_observed_remote(db, lease, receipt["binding"]["remote_url_sha256"])
    return value["parent_base"] if value else lease["expected_main"]


def _ancestor(repo, original, target):
    if subprocess.run(("git", "merge-base", "--is-ancestor", original, target), cwd=repo,
                      env=publisher.environment(), stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode:
        raise ValueError("observed main does not descend from the frozen and accepted parent bases")


def _unfinished_publication(db):
    # A receipt-before-DB-completion crash is not an external main advance.
    # Superseding that accepted build would invalidate its recovery proof.
    if db.execute("SELECT 1 FROM events i WHERE i.entity_type='catalog-publication' AND i.event_type='publication-intended' "
                  "AND NOT EXISTS(SELECT 1 FROM events d WHERE d.entity_type=i.entity_type AND d.entity_id=i.entity_id "
                  "AND d.event_type='catalog-published')").fetchone():
        raise ValueError("catalog publication intent must finish before lane reconciliation")
    return db.execute("SELECT p.* FROM lane_publications p WHERE p.status<>'published' "
        "AND NOT EXISTS(SELECT 1 FROM lane_publications done WHERE done.build_id=p.build_id AND done.status='published') "
        "AND EXISTS(SELECT 1 FROM events e WHERE e.entity_type='epoch-build' AND e.entity_id=p.build_id "
        "AND e.event_type='publication-intended') ORDER BY p.created_at LIMIT 1").fetchone()


def prepare(database, lane_id, generation, authority, repo, ledger, *, owner="lane-publisher"):
    """Return a lease or reserve one reconciliation; never advance any baseline."""
    database, repo, ledger = Path(database), Path(repo), Path(ledger).absolute()
    with publisher.locked(ledger, repo):
        with closing(store.connect(database)) as db:
            saved = lanes.require_lane(db, lane_id, generation, authority)
            parent_base = lanes._parent(db, authority)["current_base"]
            if saved["phase"] not in {"ready", "publishing"}:
                raise ValueError("publication preparation requires a ready lane")
            proof = publication._ready_proof(db, saved, saved["ready_build_id"])
            if store.canonical_json(proof) != saved["ready_proof_json"]:
                raise ValueError("ready publication proof changed")
            unfinished = _unfinished_publication(db)
            active = db.execute("SELECT * FROM lane_publications WHERE status='leased' AND lease_expires_at>?",
                                (store.now(),)).fetchone()
            if active and (active["lane_id"], active["generation"], active["owner"]) != (lane_id, generation, owner):
                return {"status": "waiting-publisher"}
            if unfinished and (unfinished["lane_id"], unfinished["generation"], unfinished["build_id"]) != (
                    lane_id, generation, saved["ready_build_id"]):
                raise ValueError("another publication requires receipt completion before reconciliation")
            # Resume the exact previous publisher before even looking at a new
            # head. This also closes receipt-before-promotion crash windows.
            if saved["phase"] == "publishing" or unfinished:
                old = db.execute("SELECT token FROM lane_publications WHERE lane_id=? AND generation=? AND build_id=? "
                    "ORDER BY created_at DESC LIMIT 1", (lane_id, generation, saved["ready_build_id"])).fetchone()
                event = db.execute("SELECT payload_json FROM events WHERE event_type='lane-publisher-acquired' "
                    "AND json_extract(payload_json,'$.token')=?", (old[0],)).fetchone() if old else None
                checksum = json.loads(event[0]).get("observation_digest") if event else None
                lease = publication.acquire_publisher(db, lane_id, generation, authority, owner, proof["publication_base"],
                                                       observation_digest=checksum)
                return {"status": "leased", "lease": lease}
        url = publisher.remote_url(repo, "origin", publisher.BRANCH)
        remote_digest = hashlib.sha256(url.encode()).hexdigest()
        publisher.require_resolved_intents(ledger, remote_digest)
        turn.settle_failure(database)
        with closing(store.connect(database)) as db:
            if not turn.available(db, saved):
                return {"status": "waiting-publisher"}
        publisher.accepted_proof(database, saved["ready_build_id"], repo)
        observed = publisher.remote_main(repo, url)
        # Fetch only this observed object, never origin/main, FETCH_HEAD or the
        # executor checkout. Fetch is not a green-base admission operation.
        publisher.git(repo, "-c", "core.hooksPath=/dev/null", "fetch", "--no-tags", "--no-write-fetch-head",
                      "--recurse-submodules=no", "--", url, observed)
        tree = publisher.exact_commit(repo, observed)
        for original in {saved["base_commit"], parent_base}:
            _ancestor(repo, original, observed)
        if publisher.remote_main(repo, url) != observed:
            raise ValueError("remote main changed during observation; no reconciliation was reserved")
        with closing(store.connect(database)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            current = lanes.require_lane(db, lane_id, generation, authority)
            if (current["phase"], current["ready_proof_json"], current["ready_build_id"]) != (
                    "ready", saved["ready_proof_json"], saved["ready_build_id"]) or lanes._parent(db, authority)["current_base"] != parent_base:
                raise ValueError("lane or accepted parent changed during main observation")
            if _unfinished_publication(db):
                raise ValueError("publication receipt completion must precede reconciliation")
            active = db.execute("SELECT 1 FROM lane_publications WHERE status='leased' AND lease_expires_at>?", (store.now(),)).fetchone()
            if active:
                return {"status": "waiting-publisher"}
            if not turn.available(db, current):
                return {"status": "waiting-publisher"}
            if observed != proof["publication_base"]:
                previous = db.execute("SELECT 1 FROM events WHERE entity_type='lane' AND entity_id=? "
                    "AND event_type='lane-reconciliation-started' AND json_extract(payload_json,'$.generation')=?",
                    (lane_id, generation)).fetchone()
                report = publisher.read_json(artifact(db, proof["report_digest"]))
                if previous or report.get("rebase_count", 0):
                    raise ValueError("cohort reconciliation allowance exhausted")
            turn.acquire(db, current)
            value = {"contract": CONTRACT, "database": str(database.resolve()), "authority": authority,
                "lane_id": lane_id, "generation": generation, "frozen_base": saved["base_commit"],
                "build_id": saved["ready_build_id"], "ready_proof_digest": publisher.digest(proof),
                "parent_base": parent_base, "remote": "origin", "remote_url_sha256": remote_digest,
                "branch": publisher.BRANCH, "observed_main": observed, "observed_tree": tree, "created_at": store.now()}
            path = ledger / (uuid.uuid4().hex + ".main-observation.json")
            publisher.retain(path, store.canonical_json(value).encode())
            checksum = store.register_artifact(db, path, "application/json")
            store.record_event(db, "lane", lane_id, "lane-main-observed", {"digest": checksum, "generation": generation})
            if observed != proof["publication_base"]:
                publication.begin_reconciliation(db, lane_id, generation, observed, authority, observation_digest=checksum)
                return {"status": "reconciling", "expected_main": observed, "observation_digest": checksum}
            lease = publication.acquire_publisher(db, lane_id, generation, authority, owner, observed,
                                                   observation_digest=checksum)
            return {"status": "leased", "lease": lease}
