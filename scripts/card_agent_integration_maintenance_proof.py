"""Positive test-only scope and two-cycle history for maintenance v2."""

from collections import Counter
import json
import re

import card_agent_contract as card
import card_agent_publish as publisher
import card_agent_review as review
import card_agent_store as store
import card_agent_epoch_checkpoint as checkpoints
import card_agent_reconciliation_patch_proof as shared
from card_agent_integration_maintenance_contract import ENQUEUED, ADMITTED, APPLIED, REVIEW, POLICY

MAX_CYCLES = 2
REVIEW_LIMIT = 8


def cycle_events(db, epoch_id):
    records = shared.rows(db, "SELECT * FROM events WHERE entity_type='epoch' AND entity_id=? "
                          "AND event_type=? ORDER BY id", epoch_id, ENQUEUED)
    if len(records) > MAX_CYCLES or [json.loads(row["payload_json"]).get("cycle") for row in records] != list(range(1, len(records) + 1)):
        raise ValueError("maintenance cycle history is invalid or exhausted")
    return records


def subject(db, epoch_id, scope, *, proposal_id=None):
    records = cycle_events(db, epoch_id)
    own = [row for row in records if json.loads(row["payload_json"]).get("job_id") == proposal_id]
    if proposal_id and (len(own) != 1 or own[0] != records[-1]):
        raise ValueError("maintenance approval is not the exact latest reserved cycle")
    previous = records[:-1] if own else records
    if len(previous) >= MAX_CYCLES:
        raise ValueError("maintenance cycle allowance exhausted")
    saved = shared._subject(db, epoch_id, scope, proposal_id=proposal_id,
        review_limit=REVIEW_LIMIT, event_prefix="integration-maintenance-", stage_failure=True)
    failed_gate = next(stage for stage in saved["failed_report"]["stages"]
                       if stage.get("stage") == "rebase-production-gate" and stage.get("status") == "failed")
    gate = json.loads(publisher.describe_registered(db, failed_gate["gate_report"]).read_text())
    stages = gate.get("stages", [])
    if isinstance(stages, dict):
        stages = [{"name": name, **stage} for name, stage in stages.items()]
    saved["failure_summary"]["failed_stages"] = [{"name": stage.get("name"), "result_code": stage.get("result_code")}
        for stage in stages if isinstance(stage, dict) and stage.get("result_code") not in {None, 0}][:20]
    log = checkpoints.artifact(db, saved["failure_summary"]["log_digest"])
    with log.open("rb") as stream:
        stream.seek(max(0, log.stat().st_size - 4000))
        saved["failure_summary"]["log_tail"] = stream.read(4000).decode("utf-8", errors="replace")
    prior = shared.rows(db, "SELECT * FROM events WHERE entity_type='epoch' AND entity_id=? "
        "AND event_type LIKE 'integration-maintenance-%' AND id<? ORDER BY id",
        epoch_id, own[0]["id"] if own else 9223372036854775807)
    saved["prior_events"] = sorted([*saved["prior_events"], *map(shared.compact, prior)], key=lambda row: row["id"])
    saved["cycle"] = len(previous) + 1
    saved["previous_maintenance"] = []
    for row in prior:
        if row["event_type"] != ADMITTED:
            continue
        checksum = json.loads(row["payload_json"])["digest"]
        value = json.loads(checkpoints.artifact(db, checksum).read_text())
        applied = [event for event in prior if event["event_type"] == APPLIED
                   and json.loads(event["payload_json"]).get("ticket_digest") == checksum]
        if applied:
            if len(applied) != 1 or value["subject"]["state"] != saved["state"] or value["policy"] != POLICY:
                raise ValueError("previous maintenance application changed its lane subject")
            from card_agent_integration_maintenance import require_prior_approval
            require_prior_approval(db, value)
            stage = json.loads(applied[0]["payload_json"])
            if (stage.get("commit"), stage.get("tree"), stage.get("status")) != (value["patch"]["commit"], value["patch"]["tree"], "passed"):
                raise ValueError("previous maintenance application differs from its approved patch")
            saved["artifacts"].append(checksum)
            saved["previous_maintenance"].append({"digest": checksum, "owner": value["job_id"],
                "commit": value["patch"]["commit"], "files": value["patch"]["files"], "applied": applied[0]})
    saved["artifacts"] = sorted(set(saved["artifacts"]))
    _review_budget(db, epoch_id)
    return saved


def _review_budget(db, epoch_id):
    records = shared.rows(db, "SELECT payload_json FROM events WHERE entity_type='epoch' AND entity_id=? AND event_type=?",
                          epoch_id, REVIEW)
    tagged = [json.loads(row["payload_json"])["job_id"] for row in records]
    history = shared.history(db, epoch_id)
    if len(tagged) != len(set(tagged)) or len(tagged) > MAX_CYCLES or not set(tagged) <= set(history) or len(set(history) - set(tagged)) > 6 or len(history) >= REVIEW_LIMIT:
        raise ValueError("maintenance final review budget exhausted or unbound")


def check_continuations(db, value):
    saved = value["subject"]
    records = cycle_events(db, saved["state"]["epoch"]["id"])
    own = [json.loads(row["payload_json"]) for row in records if json.loads(row["payload_json"]).get("job_id") == value["job_id"]]
    if len(own) != 1 or own[0] != {"failed_build_id": saved["failed_build"]["id"], "job_id": value["job_id"],
            "job_digest": own[0]["job_digest"],
            "subject_digest": review.digest(saved), "cycle": saved["cycle"]}:
        raise ValueError("maintenance admission lost its reserved cycle")
    row = db.execute("SELECT job_json FROM jobs WHERE id=?", (value["job_id"],)).fetchone()
    if not row or review.digest(json.loads(row[0])) != own[0]["job_digest"]:
        raise ValueError("maintenance cycle changed its approval job")


def _file_proof(repo, parent, commit, path, before, after):
    # The grant is proved Rust cfg(test) regions; web tests left with the hosted service (2026-12-04).
    if Counter(re.findall(r"\bfn\s+(\w+)\s*\(", before)) - Counter(re.findall(r"\bfn\s+(\w+)\s*\(", after)):
        raise ValueError("maintenance patch deletes an existing Rust test or helper")
    return shared._rust_file_proof(repo, parent, commit, path, before, after)


def patch_proof(repo, saved, commit, tests):
    card.validate_strings(tests, "maintenance tests", minimum=1, maximum=8)
    from card_agent_rust_test import parse
    if tests != sorted(set(tests)):
        raise ValueError("maintenance tests must be sorted and unique")
    for name in tests:
        parse(name)
    value = shared._patch_proof(repo, saved, commit, tests, _file_proof, POLICY)
    for previous in saved.get("previous_maintenance", []):
        publisher.git(repo, "merge-base", "--is-ancestor", previous["commit"], value["parent"])
    return value


def claims(db, patch, owner, saved):
    for path in patch["files"]:
        key = "path:" + path
        if db.execute("SELECT 1 FROM claims WHERE claim_key=?", (key,)).fetchone():
            raise ValueError("maintenance path has a candidate owner")
        row = db.execute("SELECT * FROM owner_reservations WHERE claim_key=?", (key,)).fetchone()
        previous = [item for item in saved["previous_maintenance"] if item["owner"] == (row["owner"] if row else None) and path in item["files"]]
        if row and (row["expires_epoch"] is not None or row["owner"] != owner and (owner is not None or len(previous) != 1)):
            raise ValueError("maintenance path has a foreign owner reservation")
        if owner is not None and row is None:
            raise ValueError("maintenance lost its exact path reservation")


def reserve_paths(db, patch, owner, saved, stamp):
    claims(db, patch, None, saved)
    transferred = []
    for path in patch["files"]:
        key = "path:" + path
        row = db.execute("SELECT * FROM owner_reservations WHERE claim_key=?", (key,)).fetchone()
        if row:
            transferred.append(dict(row))
            if db.execute("UPDATE owner_reservations SET owner=?,reason=?,updated_at=? WHERE claim_key=? AND owner=? AND expires_epoch IS NULL",
                (owner, POLICY + " exact patch review/application", stamp, key, row["owner"])).rowcount != 1:
                raise ValueError("maintenance reservation transfer lost its owner CAS")
        else:
            db.execute("INSERT INTO owner_reservations(claim_key,owner,reason,expires_epoch,created_at,updated_at) VALUES(?,?,?,NULL,?,?)",
                (key, owner, POLICY + " exact patch review/application", stamp, stamp))
    if transferred:
        store.record_event(db, "job", owner, "integration-maintenance-reservations-transferred",
                           {"subject_digest": review.digest(saved), "previous": transferred})
