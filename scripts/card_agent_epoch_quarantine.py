"""Park attributable failed candidates while preserving a frozen epoch's survivors."""

from contextlib import closing
import json

import card_agent_store as store
from card_agent_review import digest


def event(db, epoch_id):
    return db.execute(
        "SELECT id,payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
        "AND event_type='epoch-quarantine-applied' ORDER BY id DESC LIMIT 1",
        (epoch_id,),
    ).fetchone()


def can_resume(db, epoch_id, failed_build_id):
    applied = event(db, epoch_id)
    if applied is None:
        return False
    payload = json.loads(applied["payload_json"])
    return payload["failed_build_id"] == failed_build_id


def apply(database, supervisor_job_id, *, authority=None, lane_id=None, generation=None):
    """Atomically remove only supervisor-attributed candidates from selection.

    The failed implementation and its claims remain durable. A later owner can
    supersede it explicitly; it cannot be silently selected into another epoch.
    """
    with closing(store.connect(database)) as db:
        store.create_schema(db)
        with db:
            db.execute("BEGIN IMMEDIATE")
            store.require_lease_authority(db, authority)
            from card_agent_epoch_repair import require_lane_epoch, require_lane_jobs
            from card_agent_supervisor_contract import context, parse_job
            row = db.execute("SELECT job_json FROM jobs WHERE id=?", (supervisor_job_id,)).fetchone()
            if not row:
                raise ValueError("unknown supervisor proposal")
            header, _ = context(parse_job(json.loads(row["job_json"])))
            require_lane_epoch(db, header["epoch_id"], lane_id, generation, authority=authority)
            require_lane_jobs(db, lane_id, generation, [supervisor_job_id], authority=authority)
            require_lane_jobs(db, lane_id, generation, [header["review_id"]],
                              authority=authority, executable=False)
            existing = db.execute(
                "SELECT epoch_id,candidate_id FROM candidate_quarantine "
                "WHERE supervisor_job_id=? ORDER BY candidate_id",
                (supervisor_job_id,),
            ).fetchall()
            if existing:
                return {
                    "status": "already-quarantined",
                    "epoch_id": existing[0]["epoch_id"],
                    "candidates": [row["candidate_id"] for row in existing],
                }

            # Import here to avoid a module cycle during coordinator startup.
            from card_agent_supervisor import authorized_result
            plan, header, result, supervisor = authorized_result(db, supervisor_job_id)
            if result["decision"] != "quarantine":
                raise ValueError("supervisor did not authorize quarantine")
            epoch = db.execute("SELECT * FROM epochs WHERE id=?", (header["epoch_id"],)).fetchone()
            build = db.execute(
                "SELECT * FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1",
                (header["epoch_id"],),
            ).fetchone()
            review = db.execute("SELECT status FROM jobs WHERE id=?", (header["review_id"],)).fetchone()
            if (epoch is None or epoch["status"] != "frozen" or build is None
                    or build["id"] != header["failed_build_id"] or build["status"] != "failed"
                    or review is None or review["status"] != "needs_review"):
                raise ValueError("quarantine no longer matches the rejected frozen epoch")
            if db.execute(
                "SELECT 1 FROM events WHERE entity_type='epoch' AND entity_id=? "
                "AND event_type='epoch-repair-admitted' AND id > COALESCE(("
                "SELECT MAX(id) FROM events WHERE entity_type='epoch' AND entity_id=? "
                "AND event_type IN ('epoch-repair-applied','epoch-repair-abandoned')),0)",
                (epoch["id"], epoch["id"]),
            ).fetchone():
                raise ValueError("quarantine cannot bypass a pending epoch repair")

            from card_agent_supervisor_contract import context
            sources = {value["candidate_id"]: value for value in context(plan)[1]}
            quarantine_ids = [item["candidate_id"] for item in result["quarantines"]]
            selected = db.execute(
                "SELECT ec.candidate_id,c.job_id,c.status,j.status AS job_status,j.job_json "
                "FROM epoch_candidates ec JOIN candidates c ON c.id=ec.candidate_id "
                "JOIN jobs j ON j.id=c.job_id WHERE ec.epoch_id=? AND ec.disposition='selected' "
                "ORDER BY ec.position",
                (epoch["id"],),
            ).fetchall()
            selected_by_id = {row["candidate_id"]: row for row in selected}
            if any(candidate_id not in selected_by_id for candidate_id in quarantine_ids):
                raise ValueError("quarantine candidate is no longer selected")
            survivors = [row for row in selected if row["candidate_id"] not in quarantine_ids]
            if not survivors:
                raise ValueError("automatic quarantine requires at least one unaffected survivor")
            quarantined_jobs = {selected_by_id[value]["job_id"] for value in quarantine_ids}
            for survivor in survivors:
                dependencies = set(json.loads(survivor["job_json"])["dependencies"])
                if dependencies & quarantined_jobs:
                    raise ValueError("surviving candidate depends on quarantined work")
            for candidate_id in quarantine_ids:
                row = selected_by_id[candidate_id]
                require_lane_jobs(db, lane_id, generation, [row["job_id"]],
                                  authority=authority, executable=False)
                if lane_id is not None:
                    from card_agent_epoch_repair import require_quiescent_jobs
                    require_quiescent_jobs(db, [row["job_id"]])
                source = sources[candidate_id]
                if (row["status"] != "verified" or row["job_status"] != "verified-candidate"
                        or source["commit"] != db.execute(
                            "SELECT commit_hash FROM candidates WHERE id=?", (candidate_id,)
                        ).fetchone()[0]):
                    raise ValueError("quarantine requires the exact verified selected candidate")

            stamp = store.now()
            entries = []
            by_id = {item["candidate_id"]: item for item in result["quarantines"]}
            for candidate_id in quarantine_ids:
                row = selected_by_id[candidate_id]
                finding_digests = by_id[candidate_id]["finding_digests"]
                quarantine_id = "quarantine-" + digest([
                    epoch["id"], candidate_id, header["review_id"], supervisor_job_id,
                ])[:32]
                detail = {
                    "reason": result["summary"], "finding_digests": finding_digests,
                    "review_id": header["review_id"], "failed_build_id": build["id"],
                    "supervisor_job_id": supervisor_job_id,
                }
                db.execute(
                    "INSERT INTO candidate_quarantine(id,epoch_id,candidate_id,job_id,failed_build_id,"
                    "review_id,supervisor_job_id,status,reason,finding_digests_json,created_at) "
                    "VALUES(?,?,?,?,?,?,?,'parked',?,?,?)",
                    (quarantine_id, epoch["id"], candidate_id, row["job_id"], build["id"],
                     header["review_id"], supervisor_job_id, result["summary"],
                     store.canonical_json(finding_digests), stamp),
                )
                db.execute(
                    "UPDATE epoch_candidates SET disposition='quarantined',result_json=? "
                    "WHERE epoch_id=? AND candidate_id=? AND disposition='selected'",
                    (store.canonical_json(detail), epoch["id"], candidate_id),
                )
                db.execute("UPDATE candidates SET status='needs_review',updated_at=? WHERE id=?",
                           (stamp, candidate_id))
                db.execute("UPDATE jobs SET status='needs_review',failure_reason=?,updated_at=? WHERE id=?",
                           (result["summary"], stamp, row["job_id"]))
                entries.append({
                    "quarantine_id": quarantine_id, "candidate_id": candidate_id,
                    "job_id": row["job_id"], "finding_digests": finding_digests,
                })
            store.record_event(db, "epoch", epoch["id"], "epoch-quarantine-applied", {
                "failed_build_id": build["id"], "review_id": header["review_id"],
                "supervisor": supervisor, "reason": result["summary"],
                "quarantines": entries,
                "survivors": [row["candidate_id"] for row in survivors],
                **({"lane_id": lane_id, "lane_generation": generation} if lane_id is not None else {}),
            })
    return {"status": "quarantined", "epoch_id": header["epoch_id"],
            "candidates": quarantine_ids, "survivors": [row["candidate_id"] for row in survivors]}
