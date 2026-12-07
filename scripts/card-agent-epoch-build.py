#!/usr/bin/env python3
"""Build, gate, and record one frozen multi-set card integration epoch."""

from __future__ import annotations

import argparse
from contextlib import closing
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import resource
import shutil
import subprocess
import sys
import tempfile
import time

from card_agent_process import git
import card_agent_store as store
import card_agent_reports as reports
from card_agent_resources import maximum_resident_kib, timed_command, verification_environment
from card_agent_resources import require_capacity
from card_agent_process import OperationalFailure, OPERATIONAL_EXIT, bounded_run
from card_agent_snapshots import materialize as materialize_snapshots
from card_agent_semantic_gate import review_epoch, require_delivery_review, ReviewPending
import card_agent_epoch_checkpoint as checkpoints
from card_agent_build_progress import step as build_step
import card_agent_foundation_evidence as foundation_evidence
import card_evidence
from card_agent_paths import ROOT


BRANCH = re.compile(r"card-agent/epoch-[a-z0-9][a-z0-9._/-]{1,96}")
COMMIT = re.compile(r"[0-9a-f]{40}")
MAX_BISECT_GATES = 5


def main() -> int:
    parser = argument_parser()
    arguments = parser.parse_args()
    if arguments.command == "build":
        try:
            report = build_from_arguments(arguments)
        except OperationalFailure as error:
            report = {"contract": "card-agent-build-preflight-failure-v1", "status": "failed",
                      "epoch_id": arguments.epoch_id, "reason": str(error)[:2000]}
            # Preparation can fail before start_build creates any DB/report
            # record. Preserve that distinction and never overwrite evidence.
            try:
                arguments.report.parent.mkdir(parents=True, exist_ok=True)
                with arguments.report.open("x", encoding="utf-8") as output:
                    output.write(store.pretty_json(report))
            except FileExistsError:
                pass
            except OSError as retention_error:
                print(f"could not retain build failure: {retention_error}", file=sys.stderr)
            print(store.pretty_json(report), end="")
            return OPERATIONAL_EXIT
        print(store.pretty_json(report), end="")
        if report.get("reason", "").startswith("operational:"):
            return OPERATIONAL_EXIT
        return 0 if report["status"] == "ready" else 2
    if arguments.command == "accept":
        result = accept_build(arguments.database, arguments.build_id, arguments.repo)
    else:
        result = build_status(arguments.database, arguments.build_id)
    print(store.pretty_json(result), end="")
    return 0


def build_from_arguments(arguments):
    return build_epoch(
        arguments.database,
        arguments.epoch_id,
        arguments.worktree,
        arguments.branch,
        arguments.report,
        repo=arguments.repo,
        current_main=arguments.current_main,
        executor=arguments.executor,
        keep_worktree=arguments.keep_worktree,
        evidence_repair=foundation_evidence.read_repair(arguments.evidence_repair),
        review_timeout=arguments.review_timeout,
    )


def argument_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)
    build = subparsers.add_parser("build")
    build.add_argument("database", type=Path)
    build.add_argument("epoch_id")
    build.add_argument("--worktree", required=True, type=Path)
    build.add_argument("--branch", required=True)
    build.add_argument("--report", required=True, type=Path)
    build.add_argument("--repo", type=Path, default=ROOT)
    build.add_argument("--current-main", default="main")
    build.add_argument("--executor", default="epoch-builder-1")
    build.add_argument("--keep-worktree", action="store_true")
    build.add_argument("--review-timeout", type=float, help="seconds to wait for the existing reviewer; zero returns its checkpoint")
    build.add_argument("--evidence-repair", type=Path, help="reviewed foundation links for an exact failed publication")
    accept = subparsers.add_parser("accept")
    accept.add_argument("database", type=Path)
    accept.add_argument("build_id")
    accept.add_argument("--repo", type=Path, default=ROOT)
    status = subparsers.add_parser("status")
    status.add_argument("database", type=Path)
    status.add_argument("--build-id")
    return parser


def build_epoch(
    database: Path,
    epoch_id: str,
    worktree: Path,
    branch: str,
    report_path: Path,
    *,
    repo: Path = ROOT,
    current_main: str = "main",
    executor: str = "epoch-builder-1",
    keep_worktree: bool = False,
    stage_runner=None,
    evidence_repair: dict | None = None,
    review_timeout: float | None = None,
) -> dict:
    if review_timeout is not None and not 0 <= review_timeout <= 1800:
        raise ValueError("review timeout must be between zero and 1800 seconds")
    review_options = {"timeout": review_timeout} if review_timeout is not None else {}
    repo = repo.resolve()
    worktree = worktree.resolve()
    report_path = report_path.resolve()
    if BRANCH.fullmatch(branch) is None:
        raise ValueError("epoch branch must match card-agent/epoch-*")
    if not re.fullmatch(r"[A-Za-z0-9._-]{1,80}", executor):
        raise ValueError("invalid epoch executor")
    if worktree.exists() or report_path.exists():
        raise ValueError("epoch worktree and report must be new paths")
    if git_status(("show-ref", "--verify", f"refs/heads/{branch}"), repo) == 0:
        raise ValueError("epoch branch already exists")
    contexts, epoch = epoch_context(database, epoch_id)
    with closing(store.connect(database)) as connection:
        repaired = foundation_evidence.retained_cases(connection, epoch_id, contexts)
    if evidence_repair is not None:
        repaired = foundation_evidence.validate_repair(evidence_repair, epoch, contexts)
        foundation_evidence.require_publication_failure(database, epoch, evidence_repair)
    checkpoint = checkpoints.restore(database, epoch, contexts, repo)
    accepted = checkpoints.accepted_reconciliation(database, epoch, contexts, repo, current_main, checkpoint)
    import card_agent_reconciliation_patch as reconciliation
    import card_agent_integration_maintenance as maintenance
    maintained = maintenance.prepare_build(database, epoch, contexts, repo,
        git(repo, *("rev-parse", "--verify", f"{current_main}^{{commit}}")), checkpoint)
    reconciled = maintained or reconciliation.prepare_build(database, epoch, contexts, repo,
        git(repo, *("rev-parse", "--verify", f"{current_main}^{{commit}}")), checkpoint)
    from card_agent_lane_correction import prepare_build, apply_patch as apply_metadata_correction
    corrected = None if reconciled else prepare_build(database, epoch, contexts, repo,
        git(repo, *("rev-parse", "--verify", f"{current_main}^{{commit}}")), checkpoint)
    if reconciled:
        if accepted:
            raise ValueError("integration patch conflicts with accepted reconciliation")
        checkpoint = reconciled["checkpoint"]
    elif accepted:
        checkpoint = accepted
    elif corrected:
        checkpoint = corrected
    require_capacity(repo, worktree, report_path)
    build_id = start_build(database, epoch, contexts, branch, worktree, executor,
                           previous_accepted=accepted["accepted_proof"]["build_id"] if accepted else None,
                           metadata_correction=corrected is not None,
                           integration_maintenance=bool(maintained and maintained["apply"]),
                           reconciliation_patch=bool(not maintained and reconciled and reconciled["apply"]),
                           reconciliation_validation_retry=bool(reconciled and reconciled.get("resume_validation")),
                           reconciliation_review_resume=bool(reconciled and reconciled.get("resume_review_assembly")))
    report_path.parent.mkdir(parents=True, exist_ok=True)
    worktree.parent.mkdir(parents=True, exist_ok=True)
    log_path = report_path.with_suffix(".log")
    runner = run_timed if stage_runner is None else stage_runner
    stages: list[dict] = []
    semantic_reviews: list[dict] = []
    bisect: dict = {"status": "not-needed", "gates": 0, "suspects": []}
    primary_tree = ""
    alternate_tree = ""
    publication_base = epoch["base_commit"]
    delivery_commit = ""
    delivery_tree = ""
    delivery_bundle = None
    rebase_count = 0
    main_at_finish = ""
    status = "failed"
    reason = ""
    started = time.monotonic()
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    worktree_created = False
    if checkpoint:
        stages = checkpoint["stages"]
        semantic_reviews = checkpoint["semantic_reviews"]
        primary_tree = checkpoint["primary_tree"]
        alternate_tree = checkpoint["alternate_tree"]
        publication_base = checkpoint["publication_base"]
        rebase_count = checkpoint["rebase_count"]
    try:
        with build_step(database, build_id, "restore-checkpoint" if checkpoint else "prepare-worktree"):
            git(repo, *("worktree", "add", "-b", branch, str(worktree), checkpoint["target"] if checkpoint else epoch["base_commit"]))
            worktree_created = True
            materialize_snapshots(repo, worktree, "epoch build")
            link_build_cache(worktree)
        state_dir = report_path.parent / build_id
        state_dir.mkdir(parents=True, exist_ok=True)
        if evidence_repair is not None:
            repair_path = state_dir / "foundation-evidence-repair.json"
            repair_path.write_text(store.pretty_json(evidence_repair), encoding="utf-8")
            foundation_evidence.record_repair(database, build_id, repair_path, evidence_repair)
        with log_path.open("w", encoding="utf-8") as log:
            if reconciled and (reconciled["apply"] or reconciled.get("validate")):
                from card_agent_reconciliation_validation import refresh
                refresh(sys.modules[__name__], database, epoch, contexts, worktree, state_dir,
                        build_id, reconciled, repaired, stages, semantic_reviews, runner, log)
            for position, context in enumerate([] if checkpoint else contexts):
                with build_step(database, build_id, f"apply:{context['candidate']['id']}"):
                    applied = apply_candidate(context, worktree, log)
                    record_applied_candidate(database, build_id, context["candidate"]["id"], applied)
                run_recorded_stage(
                    database,
                    build_id,
                    stages,
                    runner,
                    focused_command(context, state_dir, epoch["base_commit"], contexts[: position + 1], worktree, repaired),
                    worktree,
                    log,
                    f"focused:{context['candidate']['id']}",
                )
            if checkpoint is None:
                primary_tree = git(worktree, *("rev-parse", "HEAD^{tree}"))
                with build_step(database, build_id, "alternate-order"):
                    alternate_tree = verify_alternate_order(
                        contexts, epoch["base_commit"], primary_tree, repo, worktree.parent, log
                    )
                run_recorded_stage(
                    database, build_id, stages, runner, consolidation_command(),
                    worktree, log, "consolidation",
                )
                run_recorded_stage(
                    database, build_id, stages, runner, publication_command(),
                    worktree, log, "publication",
                )
                run_recorded_stage(
                    database, build_id, stages, runner, test_inventory_command(contexts, state_dir),
                    worktree, log, "test-inventory",
                )
                commit_changes(worktree, f"Publish card integration {epoch_id}")
                run_recorded_stage(
                    database, build_id, stages, runner,
                    (sys.executable, str(ROOT / "scripts/card_agent_test_budget.py")),
                    worktree, log, "test-budget-policy",
                )
                run_recorded_stage(
                    database, build_id, stages, runner,
                    characterization_command(worktree, state_dir / "characterization", publication_base,
                                             database=database, contexts=contexts, epoch_id=epoch_id),
                    worktree, log, "characterization",
                )
                commit_changes(worktree, f"Retain proven card state hashes for {epoch_id}")
                checkpoints.retain(database, epoch, contexts, worktree, state_dir / "review-initial", {
                    "stages": stages, "semantic_reviews": semantic_reviews,
                    "primary_tree": primary_tree, "alternate_tree": alternate_tree,
                    "publication_base": publication_base, "rebase_count": rebase_count,
                })
            if not (accepted or corrected):
                with build_step(database, build_id, "semantic-review", mode="review"):
                    semantic_reviews.append(review_epoch(database, epoch, contexts, worktree, publication_base, stages, **review_options))
            try:
                if accepted:
                    with build_step(database, build_id, "reuse-accepted-validation"):
                        stages.append({"stage": "reuse-accepted-validation", "status": "passed", "proof": accepted["accepted_proof"]})
                elif corrected:
                    with build_step(database, build_id, "restore-correction-predecessor"):
                        stages.append({"stage": "restore-correction-predecessor", "status": "passed",
                            "proof": corrected["correction"]["accepted_gate"]})
                else:
                    run_recorded_stage(
                        database, build_id, stages, runner, reports.gate_command(state_dir),
                        worktree, log, "rebase-production-gate" if rebase_count else "production-gate",
                    )
            except subprocess.CalledProcessError as error:
                if isinstance(error, OperationalFailure):
                    raise
                if rebase_count:
                    # Frozen-base subsets omit the upstream changes that the
                    # failed reconciled tree includes. They cannot isolate it.
                    bisect = {"status": "reconciliation-required", "gates": 0, "suspects": [],
                              "publication_base": publication_base}
                    raise
                bisect = bisect_gate_failure(
                    contexts,
                    epoch["base_commit"],
                    repo,
                    worktree.parent,
                    log,
                    lambda command, cwd, log, stage: run_recorded_stage(
                        database, build_id, stages, runner, command, cwd, log, stage
                    ),
                    state_dir,
                    database=database,
                )
                raise
            requested_main = git(repo, *("rev-parse", "--verify", f"{current_main}^{{commit}}"))
            if requested_main != publication_base:
                if rebase_count:
                    raise ValueError("publication base advanced after the one permitted rebase; owner action required")
                if git_status(
                    ("merge-base", "--is-ancestor", epoch["base_commit"], requested_main), repo
                ) != 0:
                    raise ValueError("publication base does not descend from the frozen base")
                with build_step(database, build_id, "rebase"):
                    from card_agent_epoch_rebase import rebase as rebase_publication
                    replay = rebase_publication(worktree, epoch["base_commit"], requested_main, branch, primary_tree, log)
                    metrics = {"stage": "rebase-source", "status": "passed", "replay": replay}
                    stages.append(metrics)
                    persist_stage(database, build_id, len(stages) - 1, metrics)
                rebase_count = 1
                publication_base = requested_main
                if corrected:
                    with build_step(database, build_id, "upstream-metadata-correction"):
                        metrics = apply_metadata_correction(database, epoch_id, build_id, worktree)
                        stages.append(metrics)
                        persist_stage(database, build_id, len(stages) - 1, metrics)
                for context in contexts:
                    run_recorded_stage(
                        database,
                        build_id,
                        stages,
                        runner,
                        focused_command(context, state_dir, publication_base, contexts, worktree, repaired),
                        worktree,
                        log,
                        f"rebase-focused:{context['candidate']['id']}",
                    )
                run_recorded_stage(
                    database, build_id, stages, runner, consolidation_command(),
                    worktree, log, "rebase-consolidation",
                )
                run_recorded_stage(
                    database, build_id, stages, runner, publication_command(),
                    worktree, log, "rebase-publication",
                )
                run_recorded_stage(
                    database, build_id, stages, runner, test_inventory_command(contexts, state_dir),
                    worktree, log, "rebase-test-inventory",
                )
                commit_changes(worktree, f"Refresh card integration {epoch_id} after rebase")
                run_recorded_stage(
                    database, build_id, stages, runner,
                    characterization_command(worktree, state_dir / "rebase-characterization", publication_base,
                                             database=database, contexts=contexts, epoch_id=epoch_id),
                    worktree, log, "rebase-characterization",
                )
                commit_changes(worktree, f"Retain rebased card state hashes for {epoch_id}")
                checkpoints.retain(database, epoch, contexts, worktree, state_dir / "review-rebased", {
                    "stages": stages, "semantic_reviews": semantic_reviews,
                    "primary_tree": primary_tree, "alternate_tree": alternate_tree,
                    "publication_base": publication_base, "rebase_count": rebase_count,
                })
                with build_step(database, build_id, "rebase-semantic-review", mode="review"):
                    semantic_reviews.append(review_epoch(database, epoch, contexts, worktree, publication_base, stages, **review_options))
                run_recorded_stage(
                    database, build_id, stages, runner, reports.gate_command(state_dir),
                    worktree, log, "rebase-production-gate",
                )
            run_plain(("git", "diff", "--check", "HEAD"), worktree, log)
            dirty = tracked_changes(worktree)
            if dirty:
                raise ValueError(f"epoch gate left tracked changes: {dirty[0]}")
            delivery_commit = git(worktree, *("rev-parse", "HEAD"))
            delivery_tree = git(worktree, *("rev-parse", "HEAD^{tree}"))
            with build_step(database, build_id, "retain-delivery"):
                delivery_bundle = retain_delivery_bundle(worktree, state_dir, epoch["base_commit"], log)
            main_at_finish = git(repo, *("rev-parse", "--verify", f"{current_main}^{{commit}}"))
            status = "ready"
    except ReviewPending as error:
        status = "waiting-review"
        reason = str(error)
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        reason = str(error)[:2000]
    finally:
        unlink_build_cache(worktree)
        after = resource.getrusage(resource.RUSAGE_CHILDREN)
        report = {
            "contract": "card-agent-epoch-build-report-v1",
            "schema_version": 1,
            "build_id": build_id,
            "epoch_id": epoch_id,
            "status": status,
            "reason": reason,
            "semantic_reviews": semantic_reviews,
            "frozen_base": epoch["base_commit"],
            "publication_base": publication_base,
            "main_at_finish": main_at_finish,
            "main_advanced_after_rebase": bool(main_at_finish and main_at_finish != publication_base),
            "branch": branch,
            "worktree": str(worktree),
            "candidate_ids": [context["candidate"]["id"] for context in contexts],
            "application_order": [context["job"]["job_id"] for context in contexts],
            "candidate_tree": primary_tree,
            "alternate_candidate_tree": alternate_tree,
            "order_independent": bool(primary_tree and primary_tree == alternate_tree),
            "aggregate_refresh_count": sum(stage["stage"].endswith("publication") for stage in stages),
            "production_gate_count": sum(stage["stage"].endswith("production-gate") for stage in stages),
            "rebase_count": rebase_count,
            "delivery_commit": delivery_commit,
            "delivery_tree": delivery_tree,
            "delivery_bundle": delivery_bundle,
            "publication_digest": publication_digest(worktree) if status == "ready" else "",
            "bisect": bisect,
            "stages": stages,
            "elapsed_seconds": round(time.monotonic() - started, 3),
            "child_user_seconds": round(after.ru_utime - before.ru_utime, 3),
            "child_system_seconds": round(after.ru_stime - before.ru_stime, 3),
            "maximum_resident_kib": maximum_resident_kib(after),
            "log_sha256": store.sha256(log_path) if log_path.is_file() else "",
        }
        report_path.write_text(store.pretty_json(report), encoding="utf-8")
        finish_build(database, build_id, report_path, report)
        if worktree_created and (status != "ready" or not keep_worktree):
            remove_worktree(repo, worktree)
        if status != "ready":
            delete_failed_branch(repo, branch)
    return report


def retain_delivery_bundle(worktree: Path, state_dir: Path, frozen_base: str, log) -> dict:
    path = state_dir / "delivery.bundle"
    run_plain(("git", "bundle", "create", str(path), "HEAD", f"^{frozen_base}"), worktree, log)
    run_plain(("git", "bundle", "verify", str(path)), worktree, log)
    return reports.describe(path)


def epoch_context(database: Path, epoch_id: str) -> tuple[list[dict], dict]:
    epoch_module = load_script("card_agent_epoch_builder", ROOT / "scripts" / "card_agent_epoch.py")
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        epoch = connection.execute("SELECT * FROM epochs WHERE id=?", (epoch_id,)).fetchone()
        if epoch is None or epoch["status"] != "frozen":
            raise ValueError("only a frozen epoch can be built")
        require_lane_epoch(connection, epoch_id)
        candidates = connection.execute(
            "SELECT c.id FROM epoch_candidates e JOIN candidates c ON c.id=e.candidate_id "
            "WHERE e.epoch_id=? AND e.disposition='selected' ORDER BY e.position",
            (epoch_id,),
        ).fetchall()
        contexts = [epoch_module.candidate_context(connection, row["id"]) for row in candidates]
        if not contexts:
            raise ValueError("epoch has no selected candidates")
        for context in contexts:
            if context["candidate"]["status"] != "verified":
                raise ValueError(f"candidate is no longer verified: {context['candidate']['id']}")
            if context["candidate"]["base_commit"] != epoch["base_commit"]:
                raise ValueError("candidate base changed after epoch freeze")
            artifact = connection.execute(
                "SELECT uri FROM artifacts WHERE digest=?",
                (context["candidate"]["bundle_digest"],),
            ).fetchone()
            if artifact is None:
                raise ValueError(f"candidate has no retained bundle: {context['candidate']['id']}")
            context["bundle_uri"] = artifact["uri"]
    return contexts, dict(epoch)


def require_lane_epoch(db, epoch_id, *, include_paused=False):
    import card_agent_lanes as lanes
    member = lanes.epoch_membership(db, epoch_id)
    if member:
        saved = lanes.lane(db, member["lane_id"])
        return lanes.require_lane(db, member["lane_id"], member["generation"], saved["authority"],
                                  epoch_id=epoch_id, include_paused=include_paused)


def start_build(
    database: Path, epoch: dict, contexts: list[dict], branch: str, worktree: Path, executor: str,
    *, previous_accepted: str | None = None, metadata_correction: bool = False,
    reconciliation_patch: bool = False,
    reconciliation_validation_retry: bool = False,
    reconciliation_review_resume: bool = False,
    integration_maintenance: bool = False,
) -> str:
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        connection.execute("BEGIN IMMEDIATE")
        try:
            import card_agent_fleet_resources as fleet
            if not fleet.available(connection, {'integration': 1}):
                raise ValueError('shared integration slot is occupied')
            saved_lane = require_lane_epoch(connection, epoch["id"])
            if previous_accepted is not None:
                latest = connection.execute("SELECT id,status FROM epoch_builds WHERE epoch_id=? ORDER BY build_number DESC LIMIT 1",
                                            (epoch["id"],)).fetchone()
                if latest is None or tuple(latest) != (previous_accepted, "accepted"):
                    raise ValueError("accepted validation changed before reconciliation build")
            if saved_lane and (saved_lane["phase"] == "publishing" or connection.execute("SELECT 1 FROM events e JOIN epoch_builds b ON b.id=e.entity_id "
                "WHERE e.entity_type='epoch-build' AND e.event_type='publication-intended' AND b.epoch_id=?",
                (epoch["id"],)).fetchone()):
                raise ValueError("publication intent must be resolved before superseding a lane build")
            live = connection.execute(
                "SELECT id FROM epoch_builds WHERE epoch_id=? AND status IN ('building', 'ready')",
                (epoch["id"],),
            ).fetchone()
            if live is not None:
                raise ValueError(f"epoch already has a live build: {live['id']}")
            number = connection.execute(
                "SELECT COALESCE(MAX(build_number), 0) + 1 FROM epoch_builds WHERE epoch_id=?",
                (epoch["id"],),
            ).fetchone()[0]
            build_id = f"{epoch['id']}:build-{number}"
            if integration_maintenance:
                if reconciliation_patch or reconciliation_validation_retry or reconciliation_review_resume or metadata_correction or previous_accepted is not None:
                    raise ValueError("build has conflicting maintenance authorities")
                from card_agent_integration_maintenance import reserve_build
                reserve_build(connection, epoch["id"], build_id)
            if reconciliation_review_resume:
                if reconciliation_validation_retry or reconciliation_patch or metadata_correction or previous_accepted is not None:
                    raise ValueError("build has conflicting review assembly authorities")
                from card_agent_reconciliation_review_resume import reserve
                reserve(connection, epoch["id"], build_id)
            if reconciliation_validation_retry:
                if reconciliation_patch or metadata_correction or previous_accepted is not None:
                    raise ValueError("build has conflicting reconciliation continuation authorities")
                from card_agent_reconciliation_patch_retry import reserve
                reserve(connection, epoch["id"], build_id)
            if reconciliation_patch:
                if metadata_correction or previous_accepted is not None:
                    raise ValueError("build has conflicting reconciliation authorities")
                from card_agent_reconciliation_patch import reserve_build
                reserve_build(connection, epoch["id"], build_id)
            if metadata_correction:
                from card_agent_lane_correction import reserve_build
                reserve_build(connection, epoch["id"], build_id)
            stamp = store.now()
            connection.execute(
                "INSERT INTO epoch_builds(id, epoch_id, build_number, status, executor, "
                "branch, worktree, frozen_base, started_at, updated_at) "
                "VALUES(?, ?, ?, 'building', ?, ?, ?, ?, ?, ?)",
                (
                    build_id, epoch["id"], number, executor, branch, str(worktree),
                    epoch["base_commit"], stamp, stamp,
                ),
            )
            for position, context in enumerate(contexts):
                connection.execute(
                    "INSERT INTO epoch_build_candidates(build_id, candidate_id, position) "
                    "VALUES(?, ?, ?)",
                    (build_id, context["candidate"]["id"], position),
                )
            store.record_event(
                connection, "epoch-build", build_id, "epoch-build-started",
                {"epoch_id": epoch["id"], "branch": branch},
            )
            connection.commit()
        except Exception:
            connection.rollback()
            raise
    return build_id


def finish_build(database: Path, build_id: str, report_path: Path, report: dict) -> None:
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        with connection:
            connection.execute("BEGIN IMMEDIATE")
            epoch_id = connection.execute("SELECT epoch_id FROM epoch_builds WHERE id=?", (build_id,)).fetchone()[0]
            require_lane_epoch(connection, epoch_id, include_paused=True)
            if report["status"] == "ready":
                if not report.get("delivery_bundle"):
                    raise ValueError("ready epoch requires a retained delivery bundle")
                reports.register(connection, [report["delivery_bundle"]])
            digest = store.register_artifact(connection, report_path, "application/json")
            if report_path.with_suffix(".log").is_file():
                store.register_artifact(connection, report_path.with_suffix(".log"), "text/plain")
            changed = connection.execute(
                "UPDATE epoch_builds SET status=?, publication_base=?, delivery_commit=?, "
                "delivery_tree=?, rebase_count=?, report_digest=?, failure_reason=?, "
                "updated_at=?, finished_at=? WHERE id=? AND status='building'",
                (
                    report["status"], report["publication_base"], report["delivery_commit"] or None,
                    report["delivery_tree"] or None, report["rebase_count"], digest,
                    report["reason"] or None, store.now(), store.now(), build_id,
                ),
            ).rowcount
            if changed != 1:
                raise ValueError("epoch build changed before completion")
            store.record_event(
                connection, "epoch-build", build_id, f"epoch-build-{report['status']}",
                {"report_digest": digest, "delivery_commit": report["delivery_commit"]},
            )


def accept_build(database: Path, build_id: str, repo: Path = ROOT) -> dict:
    epoch_module = load_script("card_agent_epoch_accept", ROOT / "scripts" / "card_agent_epoch.py")
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        build = connection.execute("SELECT * FROM epoch_builds WHERE id=?", (build_id,)).fetchone()
        if build is None or build["status"] not in {"ready", "accepted"}:
            raise ValueError("only a ready epoch build can be accepted")
        import card_agent_lanes as lanes
        member = lanes.epoch_membership(connection, build["epoch_id"])
        if build["status"] == "accepted" and member is None:
            return {"build_id": build_id, "status": "accepted", "delivery_commit": build["delivery_commit"]}
        epoch = connection.execute("SELECT status, delivery_commit FROM epochs WHERE id=?", (build["epoch_id"],)).fetchone()
    require_delivery_review(database, dict(build))
    if member is not None:
        return accept_lane_build(database, build_id, epoch_module, repo)
    if epoch["status"] != "completed":
        result = epoch_module.complete_epoch(
            database, build["epoch_id"], build["delivery_commit"], repo.resolve()
        )
    elif epoch["delivery_commit"] == build["delivery_commit"]:
        result = {"epoch_id": build["epoch_id"], "delivery_commit": build["delivery_commit"]}
    else:
        raise ValueError("epoch completed with another delivery")
    with closing(store.connect(database)) as connection:
        with connection:
            connection.execute(
                "UPDATE epoch_builds SET status='accepted', updated_at=? "
                "WHERE id=? AND status='ready'",
                (store.now(), build_id),
            )
            store.record_event(
                connection, "epoch-build", build_id, "epoch-build-accepted",
                {"delivery_commit": build["delivery_commit"]},
            )
    return {"build_id": build_id, "status": "accepted", **result}


def accept_lane_build(database, build_id, epoch_module, repo):
    """Accept delivery evidence without publishing claims or capabilities."""
    import card_agent_lanes as lanes
    with closing(store.connect(database)) as db, db:
        db.execute("BEGIN IMMEDIATE")
        build = db.execute("SELECT * FROM epoch_builds WHERE id=?", (build_id,)).fetchone()
        member = lanes.epoch_membership(db, build["epoch_id"])
        scope = lanes.lane(db, member["lane_id"])
        lanes.require_lane(db, member["lane_id"], member["generation"], scope["authority"], epoch_id=build["epoch_id"])
        epoch = db.execute("SELECT * FROM epochs WHERE id=?", (build["epoch_id"],)).fetchone()
        if epoch["status"] != "frozen" or build["status"] not in {"ready", "accepted"}:
            raise ValueError("lane acceptance requires a frozen verified cohort")
        if db.execute("SELECT 1 FROM epoch_builds WHERE epoch_id=? AND build_number>?",
                      (build["epoch_id"], build["build_number"])).fetchone():
            raise ValueError("lane acceptance was superseded by a later build")
        contexts = epoch_module.verify_epoch_delivery(db, epoch, build["delivery_commit"], repo)
        for context in contexts:
            epoch_module.lane_candidate_number(db, context, epoch["epoch_number"], scope)
        if build["status"] == "ready":
            db.execute("UPDATE epoch_builds SET status='accepted',updated_at=? WHERE id=? AND status='ready'",
                       (store.now(), build_id))
            store.record_event(db, "epoch-build", build_id, "epoch-build-accepted", {
                "delivery_commit": build["delivery_commit"], "lane_id": member["lane_id"],
                "generation": member["generation"], "publication_pending": True})
        return {"build_id": build_id, "epoch_id": build["epoch_id"], "status": "accepted",
                "delivery_commit": build["delivery_commit"]}


def build_status(database: Path, build_id: str | None) -> dict:
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        if build_id:
            row = connection.execute("SELECT * FROM epoch_builds WHERE id=?", (build_id,)).fetchone()
            if row is None:
                raise ValueError("unknown epoch build")
            return {**dict(row), "stages": [dict(stage) for stage in connection.execute(
                "SELECT * FROM epoch_build_stages WHERE build_id=? ORDER BY position", (build_id,)
            ).fetchall()]}
        return {"builds": [dict(row) for row in connection.execute(
            "SELECT * FROM epoch_builds ORDER BY started_at, id"
        ).fetchall()]}


def apply_candidate(context: dict, worktree: Path, log) -> str:
    candidate = context["candidate"]
    bundle = Path(context["bundle_uri"])
    if not bundle.is_file() or store.sha256(bundle) != candidate["bundle_digest"]:
        raise ValueError(f"candidate bundle is missing or corrupt: {candidate['id']}")
    run_plain(("git", "fetch", str(bundle), candidate["commit_hash"]), worktree, log)
    evidence_path = (
        "fixtures/cardpacks/unlimited-playtest.evidence"
        if context["job"]["set_code"] == "2ED"
        else f"fixtures/cardpacks/sets/{context['job']['set_code']}-playtest.evidence"
    )
    assigned = set(card_evidence.meld_closure(context["job"]["set_code"],
                                              [card["oracle_id"] for card in context["job"]["cards"]], worktree))
    current = card_evidence.parse_aggregate(worktree / evidence_path)
    parent = card_evidence.parse_text(
        git(worktree, "show", f"{candidate['commit_hash']}^:{evidence_path}"),
        f"{candidate['commit_hash']}^:{evidence_path}",
    )
    incoming = card_evidence.parse_text(
        git(worktree, "show", f"{candidate['commit_hash']}:{evidence_path}"),
        f"{candidate['commit_hash']}:{evidence_path}",
    )
    combined = card_evidence.merge_selected(current, parent, incoming, assigned)
    process = bounded_run(
        ("git", "cherry-pick", "--no-commit", candidate["commit_hash"]),
        cwd=worktree,
        text=True,
        stdout=log,
        stderr=subprocess.STDOUT,
    )
    if process.returncode != 0:
        conflicts = git(worktree, "diff", "--name-only", "--diff-filter=U").splitlines()
        if conflicts != [evidence_path]:
            raise subprocess.CalledProcessError(
                process.returncode, ("git", "cherry-pick", "--no-commit", candidate["commit_hash"])
            )
    (worktree / evidence_path).write_bytes(card_evidence.assemble_bytes(combined))
    git(worktree, "add", "--", evidence_path)
    run_plain(("git", "commit", "-C", candidate["commit_hash"]), worktree, log)
    return git(worktree, *("rev-parse", "HEAD"))


def focused_command(context: dict, state_dir: Path, base: str, applied: list[dict], root: Path | None = None,
                    repaired: dict | None = None, amended: dict | None = None) -> tuple[str, ...]:
    job = focused_job(context, base, applied, root, repaired, amended)
    path = state_dir / "jobs" / f"{context['candidate']['id'].replace(':', '-')}.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(store.pretty_json(job), encoding="utf-8")
    return (sys.executable, str(ROOT / "scripts" / "card-agent-tools.py"), "--job", str(path), "check")


def focused_job(context, base, applied, root=None, repaired=None, amended=None):
    return {
        **context["job"],
        "base_commit": base,
        "allowed_paths": context["job"]["path_grant"]["exact"],
        **({"allowed_roots": context["job"]["path_grant"]["roots"]} if context["job"]["path_grant"].get("roots") else {}),
        "cohort_promotions": all_promotions(applied, context["job"]["set_code"], root, repaired, amended),
        "cohort_pending_set_cases": sorted({case for value in applied
                                            for case in value['job']['evidence']['set_cases']}),
    }


def consolidation_command() -> tuple[str, ...]:
    return (
        sys.executable,
        "scripts/check-card-scale-architecture.py",
        "check",
        "--defer-middle-tier-refresh",
    )


def publication_command() -> tuple[str, ...]:
    return ("scripts/update-publication-artifacts.sh",)


def characterization_command(worktree: Path, output: Path, base: str, *,
                             database: Path | None = None, contexts: list[dict] | None = None,
                             epoch_id: str | None = None) -> tuple[str, ...]:
    scoped = any(context["job"].get("claims", {}).get("serialized_boundaries") for context in contexts or [])
    if scoped and database is None:
        raise ValueError("versioned characterization requires the selected candidates' queue authority")
    helper = "card_agent_characterization_dispatch.py" if scoped else "card_agent_characterization.py"
    return (
        sys.executable, str(ROOT / "scripts" / helper),
        "--root", str(worktree), "--output", str(output), "--base-commit", base,
        *(("--database", str(database)) if scoped else ()),
        *(argument for context in contexts or [] if scoped
          for argument in ("--candidate-id", context["candidate"]["id"])),
        *(("--epoch-id", epoch_id) if scoped and epoch_id is not None else ()),
    )


def test_inventory_command(contexts: list[dict], state_dir: Path) -> tuple[str, ...]:
    contents = store.pretty_json([context["job"] for context in contexts])
    digest = hashlib.sha256(contents.encode()).hexdigest()
    path = state_dir / "test-inventory" / f"{digest}.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.exists():
        if path.read_text() != contents:
            raise ValueError("retained test-inventory jobs changed")
    else:
        path.write_text(contents)
    return (sys.executable, str(ROOT / "scripts/card_agent_test_inventory.py"), str(path))


def all_promotions(contexts: list[dict], set_code: str, root: Path | None = None, repaired: dict | None = None,
                   amended: dict | None = None) -> list[dict]:
    """Each card's witnesses; `amended` adds cases a sealed scope amendment
    assigned to a card, which its original job evidence does not list."""
    generated, remaining = [], []
    for context in contexts:
        job = context['job']
        if job['set_code'] != set_code:
            continue
        if 'template_generation' not in job:
            remaining.append(context)
            continue
        from card_agent_class_assignment import check_files, promotions
        if root is not None:
            check_files(root, job)
        for identity, cases in promotions(job):
            if identity in (repaired or {}) and sorted(repaired[identity]) != job[
                    'template_generation']['cards'][identity]['foundation_cases']:
                raise ValueError('template foundation repair differs from its admitted assignment')
            generated.append({'oracle_id': identity, 'case_ids': sorted(
                set(cases) | set((amended or {}).get(identity, ())))})
    return generated + [
        {
            "oracle_id": card["oracle_id"],
            "case_ids": sorted(set(
                ((repaired or {}).get(card["oracle_id"]) or
                 (foundation_evidence.card_cases(root, context["job"], card, required=False) if root is not None
                  else context["job"]["evidence"]["foundation_cases"]))
                + [card["case_id"]] + list((amended or {}).get(card["oracle_id"], ()))
            )),
        }
        for context in remaining
        if context["job"]["set_code"] == set_code
        for card in context["job"]["cards"]
    ]


def alternate_topological_order(contexts: list[dict]) -> list[dict]:
    by_job = {context["job"]["job_id"]: context for context in contexts}
    dependencies = {
        job_id: set(context["job"]["dependencies"]) & set(by_job)
        for job_id, context in by_job.items()
    }
    result = []
    remaining = set(by_job)
    while remaining:
        ready = sorted(
            (job_id for job_id in remaining if not dependencies[job_id] & remaining),
            reverse=True,
        )
        if not ready:
            raise ValueError("epoch candidate dependencies contain a cycle")
        result.extend(by_job[job_id] for job_id in ready)
        remaining.difference_update(ready)
    return result


def verify_alternate_order(
    contexts: list[dict], base: str, expected_tree: str, repo: Path, parent: Path, log
) -> str:
    alternate = alternate_topological_order(contexts)
    if [value["candidate"]["id"] for value in alternate] == [value["candidate"]["id"] for value in contexts]:
        return expected_tree
    temporary = Path(tempfile.mkdtemp(prefix="epoch-order-", dir=parent))
    path = temporary / "worktree"
    try:
        run_plain(("git", "worktree", "add", "--detach", str(path), base), repo, log)
        for context in alternate:
            apply_candidate(context, path, log)
        actual = git(path, *("rev-parse", "HEAD^{tree}"))
        if actual != expected_tree:
            raise ValueError("candidate application order changed the epoch tree")
        return actual
    finally:
        if path.exists():
            remove_worktree(repo, path)
        shutil.rmtree(temporary, ignore_errors=True)


def bisect_gate_failure(
    contexts: list[dict], base: str, repo: Path, parent: Path, log, runner, state_dir: Path,
    *, database: Path | None = None,
) -> dict:
    remaining = list(contexts)
    checks = []
    gates = 0
    while len(remaining) > 1 and gates < MAX_BISECT_GATES:
        midpoint = len(remaining) // 2
        halves = [remaining[:midpoint], remaining[midpoint:]]
        failing = []
        for half in halves:
            if gates >= MAX_BISECT_GATES:
                break
            failed = subset_gate_fails(half, base, repo, parent, log, runner, gates, state_dir,
                                      database=database)
            gates += 1
            checks.append({"candidates": [value["candidate"]["id"] for value in half], "failed": failed})
            if failed:
                failing.append(half)
        if len(failing) != 1:
            return {
                "status": "interaction" if not failing else "multiple-failures",
                "gates": gates,
                "suspects": [value["candidate"]["id"] for value in remaining],
                "checks": checks,
            }
        remaining = failing[0]
    return {
        "status": "isolated" if len(remaining) == 1 else "bounded",
        "gates": gates,
        "suspects": [value["candidate"]["id"] for value in remaining],
        "checks": checks,
    }


def subset_gate_fails(
    contexts: list[dict], base: str, repo: Path, parent: Path, log, runner, sequence: int,
    state_dir: Path, *, database: Path | None = None,
) -> bool:
    temporary = Path(tempfile.mkdtemp(prefix=f"epoch-bisect-{sequence}-", dir=parent))
    path = temporary / "worktree"
    try:
        run_plain(("git", "worktree", "add", "--detach", str(path), base), repo, log)
        materialize_snapshots(repo, path, "epoch bisection")
        link_build_cache(path)
        for context in contexts:
            apply_candidate(context, path, log)
        execute_stage(runner, consolidation_command(), path, log, f"bisect-{sequence}:consolidation")
        execute_stage(runner, publication_command(), path, log, f"bisect-{sequence}:publication")
        execute_stage(runner, test_inventory_command(contexts, state_dir), path, log, f"bisect-{sequence}:test-inventory")
        commit_changes(path, "Test card integration subset")
        execute_stage(runner, (sys.executable, str(ROOT / "scripts/card_agent_test_budget.py")),
                      path, log, f"bisect-{sequence}:test-budget-policy")
        execute_stage(
            runner, characterization_command(path, state_dir / f"bisect-{sequence}-characterization", base,
                                             database=database, contexts=contexts),
            path, log, f"bisect-{sequence}:characterization",
        )
        commit_changes(path, "Retain proven subset state hashes")
        try:
            execute_stage(
                runner, reports.gate_command(state_dir), path, log, f"bisect-{sequence}:production-gate"
            )
        except OperationalFailure:
            raise
        except subprocess.CalledProcessError:
            return True
        return False
    finally:
        unlink_build_cache(path)
        if path.exists():
            remove_worktree(repo, path)
        shutil.rmtree(temporary, ignore_errors=True)


def execute_stage(runner, command: tuple[str, ...], cwd: Path, log, stage: str) -> dict:
    return runner(command, cwd, log, stage)


def run_recorded_stage(
    database: Path,
    build_id: str,
    stages: list[dict],
    runner,
    command: tuple[str, ...],
    cwd: Path,
    log,
    stage_name: str,
) -> dict:
    with build_step(database, build_id, stage_name):
        try:
            stage = execute_stage(runner, command, cwd, log, stage_name)
        except subprocess.CalledProcessError as error:
            stage = failed_stage(stage_name, error)
            persist_stage(database, build_id, len(stages), stage)
            stages.append(stage)
            raise
        persist_stage(database, build_id, len(stages), stage)
        stages.append(stage)
    return stage


def run_timed(command: tuple[str, ...], cwd: Path, log, stage: str) -> dict:
    started = time.monotonic()
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    failure = None
    with tempfile.TemporaryFile(mode="w+") as errors:
        try:
            process = bounded_run(
                timed_command(command), cwd=cwd, env=verification_environment(),
                text=True, stdout=log, stderr=errors,
            )
        except OperationalFailure as error:
            failure = error
        errors.seek(0)
        error_text = errors.read()
    if failure is not None:
        error_text += f"\n{failure}\n"
    log.write(error_text)
    log.flush()
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    metrics = {
        "stage": stage,
        "status": "passed" if failure is None and process.returncode == 0 else "failed",
        "elapsed_seconds": round(time.monotonic() - started, 3),
        "child_user_seconds": round(after.ru_utime - before.ru_utime, 3),
        "child_system_seconds": round(after.ru_stime - before.ru_stime, 3),
        "maximum_resident_kib": maximum_resident_kib(after),
        "instruction_count_available": sys.platform == "darwin" and Path("/usr/bin/time").is_file(),
        **parse_time_metrics(error_text),
    }
    try:
        retained = reports.gate_report(command, required=False)
        if retained is not None:
            metrics["gate_report"] = retained
        if metrics["status"] == "passed":
            reports.gate_report(command, required=True)
            if len(command) > 1 and Path(command[1]).name in {
                "card_agent_characterization.py", "card_agent_characterization_dispatch.py",
            }:
                from card_agent_characterization_dispatch import retained_artifacts
                metrics["characterization_artifacts"] = retained_artifacts(
                    Path(command[command.index("--output") + 1])
                )
                if (cwd / "policy/card-scale-behavior.json").exists() and not metrics["characterization_artifacts"]:
                    raise ValueError("characterization stage did not retain its semantic proof")
    except (OSError, ValueError) as error:
        failure = failure or OperationalFailure("evidence", command, str(error))
        metrics["status"] = "failed"
    if failure is not None:
        metrics["failure_kind"] = f"operational:{failure.kind}"
        failure.stage_metrics = metrics
        raise failure
    if process.returncode != 0:
        error = subprocess.CalledProcessError(process.returncode, command)
        error.stage_metrics = metrics
        raise error
    return metrics


def parse_time_metrics(value: str) -> dict:
    patterns = {
        "time_real_seconds": r"^\s*([0-9.]+) real\s*$",
        "time_user_seconds": r"^\s*([0-9.]+) user\s*$",
        "time_system_seconds": r"^\s*([0-9.]+) sys\s*$",
        "time_maximum_resident_bytes": r"^\s*(\d+)\s+maximum resident set size\s*$",
        "time_instructions_retired": r"^\s*(\d+)\s+instructions retired\s*$",
        "time_cycles_elapsed": r"^\s*(\d+)\s+cycles elapsed\s*$",
    }
    result = {}
    for key, pattern in patterns.items():
        matches = re.findall(pattern, value, flags=re.MULTILINE)
        if matches:
            result[key] = float(matches[-1]) if "seconds" in key else int(matches[-1])
    return result


def failed_stage(stage: str, error: subprocess.CalledProcessError) -> dict:
    return getattr(error, "stage_metrics", {"stage": stage, "status": "failed"})


def persist_stage(database: Path, build_id: str, position: int, metrics: dict) -> None:
    with closing(store.connect(database)) as connection:
        with connection:
            if metrics.get("gate_report"):
                reports.register(connection, [metrics["gate_report"]])
            if metrics.get("characterization_artifacts"):
                reports.register(connection, metrics["characterization_artifacts"])
            connection.execute(
                "INSERT INTO epoch_build_stages(build_id, position, stage, status, metrics_json) "
                "VALUES(?, ?, ?, ?, ?)",
                (build_id, position, metrics["stage"], metrics["status"], store.canonical_json(metrics)),
            )


def record_applied_candidate(database: Path, build_id: str, candidate_id: str, commit: str) -> None:
    with closing(store.connect(database)) as connection:
        with connection:
            connection.execute(
                "UPDATE epoch_build_candidates SET applied_commit=? "
                "WHERE build_id=? AND candidate_id=? AND applied_commit IS NULL",
                (commit, build_id, candidate_id),
            )


def commit_changes(worktree: Path, message: str) -> None:
    if not tracked_changes(worktree):
        return
    bounded_run(("git", "add", "--all"), cwd=worktree, check=True)
    bounded_run(
        (
            "git", "-c", "user.name=Vizier Card Agent", "-c",
            "user.email=card-agent@vizier.invalid", "commit", "-m", message,
        ),
        cwd=worktree,
        check=True,
        stdout=subprocess.DEVNULL,
    )


def tracked_changes(worktree: Path) -> list[str]:
    return [line for line in git(worktree, *("status", "--porcelain")).splitlines() if line and not line.endswith(" target")]


def publication_digest(worktree: Path) -> str:
    digest = hashlib.sha256()
    prefixes = ("compliance/", "fixtures/card", "proto/")
    for path in git(worktree, *("ls-tree", "-r", "--name-only", "HEAD")).splitlines():
        if path.startswith(prefixes):
            digest.update(path.encode("utf-8") + b"\0")
            digest.update(git(worktree, *("rev-parse", f"HEAD:{path}")).encode("ascii") + b"\n")
    return digest.hexdigest()


def link_build_cache(worktree: Path) -> None:
    configured = os.environ.get("VIZIER_CARD_AGENT_EPOCH_TARGET_DIR")
    if not configured:
        return
    cache = Path(configured)
    if not cache.is_absolute():
        raise ValueError("epoch target cache must be an absolute path")
    cache.mkdir(parents=True, exist_ok=True)
    target = worktree / "target"
    if target.exists() or target.is_symlink():
        raise ValueError("epoch worktree already has a target path")
    target.symlink_to(cache, target_is_directory=True)


def unlink_build_cache(worktree: Path) -> None:
    target = worktree / "target"
    if target.is_symlink():
        target.unlink()


def remove_worktree(repo: Path, worktree: Path) -> None:
    bounded_run(
        ("git", "worktree", "remove", "--force", str(worktree)),
        cwd=repo,
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )
    bounded_run(("git", "worktree", "prune"), cwd=repo, check=True, stdout=subprocess.DEVNULL)


def delete_failed_branch(repo: Path, branch: str) -> None:
    if git_status(("show-ref", "--verify", f"refs/heads/{branch}"), repo) == 0:
        bounded_run(("git", "branch", "-D", branch), cwd=repo, check=True, stdout=subprocess.DEVNULL)


def run_plain(command: tuple[str, ...], cwd: Path, log) -> None:
    process = bounded_run(command, cwd=cwd, text=True, stdout=log, stderr=subprocess.STDOUT)
    if process.returncode != 0:
        raise subprocess.CalledProcessError(process.returncode, command)


def git_status(arguments: tuple[str, ...], cwd: Path) -> int:
    return bounded_run(
        ("git", *arguments), cwd=cwd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
    ).returncode


def load_script(name: str, path: Path):
    specification = importlib.util.spec_from_file_location(name, path)
    if specification is None or specification.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(specification)
    sys.modules[name] = module
    specification.loader.exec_module(module)
    return module


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, json.JSONDecodeError, subprocess.CalledProcessError) as error:
        print(f"card-agent epoch build failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
