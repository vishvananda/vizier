"""Recheck a retained intake approval after an admission-tooling fix."""

from contextlib import closing

import card_agent_store as store
import card_agent_worksets as intake
from card_agent_review import bounded_text, digest


def recheck(database, source_id, repo, *, reason):
    bounded_text(reason, "recheck reason", 2000)
    if not reason.strip():
        raise ValueError("recheck requires a reason")
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        workset = db.execute("SELECT * FROM card_worksets WHERE source_id=?", (source_id,)).fetchone()
        if not workset:
            raise ValueError("unknown workset")
        intake.authority(db, None, workset["base_commit"])
        if db.execute("SELECT 1 FROM canary_runs WHERE status='running'").fetchone():
            raise ValueError("recheck requires a stopped coordinator")
        if workset["status"] != "parked" or workset["implementation_job_id"] is not None:
            raise ValueError("recheck requires a parked, never-admitted assignment")
        plan, result, _ = intake.reviewed(db, workset, repo)
        if result["decision"] != "admit":
            raise ValueError("recheck cannot override an intake refusal or foundation gap")
        assignment = intake.contract.checked_assignment(plan, result, repo)
        waiting = intake.blockers(db, assignment, source_id)
        status = "owner-conflict" if waiting else "ready"
        db.execute("UPDATE card_worksets SET status=?,reason=?,updated_at=? WHERE source_id=?",
                   (status, "; ".join(waiting), store.now(), source_id))
        store.record_event(db, "workset", source_id, "workset-admission-rechecked", {
            "reason": reason, "prior_reason": workset["reason"], "status": status,
            "review_job_id": workset["review_job_id"], "assignment_digest": digest(assignment),
        })
        return dict(db.execute("SELECT * FROM card_worksets WHERE source_id=?", (source_id,)).fetchone())
