"""Deterministic declared-workload capture before an epoch's exact-tree review."""
from contextlib import closing
import json
from pathlib import Path

import card_agent_epoch_performance_capture as producer
import card_agent_lanes as lanes
import card_agent_reports as reports
import card_agent_store as store
from card_agent_contract import parse_job
from card_agent_epoch_checkpoint import artifact
from card_agent_epoch_repair import pending, require_quiescent_jobs
from card_agent_process import observe_groups, OperationalFailure
from card_agent_resources import exclusive_check_lock
from card_agent_review import digest
from card_agent_semantic_gate import git

CONTRACT = "card-epoch-declared-performance-v1"
STARTED = "epoch-declared-performance-started"
COMPLETED = "epoch-declared-performance-completed"
FAILED = "epoch-declared-performance-recovery-needed"
LABEL = "declared-exact-target-performance"


def declared(contexts):
    return any("ptap" in context["job"]["evidence"]["performance_workloads"] for context in contexts)


def boundary(db, epoch, contexts, repo, base, target, stages):
    member = lanes.epoch_membership(db, epoch["id"])
    if not member:
        raise ValueError("declared performance requires an owned lane integration build")
    saved = lanes.lane(db, member["lane_id"])
    scope = {"authority": saved["authority"], "lane_id": member["lane_id"], "generation": member["generation"]}
    lanes.require_lane(db, **scope, epoch_id=epoch["id"])
    if store.leasing_paused(db) or pending(db, epoch["id"]):
        raise ValueError("declared performance cannot run while paused or repair is pending")
    current = db.execute("SELECT * FROM epochs WHERE id=?", (epoch["id"],)).fetchone()
    build = db.execute("SELECT * FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch["id"],)).fetchone()
    if (not current or current["status"] != "frozen" or current["base_commit"] != epoch["base_commit"]
            or not build or build["status"] != "building" or Path(build["worktree"]).resolve() != repo
            or db.execute("SELECT COUNT(*) FROM epoch_builds WHERE status='building'").fetchone()[0] != 1):
        raise ValueError("declared performance requires its exact active shared integration slot")
    row = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
        "AND event_type='review-boundary-retained' ORDER BY id DESC LIMIT 1", (epoch["id"],)).fetchone()
    if not row:
        raise ValueError("declared performance requires the retained review checkpoint")
    checksum = json.loads(row[0])["digest"]
    checkpoint = json.loads(artifact(db, checksum).read_text())
    selected = [r[0] for r in db.execute("SELECT candidate_id FROM epoch_candidates WHERE epoch_id=? "
        "AND disposition='selected' ORDER BY position", (epoch["id"],))]
    if (selected != [c["candidate"]["id"] for c in contexts] or checkpoint["candidate_ids"] != selected
            or checkpoint["target"] != target or checkpoint["publication_base"] != base
            or checkpoint["stages"] != stages or not stages or any(s.get("status") != "passed" for s in stages)
            or git(repo, "rev-parse", "HEAD") != target or git(repo, "status", "--porcelain")
            or git(repo, "rev-parse", "HEAD^{tree}") != checkpoint["tree"]):
        raise ValueError("declared performance differs from its clean passed exact-target checkpoint")
    jobs = []
    for context in contexts:
        candidate = db.execute("SELECT * FROM candidates WHERE id=?", (context["candidate"]["id"],)).fetchone()
        job = db.execute("SELECT * FROM jobs WHERE id=?", (candidate["job_id"],)).fetchone()
        assignment = parse_job(json.loads(job["job_json"]))
        lanes.require_job_lane(db, job["id"], **scope)
        require_quiescent_jobs(db, [job["id"]])
        if candidate["status"] != "verified" or job["status"] != "verified-candidate" or assignment != parse_job(context["job"]):
            raise ValueError("declared performance selected assignment changed")
        jobs.append({"candidate": candidate["id"], "job_id": job["id"], "job_digest": digest(assignment)})
    binding = {"contract": CONTRACT, "epoch_id": epoch["id"], "scope": scope, "target": target,
        "tree": checkpoint["tree"], "jobs": jobs, "workloads": ["ptap"]}
    return {"binding": binding, "boundary_digest": checksum,
        "build": {k: build[k] for k in ("id", "epoch_id", "executor", "worktree", "frozen_base")}}


def history(db, epoch_id, kind, key):
    rows = db.execute("SELECT payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
        "AND event_type=? AND json_extract(payload_json,'$.key')=? ORDER BY id", (epoch_id, kind, key)).fetchall()
    if len(rows) > 1:
        raise ValueError("duplicate declared performance capture history")
    return json.loads(rows[0][0]) if rows else None


def retained(db, epoch_id, binding):
    key = digest(binding)
    completed = history(db, epoch_id, COMPLETED, key)
    if completed is None:
        return None
    started = history(db, epoch_id, STARTED, key)
    if (not started or started["state"]["binding"] != binding or completed["started_digest"] != digest(started)
            or completed["quiescence"].get("stopped") is not True):
        raise ValueError("declared performance lost its checked integration owner")
    record = json.loads(artifact(db, completed["digest"]).read_text())
    if (record["classification"] != binding or record["boundary_digest"] != started["state"]["boundary_digest"]
            or record["workflow"] != started["workflow"]
            or record["reservation"] != {"integration_build": started["state"]["build"]}):
        raise ValueError("declared performance capture differs from its exact launch")
    producer.verify(record)
    return record


def _ensure(database, epoch, contexts, repo, base, target, stages):
    with closing(store.connect(database)) as db:
        assignments = [json.loads(row[0]) for row in db.execute(
            "SELECT j.job_json FROM epoch_candidates e JOIN candidates c ON c.id=e.candidate_id "
            "JOIN jobs j ON j.id=c.job_id WHERE e.epoch_id=? AND e.disposition='selected'", (epoch["id"],))]
    required = any("ptap" in job["evidence"]["performance_workloads"] for job in assignments)
    if required != declared(contexts):
        raise ValueError("declared performance context omitted or changed the selected workload obligation")
    if not required:
        return None
    repo = Path(repo).resolve()
    with closing(store.connect(database)) as db:
        state = boundary(db, epoch, contexts, repo, base, target, stages)
        from card_agent_epoch_performance import ticket, capture_record
        previous = ticket(db, epoch["id"])
        if previous is not None:
            # The evidence-only continuation verifies and supplies its exact
            # capture through epoch_items; do not buy a second measurement.
            prior = previous["state"]
            jobs = {row["id"]: digest(parse_job(json.loads(row["job_json"]))) for row in prior["jobs"]}
            if (prior["scope"] != state["binding"]["scope"]
                    or prior["checkpoint"]["target"] != target or prior["checkpoint"]["tree"] != state["binding"]["tree"]
                    or [s["candidate_id"] for s in prior["selected"]] != [j["candidate"] for j in state["binding"]["jobs"]]
                    or jobs != {j["job_id"]: j["job_digest"] for j in state["binding"]["jobs"]}):
                raise ValueError("stale performance continuation cannot suppress a new target/selection capture; checked disposition required")
            capture_record(db, epoch["id"], previous["capture_digest"], prior, previous["classification"])
            return None
        binding = state["binding"]
        old = retained(db, epoch["id"], binding)
        if old is not None:
            return old
    workflow = git(producer.SCRIPTS.parent, "rev-parse", "HEAD")
    tools = producer.tooling(workflow)
    key = digest(binding)
    output = Path(database).resolve().parent / "epoch-performance" / key
    cache = (repo / "target").resolve()
    if not cache.is_dir() or output.is_relative_to(repo) or output.is_relative_to(cache):
        raise ValueError("declared performance requires the existing integration cache and external retained storage")
    started = {"key": key, "state": state, "workflow": workflow, "output": str(output), "cache": str(cache)}
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        if boundary(db, epoch, contexts, repo, base, target, stages) != state:
            raise ValueError("declared performance changed before admission")
        if history(db, epoch["id"], STARTED, key):
            raise OperationalFailure("performance-capture-recovery", [],
                "declared performance recovery-needed: incomplete capture intent; no automatic remeasurement or editor retry")
        store.record_event(db, "epoch", epoch["id"], STARTED, started)
    try:
        with observe_groups() as observations, exclusive_check_lock(cache / ".card-agent-check.lock"):
            record, path = producer.measure(repo, output, binding, workflow=workflow, tools=tools,
                boundary_digest=state["boundary_digest"], reservation={"integration_build": state["build"]},
                observations=observations)
            producer.verify(record)
        if any(o.get("stopped") is not True for o in observations):
            raise OperationalFailure("cleanup", [], "declared performance child quiescence is uncertain")
        with closing(store.connect(database)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            if boundary(db, epoch, contexts, repo, base, target, stages) != state:
                raise ValueError("declared performance changed while measuring")
            reports.register(db, list(record["artifacts"].values()))
            checksum = store.register_artifact(db, path, "application/json")
            store.record_event(db, "epoch", epoch["id"], COMPLETED, {"key": key, "started_digest": digest(started),
                "digest": checksum, "quiescence": {"stopped": True, "groups": observations}})
        return record
    except BaseException as error:
        with closing(store.connect(database)) as db, db:
            store.record_event(db, "epoch", epoch["id"], FAILED, {"key": key, "started_digest": digest(started),
                "output": str(output), "error": str(error)[:1500], "no_automatic_retry": True})
        if isinstance(error, Exception) and not isinstance(error, OperationalFailure):
            raise OperationalFailure("performance-capture-recovery", [], str(error)) from error
        raise


def ensure(database, epoch, contexts, repo, base, target, stages):
    try:
        return _ensure(database, epoch, contexts, repo, base, target, stages)
    except OperationalFailure:
        raise
    except Exception as error:
        # Infrastructure/proof gaps before the durable start are operational
        # too; they must never be interpreted as a request to recreate cards.
        raise OperationalFailure("performance-capture-recovery", [], str(error)) from error


def item(record):
    from card_agent_review_evidence import attachment
    binding = record["classification"]
    return attachment(LABEL, "declared-performance.json", store.canonical_json({"capture": record,
        "measurement": producer.verify(record), "scope_limit": "Declared ptap on this exact integrated target. "
        "Instrumented release, not an uninstrumented timing or performance-change claim; no review or acceptance authority."}).encode(),
        {"target_commit": binding["target"], "target_tree": binding["tree"]})
