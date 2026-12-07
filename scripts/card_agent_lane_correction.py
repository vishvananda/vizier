"""One checked upstream metadata correction at an already observed main tip.

This is not candidate repair, another reconciliation, or a gate waiver. A
paused owner authorizes one successor build and one ordinary exact-tree review
within the existing six-review ceiling. Failed history is never rewritten.
"""

import ast
from contextlib import closing
import importlib
import json
from pathlib import Path
import subprocess
import tempfile

import card_agent_baseline as baseline
import card_agent_epoch_checkpoint as checkpoints
import card_agent_epoch_repair as repair
import card_agent_lane_observation as observation
import card_agent_lanes as lanes
import card_agent_publish as publisher
import card_agent_review as review
import card_agent_store as store
import card_agent_supervisor_contract as supervisor

EVENT = "lane-metadata-correction-authorized"
SPENT = "lane-metadata-correction-build-reserved"
APPLIED = "lane-metadata-correction-applied"
REVIEW = "lane-metadata-correction-review-enqueued"
CONTRACT = "card-agent-lane-metadata-correction-v1"
LEDGER = "policy/compatibility-versions.json"
TESTS = "scripts/tests/test_card_scale_architecture.py"
FILES = (LEDGER, TESTS)
LABEL = "upstream-metadata-correction"


def event(db, epoch_id, kind):
    row = repair.event(db, epoch_id, kind)
    return json.loads(row["payload_json"]) if row else None


def ticket(db, epoch_id):
    value = event(db, epoch_id, EVENT)
    if value is not None:
        retained = json.loads(checkpoints.artifact(db, value["digest"]).read_text())
        if retained.get("contract") != CONTRACT or retained["state"]["epoch"]["id"] != epoch_id:
            raise ValueError("metadata correction receipt differs from its epoch")
        return retained
    return None


def history(db, epoch_id):
    return sorted(row[0] for row in db.execute("SELECT id FROM jobs WHERE kind='semantic-review' "
        "AND json_extract(job_json,'$.lineage_id')=?", (f"epoch-{epoch_id[:70]}",)))


def _rows(db, query, *args):
    return [dict(row) for row in db.execute(query, args)]


def _stable(db, scope):
    saved = lanes.require_lane(db, **scope, include_paused=True)
    from card_agent_lane_retirement import require_not_retired
    require_not_retired(db, scope["lane_id"], scope["generation"])
    epoch = db.execute("SELECT * FROM epochs WHERE id=?", (saved["active_epoch_id"],)).fetchone()
    if not epoch or epoch["status"] != "frozen" or epoch["base_commit"] != saved["base_commit"]:
        raise ValueError("metadata correction requires the unchanged frozen lane epoch")
    lanes.require_lane(db, **scope, epoch_id=epoch["id"], include_paused=True)
    if repair.pending(db, epoch["id"]):
        raise ValueError("metadata correction cannot replace pending candidate repair")
    if db.execute("SELECT 1 FROM lane_publications WHERE lane_id=? AND status='leased'", (saved["id"],)).fetchone() or db.execute(
        "SELECT 1 FROM events e JOIN epoch_builds b ON b.id=e.entity_id WHERE b.epoch_id=? "
        "AND e.event_type='publication-intended'", (epoch["id"],)).fetchone():
        raise ValueError("metadata correction cannot change publisher ownership or intent")
    selected = _rows(db, "SELECT * FROM epoch_candidates WHERE epoch_id=? AND disposition='selected' ORDER BY position", epoch["id"])
    candidates, jobs, claims, paths, attempts, lifetimes, validations = [], [], [], [], [], [], []
    for selection in selected:
        candidate = dict(db.execute("SELECT * FROM candidates WHERE id=?", (selection["candidate_id"],)).fetchone())
        job = dict(db.execute("SELECT * FROM jobs WHERE id=?", (candidate["job_id"],)).fetchone())
        lanes.require_job_lane(db, job["id"], **scope, include_paused=True)
        if candidate["status"] != "verified" or job["status"] != "verified-candidate":
            raise ValueError("metadata correction requires unchanged verified candidates")
        repair.require_quiescent_jobs(db, [job["id"]])
        owned = _rows(db, "SELECT * FROM claims WHERE job_id=? ORDER BY claim_key", job["id"])
        if {(r["claim_key"], r["claim_kind"]) for r in owned} != set(store.job_requirement_rows(json.loads(job["job_json"]))):
            raise ValueError("metadata correction lost exact candidate claims")
        changed = _rows(db, "SELECT * FROM candidate_paths WHERE candidate_id=? ORDER BY path", candidate["id"])
        if set(FILES) & {r["path"] for r in changed}:
            raise ValueError("metadata correction overlaps unchanged candidate paths")
        candidates.append(candidate)
        jobs.append(job)
        claims.extend(owned)
        paths.extend(changed)
        attempts.extend(_rows(db, "SELECT * FROM attempts WHERE job_id=? ORDER BY attempt_number,id", job["id"]))
        lifetimes.extend(_rows(db, "SELECT * FROM candidate_lifecycle WHERE candidate_id=?", candidate["id"]))
        validations.extend(_rows(db, "SELECT * FROM validations WHERE candidate_id=? ORDER BY id", candidate["id"]))
    if not selected:
        raise ValueError("metadata correction requires a selected cohort")
    # Additional claims are never borrowed from another live or parked owner.
    for path in FILES:
        if db.execute("SELECT 1 FROM claims WHERE claim_key=?", ("path:" + path,)).fetchone():
            raise ValueError("metadata correction path has an existing global owner")
    return {"scope": scope, "epoch": dict(epoch), "selected": selected, "candidates": candidates,
            "jobs": jobs, "claims": claims, "paths": paths, "attempts": attempts, "lifetimes": lifetimes, "validations": validations,
            "lane": {k: saved[k] for k in ("id", "generation", "authority", "base_commit", "source_digests_json", "active_epoch_id")},
            "parent_base": lanes._parent(db, scope["authority"], include_paused=True)["current_base"]}


def _boundary(db, scope):
    state = _stable(db, scope)
    saved = lanes.lane(db, scope["lane_id"])
    if (saved["phase"] != "validating" or not (saved["pause_reason"] or store.leasing_paused(db))
            or lanes.live_lane_leases(db, saved["id"])):
        raise ValueError("metadata correction authorization requires a paused quiescent validating lane")
    epoch_id = state["epoch"]["id"]
    reconciliation = db.execute("SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
        "AND event_type='lane-reconciliation-started' AND json_extract(payload_json,'$.generation')=?",
        (saved["id"], saved["generation"])).fetchall()
    if len(reconciliation) != 1:
        raise ValueError("metadata correction requires exactly one retained main observation")
    retained = json.loads(reconciliation[0][0])
    observed = observation.require_observation(db, retained["observation_digest"], saved, retained["expected_main"])
    approved = dict(db.execute("SELECT * FROM epoch_builds WHERE id=?", (retained["previous_proof"]["id"],)).fetchone())
    failed = dict(db.execute("SELECT * FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch_id,)).fetchone())
    if (approved["status"] != "accepted" or approved["failure_reason"] or failed["status"] != "failed"
            or failed["build_number"] != approved["build_number"] + 1
            or approved["epoch_id"] != epoch_id or failed["frozen_base"] != state["epoch"]["base_commit"]):
        raise ValueError("metadata correction requires the first failed reconciliation of an accepted build")
    for key in ("id", "epoch_id", "frozen_base", "publication_base", "delivery_commit", "delivery_tree", "report_digest"):
        if retained["previous_proof"][key] != approved[key]:
            raise ValueError("accepted reconciliation proof changed")
    accepted_report = json.loads(checkpoints.artifact(db, approved["report_digest"]).read_text())
    failed_report = json.loads(checkpoints.artifact(db, failed["report_digest"]).read_text())
    ids = [r["candidate_id"] for r in state["selected"]]
    if retained["previous_proof"]["candidate_ids"] != ids or observed["parent_base"] != state["parent_base"]:
        raise ValueError("metadata correction observation changed its accepted parent or selection")
    for build, report, status in ((approved, accepted_report, "ready"), (failed, failed_report, "failed")):
        if (report.get("contract") != "card-agent-epoch-build-report-v1" or report.get("schema_version") != 1
                or report.get("build_id") != build["id"] or report.get("epoch_id") != epoch_id
                or report.get("status") != status or report.get("candidate_ids") != ids
                or report.get("frozen_base") != state["epoch"]["base_commit"]):
            raise ValueError("metadata correction report changed its frozen boundary")
    stages = failed_report.get("stages", [])
    if (accepted_report.get("rebase_count", 0) != 0 or accepted_report.get("reason") != ""
            or failed_report.get("rebase_count") != 1 or failed_report.get("publication_base") != observed["observed_main"]
            or failed_report.get("reason") != failed["failure_reason"] or not stages
            or stages[-1].get("stage") not in {"rebase-focused:" + key for key in ids}
            or stages[-1].get("status") != "failed" or any(s.get("status") != "passed" for s in stages[:-1])):
        raise ValueError("metadata correction requires an isolated post-rebase focused-check failure")
    log = checkpoints.artifact(db, failed_report["log_sha256"])
    reviews = history(db, epoch_id)
    if len(reviews) >= supervisor.AUTHORITY["max_epoch_reviews"]:
        raise ValueError("metadata correction semantic review budget exhausted")
    checkpoint_event = repair.event(db, epoch_id, "review-boundary-retained")
    checkpoint_digest = json.loads(checkpoint_event["payload_json"])["digest"]
    checkpoint = json.loads(checkpoints.artifact(db, checkpoint_digest).read_text())
    if (checkpoint.get("epoch_id"), checkpoint.get("target"), checkpoint.get("tree"), checkpoint.get("candidate_ids"),
            checkpoint.get("publication_base"), checkpoint.get("rebase_count")) != (
            epoch_id, approved["delivery_commit"], approved["delivery_tree"], ids, approved["publication_base"], 0):
        raise ValueError("metadata correction lost its original accepted checkpoint")
    review_rows = _rows(db, "SELECT * FROM jobs WHERE kind='semantic-review' AND json_extract(job_json,'$.lineage_id')=? ORDER BY id",
                        f"epoch-{epoch_id[:70]}")
    return {"state": state, "accepted_build": approved, "failed_build": failed, "reconciliation": retained,
            "observation": observed, "checkpoint_digest": checkpoint_digest, "prior_review_ids": reviews,
            "prior_reviews": review_rows,
            "accepted_report": accepted_report, "failed_report": failed_report, "failure_log_digest": store.sha256(log)}


def _regression(before, after):
    original, updated = ast.parse(before), ast.parse(after)
    additions = []
    classes = {node.name: node for node in original.body if isinstance(node, ast.ClassDef)}
    for node in updated.body:
        if isinstance(node, ast.ClassDef) and node.name in classes:
            names = {item.name for item in classes[node.name].body if isinstance(item, ast.FunctionDef)}
            for item in list(node.body):
                if isinstance(item, ast.FunctionDef) and item.name not in names and item.name.startswith("test_") and not item.decorator_list:
                    additions.append(item.name)
                    node.body.remove(item)
    if not 1 <= len(additions) <= 4 or ast.dump(original) != ast.dump(updated):
        raise ValueError("metadata correction may only add bounded checker regression methods")
    return additions


def _retain(path, encoded):
    """A crash before DB admission may leave the same immutable artifact."""
    try:
        publisher.retain(path, encoded)
    except FileExistsError:
        if path.is_symlink() or not path.is_file() or path.read_bytes() != encoded:
            raise ValueError("metadata correction artifact path contains different bytes") from None


def metadata_patch(repo, observed, commit):
    publisher.exact_commit(repo, commit)
    if publisher.git(repo, "show", "-s", "--format=%P", commit) != observed:
        raise ValueError("metadata correction must have the exact observed main as its sole parent")
    if publisher.git(repo, "diff", "--name-only", observed, commit).splitlines() != list(FILES):
        raise ValueError("metadata correction must change only the owner ledger and its regression")
    files = {}
    for path in FILES:
        for rev in (observed, commit):
            if not publisher.git(repo, "ls-tree", rev, "--", path).startswith("100644 blob "):
                raise ValueError("metadata correction files must retain ordinary file modes")
        files[path] = {"before": publisher.git(repo, "rev-parse", f"{observed}:{path}"),
                       "after": publisher.git(repo, "rev-parse", f"{commit}:{path}")}
    old = json.loads(publisher.git(repo, "show", f"{observed}:{LEDGER}"))
    new = json.loads(publisher.git(repo, "show", f"{commit}:{LEDGER}"))
    added = [row for row in new["boundaries"] if row not in old["boundaries"]]
    if len(added) != 1 or {**new, "boundaries": [row for row in new["boundaries"] if row not in added]} != old:
        raise ValueError("metadata correction must add exactly one missing owner without changing history")
    entry = added[0]
    if (set(entry) != {"id", "path", "constant", "baseline", "owner", "decision"}
            or not isinstance(entry["path"], str) or not entry["path"].startswith("crates/")
            or "/src/" not in entry["path"] or not entry["path"].endswith(".rs")
            or ".." in entry["path"].split("/") or not isinstance(entry["constant"], str)
            or not {"VERSION", "PROFILE", "ABI"}.intersection(entry["constant"].split("_"))):
        raise ValueError("metadata correction needs one existing Rust version declaration")
    architecture = importlib.import_module("check-card-scale-architecture")
    source = publisher.git(repo, "show", f"{observed}:{entry['path']}")
    declarations = [{"path": entry["path"], "constant": constant, "value": int(number.replace("_", ""))}
                    for constant, number in architecture.VERSION_RE.findall(source) if constant == entry["constant"]]
    if (len(declarations) != 1 or architecture.version_failures({"versions": declarations}, [entry], [])
            or any(row["id"] == entry["id"] or (row["path"], row["constant"]) == (entry["path"], entry["constant"])
                   for row in old["boundaries"])):
        raise ValueError("metadata correction does not own an existing unregistered declaration")
    tests = _regression(publisher.git(repo, "show", f"{observed}:{TESTS}"), publisher.git(repo, "show", f"{commit}:{TESTS}"))
    return {"commit": commit, "parent": observed, "files": files, "boundary": entry, "regressions": tests}


def authorize(database, lane_id, generation, authority, repo, correction_commit, directory, *, approved_by, reason):
    """Prepare Git/artifacts without a writer, then CAS the paused exact scope."""
    for label, value, limit in (("approved_by", approved_by, 200), ("reason", reason, 1500)):
        if not isinstance(value, str) or not 1 <= len(value.strip()) <= limit:
            raise ValueError("metadata correction requires bounded " + label)
    scope = {"lane_id": lane_id, "generation": generation, "authority": authority}
    with closing(store.connect(database)) as db:
        prepared = _boundary(db, scope)
        old = ticket(db, prepared["state"]["epoch"]["id"])
        if old:
            if old["patch"]["commit"] != correction_commit or old["approved_by"] != approved_by or old["reason"] != reason:
                raise ValueError("metadata correction allowance already has a different immutable ticket")
            return old
        observed = prepared["observation"]["observed_main"]
        patch = metadata_patch(repo, observed, correction_commit)
        diagnostic = "architecture debt: version declaration has no compatibility owner: " + patch["boundary"]["path"] + "::" + patch["boundary"]["constant"]
        log = checkpoints.artifact(db, prepared["failure_log_digest"]).read_text()
        if [line for line in log.splitlines() if line.startswith("architecture debt:")] != [diagnostic]:
            raise ValueError("metadata correction failure log must prove only this upstream missing owner")
        report, build = prepared["accepted_report"], prepared["accepted_build"]
        if (report.get("delivery_commit"), report.get("delivery_tree"), report.get("publication_base")) != (
                build["delivery_commit"], build["delivery_tree"], build["publication_base"]):
            raise ValueError("accepted correction predecessor report differs from its delivery")
        stages = report.get("stages", [])
        gates = [s for s in stages if s.get("stage", "").endswith("production-gate")]
        if not stages or any(s.get("status") != "passed" for s in stages) or not gates:
            raise ValueError("metadata correction requires all original accepted stages to pass")
        gate = publisher.describe_registered(db, gates[-1]["gate_report"])
        bundle = publisher.describe_registered(db, report["delivery_bundle"])
        if publisher.git(repo, "bundle", "list-heads", str(bundle)).splitlines() != [build["delivery_commit"] + " HEAD"]:
            raise ValueError("accepted correction predecessor bundle changed")
        publisher.git(repo, "bundle", "verify", str(bundle))
        publisher.git(repo, "fetch", "--no-tags", "--no-write-fetch-head", str(bundle), build["delivery_commit"])
        proof = baseline.gate_proof(repo, build["delivery_commit"], gate)
        if proof["tested_commit"] != build["delivery_commit"] or proof["target_tree"] != build["delivery_tree"]:
            raise ValueError("metadata correction requires the exact accepted-tree production gate")
        from card_agent_semantic_gate import require_delivery_review
        require_delivery_review(database, build)
        frozen = prepared["state"]["epoch"]["base_commit"]
        before = publisher.git(repo, "merge-tree", "--write-tree", f"--merge-base={frozen}", observed, build["delivery_commit"])
        after = publisher.git(repo, "merge-tree", "--write-tree", f"--merge-base={frozen}", correction_commit, build["delivery_commit"])
        directory = Path(directory)
        directory.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(prefix="lane-correction-") as temporary:
            bundle_path = Path(temporary) / "correction.bundle"
            # Bundle requires a named ref. Keep it in a disposable local bare
            # repository, never retarget the executor checkout or shared refs.
            bare = Path(temporary) / "objects.git"
            publisher.git(repo, "clone", "--bare", "--shared", "--quiet", str(Path(repo).resolve()), str(bare))
            publisher.git(bare, "update-ref", "refs/heads/metadata-correction", correction_commit)
            publisher.git(bare, "bundle", "create", str(bundle_path), "refs/heads/metadata-correction", "^" + observed)
            encoded = bundle_path.read_bytes()
        bundle_path = directory / (review.digest(patch) + ".bundle")
        _retain(bundle_path, encoded)
        value = {"contract": CONTRACT, **prepared, "patch": patch, "reconciled_tree": before, "corrected_tree": after,
                 "accepted_gate": proof, "approved_by": approved_by, "reason": reason,
                 "correction_bundle_digest": store.sha256(bundle_path)}
        path = directory / (review.digest(value) + ".json")
        _retain(path, store.canonical_json(value).encode())
        with db:
            db.execute("BEGIN IMMEDIATE")
            epoch_id = prepared["state"]["epoch"]["id"]
            if ticket(db, epoch_id) or _boundary(db, scope) != prepared:
                raise ValueError("metadata correction boundary changed during preparation")
            store.register_artifact(db, bundle_path, "application/x-git-bundle")
            checksum = store.register_artifact(db, path, "application/json")
            store.record_event(db, "epoch", epoch_id, EVENT, {"digest": checksum})
        return value


def checked(db, value):
    if _stable(db, value["state"]["scope"]) != value["state"]:
        raise ValueError("metadata correction changed its exact candidate, claim or pin boundary")
    for key in ("accepted_build", "failed_build"):
        if dict(db.execute("SELECT * FROM epoch_builds WHERE id=?", (value[key]["id"],)).fetchone()) != value[key]:
            raise ValueError("metadata correction historical build changed")
    for row in value["prior_reviews"]:
        if dict(db.execute("SELECT * FROM jobs WHERE id=?", (row["id"],)).fetchone()) != row:
            raise ValueError("metadata correction historical review receipt changed")
    for checksum in (value["accepted_build"]["report_digest"], value["failed_build"]["report_digest"],
                     value["failure_log_digest"], value["checkpoint_digest"], value["correction_bundle_digest"],
                     value["accepted_gate"]["sha256"], value["accepted_report"]["delivery_bundle"]["sha256"]):
        checkpoints.artifact(db, checksum)
    saved = lanes.lane(db, value["state"]["scope"]["lane_id"])
    reconciliations = _rows(db, "SELECT payload_json FROM events WHERE entity_type='lane' AND entity_id=? "
        "AND event_type='lane-reconciliation-started' AND json_extract(payload_json,'$.generation')=?", saved["id"], saved["generation"])
    if len(reconciliations) != 1 or json.loads(reconciliations[0]["payload_json"]) != value["reconciliation"]:
        raise ValueError("metadata correction changed its one retained reconciliation")
    observation.require_observation(db, value["reconciliation"]["observation_digest"], saved, value["observation"]["observed_main"])


def can_resume(db, epoch_id, failed_build_id):
    value = ticket(db, epoch_id)
    if value is None or value["failed_build"]["id"] != failed_build_id or event(db, epoch_id, SPENT):
        return False
    checked(db, value)
    return history(db, epoch_id) == value["prior_review_ids"]


def prepare_build(database, epoch, contexts, repo, current_main, checkpoint):
    with closing(store.connect(database)) as db:
        value = ticket(db, epoch["id"])
        if value is None:
            return None
        if event(db, epoch["id"], SPENT):
            checked(db, value)
            latest = db.execute("SELECT status FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch["id"],)).fetchone()
            if latest[0] not in {"waiting-review", "ready", "accepted"}:
                raise ValueError("metadata correction successor allowance is spent; another failure needs owner action")
            if (not checkpoint or checkpoint.get("rebase_count") != 1 or current_main != value["observation"]["observed_main"]
                    or checkpoint.get("publication_base") != current_main
                    or not any(s.get("ticket_digest") == review.digest(value) and s.get("stage") == "upstream-metadata-correction"
                               for s in checkpoint.get("stages", []))):
                raise ValueError("metadata correction resume requires its retained corrected checkpoint")
            return None  # ReviewPending resumes the normal corrected checkpoint.
        latest = db.execute("SELECT id FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch["id"],)).fetchone()
        if not can_resume(db, epoch["id"], latest[0]):
            raise ValueError("metadata correction is not authorized for the latest failed build")
        if (current_main != value["observation"]["observed_main"] or epoch != value["state"]["epoch"]
                or [c["candidate"]["id"] for c in contexts] != [r["candidate_id"] for r in value["state"]["selected"]]
                or checkpoint != json.loads(checkpoints.artifact(db, value["checkpoint_digest"]).read_text())):
            raise ValueError("metadata correction build changed its exact reconciliation input")
        publisher.git(repo, "fetch", "--no-tags", "--no-write-fetch-head", str(checkpoints.artifact(db, value["correction_bundle_digest"])), value["patch"]["commit"])
        if metadata_patch(repo, current_main, value["patch"]["commit"]) != value["patch"]:
            raise ValueError("metadata correction patch changed")
        return {**checkpoint, "stages": value["accepted_report"]["stages"],
                "semantic_reviews": value["accepted_report"]["semantic_reviews"], "correction": value}


def reserve_build(db, epoch_id, new_build_id):
    """Call inside the builder's writer transaction, before inserting its row."""
    value = ticket(db, epoch_id)
    latest = db.execute("SELECT id FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch_id,)).fetchone()
    if not value or not can_resume(db, epoch_id, latest[0]):
        raise ValueError("metadata correction successor build allowance is spent or stale")
    if not db.in_transaction or new_build_id != f"{epoch_id}:build-{value['failed_build']['build_number'] + 1}":
        raise ValueError("metadata correction requires its exact next build inside the builder transaction")
    lanes.require_lane(db, **value["state"]["scope"], epoch_id=epoch_id)
    if lanes.live_lane_leases(db, value["state"]["scope"]["lane_id"]):
        raise ValueError("metadata correction cannot supersede a live lane execution")
    store.record_event(db, "epoch", epoch_id, SPENT, {"ticket_digest": review.digest(value), "build_id": new_build_id})


def _building(db, value, epoch_id, build_id):
    if event(db, epoch_id, SPENT) != {"ticket_digest": review.digest(value), "build_id": build_id} or event(db, epoch_id, APPLIED):
        raise ValueError("metadata correction applies only once in its reserved build")
    row = db.execute("SELECT id,status FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1", (epoch_id,)).fetchone()
    if row is None or tuple(row) != (build_id, "building"):
        raise ValueError("metadata correction requires its exact latest live builder")


def apply_patch(database, epoch_id, build_id, worktree):
    with closing(store.connect(database)) as db:
        value = ticket(db, epoch_id)
        checked(db, value)
        _building(db, value, epoch_id, build_id)
    if publisher.git(worktree, "status", "--porcelain") or publisher.git(worktree, "rev-parse", "HEAD^{tree}") != value["reconciled_tree"]:
        raise ValueError("metadata correction differs from the exact reconstructed reconciliation tree")
    publisher.git(worktree, "merge-base", "--is-ancestor", value["observation"]["observed_main"], "HEAD")
    publisher.git(worktree, "-c", "core.hooksPath=/dev/null", "cherry-pick", value["patch"]["commit"])
    target, tree = publisher.git(worktree, "rev-parse", "HEAD"), publisher.git(worktree, "rev-parse", "HEAD^{tree}")
    if tree != value["corrected_tree"]:
        raise ValueError("metadata correction produced another tree")
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        checked(db, value)
        _building(db, value, epoch_id, build_id)
        store.record_event(db, "epoch", epoch_id, APPLIED, {"ticket_digest": review.digest(value), "build_id": build_id, "commit": target, "tree": tree})
    return {"stage": "upstream-metadata-correction", "status": "passed", "ticket_digest": review.digest(value), "commit": target, "tree": tree}


def review_authorization(db, job, prior_ids):
    if not job["lineage_id"].startswith("epoch-"):
        return None
    epoch_id = job["lineage_id"][6:]
    value = ticket(db, epoch_id)
    if value is None or not event(db, epoch_id, APPLIED) or event(db, epoch_id, REVIEW):
        return None
    checked(db, value)
    if prior_ids != value["prior_review_ids"] or history(db, epoch_id) != prior_ids or len(prior_ids) >= supervisor.AUTHORITY["max_epoch_reviews"]:
        raise ValueError("metadata correction review allowance is spent or exhausted")
    boundary_event = repair.event(db, epoch_id, "review-boundary-retained")
    applied_event = repair.event(db, epoch_id, APPLIED)
    checkpoint = json.loads(checkpoints.artifact(db, json.loads(boundary_event["payload_json"])["digest"]).read_text())
    integration = json.loads(job["evidence"][0]["content"])
    if (boundary_event["id"] <= applied_event["id"] or checkpoint.get("target") != job["base_ref"]
            or checkpoint.get("publication_base") != value["observation"]["observed_main"] or checkpoint.get("rebase_count") != 1
            or checkpoint.get("candidate_ids") != [r["candidate_id"] for r in value["state"]["selected"]]
            or integration.get("base") != checkpoint["publication_base"] or integration.get("target") != checkpoint["target"]
            or integration.get("checks") != {"candidate_ids": checkpoint["candidate_ids"], "stages": checkpoint["stages"]}
            or any(s.get("status") != "passed" for s in checkpoint["stages"])
            or not any(s.get("ticket_digest") == review.digest(value) and s.get("stage") == "upstream-metadata-correction" for s in checkpoint["stages"])):
        raise ValueError("metadata correction review differs from its corrected checkpoint")
    return {"approved_by": value["approved_by"], "reason": value["reason"] + " [metadata-correction " + review.digest(value) + "]", "prior_review_ids": prior_ids}


def require_enqueue(db, job, authorization, checksum, scope):
    epoch_id = job["lineage_id"][6:]
    value = ticket(db, epoch_id)
    if (value is None or authorization is None or review.digest(value) != checksum or value["state"]["scope"] != scope
            or review_authorization(db, job, history(db, epoch_id)) != authorization):
        raise ValueError("metadata correction enqueue requires its exact one-use ticket")
    store.record_event(db, "epoch", epoch_id, REVIEW, {"ticket_digest": checksum, "job_id": job["job_id"], "job_digest": review.digest(job)})


def main(argv=None):
    import argparse
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--database", type=Path, required=True)
    parser.add_argument("--lane", required=True)
    parser.add_argument("--generation", type=int, required=True)
    parser.add_argument("--authority", required=True)
    parser.add_argument("--repo", type=Path, required=True)
    parser.add_argument("--correction-commit", required=True)
    parser.add_argument("--directory", type=Path, required=True)
    parser.add_argument("--approved-by", required=True)
    parser.add_argument("--reason", required=True)
    args = parser.parse_args(argv)
    try:
        value = authorize(args.database, args.lane, args.generation, args.authority, args.repo,
            args.correction_commit, args.directory, approved_by=args.approved_by, reason=args.reason)
    except (OSError, ValueError, KeyError, subprocess.CalledProcessError) as error:
        parser.exit(2, str(error) + "\n")
    print(store.canonical_json({"status": "authorized", "ticket_digest": review.digest(value),
        "epoch_id": value["state"]["epoch"]["id"], "correction_commit": value["patch"]["commit"],
        "expected_main": value["observation"]["observed_main"], "prior_review_ids": value["prior_review_ids"]}))


if __name__ == "__main__":
    main()
