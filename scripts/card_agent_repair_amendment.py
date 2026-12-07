"""One owner-approved scope correction, retaining a blocked repair's identity."""

from contextlib import closing
import json

import card_agent_store as store
import card_agent_epoch_repair as repair
from card_agent_repair_approval import authorize, require_retained


def amend(database, path, approval, supersedes, *, supervisor_job_id=None, repo=None):
    manifest = repair.read_manifest(path)
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        store.require_lease_authority(db, None)
        from card_agent_repair_scope_proposal import require_legacy_boundary
        require_legacy_boundary(db, manifest["epoch_id"], [manifest["review_id"],
            *[item["job"]["job_id"] for item in manifest["replacements"]],
            *([supervisor_job_id] if supervisor_job_id is not None else [])])
        if not store.leasing_paused(db) or store.live_lease_count(db):
            raise ValueError("repair amendment requires a paused, quiescent queue")
        pending = repair.pending(db, manifest["epoch_id"])
        if not pending:
            raise ValueError("there is no pending repair to amend")
        prior = json.loads(pending["payload_json"])
        if prior["manifest_digest"] == store.sha256(path):
            return {"status": "already-amended", "epoch_id": manifest["epoch_id"]}
        if prior["manifest_digest"] != supersedes:
            raise ValueError("amendment must name the exact pending manifest digest")
        if repair.event(db, manifest["epoch_id"], "epoch-repair-scope-amended"):
            raise ValueError("owner scope amendment budget exhausted")
        original = repair.read_manifest(repair.artifact(db, supersedes))
        require_retained(db, original, prior)
        repair.reviewed_failure(db, manifest, check_budget=supervisor_job_id is None)
        supervisor = None
        if supervisor_job_id is not None:
            from card_agent_repair_scope_proposal import require_proposal
            supervisor = require_proposal(db, path, manifest, prior, supervisor_job_id, repo)
        approved = authorize(db, path, manifest, approval, active=False, supervisor=supervisor)
        if not approved or not prior.get("owner_approval"):
            raise ValueError("scope amendments require explicit original and replacement owner approval")
        if approved["compatibility_decision"] != prior["owner_approval"]["compatibility_decision"]:
            raise ValueError("scope amendment cannot change the approved compatibility decision")
        for key in ("epoch_id", "failed_build_id", "review_id"):
            if manifest[key] != original[key]:
                raise ValueError("scope amendment cannot change the reviewed boundary")
        if len(manifest["replacements"]) != len(original["replacements"]):
            raise ValueError("scope amendment cannot change replacement intake")
        jobs, requirements = [], set()
        for old, new in zip(original["replacements"], manifest["replacements"]):
            if old["candidate_id"] != new["candidate_id"] or old["commit"] != new["commit"]:
                raise ValueError("scope amendment cannot change source candidates")
            before, after = old["job"], new["job"]
            for key in before.keys() - {"contract_spec", "path_grant", "evidence"}:
                if before[key] != after[key]:
                    raise ValueError(f"scope amendment cannot change job {key}")
            for key in ("exact", "required"):
                if not set(before["path_grant"][key]) <= set(after["path_grant"][key]):
                    raise ValueError("scope amendment cannot remove prior paths")
            added = set(after["path_grant"]["exact"]) - set(before["path_grant"]["exact"])
            if not added or len(added) > 12:
                raise ValueError("scope amendment requires 1–12 added exact paths")
            if any(not set(before["evidence"][k]) <= set(after["evidence"][k]) for k in before["evidence"]):
                raise ValueError("scope amendment cannot remove evidence")
            row = db.execute("SELECT * FROM jobs WHERE id=?", (after["job_id"],)).fetchone()
            if (not row or row["status"] not in {"failed", "needs_review", "needs_foundation"}
                    or json.loads(row["job_json"]) != before
                    or db.execute("SELECT 1 FROM candidates WHERE job_id=?", (after["job_id"],)).fetchone()):
                raise ValueError("scope amendment requires an unchanged blocked job without candidates")
            for key, _ in store.job_requirement_rows(after):
                if key in requirements:
                    raise ValueError(f"scope amendment creates overlapping assignments: {key}")
                requirements.add(key)
                claim = db.execute("SELECT job_id FROM claims WHERE claim_key=?", (key,)).fetchone()
                reserved = db.execute("SELECT owner FROM owner_reservations WHERE claim_key=?", (key,)).fetchone()
                if (claim and claim[0] != after["job_id"]) or (reserved and reserved[0] != after["job_id"]):
                    raise ValueError(f"scope amendment conflicts with ownership: {key}")
            jobs.append((dict(row), after))
        manifest_digest = store.register_artifact(db, path, "application/json")
        for before, after in jobs:
            store.record_event(db, "job", before["id"], "repair-scope-amended", {
                "prior_job": before, "manifest_digest": manifest_digest, "supersedes": supersedes,
            })
            db.execute("UPDATE jobs SET status='queued',job_json=?,result_json=NULL,failure_reason=NULL,updated_at=? WHERE id=?",
                       (store.canonical_json(after), store.now(), before["id"]))
            for key, kind in store.job_requirement_rows(after):
                db.execute("INSERT OR IGNORE INTO claims(claim_key,job_id,claim_kind) VALUES(?,?,?)",
                           (key, before["id"], kind))
            store.record_job_metadata(db, after)
        payload = {"manifest_digest": manifest_digest, "review_id": manifest["review_id"],
                   "failed_build_id": manifest["failed_build_id"], "owner_approval": approved,
                   "supersedes": supersedes, **({"supervisor": supervisor} if supervisor else {})}
        store.record_event(db, "epoch", manifest["epoch_id"], "epoch-repair-owner-authorized", approved)
        store.record_event(db, "epoch", manifest["epoch_id"], "epoch-repair-scope-amended", payload)
        store.record_event(db, "epoch", manifest["epoch_id"], "epoch-repair-admitted", payload)
    return {"status": "amended", "epoch_id": manifest["epoch_id"], "jobs": [j["job_id"] for _, j in jobs]}
