"""One retained Astra replan of a terminal, candidate-free epoch repair.

Planning uses the existing read-only supervisor executor. Admission stays in
the ordinary repair transaction, including its scoped quiescence and global grants.
"""

from contextlib import closing
import json
from pathlib import Path
import time

import card_agent_contract as card
import card_agent_epoch_repair as repair
import card_agent_store as store
import card_agent_supervisor as supervisor
import card_agent_supervisor_contract as contract
from card_agent_epoch_checkpoint import artifact
from card_agent_foundation_authority import VERSION as FOUNDATION_VERSION
from card_agent_review import digest

LEGACY_VERSION = "card-repair-replan-v1"
VERSION = "card-repair-replan-v2"
MAX_REPLANS_PER_REVIEW = 1
BLOCKED = frozenset({"needs_review", "needs_foundation"})
GUIDANCE = (
    "Reconsider unsupported proof requirements invented by the admitted planner, using the terminal editor's "
    "concrete evidence. Preserve ORIGINAL selected candidate obligations, every blocking semantic finding, "
    "and the recorded foundation ownership and compatibility decision/proof. Do not add an unused engine "
    "feature merely to satisfy a planner-invented witness. Exercise existing production paths; where no command "
    "exists, test the relevant typed representation's preservation and document the coverage gap "
    "honestly. You may replace planner-added unsupported proof IDs with exact executable witnesses, but never "
    "drop original candidate evidence, bypass validation, or declare the semantic defect fixed without proof. "
    "Assign the complete repair on green_base under the existing delegated Astra authority."
)


def blocked_jobs(db, manifest):
    """Require terminal scope feedback for every replaced job, with no delivery."""
    jobs = []
    for item in manifest["replacements"]:
        identity = item["job"]["job_id"]
        row = db.execute("SELECT * FROM jobs WHERE id=?", (identity,)).fetchone()
        if (not row or row["status"] not in BLOCKED or row["candidate_json"] is not None
                or db.execute("SELECT 1 FROM candidates WHERE job_id=?", (identity,)).fetchone()):
            raise ValueError("repair replan requires blocked candidate-free repair jobs")
        if json.loads(row["job_json"]) != item["job"]:
            raise ValueError("blocked repair assignment differs from the admitted manifest")
        result = card.parse_result(json.loads(row["result_json"] or "null"), item["job"])
        if result["decision"] != row["status"]:
            raise ValueError("repair replan requires the exact terminal editor result")
        attempt = db.execute("SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number DESC LIMIT 1",
                             (identity,)).fetchone()
        finished = db.execute("SELECT id,payload_json FROM events WHERE entity_type='job' AND entity_id=? "
                              "AND event_type='job-finished' ORDER BY id DESC LIMIT 1", (identity,)).fetchone()
        receipt = json.loads(finished["payload_json"]) if finished else {}
        if (not attempt or attempt["stage"] not in store.TERMINAL_ATTEMPT_STATES
                or attempt["stage"] not in {row["status"], row["status"].replace("_", "-")}
                or receipt.get("attempt_id") != attempt["id"] or receipt.get("status") != row["status"]
                or receipt.get("candidate_id") is not None or attempt["base_commit"] != item["job"]["base_ref"]
                or db.execute("SELECT 1 FROM attempts WHERE job_id=? AND stage IN (?,?,?,?,?)",
                              (identity, *sorted(store.LIVE_ATTEMPT_STATES))).fetchone()
                or db.execute("SELECT 1 FROM refresh_requests WHERE job_id=? AND status='leased'", (identity,)).fetchone()):
            raise ValueError("repair replan requires retained terminal attempt feedback")
        jobs.append({"job_id": identity, "job_digest": digest(item["job"]),
                     "status": row["status"], "result": result, "result_digest": digest(result),
                     "attempt_id": attempt["id"], "attempt_number": attempt["attempt_number"],
                     "attempt_stage": attempt["stage"], "finished_event_id": finished["id"]})
    return jobs


def review_events(db, epoch_id, review_id):
    """Count corrections against the independent rejection, not changed feedback."""
    matches = []
    for row in db.execute("SELECT payload_json FROM events WHERE entity_type='epoch' AND entity_id=? "
                          "AND event_type='epoch-repair-replan-enqueued' ORDER BY id", (epoch_id,)):
        value = json.loads(row[0])
        job = db.execute("SELECT job_json FROM jobs WHERE id=?", (value["job_id"],)).fetchone()
        plan = contract.parse_job(json.loads(job[0])) if job else None
        if not plan or value["job_digest"] != digest(plan):
            raise ValueError("retained repair replan input changed")
        header, _ = contract.context(plan)
        if header["epoch_id"] != epoch_id:
            raise ValueError("retained replan belongs to another epoch")
        if header["review_id"] == review_id:
            matches.append(row)
    return matches


def validate_budget(context):
    key = "max_replans_per_epoch" if context["version"] == LEGACY_VERSION else "max_replans_per_review"
    if context["version"] not in {LEGACY_VERSION, VERSION} or context.get(key) != 1:
        raise ValueError("unknown repair replan authority")


def packet(db, epoch_id):
    previous = repair.pending(db, epoch_id)
    if not previous:
        raise ValueError("repair replan requires a pending admitted repair")
    payload = json.loads(previous["payload_json"])
    manifest = repair.read_manifest(artifact(db, payload["manifest_digest"]))
    from card_agent_repair_approval import require_retained
    require_retained(db, manifest, payload)
    if payload.get("supervisor", {}).get("delegation_policy") != FOUNDATION_VERSION:
        raise ValueError("repair replan requires the existing delegated Astra v2 decision")
    plan, wave_id = supervisor.packet(db, epoch_id, delegated=FOUNDATION_VERSION)
    header, _ = contract.context(plan)
    existing = review_events(db, epoch_id, header["review_id"])
    version = VERSION
    if existing:
        prior_id = json.loads(existing[0][0])["job_id"]
        prior = json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (prior_id,)).fetchone()[0])
        version = contract.context(prior)[0]["replan"]["version"]
    budget_key = "max_replans_per_epoch" if version == LEGACY_VERSION else "max_replans_per_review"
    header["replan"] = {
        "version": version, budget_key: 1,
        "admission_event_id": previous["id"], "manifest_digest": payload["manifest_digest"],
        "manifest": manifest, "blocked_jobs": blocked_jobs(db, manifest),
        "prior_compatibility": payload["owner_approval"]["compatibility_decision"],
        "guidance": GUIDANCE if version == LEGACY_VERSION else GUIDANCE +
            " Editors implement only their assigned replacement packets. The coordinator integrates retained "
            "sibling candidates and runs their combined tests; do not require editors to import sibling files "
            "outside their grants. Correct this division explicitly in the replacement contract.",
    }
    plan["evidence"][0] = supervisor.context_evidence(db, plan, header)
    fingerprint = digest([plan, previous["id"], payload["manifest_digest"]])
    plan["job_id"] = "repair-replan-" + fingerprint[:32]
    plan["failure_fingerprint"] = fingerprint
    plan["subject"] = f"Replan blocked repair for epoch {epoch_id}"
    plan["questions"] = [GUIDANCE]
    return contract.parse_job(plan), wave_id


def require_scope(db, epoch_id, lane_id, generation, authority, *, plan_id=None):
    repair.require_lane_epoch(db, epoch_id, lane_id, generation, authority=authority)
    if plan_id is not None:
        repair.require_lane_jobs(db, lane_id, generation, [plan_id], authority=authority)
    previous = repair.pending(db, epoch_id)
    if previous:
        payload = json.loads(previous["payload_json"])
        manifest = repair.read_manifest(artifact(db, payload["manifest_digest"]))
        repair.require_lane_jobs(db, lane_id, generation,
                                 [item["job"]["job_id"] for item in manifest["replacements"]], authority=authority)
        source_ids = [db.execute("SELECT job_id FROM candidates WHERE id=?", (item["candidate_id"],)).fetchone()[0]
                      for item in manifest["replacements"]]
        repair.require_lane_jobs(db, lane_id, generation, [manifest["review_id"], *source_ids],
                                 authority=authority, executable=False)


def enqueue(database, epoch_id, *, authority=None, lane_id=None, generation=None):
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        store.require_lease_authority(db, authority)
        require_scope(db, epoch_id, lane_id, generation, authority)
        plan, wave_id = packet(db, epoch_id)
        events = review_events(db, epoch_id, contract.context(plan)[0]["review_id"])
        if events:
            previous = json.loads(events[0]["payload_json"])
            if previous["job_id"] != plan["job_id"]:
                raise ValueError("epoch repair replan budget exhausted; retained planning input cannot reset")
            row = db.execute("SELECT job_json FROM jobs WHERE id=?", (plan["job_id"],)).fetchone()
            if not row or json.loads(row[0]) != plan or previous["job_digest"] != digest(plan):
                raise ValueError("retained repair replan input changed")
            repair.require_lane_jobs(db, lane_id, generation, [plan["job_id"]], authority=authority)
            return plan
        stamp = store.now()
        db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                   "VALUES(?,?,'supervisor','D',4,'queued',?,?,?)",
                   (plan["job_id"], wave_id, store.canonical_json(plan), stamp, stamp))
        repair.bind_lane_jobs(db, lane_id, generation, [plan["job_id"]], authority=authority, role="review")
        header, _ = contract.context(plan)
        store.record_event(db, "epoch", epoch_id, "epoch-repair-replan-enqueued", {
            "job_id": plan["job_id"], "job_digest": digest(plan), "policy": VERSION,
            "manifest_digest": header["replan"]["manifest_digest"],
            "admission_event_id": header["replan"]["admission_event_id"],
        })
    return plan


def validate_result(result, plan):
    """Correct a planner's witnesses while retaining the defect and foundation."""
    header, _ = contract.context(plan)
    context = header["replan"]
    validate_budget(context)
    if header["authority"]["version"] != FOUNDATION_VERSION:
        raise ValueError("unknown repair replan authority")
    if result["decision"] != "repair":
        return
    old = {item["candidate_id"]: item["job"] for item in context["manifest"]["replacements"]}
    if {item["candidate_id"] for item in result["replacements"]} != set(old):
        raise ValueError("repair replan must retain the complete pending candidate packet")
    if result.get("compatibility") != context["prior_compatibility"]:
        raise ValueError("repair replan must preserve the compatibility decision and proof")
    for item in result["replacements"]:
        before, after = old[item["candidate_id"]], item["assignment"]
        for kind in before["claims"]:
            if not set(before["claims"][kind]) <= set(after["claims"][kind]):
                raise ValueError("repair replan cannot weaken admitted foundation ownership")
        if before["job_kind"] == "typed-foundation" and after["job_kind"] != "typed-foundation":
            raise ValueError("repair replan must retain typed-foundation obligations")


def poll(database, epoch_id, plan_id, *, authority=None, lane_id=None, generation=None):
    with closing(store.connect(database)) as db:
        store.require_lease_authority(db, authority)
        require_scope(db, epoch_id, lane_id, generation, authority, plan_id=plan_id)
        row = db.execute("SELECT * FROM jobs WHERE id=?", (plan_id,)).fetchone()
        if not row or row["kind"] != "supervisor":
            raise ValueError("unknown repair replan")
        plan = contract.parse_job(json.loads(row["job_json"]))
        header, _ = contract.context(plan)
        if header["epoch_id"] != epoch_id or "replan" not in header:
            raise ValueError("repair replan belongs to another epoch")
        current, _ = packet(db, epoch_id)
        if digest(current) != digest(plan):
            raise ValueError("repair replan is stale for the admitted repair or editor feedback")
        if row["status"] in {"queued", "leased"}:
            return {"status": "waiting", "epoch_id": epoch_id, "job_id": plan_id}
        if row["status"] != "investigated":
            result = json.loads(row["result_json"] or "{}").get("result", {})
            return {"status": "blocked", "epoch_id": epoch_id, "job_id": plan_id,
                    "reason": result.get("summary", row["status"])}
        _, _, result, _ = supervisor.authorized_result(db, plan_id)
        if result["decision"] != "repair":
            return {"status": "blocked", "epoch_id": epoch_id, "job_id": plan_id,
                    "reason": result["summary"]}
    return {"status": "ready", "epoch_id": epoch_id, "job_id": plan_id}


def prepare(database, epoch_id, plan_id, directory, repo, *, authority=None, lane_id=None, generation=None):
    """Materialize one completed proposal without waiting or admitting work."""
    state = poll(database, epoch_id, plan_id, authority=authority, lane_id=lane_id, generation=generation)
    if state["status"] != "ready":
        return state
    with closing(store.connect(database)) as db:
        manifest, _ = supervisor.authorized_manifest(db, plan_id, repo)
    directory = Path(directory)
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / f"{plan_id}-{digest(manifest)}.json"
    content = store.canonical_json(manifest)
    if path.exists() and path.read_text() != content:
        raise ValueError("immutable replan manifest changed")
    if not path.exists():
        with path.open("x") as output:
            output.write(content)
    return {**state, "manifest_path": path}


def propose(database, epoch_id, directory, repo, *, authority=None, timeout=1800, poll_interval=5,
            progress=None, lane_id=None, generation=None):
    plan = enqueue(database, epoch_id, authority=authority, lane_id=lane_id, generation=generation)
    deadline = time.monotonic() + timeout
    while True:
        state = prepare(database, epoch_id, plan["job_id"], directory, repo, authority=authority,
                        lane_id=lane_id, generation=generation)
        if state["status"] == "blocked":
            raise ValueError(f"repair replanner stopped: {state['reason']}")
        if state["status"] == "ready":
            return state
        if time.monotonic() >= deadline:
            raise ValueError(f"repair replanner {plan['job_id']} is pending; retained for restart")
        if progress is not None:
            progress()
        time.sleep(min(poll_interval, max(0, deadline - time.monotonic())))


def validate_replacement(db, previous, manifest, supervisor_job_id, *, authority=None,
                         lane_id=None, generation=None):
    """Validate the pending-repair exception inside ordinary admission."""
    if not supervisor_job_id:
        raise ValueError("epoch already has a pending repair")
    require_scope(db, manifest["epoch_id"], lane_id, generation, authority, plan_id=supervisor_job_id)
    plan, header, result, _ = supervisor.authorized_result(db, supervisor_job_id)
    context = header.get("replan")
    if not context or result["decision"] != "repair":
        raise ValueError("epoch already has a pending repair; an exact replan is required")
    if (context["admission_event_id"] != previous["id"]
            or context["manifest_digest"] != json.loads(previous["payload_json"])["manifest_digest"]
            or header["epoch_id"] != manifest["epoch_id"]):
        raise ValueError("repair replan no longer matches the pending admission")
    from card_agent_foundation_approval import matches_manifest
    if not matches_manifest(plan, result, manifest):
        raise ValueError("replacement manifest differs from the checked repair replan")
    retained = review_events(db, header["epoch_id"], header["review_id"])
    if (len(retained) != MAX_REPLANS_PER_REVIEW
            or json.loads(retained[0][0])["job_id"] != supervisor_job_id
            or json.loads(retained[0][0])["job_digest"] != digest(plan)):
        raise ValueError("repair replan has no retained bounded planning authorization")
    return {"epoch_id": header["epoch_id"], "previous_admission_event_id": previous["id"],
            "previous_manifest_digest": context["manifest_digest"],
            "blocked_jobs": blocked_jobs(db, context["manifest"])}


def release_replaced(db, ticket, manifest, supervisor_job_id, *, authority=None,
                     lane_id=None, generation=None):
    """Release only the exact stopped repair owners; rollback with admission."""
    if not db.in_transaction:
        raise ValueError("repair replan replacement requires the admission transaction")
    require_scope(db, manifest["epoch_id"], lane_id, generation, authority, plan_id=supervisor_job_id)
    retained = []
    for entry in ticket["blocked_jobs"]:
        identity = entry["job_id"]
        claims = [dict(row) for row in db.execute("SELECT * FROM claims WHERE job_id=? ORDER BY claim_key", (identity,))]
        db.execute("DELETE FROM claims WHERE job_id=?", (identity,))
        changed = db.execute("UPDATE jobs SET status='superseded',updated_at=? WHERE id=? AND status=?",
                             (store.now(), identity, entry["status"])).rowcount
        if changed != 1:
            raise ValueError("blocked repair changed during replan admission")
        replacements = [item["job"]["job_id"] for item in manifest["replacements"]]
        store.record_event(db, "job", identity, "repair-replanned", {
            **entry, "claims": claims, "replacements": replacements, "supervisor_job_id": supervisor_job_id,
            "previous_manifest_digest": ticket["previous_manifest_digest"],
        })
        retained.append({"job_id": identity, "claims": claims})
    store.record_event(db, "epoch", ticket["epoch_id"], "epoch-repair-replan-applied", {
        "supervisor_job_id": supervisor_job_id, "previous_admission_event_id": ticket["previous_admission_event_id"],
        "previous_manifest_digest": ticket["previous_manifest_digest"], "manifest_digest": digest(manifest),
        "replaced_jobs": retained,
    })


def apply(database, epoch_id, plan_id, manifest_path, repo, *, authority=None, lane_id=None, generation=None):
    manifest_path = Path(manifest_path)
    manifest = repair.read_manifest(manifest_path)
    if manifest["epoch_id"] != epoch_id or manifest["reviewed_by"] != f"supervisor:{plan_id}":
        raise ValueError("repair replan manifest belongs to another epoch or planner")
    return repair.admit(database, manifest_path, authority=authority, supervisor_job_id=plan_id, repo=repo,
                        lane_id=lane_id, generation=generation)


def replan_blocked(database, epoch_id, directory, repo, *, authority=None, timeout=1800, progress=None,
                   lane_id=None, generation=None):
    proposed = propose(database, epoch_id, directory, repo, authority=authority, timeout=timeout,
                       progress=progress, lane_id=lane_id, generation=generation)
    return apply(database, epoch_id, proposed["job_id"], proposed["manifest_path"], repo,
                 authority=authority, lane_id=lane_id, generation=generation)
