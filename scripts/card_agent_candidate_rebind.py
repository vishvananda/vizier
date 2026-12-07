"""Rebind one unissued candidate retry after an executor-upgrade preparation failure."""

from contextlib import closing
import json

import card_agent_store as store
from card_agent_candidate_upgrade import (
    PIN_FAILURE, require_preexecution, require_source, require_unissued,
    require_upgrade_receipt, require_workflow_delta,
)
from card_agent_review import digest
from card_agent_semantic_gate import git


def rebind(database, job_id, repo, reason):
    if not isinstance(reason, str) or not 1 <= len(reason.strip()) <= 500:
        raise ValueError("rebind requires an operator reason of at most 500 characters")
    head = git(repo, "rev-parse", "HEAD")
    if git(repo, "status", "--porcelain"):
        raise ValueError("rebind requires a clean executor")
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        store.require_lease_authority(db, None)
        if not store.leasing_paused(db) or store.live_lease_count(db) or db.execute(
                "SELECT 1 FROM canary_runs WHERE status='running'").fetchone():
            raise ValueError("rebind requires a paused, quiescent queue")
        event = db.execute("SELECT * FROM events WHERE entity_type='job' AND entity_id=? "
                           "AND event_type IN ('candidate-retry-authorized','terminal-retry-authorized') "
                           "ORDER BY id DESC LIMIT 1", (job_id,)).fetchone()
        row = db.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
        if not event or event["event_type"] != "candidate-retry-authorized" or not row or row["status"] != "failed":
            raise ValueError("rebind requires a failed, authorized candidate continuation")
        approval = json.loads(event["payload_json"])
        if approval.get("preparation_failure") or db.execute(
                "SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? "
                "AND event_type='draft-continuation-issued' AND id>?", (job_id, event["id"])).fetchone():
            raise ValueError("candidate continuation was issued or already rebound")
        require_unissued(db, row, approval)
        attempt = db.execute("SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number DESC LIMIT 1", (job_id,)).fetchone()
        failed = db.execute("SELECT * FROM events WHERE entity_type='job' AND entity_id=? "
                            "AND event_type='job-failed' ORDER BY id DESC LIMIT 1", (job_id,)).fetchone()
        failure = json.loads(failed["payload_json"]) if failed else {}
        if (not attempt or attempt["attempt_number"] != approval["parent_attempt"]["attempt_number"] + 1
                or attempt["stage"] != "executor-failed" or not attempt["finished_at"]
                or failure.get("attempt_id") != attempt["id"] or failure.get("reason") != row["failure_reason"]
                or failure.get("worker") != attempt["worker"] or failed["id"] <= event["id"]
                or attempt["job_id"] != job_id or attempt["kind"] != row["kind"]
                or attempt["base_commit"] != json.loads(row["job_json"])["base_ref"]):
            raise ValueError("rebind requires exactly one failed pre-executor preparation")
        require_preexecution(db, row, attempt, event["id"])
        upgrades = db.execute("SELECT * FROM events WHERE event_type='workflow-upgrade-authorized' "
                              "ORDER BY id DESC").fetchall()
        receipt = None
        for upgrade in upgrades:
            if upgrade["id"] <= event["id"]:
                continue
            try:
                receipt = require_upgrade_receipt(db, upgrade, head)
                break
            except ValueError:
                continue
        if receipt is None:
            raise ValueError("rebind requires the recorded executor upgrade")
        require_workflow_delta(repo, approval["executor_commit"], head)
        require_source(db, row, approval, repo)
        if row["failure_reason"] == PIN_FAILURE and approval["executor_commit"] == head:
            raise ValueError("raw candidate preparation failure requires a changed executor pin")
        prior_pin = approval["executor_commit"]
        prior_digest = digest(approval)
        approval.update(executor_commit=head, next_attempt_number=attempt["attempt_number"] + 1,
                        preparation_failure=dict(attempt), rebound_from_event_id=event["id"],
                        rebound_upgrade=receipt, preparation_failure_event=dict(failed))
        store.record_event(db, "job", job_id, "candidate-retry-rebound", {
            "reason": reason, "prior_authorization": event["id"], "old_executor": prior_pin,
            "new_executor": head, "failed_attempt": attempt["id"],
            "prior_authorization_digest": prior_digest, "workflow_upgrade": receipt,
            "failure_event_id": failed["id"],
        })
        store.record_event(db, "job", job_id, "candidate-retry-authorized", approval)
        db.execute("UPDATE jobs SET status='queued',failure_reason=NULL,updated_at=? WHERE id=?", (store.now(), job_id))
        from card_agent_workset_retry_recovery import restore_in_transaction
        restore_in_transaction(db, job_id)
        return {"job_id": job_id, "status": "queued", "executor_commit": head,
                "candidate": approval["candidate"]["id"], "retained_failed_attempt": attempt["id"]}
