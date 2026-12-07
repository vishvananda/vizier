"""Recover accepted bookkeeping before explicitly abandoning a crashed canary.

The caller owns the canary lock. This helper requires paused, quiescent leases
and leaves the run running so the caller can abandon only its unaccepted tail.
It never accepts a build, changes candidate ownership, publishes, or runs gates.
"""

from contextlib import closing
import hashlib
import json
import os
from pathlib import Path
import subprocess
import tempfile

import card_agent_reports as reports
import card_agent_store as store
from card_agent_epoch_checkpoint import artifact


def _descriptor(db, value):
    if not isinstance(value, dict) or reports.describe(Path(value["path"])) != value:
        raise ValueError("accepted crash recovery evidence changed")
    return artifact(db, value["sha256"])


def _write_report(state_dir, retained):
    content = store.canonical_json(retained)
    directory = Path(state_dir).resolve() / "canary-crash-recovery"
    directory.mkdir(parents=True, exist_ok=True)
    if directory.resolve().parent != Path(state_dir).resolve():
        raise ValueError("crash recovery artifact directory escapes retained state")
    path = directory / f"{hashlib.sha256(content.encode()).hexdigest()}.json"
    # Publish only complete bytes. Death before linking leaves an unregistered
    # temporary file, never a partial report at the immutable digest path.
    temporary = None
    try:
        with tempfile.NamedTemporaryFile(mode="w", encoding="utf-8", dir=directory,
                                         prefix=".pending-", delete=False) as output:
            temporary = Path(output.name)
            output.write(content)
            output.flush()
            os.fsync(output.fileno())
        try:
            os.link(temporary, path)
        except FileExistsError:
            if path.is_symlink() or path.read_text() != content:
                raise ValueError("crash recovery report changed") from None
    finally:
        if temporary is not None:
            temporary.unlink(missing_ok=True)
    return path


def _accepted_report(db, database, build, epoch, base, repo, require_review):
    if (epoch is None or build["status"] != "accepted" or build["failure_reason"]
            or epoch["status"] != "completed" or build["epoch_id"] != epoch["id"]
            or epoch["base_commit"] != base or build["frozen_base"] != base
            or epoch["delivery_commit"] != build["delivery_commit"]
            or epoch["integration_head"] != build["delivery_commit"]):
        raise ValueError("accepted crash recovery has a broken delivery chain")
    report = json.loads(artifact(db, build["report_digest"]).read_text())
    selected = db.execute(
        "SELECT c.id,c.status,j.status AS job_status FROM epoch_candidates ec "
        "JOIN candidates c ON c.id=ec.candidate_id JOIN jobs j ON j.id=c.job_id "
        "WHERE ec.epoch_id=? AND ec.disposition='selected' ORDER BY ec.position",
        (epoch["id"],),
    ).fetchall()
    if (report.get("contract") != "card-agent-epoch-build-report-v1"
            or report.get("schema_version") != 1 or report.get("status") != "ready"
            or report.get("reason") != "" or report.get("build_id") != build["id"]
            or any(report.get(key) != build[key] for key in
                   ("epoch_id", "frozen_base", "publication_base", "delivery_commit", "delivery_tree"))
            or not selected or report.get("candidate_ids") != [row["id"] for row in selected]
            or any(row["status"] != "promoted" or row["job_status"] != "promoted" for row in selected)):
        raise ValueError("accepted crash recovery report differs from its completed epoch")
    stages = report.get("stages", [])
    gates = [stage for stage in stages if stage.get("stage", "").endswith("production-gate")]
    if not stages or any(stage.get("status") != "passed" for stage in stages) or not gates:
        raise ValueError("accepted crash recovery requires all passing stages and a production gate")
    gate = json.loads(_descriptor(db, gates[-1].get("gate_report")).read_text())
    if (gate.get("schema_version") != 1 or gate.get("verification_lane") != "production-integration"
            or gate.get("failures") != [] or gate.get("git", {}).get("commit") != build["delivery_commit"]):
        raise ValueError("accepted crash recovery requires retained passing production evidence")
    bundle = _descriptor(db, report.get("delivery_bundle"))
    delivery = build["delivery_commit"]
    advertised = subprocess.check_output(
        ("git", "bundle", "list-heads", str(bundle)), cwd=repo, text=True, timeout=30,
    ).splitlines()
    tree = subprocess.check_output(
        ("git", "rev-parse", f"{delivery}^{{tree}}"), cwd=repo, text=True, timeout=30,
    ).strip()
    if (advertised != [f"{delivery} HEAD"] or tree != build["delivery_tree"]
            or any(subprocess.run(("git", "merge-base", "--is-ancestor", ancestor, delivery), cwd=repo,
                                  stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=30).returncode
                   for ancestor in (base, build["publication_base"]))):
        raise ValueError("accepted crash recovery delivery is not the retained descendant tree")
    # This is the normal receipt validator, not the review dispatcher.
    require_review(database, dict(build))
    return report


def _prefix(db, database, run, repo, require_review):
    links = db.execute("SELECT * FROM canary_epochs WHERE canary_id=? ORDER BY sequence", (run["id"],)).fetchall()
    accepted, base, tail = [], run["initial_base"], False
    for sequence, link in enumerate(links, 1):
        if link["sequence"] != sequence:
            raise ValueError("accepted crash recovery canary sequence has a gap")
        epoch = db.execute("SELECT * FROM epochs WHERE id=?", (link["epoch_id"],)).fetchone()
        builds = db.execute("SELECT * FROM epoch_builds WHERE epoch_id=? AND status='accepted'",
                            (link["epoch_id"],)).fetchall()
        if not builds:
            if epoch is None or epoch["status"] == "completed" or link["status"] == "completed":
                raise ValueError("completed epoch lacks an accepted build; explicit acceptance reconciliation required")
            tail = True
            continue
        if tail or len(builds) != 1 or link["status"] not in ("building", "completed"):
            raise ValueError("accepted crash recovery requires one contiguous accepted prefix")
        build = builds[0]
        if (link["build_id"] not in (None, build["id"])
                or link["delivery_commit"] not in (None, build["delivery_commit"])
                or (link["status"] == "completed" and
                    (link["build_id"] is None or link["delivery_commit"] is None))):
            raise ValueError("accepted crash recovery canary link conflicts with its build")
        report = _accepted_report(db, database, build, epoch, base, repo, require_review)
        accepted.append((dict(link), dict(build), report))
        base = build["delivery_commit"]
    heads = [run["initial_base"], *(build["delivery_commit"] for _, build, _ in accepted)]
    if (run["completed_epochs"] < 0 or run["completed_epochs"] >= len(heads)
            or run["current_base"] != heads[run["completed_epochs"]]
            or len(accepted) > run["target_epochs"]):
        raise ValueError("accepted crash recovery counters conflict with the durable prefix")
    return accepted, base


def recover_accepted_prefix(database, canary_id, state_dir, reason, repo, require_review):
    """Repair only accepted canary links and retain a failed report for resume.

    An accepted build and completed epoch must both already exist. In particular,
    a ready build with a completed epoch is refused, never silently accepted or
    abandoned. Repeating this helper is safe if the caller died before its final
    abandonment transaction. No report is invented for a zero-acceptance run.
    """
    if not reason.strip():
        raise ValueError("crash recovery requires an explicit abandonment reason")
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        if not store.leasing_paused(db) or store.live_lease_count(db):
            raise ValueError("crash recovery requires paused and quiescent leases")
        run = db.execute("SELECT * FROM canary_runs WHERE id=?", (canary_id,)).fetchone()
        if run is None or run["status"] != "running":
            raise ValueError("crash recovery requires a running canary")
        authority = db.execute("SELECT lease_authority FROM queue_control WHERE singleton=1").fetchone()[0]
        if authority != canary_id:
            raise ValueError("crash recovery canary no longer owns the queue")
        accepted, base = _prefix(db, database, run, repo, require_review)
        result = {"accepted_epoch_ids": [link["epoch_id"] for link, _, _ in accepted],
                  "accepted_build_ids": [build["id"] for _, build, _ in accepted],
                  "recovered_links": sum(link["status"] != "completed" for link, _, _ in accepted),
                  "report_digest": run["report_digest"], "current_base": base,
                  "completed_epochs": len(accepted)}
        if not accepted:
            return result
        config = json.loads(run["config_json"])
        if (config.get("base_commit") != run["initial_base"] or config.get("review_id") != run["review_id"]
                or config.get("target_epochs") != run["target_epochs"]):
            raise ValueError("crash recovery configuration differs from its canary")
        retained = {"contract": "card-agent-canary-report-v1", "schema_version": 1,
                    "canary_id": canary_id, "status": "failed", "reason": reason,
                    "review_id": run["review_id"], "initial_base": run["initial_base"],
                    "current_base": base, "completed_epochs": len(accepted),
                    "target_epochs": run["target_epochs"], "workflow_commit": config.get("workflow_commit"),
                    "workflow_versions": config.get("workflow_versions"),
                    "epochs": [report for _, _, report in accepted],
                    "crash_recovery": {"contract": "card-agent-canary-crash-recovery-v1",
                        "reason": reason, "build_report_digests": [build["report_digest"] for _, build, _ in accepted],
                        "unrecorded_activity": "No total-run performance, replay, or publication outcome inferred."}}
        if run["report_digest"]:
            previous = json.loads(artifact(db, run["report_digest"]).read_text())
            if any(previous.get(key) != retained[key] for key in
                   ("contract", "schema_version", "canary_id", "status", "initial_base", "current_base", "epochs", "completed_epochs")):
                raise ValueError("existing crash recovery report conflicts with the accepted prefix")
        else:
            path = _write_report(state_dir, retained)
            result["report_digest"] = store.register_artifact(db, path, "application/json")
        for link, build, _ in accepted:
            db.execute("UPDATE canary_epochs SET status='completed',build_id=?,delivery_commit=? "
                       "WHERE canary_id=? AND sequence=?",
                       (build["id"], build["delivery_commit"], canary_id, link["sequence"]))
        db.execute("UPDATE canary_runs SET current_base=?,completed_epochs=?,report_digest=?,updated_at=? WHERE id=?",
                   (base, len(accepted), result["report_digest"], store.now(), canary_id))
        if not run["report_digest"] or result["recovered_links"]:
            store.record_event(db, "canary", canary_id, "canary-crash-prefix-retained", {"reason": reason, **result})
        return result
