"""One validation continuation for the diagnosed dirty-tree ordering defect.

This spends no patch/model/review allowance. The original application and failed
build stay immutable; only its already-approved commit is restored and every
post-application check is rerun. A second validation failure is terminal here.
"""

import copy
import json
import re

import card_agent_epoch_checkpoint as checkpoints
import card_agent_reconciliation_patch as patch
import card_agent_review as review
import card_agent_store as store

EVENT = "reconciliation-validation-continuation-reserved"
POLICY = "reconciliation-clean-tree-continuation-v1"
FAILED_STAGE = "reconciliation-test-budget-policy"
DIAGNOSTIC = "ValueError: test-budget migration requires a clean disposable tree"


def _failure(db, value, build_id):
    """Validate immutable evidence without requiring this to remain latest."""
    saved, checksum = value["subject"], review.digest(value)
    epoch_id = saved["state"]["epoch"]["id"]
    row = db.execute("SELECT * FROM epoch_builds WHERE id=?", (build_id,)).fetchone()
    spent = patch.event(db, epoch_id, patch.SPENT)
    applied = patch.event(db, epoch_id, patch.APPLIED)
    if (row is None or row["epoch_id"] != epoch_id or row["status"] != "failed" or not row["finished_at"]
            or row["build_number"] != saved["failed_build"]["build_number"] + 1
            or spent != {"ticket_digest": checksum, "build_id": build_id}
            or applied != {"stage": patch.STAGE, "status": "passed", "ticket_digest": checksum,
                           "build_id": build_id, "commit": value["patch"]["commit"], "tree": value["patch"]["tree"]}):
        raise ValueError("validation continuation lost its exact failed applied build")
    report = json.loads(checkpoints.artifact(db, row["report_digest"]).read_text())
    checkpoint = saved["checkpoint"]
    expected = {"contract": "card-agent-epoch-build-report-v1", "schema_version": 1,
        "build_id": build_id, "epoch_id": epoch_id, "status": "failed", "reason": row["failure_reason"],
        "candidate_ids": saved["state"]["candidate_ids"], "frozen_base": saved["state"]["epoch"]["base_commit"],
        "publication_base": checkpoint["publication_base"], "rebase_count": 1,
        "semantic_reviews": checkpoint["semantic_reviews"], "delivery_commit": "", "delivery_tree": ""}
    if (any(report.get(key) != item for key, item in expected.items())
            or row["publication_base"] != checkpoint["publication_base"] or row["rebase_count"] != 1
            or row["delivery_commit"] or row["delivery_tree"] or report.get("operational_failure")
            or report.get("delivery_bundle") or report.get("bisect", {}).get("status") != "not-needed"
            or report.get("bisect", {}).get("gates") != 0):
        raise ValueError("validation continuation failure changed its checkpoint or attempted later work")
    prefix = checkpoint["stages"] + [applied]
    tail = ["reconciliation-required-tests",
        *("reconciliation-focused:" + item for item in expected["candidate_ids"]),
        "reconciliation-consolidation", "reconciliation-publication", "reconciliation-test-inventory",
        "reconciliation-required-test-inventory", FAILED_STAGE]
    stages = report.get("stages", [])
    if (not prefix or any(stage.get("status") != "passed" for stage in prefix)
            or stages[:len(prefix)] != prefix or [s.get("stage") for s in stages[len(prefix):]] != tail
            or any(stage.get("status") != "passed" for stage in stages[:-1])
            or stages[-1].get("status") != "failed" or stages[-1].get("failure_kind")
            or any(stage.get("gate_report") for stage in stages[len(prefix):])):
        raise ValueError("validation continuation requires only the exact final budget precondition failure")
    log = checkpoints.artifact(db, report.get("log_sha256")).read_text(errors="strict")
    exceptions = re.findall(r"^(?:[\w.]*Error|[\w.]*Exception):.*$", log, re.MULTILINE)
    if (exceptions != [DIAGNOSTIC] or 'card_agent_test_budget.py' not in log
            or not re.search(r"card_agent_test_budget\.py.*returned non-zero exit status 1\.$", report["reason"])):
        raise ValueError("validation continuation requires the registered exact clean-tree diagnostic")
    finished = patch.rows(db, "SELECT * FROM events WHERE entity_type='epoch-build' AND entity_id=? "
                          "AND event_type='epoch-build-failed' ORDER BY id", build_id)
    if (len(finished) != 1 or json.loads(finished[0]["payload_json"]) != {
            "report_digest": row["report_digest"], "delivery_commit": ""}):
        raise ValueError("validation continuation lost its terminal failure receipt")
    return {"failed_build": patch.compact(row), "failure_event": patch.compact(finished[0]),
            "report_digest": row["report_digest"], "log_digest": report["log_sha256"],
            "spent": spent, "applied": applied}


def proof(db, value, failed_build_id):
    """Return the one still-unspent diagnosed continuation, otherwise None."""
    epoch_id = value["subject"]["state"]["epoch"]["id"]
    if patch.event(db, epoch_id, EVENT) or patch.event(db, epoch_id, patch.REVIEW):
        return None
    latest = db.execute("SELECT id,status FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch_id,)).fetchone()
    if (latest is None or tuple(latest) != (failed_build_id, "failed")
            or patch.history(db, epoch_id) != value["subject"]["prior_review_ids"]
            or len(value["subject"]["prior_review_ids"]) >= patch.supervisor.AUTHORITY["max_epoch_reviews"]):
        return None
    try:
        return _failure(db, value, failed_build_id)
    except ValueError:
        return None


def prepared(db, value, checkpoint):
    """A restore instruction, not a fabricated passed checkpoint receipt."""
    epoch_id = value["subject"]["state"]["epoch"]["id"]
    spent = patch.event(db, epoch_id, patch.SPENT)
    if not spent or not proof(db, value, spent["build_id"]):
        return None
    if checkpoint != value["subject"]["checkpoint"]:
        raise ValueError("validation continuation changed its original retained checkpoint")
    restored = copy.deepcopy(checkpoint)
    restored.update(target=value["patch"]["commit"], tree=value["patch"]["tree"],
                    bundle_digest=value["bundle_digest"])
    restored["stages"].append(patch.event(db, epoch_id, patch.APPLIED))
    return {"checkpoint": restored, "apply": False, "validate": True,
            "resume_validation": True, "ticket": value}


def reserve(db, epoch_id, new_build_id):
    """Spend once atomically with the normal next build insertion."""
    value = patch.ticket(db, epoch_id)
    if not db.in_transaction or value is None:
        raise ValueError("validation continuation requires a retained ticket and writer transaction")
    patch.checked(db, value)
    spent = patch.event(db, epoch_id, patch.SPENT)
    evidence = proof(db, value, spent["build_id"]) if spent else None
    if evidence is None or new_build_id != f"{epoch_id}:build-{evidence['failed_build']['build_number'] + 1}":
        raise ValueError("validation continuation allowance is spent, stale or not its exact next build")
    scope = value["subject"]["state"]["scope"]
    patch.lanes.require_lane(db, **scope, epoch_id=epoch_id)
    patch._quiescent(db, scope["lane_id"])
    store.record_event(db, "epoch", epoch_id, EVENT, {"policy": POLICY, "ticket_digest": review.digest(value),
        "build_id": new_build_id, "evidence": evidence})


def check_reserved(db, value):
    """All subsequent ticket checks keep the failed continuation evidence exact."""
    epoch_id = value["subject"]["state"]["epoch"]["id"]
    records = patch.rows(db, "SELECT payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
                         "AND event_type=?", epoch_id, EVENT)
    if not records:
        return
    retained = json.loads(records[0]["payload_json"])
    evidence = retained.get("evidence", {})
    failed = evidence.get("failed_build", {})
    if (len(records) != 1 or retained.get("policy") != POLICY or retained.get("ticket_digest") != review.digest(value)
            or retained.get("build_id") != f"{epoch_id}:build-{failed.get('build_number', -2) + 1}"
            or _failure(db, value, failed.get("id")) != evidence):
        raise ValueError("validation continuation changed its immutable reservation or failed evidence")
