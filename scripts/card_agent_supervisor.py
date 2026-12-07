"""One durable supervisor proposal per rejected epoch boundary, on local Astra."""

from contextlib import closing
import hashlib
import json
import time

import card_agent_epoch_repair as repair
import card_agent_store as store
import card_agent_supervisor_contract as contract
from card_agent_epoch_checkpoint import artifact
from card_agent_review import digest
from card_agent_profiles import trusted_role_execution


def evidence(label, value):
    content = store.canonical_json(value)
    return {"label": label, "content": content, "sha256": hashlib.sha256(content.encode()).hexdigest()}


def context_evidence(db, plan, header):
    """Carry a grown planning context losslessly inside the bounded item limit.

    Retained terminal feedback and admitted manifests keep growing across
    repairs. Attach the identical header bytes to the exact reviewed target
    instead of truncating them; the item, attachment and packet limits and the
    ordinary planning authority stay unchanged.
    """
    entry = evidence(contract.CONTEXT_LABEL, header)
    if len(entry["content"]) <= contract.MAX_EVIDENCE_BYTES:
        return entry
    from card_agent_review_evidence import attachment
    row = db.execute("SELECT result_json FROM jobs WHERE id=?", (header["review_id"],)).fetchone()
    receipt = json.loads(row["result_json"]) if row and row["result_json"] else {}
    if receipt.get("commit") != plan["base_ref"] or not receipt.get("tree"):
        raise ValueError("bounded planning context requires the exact reviewed target receipt")
    return attachment(contract.CONTEXT_LABEL, "repair-context.json", store.canonical_json(header).encode(),
                      {"target_commit": receipt["commit"], "target_tree": receipt["tree"]})


def packet(db, epoch_id, *, delegated=False):
    build = db.execute("SELECT * FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1",
                       (epoch_id,)).fetchone()
    row = db.execute("SELECT * FROM jobs WHERE kind='semantic-review' "
                     "AND json_extract(job_json,'$.lineage_id')=? ORDER BY created_at DESC,id DESC LIMIT 1",
                     (f"epoch-{epoch_id[:70]}",)).fetchone()
    if not build or not row:
        raise ValueError("supervisor requires a rejected epoch review")
    header = {"epoch_id": epoch_id, "failed_build_id": build["id"], "review_id": row["id"]}
    review_count = db.execute(
        "SELECT COUNT(*) FROM jobs WHERE kind='semantic-review' AND "
        "json_extract(job_json,'$.lineage_id')=?",
        (f"epoch-{epoch_id[:70]}",),
    ).fetchone()[0]
    # Repair and survivor quarantine both require one fresh exact-tree review.
    # Do not spend a planner when that mandatory review cannot be admitted.
    if review_count >= contract.AUTHORITY["max_epoch_reviews"]:
        raise ValueError("epoch automatic semantic repair budget exhausted")
    epoch, review = repair.reviewed_failure(db, header, check_budget=False)
    receipt = json.loads(row["result_json"])
    from card_agent_foundation_authority import authority as foundation_authority, VERSION, LEGACY_VERSION
    version = VERSION if delegated is True else delegated
    allowed = foundation_authority(contract.AUTHORITY, version) if version else contract.AUTHORITY
    header.update(authority=allowed, review_receipt_digest=digest(receipt), findings=review,
                  green_base=epoch["base_commit"])
    candidates = [
        {"candidate_id": r["id"], "commit": r["commit_hash"], "job": json.loads(r["job_json"])}
        for r in db.execute("SELECT c.id,c.commit_hash,j.job_json FROM epoch_candidates e "
                            "JOIN candidates c ON c.id=e.candidate_id JOIN jobs j ON j.id=c.job_id "
                            "WHERE e.epoch_id=? AND e.disposition='selected' ORDER BY e.position", (epoch_id,))
    ]
    if not 1 <= len(candidates) <= 8:
        raise ValueError("supervisor requires a bounded candidate packet")
    return contract.parse_job({
        "contract": contract.CONTRACT,
        # Policy changes or restarts cannot evade the one-plan-per-failure cap.
        "job_id": ("supervise-delegated-" if version == LEGACY_VERSION else
                   "supervise-foundation-v2-" if version else "supervise-") + digest([epoch_id, row["id"]])[:32],
        "base_ref": receipt["commit"], "execution_profile": "astra-supervise", "job_kind": "supervisor",
        "subject": f"Repair rejected epoch {epoch_id}", "scope": json.loads(row["job_json"])["scope"],
        "questions": ["Assign the smallest complete repairs within the supplied authority."],
        "evidence": [evidence("repair-context", header)] + [evidence(f"candidate-{i}", c) for i, c in enumerate(candidates)],
        "lineage_id": f"epoch-{epoch_id[:70]}", "failure_fingerprint": row["id"],
    }), row["wave_id"]


def enqueue(database, epoch_id, *, authority=None, delegated=False,
            lane_id=None, generation=None):
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        store.require_lease_authority(db, authority)
        repair.require_lane_epoch(db, epoch_id, lane_id, generation, authority=authority)
        job, wave_id = packet(db, epoch_id, delegated=delegated)
        header, candidates = contract.context(job)
        repair.require_lane_jobs(db, lane_id, generation,
                                 [header["review_id"], *[item["job"]["job_id"] for item in candidates]],
                                 authority=authority, executable=False)
        old = db.execute("SELECT job_json FROM jobs WHERE id=?", (job["job_id"],)).fetchone()
        if old:
            if digest(json.loads(old[0])) != digest(job):
                raise ValueError("supervisor input changed; automatic planning budget cannot reset")
            repair.require_lane_jobs(db, lane_id, generation, [job["job_id"]], authority=authority)
            return job
        stamp = store.now()
        db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                   "VALUES(?,?,'supervisor','D',4,'queued',?,?,?)",
                   (job["job_id"], wave_id, store.canonical_json(job), stamp, stamp))
        repair.bind_lane_jobs(db, lane_id, generation, [job["job_id"]], authority=authority, role="review")
        store.record_event(db, "epoch", epoch_id, "supervisor-enqueued", {
            "job_id": job["job_id"], "job_digest": digest(job), "review_id": job["failure_fingerprint"],
        })
    return job


def authorized_result(db, plan_id):
    row = db.execute("SELECT * FROM jobs WHERE id=?", (plan_id,)).fetchone()
    if not row or row["kind"] != "supervisor" or row["status"] != "investigated":
        raise ValueError("supervisor proposal is not complete")
    plan = contract.parse_job(json.loads(row["job_json"]))
    header, _ = contract.context(plan)
    from card_agent_foundation_authority import delegated
    if "scope_amendment" in header:
        from card_agent_repair_scope_proposal import packet as scope_packet
        current, _ = scope_packet(db, header["epoch_id"])
    elif "replan" in header:
        from card_agent_repair_replan import packet as replan_packet
        current, _ = replan_packet(db, header["epoch_id"])
    else:
        current, _ = packet(db, header["epoch_id"], delegated=header["authority"]["version"] if delegated(header["authority"]) else False)
    if digest(plan) != digest(current):
        raise ValueError("supervisor proposal is stale for this review, selection or policy")
    receipt = json.loads(row["result_json"])
    review = json.loads(db.execute("SELECT result_json FROM jobs WHERE id=?", (header["review_id"],)).fetchone()[0])
    if (receipt.get("policy") != contract.POLICY or receipt.get("job_digest") != digest(plan)
            or receipt.get("commit") != plan["base_ref"] or receipt.get("tree") != review["tree"]
            or not trusted_role_execution(plan["execution_profile"], receipt.get("execution"))):
        raise ValueError("supervisor receipt does not match the pinned task/tree/lane contract")
    # The receipt must survive independently of mutable job status fields.
    finished = db.execute("SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? "
                          "AND event_type='supervisor-finished' ORDER BY id DESC LIMIT 1", (plan_id,)).fetchone()
    receipt_artifact = json.loads(finished[0]).get("artifact_digest") if finished else None
    if receipt_artifact is None or json.loads(artifact(db, receipt_artifact).read_text()) != receipt:
        raise ValueError("supervisor receipt artifact is missing or corrupt")
    result = contract.parse_result(receipt["result"], plan)
    return plan, header, result, {
        "job_id": plan_id, "receipt_digest": receipt_artifact, "policy": contract.POLICY,
    }


def authorized_manifest(db, plan_id, repo):
    plan, header, result, supervisor = authorized_result(db, plan_id)
    from card_agent_foundation_authority import delegated
    if delegated(header["authority"]):
        supervisor.update(delegation_policy=header["authority"]["version"], compatibility=result.get("compatibility"))
    return contract.manifest(plan, result, repo, authority=header["authority"]), supervisor


def planning_policy(db, epoch_id):
    from card_agent_foundation_authority import LEGACY_VERSION, VERSION
    # Preserve each existing decision. Only an older scope refusal may advance
    # to the installed policy; a restart cannot repeat its planning execution.
    for policy in (False, LEGACY_VERSION, VERSION):
        plan, _ = packet(db, epoch_id, delegated=policy)
        prior = db.execute("SELECT status,result_json FROM jobs WHERE id=?", (plan["job_id"],)).fetchone()
        if prior and not (prior["status"] == "needs_review" and
                json.loads(prior["result_json"] or "{}").get("result", {}).get("decision") == "owner-review"):
            return policy
    return VERSION


def enqueue_current(database, epoch_id, *, authority=None, lane_id=None, generation=None):
    """Resume the retained planning policy without repeating a model decision."""
    with closing(store.connect(database)) as db:
        repair.require_lane_epoch(db, epoch_id, lane_id, generation, authority=authority)
        policy = planning_policy(db, epoch_id)
    return enqueue(database, epoch_id, authority=authority, delegated=policy,
                   lane_id=lane_id, generation=generation)


def poll(database, epoch_id, plan_id, *, authority=None, lane_id=None, generation=None):
    """Read one exact proposal; never wait, execute models or reset attempts."""
    with closing(store.connect(database)) as db:
        store.require_lease_authority(db, authority)
        repair.require_lane_epoch(db, epoch_id, lane_id, generation, authority=authority)
        repair.require_lane_jobs(db, lane_id, generation, [plan_id], authority=authority)
        row = db.execute("SELECT * FROM jobs WHERE id=?", (plan_id,)).fetchone()
        if row is None or row["kind"] != "supervisor":
            raise ValueError("unknown supervisor proposal")
        header, _ = contract.context(contract.parse_job(json.loads(row["job_json"])))
        if header["epoch_id"] != epoch_id:
            raise ValueError("supervisor proposal belongs to another epoch")
        if row["status"] in {"queued", "leased"}:
            return {"status": "waiting", "epoch_id": epoch_id, "job_id": plan_id,
                    "job_status": row["status"]}
        if row["status"] != "investigated":
            result = json.loads(row["result_json"] or "{}").get("result", {})
            return {"status": "blocked", "epoch_id": epoch_id, "job_id": plan_id,
                    "job_status": row["status"], "decision": result.get("decision", row["status"]),
                    "reason": result.get("summary", "")}
        _, _, result, _ = authorized_result(db, plan_id)
    return {"status": "ready", "epoch_id": epoch_id, "job_id": plan_id,
            "decision": result["decision"]}


def apply(database, epoch_id, plan_id, directory, repo, *, authority=None,
          lane_id=None, generation=None):
    """Admit one finished exact proposal without joining unrelated editors."""
    state = poll(database, epoch_id, plan_id, authority=authority,
                 lane_id=lane_id, generation=generation)
    if state["status"] != "ready":
        return state
    if state["decision"] == "quarantine":
        from card_agent_epoch_quarantine import apply
        return apply(database, plan_id, authority=authority,
                     lane_id=lane_id, generation=generation)
    with closing(store.connect(database)) as db:
        manifest, _ = authorized_manifest(db, plan_id, repo)
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / f"{plan_id}-{digest(manifest)}.json"
    content = store.canonical_json(manifest)
    if path.exists() and path.read_text() != content:
        raise ValueError("immutable supervisor manifest changed")
    if not path.exists():
        with path.open("x") as output:
            output.write(content)
    return repair.admit(database, path, authority=authority, supervisor_job_id=plan_id, repo=repo,
                        lane_id=lane_id, generation=generation)


def supervise(database, epoch_id, directory, repo, *, authority=None, timeout=1800, poll=5):
    job = enqueue_current(database, epoch_id, authority=authority)
    deadline = time.monotonic() + timeout
    while True:
        state = apply(database, epoch_id, job["job_id"], directory, repo, authority=authority)
        if state["status"] == "blocked":
            raise ValueError(f"supervisor {job['job_id']}: {state['decision']}: {state['reason']}")
        if state["status"] != "waiting":
            return state
        if time.monotonic() >= deadline:
            raise ValueError(f"supervisor {job['job_id']} is pending; retained for restart")
        time.sleep(min(poll, max(0, deadline - time.monotonic())))


def failed_epoch(db, epoch_id, base, workflows, *, authority=None,
                 lane_id=None, generation=None):
    """Whether this exact epoch has a semantic failure eligible for planning."""
    repair.require_lane_epoch(db, epoch_id, lane_id, generation, authority=authority)
    row = db.execute("SELECT * FROM epochs WHERE id=?", (epoch_id,)).fetchone()
    if (not row or row["status"] != "frozen" or row["base_commit"] != base
            or json.loads(row["workflow_versions_json"]) != workflows or repair.pending(db, epoch_id)):
        return False
    build = db.execute("SELECT id,status FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch_id,)).fetchone()
    from card_agent_epoch_quarantine import can_resume as can_resume_quarantine
    if (not build or build["status"] != "failed" or repair.can_resume(db, epoch_id, build["id"])
            or can_resume_quarantine(db, epoch_id, build["id"])):
        return False
    boundary_row = repair.event(db, epoch_id, "review-boundary-retained")
    if not boundary_row:
        return False
    boundary = json.loads(artifact(db, json.loads(boundary_row["payload_json"])["digest"]).read_text())
    return bool(db.execute("SELECT 1 FROM jobs WHERE kind='semantic-review' AND status='needs_review' "
                          "AND json_extract(job_json,'$.lineage_id')=? AND "
                          "json_extract(result_json,'$.commit')=? AND "
                          "json_extract(result_json,'$.result.decision') IN ('repair','quarantine')",
                          (f"epoch-{epoch_id[:70]}", boundary["target"])).fetchone())


def resume_failed(database, base, workflows, directory, repo, validate, *, authority=None, implementation=None):
    """Handle only a semantic rejection; never reinterpret a test/build failure."""
    with closing(store.connect(database)) as db:
        rows = db.execute("SELECT * FROM epochs WHERE status='frozen'").fetchall()
        if not rows or any(repair.pending(db, r["id"]) for r in rows):
            return False
        if len(rows) != 1 or rows[0]["base_commit"] != base or json.loads(rows[0]["workflow_versions_json"]) != workflows:
            return False
        epoch_id = rows[0]["id"]
        if not failed_epoch(db, epoch_id, base, workflows):
            return False
    supervise(database, epoch_id, directory, repo, authority=authority)
    repair.finish_pending(database, base, workflows, validate, authority=authority,
                          **({"implementation": implementation} if implementation is not None else {}))
    return True


def build_with_repairs(build, recover):
    report = build(0)
    # Every failed exact-tree review may receive one independently planned and
    # validated repair. Other build failures stop immediately, and the
    # epoch-wide cap prevents an endless semantic repair loop.
    for attempt in range(1, contract.AUTHORITY["max_epoch_reviews"] + 1):
        if report["status"] != "failed" or not recover():
            break
        report = build(attempt)
    return report
