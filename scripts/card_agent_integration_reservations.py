"""Release applied integration reservations after exact trusted publication.

This does not settle unapplied approvals, candidate claims or Oracle history.
Git and registered-artifact verification stay outside the SQLite writer.
"""

from contextlib import closing
import json
from pathlib import Path, PurePosixPath

import card_agent_epoch_checkpoint as checkpoints
import card_agent_lane_correction as correction
import card_agent_publish as publisher
import card_agent_review as review
import card_agent_store as store

EVENT = "integration-reservations-released"
FAILED = "integration-reservation-cleanup-failed"
CONTRACT = "card-integration-reservation-release-v1"
PROTOCOLS = (
    (correction.EVENT, correction.APPLIED, correction.SPENT, correction.CONTRACT),
    ("reconciliation-patch-admitted", "reconciliation-patch-applied",
     "reconciliation-patch-build-reserved", "card-reconciliation-patch-v1"),
    ("integration-maintenance-admitted", "integration-maintenance-applied",
     "integration-maintenance-build-reserved", "integration-maintenance-v2"),
)


def _rows(db, sql, *parameters):
    return [dict(row) for row in db.execute(sql, parameters)]


def pending(database, authority):
    """Cheap restart discovery; no Git, artifact reads or current-generation filter."""
    with closing(store.connect(database)) as db:
        return _rows(db, "SELECT DISTINCT e.id AS epoch_id,m.lane_id,m.generation,l.authority,e.epoch_number "
            "FROM epochs e JOIN lane_epochs m ON m.epoch_id=e.id JOIN pipeline_lanes l ON l.id=m.lane_id "
            "JOIN epoch_builds b ON b.epoch_id=e.id JOIN lane_publications p ON p.build_id=b.id "
            "WHERE l.authority=? AND e.status='completed' AND p.status='published' AND EXISTS("
            "SELECT 1 FROM events x WHERE x.entity_type='epoch' AND x.entity_id=e.id AND x.event_type IN (?,?,?)) "
            "AND NOT EXISTS(SELECT 1 FROM events x WHERE x.entity_type='epoch' AND x.entity_id=e.id "
            "AND x.event_type=?) ORDER BY e.epoch_number,e.id", authority, *(p[0] for p in PROTOCOLS), EVENT)


def record_failure(database, work, reason):
    """Retain a bounded scoped diagnostic without changing published lane state."""
    result = {"status": "integration-cleanup-failed", **{key: work[key] for key in
              ("epoch_id", "lane_id", "generation", "authority")}, "reason": str(reason)[:2000]}
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        member = db.execute("SELECT m.lane_id,m.generation,l.authority FROM lane_epochs m "
            "JOIN pipeline_lanes l ON l.id=m.lane_id WHERE m.epoch_id=?", (work["epoch_id"],)).fetchone()
        if not member or tuple(member) != (work["lane_id"], work["generation"], work["authority"]):
            raise ValueError("integration cleanup diagnostic lost its historical authority")
        payload = store.canonical_json(result)
        if not db.execute("SELECT 1 FROM events WHERE entity_type='epoch' AND entity_id=? "
                "AND event_type=? AND payload_json=?", (work["epoch_id"], FAILED, payload)).fetchone():
            store.record_event(db, "epoch", work["epoch_id"], FAILED, result)
    return result


def _snapshot(db, epoch_id, scope):
    """Only historical publication authority and this epoch's retained proof."""
    epoch = _rows(db, "SELECT * FROM epochs WHERE id=?", epoch_id)
    membership = _rows(db, "SELECT * FROM lane_epochs WHERE epoch_id=?", epoch_id)
    owner = _rows(db, "SELECT id,authority FROM pipeline_lanes WHERE id=?", scope["lane_id"])
    if (len(epoch) != 1 or epoch[0]["status"] != "completed" or len(membership) != 1
            or (membership[0]["lane_id"], membership[0]["generation"]) != (scope["lane_id"], scope["generation"])
            or owner != [{"id": scope["lane_id"], "authority": scope["authority"]}]
            or not db.execute("SELECT 1 FROM canary_runs WHERE id=?", (scope["authority"],)).fetchone()):
        raise ValueError("integration cleanup requires its exact completed historical lane epoch")
    publications = _rows(db, "SELECT p.* FROM lane_publications p JOIN epoch_builds b ON b.id=p.build_id "
        "WHERE b.epoch_id=? AND p.status='published'", epoch_id)
    if (len(publications) != 1 or (publications[0]["lane_id"], publications[0]["generation"]) !=
            (scope["lane_id"], scope["generation"])):
        raise ValueError("integration cleanup requires one exact published lane receipt")
    events = _rows(db, "SELECT * FROM events WHERE (entity_type='epoch' AND entity_id=?) OR "
        "(entity_type='epoch-build' AND entity_id IN (SELECT id FROM epoch_builds WHERE epoch_id=?)) "
        "OR (entity_type='lane' AND entity_id=? AND event_type='lane-published' "
        "AND json_extract(payload_json,'$.generation')=?) ORDER BY id",
        epoch_id, epoch_id, scope["lane_id"], scope["generation"])
    published = {"token": publications[0]["token"], "generation": scope["generation"],
        "delivery_commit": epoch[0]["delivery_commit"], "receipt_digest": publications[0]["receipt_digest"]}
    if sum(row["event_type"] == "lane-published" and json.loads(row["payload_json"]) == published for row in events) != 1:
        raise ValueError("integration cleanup lost its publication completion event")
    review_ids = {json.loads(row["payload_json"])["job_id"] for row in events if row["event_type"] in
                  {"reconciliation-patch-enqueued", "integration-maintenance-enqueued"}}
    checksums = {json.loads(row["payload_json"]).get("digest") for row in events}
    return {"epoch": epoch[0], "membership": membership[0], "authority": owner,
        "publication": publications[0], "events": events,
        "builds": _rows(db, "SELECT * FROM epoch_builds WHERE epoch_id=? ORDER BY build_number", epoch_id),
        "selection": _rows(db, "SELECT * FROM epoch_candidates WHERE epoch_id=? ORDER BY position,candidate_id", epoch_id),
        "reviews": [_rows(db, "SELECT * FROM jobs WHERE id=?", job_id) for job_id in sorted(review_ids)],
        "review_memberships": [_rows(db, "SELECT * FROM lane_jobs WHERE job_id=?", job_id) for job_id in sorted(review_ids)],
        "review_attempts": [_rows(db, "SELECT * FROM attempts WHERE job_id=? ORDER BY id", job_id) for job_id in sorted(review_ids)],
        "artifacts": [_rows(db, "SELECT * FROM artifacts WHERE digest=?", checksum) for checksum in sorted(checksums - {None})],
        "metadata_owners": _rows(db, "SELECT * FROM events WHERE entity_type='owner-reservation' "
            "AND event_type='owner-reserved' AND json_extract(payload_json,'$.owner')=? ORDER BY id",
            "metadata-correction-" + epoch_id)}


def _targets(db, boundary, scope, repo):
    events = boundary["events"]
    targets, unapplied = [], []
    for admitted, applied, spent, policy in PROTOCOLS:
        for record in (row for row in events if row["event_type"] == admitted):
            checksum = json.loads(record["payload_json"])["digest"]
            value = json.loads(checkpoints.artifact(db, checksum).read_text())
            metadata = admitted == correction.EVENT
            state = value["state"] if metadata else value["subject"]["state"]
            if ((value.get("contract") if metadata else value.get("policy")) != policy
                    or state["scope"] != scope or state["epoch"]["id"] != boundary["epoch"]["id"]
                    or state["epoch"]["base_commit"] != boundary["epoch"]["base_commit"]):
                raise ValueError("integration reservation receipt changed its historical scope")
            selected = ([r["candidate_id"] for r in state["selected"] if r["disposition"] == "selected"]
                        if metadata else state["candidate_ids"])
            if selected != [r["candidate_id"] for r in boundary["selection"] if r["disposition"] == "selected"]:
                raise ValueError("integration reservation receipt changed its selected candidates")
            paths = sorted(value["patch"]["files"])
            if (not 1 <= len(paths) <= 4 or any(not isinstance(path, str) or not path
                    or PurePosixPath(path).is_absolute() or ".." in path.split("/") for path in paths)
                    or metadata and paths != sorted(correction.FILES)):
                raise ValueError("integration reservation receipt has invalid exact paths")
            owner = "metadata-correction-" + state["epoch"]["id"] if metadata else value["job_id"]
            if not metadata:
                row = db.execute("SELECT kind,status,job_json FROM jobs WHERE id=?", (owner,)).fetchone()
                member = db.execute("SELECT lane_id,generation,role FROM lane_jobs WHERE job_id=?", (owner,)).fetchone()
                enqueued = [json.loads(r["payload_json"]) for r in events
                            if r["event_type"] == admitted.replace("-admitted", "-enqueued")
                            and json.loads(r["payload_json"]).get("job_id") == owner]
                if (row is None or row["kind"] != "supervisor" or member is None
                        or tuple(member) != (scope["lane_id"], scope["generation"], "review")
                        or value["approval"]["job"]["id"] != owner or len(enqueued) != 1
                        or enqueued[0]["job_digest"] != review.digest(json.loads(row["job_json"]))
                        or enqueued[0]["subject_digest"] != review.digest(value["subject"])
                        or json.loads(row["job_json"])["scope"] != paths
                        or json.loads(row["job_json"])["job_id"] != owner):
                    raise ValueError("integration reservation lost its retained approval owner")
            digest = review.digest(value)
            matches = [row for row in events if row["event_type"] == applied
                       and json.loads(row["payload_json"]).get("ticket_digest") == digest]
            if not matches:
                unapplied.append({"owner": owner, "admission_digest": checksum})
                continue
            if len(matches) != 1:
                raise ValueError("integration reservation has ambiguous application receipts")
            if not metadata and (row["status"] != "investigated" or any(r[0] in store.LIVE_ATTEMPT_STATES
                    for r in db.execute("SELECT stage FROM attempts WHERE job_id=?", (owner,)))):
                raise ValueError("applied integration reservation still has an active approval")
            application = json.loads(matches[0]["payload_json"])
            expected = {"ticket_digest": digest, "build_id": application["build_id"]}
            reservations = [r for r in events if r["event_type"] == spent and json.loads(r["payload_json"]) == expected]
            completion = [r for r in events if r["event_type"] == "publication-completed"
                          and r["entity_id"] == boundary["publication"]["build_id"]]
            if (len(reservations) != 1 or len(completion) != 1
                    or not any(row["id"] == application["build_id"] for row in boundary["builds"])
                    or not record["id"] < reservations[0]["id"] < matches[0]["id"] < completion[0]["id"]):
                raise ValueError("integration reservation lost its exact reserved application")
            publisher.exact_commit(repo, application["commit"])
            if publisher.git(repo, "rev-parse", application["commit"] + "^{tree}") != application["tree"]:
                raise ValueError("integration reservation application tree changed")
            publisher.git(repo, "merge-base", "--is-ancestor", application["commit"], boundary["epoch"]["delivery_commit"])
            for path in paths:
                if metadata and not db.execute("SELECT 1 FROM events WHERE entity_type='owner-reservation' "
                        "AND entity_id=? AND event_type='owner-reserved' AND json_extract(payload_json,'$.owner')=? AND id<?",
                        ("path:" + path, owner, completion[0]["id"])).fetchone():
                    raise ValueError("metadata reservation lacks its retained exact owner event")
                targets.append({"claim_key": "path:" + path, "owner": owner, "admission_digest": checksum,
                    "ticket_digest": digest, "authorization_event_id": record["id"], "applied_event_id": matches[0]["id"]})
    known = {item["owner"] for item in targets + unapplied}
    for record in events:
        if record["event_type"] not in {"reconciliation-patch-enqueued", "integration-maintenance-enqueued"}:
            continue
        owner = json.loads(record["payload_json"])["job_id"]
        if owner not in known:
            unapplied.append({"owner": owner, "enqueue_event_id": record["id"], "reason": "no admitted application"})
            known.add(owner)
    return targets, unapplied


def release_published(database, epoch_id, repo, *, lane_id, generation, authority, check_only=False):
    """Keep proof/history intact; never release a replacement owner's reservation."""
    database, repo = Path(database), Path(repo)
    scope = {"lane_id": lane_id, "generation": generation, "authority": authority}
    with closing(store.connect(database)) as db:
        db.execute("BEGIN")
        boundary = _snapshot(db, epoch_id, scope)
        publication = boundary["publication"]
        publisher.require_completed_receipt(db, database, epoch_id, boundary["epoch"]["delivery_commit"],
                                            publication["receipt_digest"], repo)
        try:
            targets, unapplied = _targets(db, boundary, scope, repo)
        except (KeyError, TypeError, AttributeError) as error:
            raise ValueError("malformed retained integration reservation proof") from error
        previous = [json.loads(row["payload_json"]) for row in boundary["events"] if row["event_type"] == EVENT]
        binding = {"contract": CONTRACT, "epoch_id": epoch_id, **scope,
            "publication_token": publication["token"], "publication_receipt_digest": publication["receipt_digest"],
            "delivery_commit": boundary["epoch"]["delivery_commit"], "targets": targets, "retained_unapplied": unapplied}
        if previous:
            if len(previous) != 1 or any(previous[0].get(key) != value for key, value in binding.items()):
                raise ValueError("integration reservation cleanup receipt changed")
            return {**previous[0], "status": "already-cleaned"}
        db.rollback()
        with db:
            db.execute("BEGIN" if check_only else "BEGIN IMMEDIATE")
            if _snapshot(db, epoch_id, scope) != boundary:
                raise ValueError("integration publication boundary changed during cleanup preparation")
            released, absent, changed, transferred = [], [], [], []
            for target in targets:
                current = db.execute("SELECT owner FROM owner_reservations WHERE claim_key=?", (target["claim_key"],)).fetchone()
                if not current:
                    absent.append(target)
                elif current[0] != target["owner"]:
                    known = any(item["claim_key"] == target["claim_key"] and item["owner"] == current[0]
                                and item["applied_event_id"] > target["applied_event_id"] for item in targets)
                    (transferred if known else changed).append({**target, "current_owner": current[0]})
                else:
                    released.append(target)
                    if not check_only:
                        db.execute("DELETE FROM owner_reservations WHERE claim_key=? AND owner=?",
                                   (target["claim_key"], target["owner"]))
            result = {**binding, "status": "owner-changed" if changed else "released", "released": released,
                      "already_absent": absent, "owner_changed": changed, "already_transferred": transferred}
            if not check_only:
                store.record_event(db, "epoch", epoch_id, EVENT, result)
            return {**result, "status": "checked"} if check_only else result
