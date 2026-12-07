"""One authority-classified evidence-only review of an unchanged frozen target.

Classification is not acceptance. Only the independent new review can discharge
the original findings. Capture receipts must originate in the trusted producer;
neither a model report nor a candidate-only measurement is attachment authority.
"""
from contextlib import closing
import json
from pathlib import Path

import card_agent_lane_owner_evidence as unchanged
import card_agent_store as store
from card_agent_contract import bounded_text
from card_agent_epoch_checkpoint import artifact
from card_agent_review import digest

EVENT = "epoch-performance-evidence-authorized"
CAPTURE = "epoch-performance-captured"
CLASSIFICATION = "card-epoch-performance-classification-v1"
LABEL = "exact-target-runtime-performance"


def ticket(db, epoch_id):
    row = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
        "AND event_type=? ORDER BY id DESC LIMIT 1", (epoch_id, EVENT)).fetchone()
    return json.loads(row[0]) if row else None


def boundary(db, epoch_id, review_id, scope, **options):
    return unchanged.boundary(db, epoch_id, review_id, scope, purpose="runtime-performance", **options)


def classify(value, state):
    keys = {"contract", "scope", "epoch_id", "review_id", "review_digest", "target", "tree",
            "findings", "approved_by", "reason"}
    if not isinstance(value, dict) or set(value) != keys or value["contract"] != CLASSIFICATION:
        raise ValueError("invalid explicit runtime-performance classification")
    for key, maximum in (("approved_by", 200), ("reason", 1500)):
        bounded_text(value[key], key, maximum)
        if not value[key].strip():
            raise ValueError("classification needs a named approver and reason")
    receipt = json.loads(state["review"]["result_json"])
    expected = {"scope": state["scope"], "epoch_id": state["epoch"]["id"],
        "review_id": state["review"]["id"], "review_digest": digest(receipt),
        "target": state["checkpoint"]["target"], "tree": state["checkpoint"]["tree"]}
    if any(value[key] != entry for key, entry in expected.items()):
        raise ValueError("classification differs from exact review, authority or target")
    blocking = [digest(f) for f in receipt["result"]["findings"] if f["severity"] == "blocking"]
    entries = value["findings"]
    if not isinstance(entries, list) or len(entries) != len(blocking) or not entries:
        raise ValueError("every blocking finding requires explicit classification")
    for entry in entries:
        if (not isinstance(entry, dict) or set(entry) != {"finding_digest", "decision", "workloads"}
                or entry["decision"] != "evidence-only/runtime-performance"
                or entry["workloads"] != ["ptap"]):
            raise ValueError("unsupported performance obligation; this producer currently supports ptap only")
    if sorted(e["finding_digest"] for e in entries) != sorted(blocking) or len(set(blocking)) != len(blocking):
        raise ValueError("unclassified or duplicated blocking findings")
    return value


def capture_record(db, epoch_id, checksum, state, classification):
    from card_agent_epoch_performance_capture import verify
    row = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
        "AND event_type=? AND json_extract(payload_json,'$.digest')=?", (epoch_id, CAPTURE, checksum)).fetchone()
    if not row:
        raise ValueError("performance evidence lacks its trusted capture completion")
    record = json.loads(artifact(db, checksum).read_text())
    import card_agent_fleet_resources as fleet
    reservation = record["reservation"]
    started = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
        "AND event_type='epoch-performance-capture-started' AND json_extract(payload_json,'$.token')=?",
        (epoch_id, reservation["token"])).fetchone()
    started = json.loads(started[0]) if started else None
    if (not started or started.get("owner") != reservation["owner"]
            or started.get("classification_digest") != digest(classification)
            or started.get("boundary_digest") != state["boundary_digest"]
            or reservation["owner"]["stage"] != "epoch-performance:" + epoch_id):
        raise ValueError("performance capture lost its exact trusted launch intent")
    resource = fleet.records(db).get(reservation["token"])
    if (not resource or resource["reservation"]["owner"] != reservation["owner"]
            or resource["reservation"]["authority"] != state["scope"]["authority"]
            or resource["reservation"]["resources"] != {"validator": 1} or not resource["release"]):
        raise ValueError("performance capture lacks completed trusted validator ownership")
    event = json.loads(row[0])
    if (event != {"digest": checksum, "classification_digest": digest(classification),
                 "boundary_digest": state["boundary_digest"]}
            or record["classification"] != classification or record["boundary_digest"] != state["boundary_digest"]):
        raise ValueError("performance capture is not bound to this classification and boundary")
    verify(record)
    return record


def evidence_items(state, classification, record):
    from card_agent_review_evidence import attachment
    from card_agent_epoch_performance_capture import verify
    checkpoint = state["checkpoint"]
    content = {"classification": classification, "original_review": json.loads(state["review"]["result_json"]),
        "capture": record, "measurement": verify(record), "scope_limit": "Evidence only; no semantic finding is waived. Independently review the original findings, "
        "classification and exact-target measurement. No performance-change claim or acceptance authority is supplied."}
    return [attachment(LABEL, "exact-target-performance.json", store.canonical_json(content).encode(),
        {"target_commit": checkpoint["target"], "target_tree": checkpoint["tree"]})]


def authorize(database, epoch_id, review_id, repo, classification, capture_digest, *, authority, lane_id, generation):
    from card_agent_review_evidence import binding
    from card_agent_semantic_gate import review_job
    scope = {"authority": authority, "lane_id": lane_id, "generation": generation}
    with closing(store.connect(database)) as db:
        old = ticket(db, epoch_id)
        state = boundary(db, epoch_id, review_id, scope, paused=True,
            build_id=old["state"]["build"]["id"] if old else None)
        classify(classification, state)
        record = capture_record(db, epoch_id, capture_digest, state, classification)
        if old:
            if old["state"] != state or old["classification"] != classification or old["capture_digest"] != capture_digest:
                raise ValueError("epoch performance allowance already issued for another attachment")
            return {"status": "authorized", "review_id": old["next_review"]["job_id"], "ticket_digest": digest(old)}
        original = json.loads(state["review"]["job_json"])
        if any(entry["label"] == LABEL for entry in original["evidence"]):
            raise ValueError("performance review allowance is already consumed")
        checkpoint = state["checkpoint"]
        target = binding(Path(repo), checkpoint["publication_base"], checkpoint["target"])
        if target["target_tree"] != checkpoint["tree"]:
            raise ValueError("performance evidence target tree changed")
        evidence = evidence_items(state, classification, record)
        integration = json.loads(original["evidence"][0]["content"])
        next_review = review_job(Path(repo), target["base_commit"], checkpoint["target"], original["subject"],
            original["lineage_id"], integration["checks"], retained_evidence=[*original["evidence"][1:], *evidence])
        prepared = {"state": state, "classification": classification, "capture_digest": capture_digest,
            "prior_review_ids": unchanged.review_ids(db, epoch_id), "next_review": next_review, "evidence": evidence}
        with db:
            db.execute("BEGIN IMMEDIATE")
            if (ticket(db, epoch_id) or boundary(db, epoch_id, review_id, scope, paused=True) != state
                    or unchanged.review_ids(db, epoch_id) != prepared["prior_review_ids"]):
                raise ValueError("performance boundary changed during authorization")
            capture_record(db, epoch_id, capture_digest, state, classification)
            store.record_event(db, "epoch", epoch_id, EVENT, prepared)
    return {"status": "authorized", "review_id": next_review["job_id"], "ticket_digest": digest(prepared)}


def checked(db, value):
    state = value["state"]
    if boundary(db, state["epoch"]["id"], state["review"]["id"], state["scope"], build_id=state["build"]["id"]) != state:
        raise ValueError("performance evidence lost its unchanged lane boundary")
    classify(value["classification"], state)
    capture_record(db, state["epoch"]["id"], value["capture_digest"], state, value["classification"])
    if unchanged.review_ids(db, state["epoch"]["id"]) != value["prior_review_ids"]:
        raise ValueError("performance review allowance is already consumed")


def can_resume(db, epoch_id, build_id):
    from card_agent_lane_resume import can_resume as retained_evidence_can_resume
    return retained_evidence_can_resume(db, epoch_id, build_id, ticket=ticket, checked=checked)


def items(db, epoch_id, scope):
    value = ticket(db, epoch_id)
    if value is None:
        return None
    checkpoint = value["state"]["checkpoint"]
    if (scope["target_commit"], scope["target_tree"]) != (checkpoint["target"], checkpoint["tree"]):
        raise ValueError("performance attachment cannot follow a changed integration target")
    capture_record(db, epoch_id, value["capture_digest"], value["state"], value["classification"])
    # Freeze all previous evidence verbatim, including candidate-only coverage.
    return value["next_review"]["evidence"][1:]


def review_authorization(db, job):
    value = ticket(db, job["lineage_id"][6:]) if job["lineage_id"].startswith("epoch-") else None
    if value is None or value["next_review"]["job_id"] != job["job_id"]:
        return None
    checked(db, value)
    if value["next_review"] != job:
        raise ValueError("performance evidence changed its exact next review")
    return {"approved_by": value["classification"]["approved_by"], "prior_review_ids": value["prior_review_ids"],
        "reason": value["classification"]["reason"] + " [performance-evidence " + digest(value) + "]"}


def require_enqueue(db, job, authorization, checksum, scope):
    value = ticket(db, job["lineage_id"][6:])
    if (value is None or digest(value) != checksum or value["state"]["scope"] != scope
            or review_authorization(db, job) != authorization):
        raise ValueError("performance enqueue requires its exact one-use lane ticket")
