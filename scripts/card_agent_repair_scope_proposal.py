"""One checked Astra scope amendment, without renewing repair/replan budgets."""

from contextlib import closing
import copy
import json
from pathlib import Path
import time

import card_agent_contract as card
import card_agent_epoch_repair as repair
import card_agent_store as store
import card_agent_supervisor as supervisor
import card_agent_supervisor_contract as contract
from card_agent_foundation_authority import VERSION as FOUNDATION_VERSION
from card_agent_review import digest

VERSION = "card-repair-scope-proposal-v1"
EVENT = "epoch-repair-scope-proposed"
GUIDANCE = (
    "Decide one exact scope amendment for the retained candidate-free blocked repair, using its terminal "
    "editor feedback. This is not another replan. Keep each admitted job's identity, source, model, base, "
    "claims, dependencies and examples unchanged; copy its existing contract_spec verbatim and only append "
    "necessary instructions. Preserve every existing path, required path, evidence ID, semantic obligation "
    "and the exact compatibility decision/proof. Add only 1–12 exact paths and executable witnesses needed "
    "by the recorded missing-grant diagnosis. This separate one-use scope allowance is measured against the "
    "retained admitted manifest, not renewed original repair capacity; the 96-total-path limit still applies. "
    "Preserve frozen known-answer inputs and expected answers; "
    "pin their historical version tuples explicitly where current defaults would change, and require a "
    "separate current-profile witness. Never regenerate an old expected vector, waive a check, add unrelated "
    "features or change a retry budget. Return the complete amended assignment using the existing supervisor "
    "result format. The host retains the old repair job ID and all attempts. Fresh implementation, independent "
    "validation and exact-tree semantic review remain required. Keep contract_spec within 4000 characters: "
    "it already includes compatibility JSON and the host will not append that JSON again for amendments. "
    "Each evidence list has at most 24 IDs; if runtime_tests is full, put an added compatibility/known-answer "
    "Rust witness in roundtrip_tests without removing or moving any prior ID. Refuse if this bounded amendment is insufficient."
)


def require_legacy_boundary(db, epoch_id, job_ids=()):
    """This paused recovery allowance cannot operate on lane-owned history."""
    tables = {row[0] for row in db.execute("SELECT name FROM sqlite_master WHERE type='table' "
                                         "AND name IN ('lane_epochs','lane_jobs')")}
    if "lane_epochs" in tables and db.execute("SELECT 1 FROM lane_epochs WHERE epoch_id=?", (epoch_id,)).fetchone():
        raise ValueError("legacy scope amendment cannot operate on a lane epoch")
    if "lane_jobs" not in tables:
        return  # Schema 19 has no lane memberships and keeps the existing path.
    related = set(job_ids)
    related.update(row[0] for row in db.execute("SELECT c.job_id FROM epoch_candidates e "
                   "JOIN candidates c ON c.id=e.candidate_id WHERE e.epoch_id=?", (epoch_id,)))
    if any(db.execute("SELECT 1 FROM lane_jobs WHERE job_id=?", (job_id,)).fetchone() for job_id in related):
        raise ValueError("legacy scope amendment cannot operate on a lane job")


def packet(db, epoch_id):
    require_legacy_boundary(db, epoch_id)
    previous = repair.pending(db, epoch_id)
    if not previous:
        raise ValueError("scope proposal requires a pending repair")
    if repair.event(db, epoch_id, "epoch-repair-scope-amended"):
        raise ValueError("owner scope amendment budget exhausted")
    payload = json.loads(previous["payload_json"])
    manifest = repair.read_manifest(repair.artifact(db, payload["manifest_digest"]))
    require_legacy_boundary(db, epoch_id, [manifest["review_id"],
        *[item["job"]["job_id"] for item in manifest["replacements"]],
        *([payload["supervisor"]["job_id"]] if payload.get("supervisor") else [])])
    from card_agent_repair_approval import require_retained
    from card_agent_repair_replan import blocked_jobs
    require_retained(db, manifest, payload)
    if payload.get("owner_approval", {}).get("approval_kind") != FOUNDATION_VERSION:
        raise ValueError("scope proposal requires retained delegated Astra v2 approval")
    plan, wave = supervisor.packet(db, epoch_id, delegated=FOUNDATION_VERSION)
    header, _ = contract.context(plan)
    header["scope_amendment"] = {
        "version": VERSION, "max_amendments_per_epoch": 1, "max_added_paths": 12,
        "admission_event_id": previous["id"], "manifest_digest": payload["manifest_digest"],
        "manifest": manifest, "blocked_jobs": blocked_jobs(db, manifest),
        "compatibility": payload["owner_approval"]["compatibility_decision"], "guidance": GUIDANCE,
    }
    plan["evidence"][0] = supervisor.context_evidence(db, plan, header)
    fingerprint = digest(plan)
    plan.update(job_id="repair-scope-" + fingerprint[:32], failure_fingerprint=fingerprint,
                subject=f"Amend blocked repair scope for epoch {epoch_id}",
                questions=["Follow repair-context.scope_amendment.guidance and its retained terminal feedback; decide only the bounded missing scope."])
    require_legacy_boundary(db, epoch_id, [plan["job_id"]])
    return contract.parse_job(plan), wave


def replacement_job(plan, source, assignment, compatibility):
    context = contract.context(plan)[0]["scope_amendment"]
    previous = next((item for item in context["manifest"]["replacements"]
                     if item["candidate_id"] == source["candidate_id"]), None)
    if previous is None or previous["commit"] != source["commit"]:
        raise ValueError("scope amendment cannot change source candidates")
    before = previous["job"]
    after = {**copy.deepcopy(before), **copy.deepcopy(assignment)}
    if any(before[key] != after[key] for key in before.keys() - {"contract_spec", "path_grant", "evidence"}):
        raise ValueError("scope amendment cannot change job identity, claims or assignment")
    if not after["contract_spec"].startswith(before["contract_spec"]):
        raise ValueError("scope amendment must retain the original contract verbatim")
    for key in ("exact", "required"):
        if not set(before["path_grant"][key]) <= set(after["path_grant"][key]):
            raise ValueError("scope amendment cannot remove prior paths")
    added = set(after["path_grant"]["exact"]) - set(before["path_grant"]["exact"])
    if not 1 <= len(added) <= 12:
        raise ValueError("scope amendment requires 1–12 added exact paths")
    if any(not set(before["evidence"][key]) <= set(after["evidence"][key]) for key in before["evidence"]):
        raise ValueError("scope amendment cannot remove evidence")
    if compatibility != context["compatibility"]:
        raise ValueError("scope amendment cannot change the approved compatibility decision")
    return card.parse_job(after)


def validate_result(result, plan):
    header, _ = contract.context(plan)
    context = header["scope_amendment"]
    if (context["version"] != VERSION or context["max_amendments_per_epoch"] != 1
            or context["max_added_paths"] != 12
            or header["authority"]["version"] != FOUNDATION_VERSION):
        raise ValueError("unknown scope amendment authority")
    if result["decision"] != "repair":
        return
    if {item["candidate_id"] for item in result["replacements"]} != {
            item["candidate_id"] for item in context["manifest"]["replacements"]}:
        raise ValueError("scope amendment must retain the complete pending intake")


def enqueue(database, epoch_id, *, authority=None):
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        store.require_lease_authority(db, authority)
        plan, wave = packet(db, epoch_id)
        prior = repair.event(db, epoch_id, EVENT)
        if prior:
            value = json.loads(prior["payload_json"])
            row = db.execute("SELECT job_json FROM jobs WHERE id=?", (value["job_id"],)).fetchone()
            if value["job_id"] != plan["job_id"] or value["job_digest"] != digest(plan):
                raise ValueError("scope proposal budget exhausted; retained input cannot reset")
            if not row or json.loads(row[0]) != plan:
                raise ValueError("retained scope proposal changed")
            return plan
        stamp = store.now()
        db.execute("INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) "
                   "VALUES(?,?,'supervisor','D',4,'queued',?,?,?)",
                   (plan["job_id"], wave, store.canonical_json(plan), stamp, stamp))
        context = contract.context(plan)[0]["scope_amendment"]
        store.record_event(db, "epoch", epoch_id, EVENT, {
            "job_id": plan["job_id"], "job_digest": digest(plan), "policy": VERSION,
            "manifest_digest": context["manifest_digest"], "admission_event_id": context["admission_event_id"],
        })
    return plan


def require_maintenance_claim(db, plan_id):
    """Fence one read-only approval while ordinary queue leasing stays paused."""
    store.require_lease_authority(db, None)
    if (not store.leasing_paused(db) or store.live_lease_count(db)
            or db.execute("SELECT 1 FROM canary_runs WHERE status='running'").fetchone()):
        raise ValueError("scope maintenance requires a paused, quiescent queue without a running parent")
    row = db.execute("SELECT * FROM jobs WHERE id=?", (plan_id,)).fetchone()
    if (not row or row["kind"] != "supervisor" or row["status"] != "queued"
            or db.execute("SELECT 1 FROM attempts WHERE job_id=?", (plan_id,)).fetchone()):
        raise ValueError("scope maintenance requires an unattempted queued proposal")
    plan = contract.parse_job(json.loads(row["job_json"]))
    header, _ = contract.context(plan)
    if "scope_amendment" not in header:
        raise ValueError("scope maintenance cannot lease ordinary work or other reviews")
    current, _ = packet(db, header["epoch_id"])
    retained = repair.event(db, header["epoch_id"], EVENT)
    if (current != plan or plan_id != plan["job_id"] or not retained
            or json.loads(retained["payload_json"])["job_id"] != plan_id
            or json.loads(retained["payload_json"])["job_digest"] != digest(plan)):
        raise ValueError("scope maintenance requires the exact retained proposal")
    return plan


def poll(database, epoch_id, plan_id, *, authority=None):
    with closing(store.connect(database)) as db:
        store.require_lease_authority(db, authority)
        plan, _ = packet(db, epoch_id)
        if plan["job_id"] != plan_id:
            raise ValueError("scope proposal is stale or belongs to another epoch")
        row = db.execute("SELECT * FROM jobs WHERE id=?", (plan_id,)).fetchone()
        if not row or json.loads(row["job_json"]) != plan:
            raise ValueError("unknown or changed scope proposal")
        state = {"epoch_id": epoch_id, "job_id": plan_id}
        if row["status"] in {"queued", "leased"}:
            return {**state, "status": "waiting"}
        if row["status"] != "investigated":
            return {**state, "status": "blocked", "reason": json.loads(row["result_json"] or "{}").get("result", {}).get("summary", row["status"])}
        _, _, result, _ = supervisor.authorized_result(db, plan_id)
        return {**state, "status": "ready" if result["decision"] == "repair" else "blocked", "reason": result["summary"]}


def prepare(database, epoch_id, plan_id, directory, repo, *, authority=None):
    state = poll(database, epoch_id, plan_id, authority=authority)
    if state["status"] != "ready":
        return state
    with closing(store.connect(database)) as db:
        manifest, _ = supervisor.authorized_manifest(db, plan_id, repo)
        supersedes = contract.context(json.loads(db.execute("SELECT job_json FROM jobs WHERE id=?", (plan_id,)).fetchone()[0]))[0]["scope_amendment"]["manifest_digest"]
    directory = Path(directory)
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / f"{plan_id}-{digest(manifest)}.json"
    content = store.canonical_json(manifest)
    if path.exists() and path.read_text() != content:
        raise ValueError("immutable scope manifest changed")
    if not path.exists():
        with path.open("x") as output:
            output.write(content)
    return {**state, "manifest_path": path, "supersedes": supersedes}


def propose(database, epoch_id, directory, repo, *, authority=None, timeout=1800, poll_interval=5, progress=None):
    plan = enqueue(database, epoch_id, authority=authority)
    deadline = time.monotonic() + timeout
    while True:
        state = prepare(database, epoch_id, plan["job_id"], directory, repo, authority=authority)
        if state["status"] == "ready":
            return state
        if state["status"] == "blocked":
            raise ValueError(f"scope proposal stopped: {state['reason']}")
        if time.monotonic() >= deadline:
            raise ValueError(f"scope proposal {plan['job_id']} is pending; retained for restart")
        if progress:
            progress()
        time.sleep(min(poll_interval, max(0, deadline - time.monotonic())))


def require_proposal(db, path, manifest, prior, plan_id, repo):
    expected, supervisor_ticket = supervisor.authorized_manifest(db, plan_id, repo)
    row = db.execute("SELECT job_json FROM jobs WHERE id=?", (plan_id,)).fetchone()
    plan = json.loads(row[0])
    context = contract.context(plan)[0].get("scope_amendment")
    proposed = repair.event(db, manifest["epoch_id"], EVENT)
    if (not context or expected != manifest or context["manifest_digest"] != prior["manifest_digest"]
            or not proposed or json.loads(proposed["payload_json"])["job_id"] != plan_id
            or json.loads(proposed["payload_json"])["job_digest"] != digest(plan)):
        raise ValueError("scope amendment differs from its exact retained Astra proposal")
    return supervisor_ticket


def apply(database, epoch_id, plan_id, manifest_path, supersedes, repo):
    from card_agent_repair_amendment import amend
    path = Path(manifest_path)
    manifest = repair.read_manifest(path)
    if manifest["epoch_id"] != epoch_id or manifest["reviewed_by"] != f"supervisor:{plan_id}":
        raise ValueError("scope amendment belongs to another epoch or planner")
    return amend(database, path, None, supersedes, supervisor_job_id=plan_id, repo=repo)


def main():
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("operation", choices=("enqueue", "poll", "prepare", "propose", "apply"))
    parser.add_argument("database", type=Path)
    parser.add_argument("epoch_id")
    parser.add_argument("--job-id")
    parser.add_argument("--directory", type=Path)
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--authority")
    parser.add_argument("--timeout", type=float, default=1800)
    parser.add_argument("--manifest", type=Path)
    parser.add_argument("--supersedes")
    args = parser.parse_args()
    if args.operation in {"poll", "prepare", "apply"} and not args.job_id:
        parser.error("this operation requires --job-id")
    if args.operation in {"prepare", "propose"} and not args.directory:
        parser.error("this operation requires --directory")
    if args.operation == "enqueue":
        plan = enqueue(args.database, args.epoch_id, authority=args.authority)
        result = {"status": "enqueued", "epoch_id": args.epoch_id, "job_id": plan["job_id"]}
    elif args.operation == "poll":
        result = poll(args.database, args.epoch_id, args.job_id, authority=args.authority)
    elif args.operation == "prepare":
        result = prepare(args.database, args.epoch_id, args.job_id, args.directory, args.repo, authority=args.authority)
    elif args.operation == "propose":
        result = propose(args.database, args.epoch_id, args.directory, args.repo, authority=args.authority, timeout=args.timeout)
    else:
        if not args.manifest or not args.supersedes or args.authority:
            parser.error("apply requires --manifest, --supersedes and a paused queue with no --authority")
        result = apply(args.database, args.epoch_id, args.job_id, args.manifest, args.supersedes, args.repo)
    print(json.dumps(result, default=str))


if __name__ == "__main__":
    main()
