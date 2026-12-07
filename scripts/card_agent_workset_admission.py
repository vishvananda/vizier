"""Atomic terminal-claim transfer for an exact reviewed, disjoint workset."""

from contextlib import closing
import importlib.util
from pathlib import Path

import card_agent_store as store
import card_agent_supersession as supersession
import card_agent_worksets as intake
from card_agent_review import digest


def admit(database, source_id, repo, directory, *, owner=None, lane_id=None, generation=None):
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        workset = db.execute("SELECT * FROM card_worksets WHERE source_id=?", (source_id,)).fetchone()
        if not workset:
            raise ValueError("unknown workset")
        intake.authority(db, owner, workset["base_commit"], lane_id=lane_id, generation=generation)
        intake.require_membership(db, source_id, lane_id, generation, owner)
        intake.require_membership(db, workset["review_job_id"], lane_id, generation, owner)
        intake.require_source_pins(db, source_id, lane_id, generation)
        if workset["implementation_job_id"]:
            intake.require_membership(db, workset["implementation_job_id"], lane_id, generation, owner)
            return {"status": "already-admitted", "job_id": workset["implementation_job_id"]}
        if workset["status"] not in {"ready", "owner-conflict", "capacity"}:
            raise ValueError("workset has no checked intake assignment")
        plan, result, saved = intake.reviewed(db, workset, repo)
        job = intake.contract.checked_assignment(plan, result, repo)
        return admit_reviewed(db, workset, (plan, result, saved, job), repo, directory,
                              owner=owner, lane_id=lane_id, generation=generation)


def admit_reviewed(db, workset, checked, repo, directory, *, owner, lane_id, generation):
    """Transfer a caller-validated exact assignment through the one admission path."""
    if not db.in_transaction:
        raise ValueError("checked workset admission requires the caller's transaction")
    plan, result, saved, job = checked
    source_id = workset["source_id"]
    intake.authority(db, owner, workset["base_commit"], lane_id=lane_id, generation=generation)
    intake.require_membership(db, source_id, lane_id, generation, owner)
    intake.require_membership(db, plan["job_id"], lane_id, generation, owner)
    intake.require_source_pins(db, source_id, lane_id, generation)
    return _apply_reviewed(db, workset, checked, directory, owner=owner, lane_id=lane_id, generation=generation)


def _apply_reviewed(db, workset, checked, directory, *, owner, lane_id, generation):
    plan, result, saved, job = checked
    source_id = workset["source_id"]
    waiting = intake.blockers(db, job, source_id, promoted_only=lane_id is not None)
    policy = db.execute("SELECT * FROM planner_policy WHERE singleton=1").fetchone()
    occupied = db.execute("SELECT COALESCE(SUM(json_array_length(job_json,'$.cards')),0) FROM jobs "
                          "WHERE kind IN ('parsed-consumer','compiler-cluster','typed-foundation') "
                          "AND status IN ('blocked-base','queued','leased','candidate-unverified','validating','verified-candidate')").fetchone()[0]
    capacity = not policy or occupied + len(job["cards"]) > min(2, policy["horizon_epochs"]) * policy["epoch_candidate_limit"]
    if lane_id is not None:
        from card_agent_workset_batch import card_capacity
        # This source's cards were reserved when its review entered the
        # horizon. Admission transfers that reservation to its successor.
        capacity = card_capacity(db, lane_id=lane_id, generation=generation, exclude_source=source_id) < len(job["cards"])
    if waiting or capacity:
        status, reason = ("owner-conflict", "; ".join(waiting)) if waiting else ("capacity", "two-epoch card horizon is full")
        db.execute("UPDATE card_worksets SET status=?,reason=?,updated_at=? WHERE source_id=?",
                   (status, reason, store.now(), source_id))
        return {"status": status, "reason": reason}
    stamp = store.now()
    # Foundation decisions join this same ledger only after the live
    # ownership/capacity gate passes; their retained review stays unchanged.
    if not db.execute("SELECT 1 FROM card_worksets WHERE source_id=?", (source_id,)).fetchone():
        db.execute("INSERT INTO card_worksets(source_id,review_job_id,base_commit,source_digest,status,reason,created_at,updated_at) "
                   "VALUES(?,?,?,?,'ready','',?,?)", (source_id, plan["job_id"], job["base_ref"], digest(saved), stamp, stamp))
    from card_agent_waves import requeue_wave
    wave_id = requeue_wave(db, source_id, job["base_ref"])
    # Insert the proposal in this same transaction, then use the shared
    # supersession validators and mutation path before ordinary claim acquisition.
    db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,automatic_edit_retries,created_at,updated_at) "
               "VALUES(?,?,?,?,1,'proposed',?,?,?,?)",
               (job["job_id"], wave_id, job["job_kind"], job["route"],
                store.canonical_json(job), max(1, saved["job"]["automatic_edit_retries"]), stamp, stamp))
    for dependency in job["dependencies"]:
        db.execute("INSERT INTO dependencies(job_id,dependency_id) VALUES(?,?)", (job["job_id"], dependency))
    store.record_job_metadata(db, job)
    db.execute("INSERT INTO job_planning(job_id,source_digest,available_at) VALUES(?,?,?)",
               (job["job_id"], digest(plan), stamp))
    review = {"contract": supersession.CONTRACT, "schema_version": 1, "base_commit": job["base_ref"],
        "reviewed_by": plan["job_id"], "reason": result["summary"],
        "sources": [{"job_id": source_id, "snapshot_sha256": supersession.digest(saved), "successors": [job["job_id"]]}],
        "replacements": [{"job_id": job["job_id"], "job_sha256": supersession.digest(job), supersession.RETRY_FLOOR: 1}],
        "claims": [{"claim_key": claim["claim_key"], "owner": source_id, "target": job["job_id"], "release_reason": ""}
                   for claim in saved["claims"]]}
    supersession.validate_review(review)
    jobs = supersession.validate_replacements(db, review)
    snapshots = supersession.validate_sources(db, review, jobs)
    supersession.validate_claims(db, review, jobs, snapshots)
    directory = Path(directory)
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / (plan["job_id"] + "-" + digest(source_id)[:12] + "-admission.json")
    content = store.canonical_json(review)
    if path.exists() and path.read_text() != content:
        raise ValueError("retained workset admission changed")
    if not path.exists():
        with path.open("x") as stream:
            stream.write(content)
    receipt = store.register_artifact(db, path, "application/json")
    supersession.apply_checked(db, review, receipt, snapshots)
    spec = importlib.util.spec_from_file_location("workset_global_planner", Path(__file__).with_name("card_agent_global.py"))
    planner = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(planner)
    planner.acquire_job_claims(db, job)
    if lane_id is not None:
        from card_agent_lanes import bind_jobs, require_dependencies
        bind_jobs(db, lane_id, generation, [job["job_id"]], owner, role="work")
        require_dependencies(db, lane_id, generation, job)
    db.execute("UPDATE jobs SET status='queued',updated_at=? WHERE id=?", (store.now(), job["job_id"]))
    db.execute("UPDATE card_worksets SET status='admitted',reason='',implementation_job_id=?,updated_at=? WHERE source_id=?",
               (job["job_id"], store.now(), source_id))
    store.record_event(db, "workset", source_id, "workset-admitted", {"job_id": job["job_id"],
        "job_digest": digest(job), "review_job_id": plan["job_id"], "admission_digest": receipt})
    return {"status": "admitted", "job_id": job["job_id"]}
