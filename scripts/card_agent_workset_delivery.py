"""One replacement delivery for an intake cancelled before its executor started."""

from contextlib import closing
import json

import card_agent_store as store
import card_agent_worksets as intake
from card_agent_review import digest


def redeliver(database, source_id, base, *, owner=None, reason, lane_id=None, generation=None):
    if not isinstance(reason, str) or not 1 <= len(reason.strip()) <= 500:
        raise ValueError("redelivery requires a reason of at most 500 characters")
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        intake.authority(db, owner, base, lane_id=lane_id, generation=generation)
        intake.require_membership(db, source_id, lane_id, generation, owner)
        entry = db.execute("SELECT * FROM card_worksets WHERE source_id=?", (source_id,)).fetchone()
        if (not entry or entry["base_commit"] != base or entry["implementation_job_id"]
                or entry["status"] not in {"reviewing", "parked"}):
            raise ValueError("redelivery requires unadmitted intake on the current base")
        if db.execute("SELECT 1 FROM events WHERE entity_type='workset' AND entity_id=? "
                      "AND event_type='workset-review-redelivered'", (source_id,)).fetchone():
            raise ValueError("workset delivery retry exhausted")
        old = db.execute("SELECT * FROM jobs WHERE id=?", (entry["review_job_id"],)).fetchone()
        intake.require_membership(db, old["id"], lane_id, generation, owner)
        peers = db.execute("SELECT * FROM card_worksets WHERE review_job_id=?", (old["id"],)).fetchall()
        for peer in peers:
            intake.require_membership(db, peer["source_id"], lane_id, generation, owner)
            intake.require_source_pins(db, peer["source_id"], lane_id, generation)
            if peer["implementation_job_id"] or peer["status"] not in {"reviewing", "parked"}:
                raise ValueError("review peer was already collected or admitted")
            if db.execute("SELECT 1 FROM events WHERE entity_type='workset' AND entity_id=? "
                          "AND event_type='workset-review-redelivered'", (peer["source_id"],)).fetchone():
                raise ValueError("workset delivery retry exhausted")
        attempts = db.execute("SELECT * FROM attempts WHERE job_id=?", (old["id"],)).fetchall()
        if (old["status"] not in {"queued", "needs_review"} or old["result_json"]
                or len(attempts) != 1 or attempts[0]["stage"] != "executor-failed"
                or attempts[0]["finished_at"] is None
                or json.loads(attempts[0]["state_json"]).get("reason") != "job lease expired"):
            raise ValueError("review was not cancelled before execution")
        stages = [json.loads(row[0]) for row in db.execute(
            "SELECT payload_json FROM events WHERE entity_type='attempt' AND entity_id=? "
            "AND event_type='attempt-stage' ORDER BY id", (attempts[0]["id"],))]
        if stages != [{"from": "leased", "to": "executor-failed"}]:
            raise ValueError("review execution started; cannot redeliver")
        if db.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? "
                      "AND event_type='supervisor-finished'", (old["id"],)).fetchone():
            raise ValueError("review already produced a receipt")
        for peer in peers:
            saved, _ = intake.source(db, peer["source_id"], base)
            if digest(saved) != peer["source_digest"]:
                raise ValueError("source changed before review delivery")
        count = db.execute("SELECT COUNT(DISTINCT j.id) FROM card_worksets w JOIN jobs j ON j.id=w.review_job_id "
                           "WHERE j.status IN ('queued','leased') AND j.id<>?", (old["id"],)).fetchone()[0]
        if count >= intake.MAX_PENDING_REVIEWS:
            raise ValueError("workset review capacity reserved for publication")
        if lane_id is not None and db.execute(
                "SELECT 1 FROM card_worksets w JOIN jobs j ON j.id=w.review_job_id "
                "JOIN lane_jobs m ON m.job_id=j.id WHERE j.status IN ('queued','leased') AND j.id<>? "
                "AND m.lane_id=? AND m.generation=?", (old["id"], lane_id, generation)).fetchone():
            raise ValueError("lane already has its pending intake review")
        plan = json.loads(old["job_json"])
        plan["job_id"] += "-delivery1"
        from card_agent_workset_batch_contract import CONTRACT as BATCH, parse_job as parse_batch
        (parse_batch if plan["contract"] == BATCH else intake.contract.parse_job)(plan)
        stamp = store.now()
        db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                   "VALUES(?,?,'supervisor','D',1,'queued',?,?,?)",
                   (plan["job_id"], old["wave_id"], store.canonical_json(plan), stamp, stamp))
        if lane_id is not None:
            from card_agent_lanes import bind_jobs
            bind_jobs(db, lane_id, generation, [plan["job_id"]], owner, role="review")
        db.execute("UPDATE jobs SET status='needs_review',updated_at=? WHERE id=?", (stamp, old["id"]))
        db.execute("UPDATE card_worksets SET review_job_id=?,status='reviewing',reason='',updated_at=? WHERE review_job_id=?",
                   (plan["job_id"], stamp, old["id"]))
        for peer in peers:
            store.record_event(db, "workset", peer["source_id"], "workset-review-redelivered", {
                "reason": reason, "previous_review_job_id": old["id"], "review_job_id": plan["job_id"],
                "previous_job_digest": digest(json.loads(old["job_json"])), "job_digest": digest(plan),
                "retained_attempt": dict(attempts[0]), "source_digest": peer["source_digest"],
            })
        return {"source_id": source_id, "review_job_id": plan["job_id"], "status": "reviewing"}
