"""Close blocked, unissued intake without holding a settled cohort hostage.

This grants no work and releases no ownership. Deferred sources and reviews
remain members of the same generation and consume its original admission
budget. A future generation must explicitly reconcile them before admission.
"""

from contextlib import closing
import json

import card_agent_lanes as lanes
import card_agent_store as store
from card_agent_review import digest
from card_agent_workset_batch import lane_cohort


def defer_blocked(database, lane_id, generation, authority):
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        saved = lanes.require_lane(db, lane_id, generation, authority)
        if saved["active_epoch_id"] is not None or lane_cohort(db, lane_id, generation)["status"] == "admitting":
            return []
        # An editor, validator or reviewer still in flight may remove the
        # blocker. Let that owned work finish before drawing this boundary.
        if db.execute("SELECT 1 FROM jobs j JOIN lane_jobs m ON m.job_id=j.id "
                "WHERE m.lane_id=? AND m.generation=? AND m.role IN ('work','review') "
                "AND j.status IN ('queued','blocked-base','leased','candidate-unverified','validating') LIMIT 1",
                (lane_id, generation)).fetchone():
            return []
        candidates = [row[0] for row in db.execute("SELECT c.id FROM candidates c JOIN jobs j ON j.id=c.job_id "
            "JOIN lane_jobs m ON m.job_id=j.id WHERE m.lane_id=? AND m.generation=? AND m.role='work' "
            "AND j.status='verified-candidate' AND c.status='verified' "
            "AND c.generation=(SELECT MAX(n.generation) FROM candidates n WHERE n.job_id=j.id) ORDER BY c.id",
            (lane_id, generation))]
        if not candidates:
            return []
        pending = db.execute("SELECT w.* FROM card_worksets w JOIN lane_jobs m ON m.job_id=w.source_id "
            "WHERE m.lane_id=? AND m.generation=? AND w.implementation_job_id IS NULL "
            "AND w.status IN ('owner-conflict','capacity') ORDER BY w.source_id", (lane_id, generation)).fetchall()
        deferred = []
        for entry in pending:
            lanes.require_job_membership(db, entry["review_job_id"], lane_id, generation, authority)
            review = db.execute("SELECT * FROM jobs WHERE id=?", (entry["review_job_id"],)).fetchone()
            if review["status"] != "investigated" or not review["result_json"] or not entry["reason"]:
                continue
            receipt = db.execute("SELECT id,payload_json FROM events WHERE entity_type='job' AND entity_id=? "
                "AND event_type='supervisor-finished' ORDER BY id DESC LIMIT 1", (review["id"],)).fetchone()
            if not receipt:
                continue
            reason = "Deferred blocked intake until next cohort: " + entry["reason"]
            store.record_event(db, "workset", entry["source_id"], "lane-intake-deferred", {
                "lane_id": lane_id, "generation": generation, "base_commit": saved["base_commit"],
                "previous_workset": dict(entry), "review_event_id": receipt["id"],
                "review_receipt": json.loads(receipt["payload_json"]),
                "review_result_digest": digest(json.loads(review["result_json"])),
                "ready_candidates": candidates, "reason": reason,
                "ownership_released": False, "retry_granted": False,
            })
            db.execute("UPDATE card_worksets SET status='parked',reason=?,updated_at=? WHERE source_id=?",
                       (reason[:2000], store.now(), entry["source_id"]))
            deferred.append(entry["source_id"])
        return deferred
