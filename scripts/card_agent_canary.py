#!/usr/bin/env python3
"""Run a reviewed two-epoch global card-queue canary without live supervision."""

from __future__ import annotations

import argparse
from contextlib import closing, nullcontext
from datetime import datetime
from functools import wraps
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import sqlite3
import subprocess
import sys
import tempfile
import time

import card_agent_store as store
import card_agent_foundation_evidence as foundation_evidence
from card_agent_resources import require_capacity, build_environment
from card_agent_process import OperationalFailure, bounded_run, canary_lock
from card_agent_semantic_gate import review_foundations
from card_agent_paths import ROOT


def load_script(name: str, path: Path):
    specification = importlib.util.spec_from_file_location(name, path)
    if specification is None or specification.loader is None:
        raise RuntimeError(f"cannot load {path}")
    module = importlib.util.module_from_spec(specification)
    sys.modules[name] = module
    specification.loader.exec_module(module)
    return module


GLOBAL = load_script("card_agent_global_canary", ROOT / "scripts" / "card_agent_global.py")
EPOCH = load_script("card_agent_epoch_canary", ROOT / "scripts" / "card_agent_epoch.py")
BUILDER = load_script("card_agent_epoch_build_canary", ROOT / "scripts" / "card-agent-epoch-build.py")
REFRESH = load_script("card_agent_refresh_canary", ROOT / "scripts" / "card-agent-refresh.py")
LAUNCH = ROOT / "scripts" / "card-agent-launch.py"
VALIDATE = ROOT / "scripts" / "card-agent-validation-launch.py"
PIPELINE = ROOT / "scripts" / "card-agent-pipeline.py"
REFRESH_LAUNCH = ROOT / "scripts" / "card-agent-refresh-launch.py"
CLEANUP = ROOT / "scripts" / "card-agent-cleanup.py"
DEFAULT_REVIEW_SETS = ("ARN", "ATQ")
AUTOMATIC_CLASSIFICATIONS = frozenset(
    {"replayable", "absorbed", "semantic-stale", "text-drift"}
)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)
    run = subparsers.add_parser("run", help="run one reviewed one- or two-epoch canary")
    run.add_argument("database", type=Path)
    run.add_argument("--review-id", required=True)
    run.add_argument(
        "--review-set",
        action="append",
        dest="review_sets",
        help="required retrospective set code (defaults to ARN and ATQ)",
    )
    run.add_argument("--base-commit", required=True)
    run.add_argument("--workflow-commit", help="exact clean executor revision (defaults to the source base)")
    run.add_argument("--state-dir", required=True, type=Path)
    run.add_argument("--slot-root", required=True, type=Path)
    run.add_argument("--report", required=True, type=Path)
    run.add_argument("--repo", type=Path, default=ROOT)
    run.add_argument("--publication-ref", default="origin/main")
    run.add_argument("--epochs", type=int, default=2)
    run.add_argument("--max-cards", type=int, default=16)
    run.add_argument("--workers", type=int, default=12)
    run.add_argument("--validators", type=int, default=2)
    run.add_argument("--refresh-workers", type=int, default=2)
    run.add_argument("--retry-failed-build", help="explicitly retry this exact pre-review focused-check failure in its retained epoch")
    run.add_argument("--retry-reason", help="required owner diagnosis/repair for --retry-failed-build")
    run.add_argument("--evidence-repair", type=Path, help="reviewed exact-candidate foundation links for a publication retry")
    abandon = subparsers.add_parser(
        "abandon", help="close a crashed canary after its queue is quiescent"
    )
    abandon.add_argument("database", type=Path)
    abandon.add_argument("canary_id")
    abandon.add_argument("--state-dir", required=True, type=Path)
    abandon.add_argument("--reason", required=True)
    abandon.add_argument("--repo", type=Path, default=ROOT)
    status = subparsers.add_parser("status", help="show retained canary state")
    status.add_argument("database", type=Path)
    status.add_argument("canary_id", nargs="?")
    arguments = parser.parse_args()
    if arguments.command == "abandon":
        report = abandon_canary(
            arguments.database,
            arguments.canary_id,
            arguments.state_dir,
            arguments.reason,
            arguments.repo,
        )
        print(store.pretty_json(report), end="")
        return 0
    if arguments.command == "status":
        print(store.pretty_json(canary_status(arguments.database, arguments.canary_id)), end="")
        return 0
    report = run_canary(
        arguments.database,
        arguments.review_id,
        arguments.base_commit,
        arguments.state_dir,
        arguments.slot_root,
        arguments.report,
        repo=arguments.repo,
        publication_ref=arguments.publication_ref,
        target_epochs=arguments.epochs,
        max_cards=arguments.max_cards,
        workers=arguments.workers,
        validators=arguments.validators,
        refresh_workers=arguments.refresh_workers,
        required_review_sets=arguments.review_sets or DEFAULT_REVIEW_SETS,
        workflow_commit=arguments.workflow_commit,
        retry_failed_build=arguments.retry_failed_build,
        retry_reason=arguments.retry_reason,
        evidence_repair=foundation_evidence.read_repair(arguments.evidence_repair),
    )
    print(store.pretty_json(report), end="")
    return 0 if report["status"] == "ready-for-publication" else 2


def with_canary_lock(function):
    @wraps(function)
    def locked(database: Path, *args, **kwargs):
        with canary_lock(database):
            return function(database, *args, **kwargs)

    return locked


@with_canary_lock
def run_canary(
    database: Path,
    review_id: str,
    base_commit: str,
    state_dir: Path,
    slot_root: Path,
    report_path: Path,
    *,
    repo: Path = ROOT,
    publication_ref: str = "origin/main",
    target_epochs: int = 2,
    max_cards: int = 16,
    workers: int = 12,
    validators: int = 2,
    refresh_workers: int = 2,
    command_runner=None,
    validation_runner=None,
    build_stage_runner=None,
    required_review_sets: tuple[str, ...] | list[str] = DEFAULT_REVIEW_SETS,
    workflow_commit: str | None = None,
    retry_failed_build: str | None = None,
    retry_reason: str | None = None,
    evidence_repair: dict | None = None,
    rolling_publication: dict | None = None,
    initial_prefill_plan: dict | None = None,
) -> dict:
    if bool(retry_failed_build) != bool(retry_reason and retry_reason.strip()):
        raise ValueError("an exact failed-build retry requires an owner reason")
    if evidence_repair is not None and evidence_repair["failed_build_id"] != retry_failed_build:
        raise ValueError("evidence repair must name the explicitly retried build")
    if rolling_publication is not None and not 1 <= target_epochs <= 1000:
        raise ValueError("rolling publication requires 1–1000 bounded batches")
    if rolling_publication is None and not 1 <= target_epochs <= 2:
        raise ValueError("canary must contain one or two epochs")
    if not 1 <= max_cards <= 32 or not 1 <= workers <= 12:
        raise ValueError("invalid canary card or worker bound")
    if not 1 <= validators <= 3 or not 1 <= refresh_workers <= 4:
        raise ValueError("invalid canary validator or refresh bound")
    if re.fullmatch(r"[0-9a-f]{40}", base_commit) is None:
        raise ValueError("canary requires an exact base commit")
    repo = repo.resolve()
    state_dir = state_dir.resolve()
    slot_root = slot_root.resolve()
    report_path = report_path.resolve()
    if report_path.exists():
        raise ValueError("canary report already exists")
    require_execution_checkout(
        repo, base_commit, allow_external=command_runner is not None,
        workflow_commit=workflow_commit,
    )
    review, workflows = require_frozen_review(
        database, review_id, base_commit, repo, required_review_sets
    )
    rollout = None
    if rolling_publication is not None:
        from card_agent_rollout import Rollout
        rollout = Rollout(database, repo, rolling_publication, base_commit)
        rollout.require_admission(max_cards)
    capacity = require_capacity(repo, state_dir, slot_root, database, startup=True, cache_roots=(slot_root,))
    require_tools(repo, command_runner)
    runner = run_checked if command_runner is None else command_runner
    validate = default_validation_runner if validation_runner is None else validation_runner
    config = {
        "review_id": review_id,
        "review_rebase_commit": review["rebased_commit"],
        "review_rebase_report_digest": review["rebase_report_digest"],
        "review_sets": review["sets"],
        "base_commit": base_commit,
        "workflow_commit": workflow_commit or base_commit,
        "publication_ref": publication_ref,
        "target_epochs": target_epochs,
        "max_cards": max_cards,
        "workers": workers,
        "validators": validators,
        "refresh_workers": refresh_workers,
        "workflow_versions": workflows,
        "resource_preflight": capacity,
        "tool_preflight": "check-tools.sh all",
        "cargo_build_jobs": int(build_environment()["CARGO_BUILD_JOBS"]),
        "cargo_incremental": False,
        "retry_failed_build": retry_failed_build,
        "retry_reason": retry_reason,
        "evidence_repair": evidence_repair,
    }
    if rollout:
        config["rolling_publication"] = rolling_publication
    if initial_prefill_plan is not None:
        if not rollout:
            raise ValueError("initial mixed prefill requires rolling publication authority")
        import card_agent_prefill as prefill
        config["initial_prefill"] = prefill.prepare(database, initial_prefill_plan, base_commit, max_cards, workers=workers)
    canary_id = start_canary(database, config)
    report_path.parent.mkdir(parents=True, exist_ok=True)
    state_dir.mkdir(parents=True, exist_ok=True)
    current_base = base_commit
    epoch_reports = []
    replay_reports = []
    status = "failed"
    reason = ""
    resumed_from = None
    resumed_epochs = 0
    prior_authority = os.environ.get("VIZIER_CARD_QUEUE_AUTHORITY")
    os.environ["VIZIER_CARD_QUEUE_AUTHORITY"] = canary_id
    try:
        from card_agent_canary_recovery import accepted_prefix, ready_build
        resumed_from, epoch_reports = accepted_prefix(database, config, repo, BUILDER.require_delivery_review)
        resumed_epochs = len(epoch_reports)
        for sequence, previous in enumerate(epoch_reports, 1):
            record_canary_epoch(database, canary_id, sequence, previous["epoch_id"])
            finish_canary_epoch(database, canary_id, sequence, previous["build_id"], previous["delivery_commit"])
            current_base = previous["delivery_commit"]
            if rollout:
                rollout.accept(previous, recovered=True)
        from card_agent_workset_interruption import restore as restore_interrupted_worksets
        restore_interrupted_worksets(database, resumed_from, authority=canary_id)
        from card_agent_epoch_repair import finish_pending
        from card_agent_staging import implementation
        from card_agent_supervisor import resume_failed, build_with_repairs
        stage_implementation = lambda epoch_id: implementation(
            database, epoch_id, current_base, state_dir, workers, max_cards,
            authority=canary_id, repo=repo, continuous=bool(rollout),
        )
        recover = lambda: resume_failed(
            database, current_base, workflows, state_dir / "supervisor", repo,
            lambda: validate(database, state_dir, slot_root, validators, runner), authority=canary_id,
            implementation=stage_implementation,
        )
        recover()
        finish_pending(database, current_base, workflows,
                       lambda: validate(database, state_dir, slot_root, validators, runner), authority=canary_id,
                       implementation=stage_implementation)
        if rollout:
            # Retained, admitted repairs finish on their pinned base even if
            # another writer moved main. No new epoch work may cross that move.
            rollout.require_remote_head()
        retained_epoch = require_resumable_epoch(database, current_base, workflows, retry_failed_build, evidence_repair)
        runner(
            (
                sys.executable, str(CLEANUP), str(state_dir), "--database", str(database),
                "--stale-hours", "4",
            ),
            repo,
        )
        if rollout and epoch_reports:
            rollout.reconcile_waiting(sys.modules[__name__], epoch_reports[-1], state_dir,
                                      lambda: validate(database, state_dir, slot_root, validators, runner))
        replay_reports.extend(
            resume_classified_waiting(
                database,
                current_base,
                state_dir,
                slot_root,
                repo,
                validators,
                refresh_workers,
                min(2, target_epochs - resumed_epochs) * max_cards,
                runner,
                validate,
            )
        )
        if rollout and epoch_reports and not retained_epoch and resumed_epochs < target_epochs:
            rollout.continue_intake(max_cards, canary_id)
        if config.get("initial_prefill") and not epoch_reports and not retained_epoch:
            # Join the reviewed mixed cohort before freezing, even if an early
            # Luna candidate already passed. No new plan/model lineage is made.
            import card_agent_prefill as prefill
            scope = config["initial_prefill"]
            prefill.start(database, scope, canary_id)
            scope_path = state_dir / "canary" / canary_id / "initial-prefill.json"
            scope_path.parent.mkdir(parents=True, exist_ok=True)
            scope_path.write_text(store.pretty_json(scope))
            runner((sys.executable, str(PIPELINE), str(database), "--state-dir", str(state_dir),
                    "--slot-root", str(slot_root), "--workers", str(workers), "--validators", str(validators),
                    "--initial-prefill", str(scope_path)), ROOT)
            prefill.finish(database, scope, canary_id)
        if (resumed_epochs < target_epochs and not retained_epoch
                and not (rollout and verified_card_count(database, current_base))):
            frontload_horizon(
                database,
                current_base,
                state_dir,
                slot_root,
                (1 if rollout else target_epochs - resumed_epochs) * max_cards,
                workers,
                validators,
                runner,
                validate,
                plan_guard=rollout.plan_guard if rollout else None,
                scope_guard=(lambda: rollout.require_edit_scope(current_base)) if rollout else None,
            )
        for sequence in range(resumed_epochs + 1, target_epochs + 1):
            if rollout:
                rollout.require_remote_head()
                rollout.require_edit_scope(current_base)
                if not retained_epoch and not select_epoch_candidates(database, current_base, max_cards):
                    rollout.stop_reason = "no-admissible-candidates"
                    break
            epoch_dir = state_dir / "canary" / canary_id / f"epoch-{sequence:02d}"
            manifest = freeze_or_resume_epoch(
                database, current_base, workflows, epoch_dir / "manifest.json", max_cards,
                retry_failed_build if sequence == resumed_epochs + 1 else None,
                evidence_repair if sequence == resumed_epochs + 1 else None,
            )
            record_canary_epoch(database, canary_id, sequence, manifest["epoch_id"])
            branch = f"card-agent/epoch-{canary_id}-{sequence:02d}"
            epoch_publication_ref = current_base if rollout else publication_target(repo, current_base, publication_ref)
            build_report = ready_build(database, manifest['epoch_id'], epoch_publication_ref,
                                       repo, BUILDER.require_delivery_review)
            from card_agent_staging import overlap
            if rollout and build_report is None:
                rollout.stage_next(sys.modules[__name__], current_base, state_dir, workers)
            with (overlap(database, manifest["epoch_id"], current_base, state_dir, workers, max_cards,
                          authority=canary_id, repo=repo, continuous=True)
                  if rollout and build_report is None else nullcontext()) as editors:
                def joined_recovery():
                    # Repair admission transfers exact frozen claims and needs
                    # a joined boundary. Keep editing during the gate/review,
                    # then join before the supervisor applies its replacement.
                    if editors:
                        editors.drain(time.monotonic() + 7200)
                    return recover()
                if build_report is None:
                    build_report = build_with_repairs(lambda attempt: BUILDER.build_epoch(
                        database,
                        manifest["epoch_id"],
                        epoch_dir / "worktree",
                        branch,
                        epoch_dir / ("build.json" if attempt == 0 else f"repair-build-{attempt}.json"),
                        repo=repo,
                        current_main=epoch_publication_ref,
                        executor=f"canary-{sequence:02d}",
                        stage_runner=build_stage_runner,
                        evidence_repair=evidence_repair if sequence == resumed_epochs + 1 else None,
                    ), joined_recovery)
                if build_report["status"] != "ready":
                    raise ValueError(f"canary epoch build failed: {build_report['reason']}")
                BUILDER.accept_build(database, build_report["build_id"], repo)
                current_base = build_report["delivery_commit"]
                finish_canary_epoch(
                    database, canary_id, sequence, build_report["build_id"], current_base
                )
                epoch_reports.append(build_report)
                if rollout:
                    # Publish the green cohort now; disjoint editors retain
                    # their original base until the overlap scope joins them.
                    rollout.accept(build_report)
            if rollout:
                # The overlap scope has joined its editors. One existing pool
                # validates their immutable candidates before stale classification.
                validate(database, state_dir, slot_root, validators, runner)
            staleness = EPOCH.classify_waiting(
                database,
                manifest["epoch_id"],
                current_base,
                repo,
                epoch_dir / "staleness.json",
            )
            if sequence < target_epochs:
                replay_reports.extend(
                    refresh_waiting(
                        database,
                        manifest["epoch_id"],
                        current_base,
                        staleness,
                        state_dir,
                        slot_root,
                        repo,
                        validators,
                        refresh_workers,
                        max_cards,
                        runner,
                        validate,
                    )
                )
                if rollout:
                    rollout.continue_intake(max_cards, canary_id)
                if rollout and not verified_card_count(database, current_base):
                    frontload_horizon(database, current_base, state_dir, slot_root, max_cards,
                                      workers, validators, runner, validate, plan_guard=rollout.plan_guard,
                                      scope_guard=lambda: rollout.require_edit_scope(current_base))
            retained_epoch = None
        status = "ready-for-publication"
    except Exception as error:
        reason = str(error)[:2000]
    finally:
        if prior_authority is None:
            os.environ.pop("VIZIER_CARD_QUEUE_AUTHORITY", None)
        else:
            os.environ["VIZIER_CARD_QUEUE_AUTHORITY"] = prior_authority
    interventions = manual_interventions(database, canary_id)
    if status == "ready-for-publication" and interventions:
        status = "failed"
        reason = "operator intervention occurred during the unattended canary"
    report = {
        "contract": "card-agent-canary-report-v1",
        "schema_version": 1,
        "canary_id": canary_id,
        "status": status,
        "reason": reason,
        "review_id": review_id,
        "review_end_commit": review["end_commit"],
        "review_rebase_commit": review["rebased_commit"],
        "review_rebase_report_digest": review["rebase_report_digest"],
        "review_sets": review["sets"],
        "initial_base": base_commit,
        "workflow_commit": workflow_commit or base_commit,
        "resumed_from": resumed_from,
        "retry_failed_build": retry_failed_build,
        "retry_reason": retry_reason,
        "evidence_repair": evidence_repair,
        "resumed_epochs": resumed_epochs,
        "current_base": current_base,
        "target_epochs": target_epochs,
        "completed_epochs": len(epoch_reports),
        "workflow_versions": workflows,
        "epochs": [
            {
                "epoch_id": value["epoch_id"],
                "build_id": value["build_id"],
                "branch": value["branch"],
                "candidate_ids": value["candidate_ids"],
                "delivery_commit": value["delivery_commit"],
                "rebase_count": value["rebase_count"],
                "aggregate_refresh_count": value["aggregate_refresh_count"],
                "production_gate_count": value["production_gate_count"],
                "elapsed_seconds": value["elapsed_seconds"],
                "child_user_seconds": value["child_user_seconds"],
                "child_system_seconds": value["child_system_seconds"],
                "maximum_resident_kib": value["maximum_resident_kib"],
            }
            for value in epoch_reports
        ],
        "replays": replay_reports,
        "queue": queue_summary(database),
        "manual_interventions": len(interventions),
        "interventions": interventions,
    }
    if rollout:
        report["rolling_publication"] = rollout.summary()
    try:
        report["performance"] = performance_metrics(
            database,
            canary_id,
            state_dir,
            report,
            epoch_reports,
            replay_reports,
            workers,
            validators,
        )
        if resumed_epochs:
            # A recovery interval does not measure queue-start-to-delivery throughput.
            report["performance"].update(throughput_scope="recovery-interval-v1",
                                         cards_per_hour=None, delivered_cards_per_hour=None)
    except Exception as error:
        report["status"] = "failed"
        report["reason"] = f"performance evidence failed: {error}"[:2000]
        report["performance"] = {"measurement_error": str(error)[:2000]}
    report_path.write_text(store.pretty_json(report), encoding="utf-8")
    finish_canary(database, canary_id, report_path, report)
    return report


@with_canary_lock
def abandon_canary(
    database: Path, canary_id: str, state_dir: Path, reason: str, repo: Path = ROOT
) -> dict:
    if not reason.strip():
        raise ValueError("abandoning a canary requires a reason")
    state_dir = state_dir.resolve()
    repo = repo.resolve()
    queue = store.quiescence(database)
    if not queue["quiescent"]:
        raise ValueError("abandon requires paused leases and a quiescent queue")
    from card_agent_canary_crash import recover_accepted_prefix
    retained = recover_accepted_prefix(database, canary_id, state_dir, reason, repo,
                                       BUILDER.require_delivery_review)
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        run = connection.execute(
            "SELECT * FROM canary_runs WHERE id=?", (canary_id,)
        ).fetchone()
        if run is None or run["status"] != "running":
            raise ValueError("only a running canary can be abandoned")
        builds = connection.execute(
            "SELECT eb.id, eb.branch, eb.worktree FROM canary_epochs ce "
            "JOIN epoch_builds eb ON eb.epoch_id=ce.epoch_id "
            "WHERE ce.canary_id=? AND eb.status='building' ORDER BY ce.sequence",
            (canary_id,),
        ).fetchall()
    for build in builds:
        worktree = Path(build["worktree"]).resolve()
        if not worktree.is_relative_to(state_dir):
            raise ValueError("recorded canary worktree escapes its state directory")
        if worktree.exists():
            BUILDER.unlink_build_cache(worktree)
            BUILDER.remove_worktree(repo, worktree)
        BUILDER.delete_failed_branch(repo, build["branch"])
    stamp = store.now()
    with closing(store.connect(database)) as connection:
        connection.execute("BEGIN IMMEDIATE")
        try:
            for build in builds:
                connection.execute(
                    "UPDATE epoch_builds SET status='failed', failure_reason=?, "
                    "updated_at=?, finished_at=? WHERE id=? AND status='building'",
                    (reason[:2000], stamp, stamp, build["id"]),
                )
            connection.execute(
                "UPDATE epochs SET status='abandoned', updated_at=? WHERE id IN ("
                "SELECT epoch_id FROM canary_epochs WHERE canary_id=? AND status='building')",
                (stamp, canary_id),
            )
            connection.execute(
                "UPDATE epoch_candidates SET disposition='abandoned' WHERE epoch_id IN ("
                "SELECT epoch_id FROM canary_epochs WHERE canary_id=? AND status='building')",
                (canary_id,),
            )
            connection.execute(
                "UPDATE canary_epochs SET status='failed' "
                "WHERE canary_id=? AND status='building'",
                (canary_id,),
            )
            changed = connection.execute(
                "UPDATE canary_runs SET status='failed', failure_reason=?, updated_at=?, "
                "finished_at=? WHERE id=? AND status='running'",
                (reason[:2000], stamp, stamp, canary_id),
            ).rowcount
            if changed != 1:
                raise ValueError("canary changed before abandonment")
            store.record_event(
                connection,
                "canary",
                canary_id,
                "canary-abandoned",
                {"reason": reason[:2000], "builds": [row["id"] for row in builds]},
            )
            store.release_lease_authority(connection, canary_id)
            connection.commit()
        except Exception:
            connection.rollback()
            raise
    return {"canary_id": canary_id, "status": "failed", "abandoned_builds": len(builds),
            "retained_prefix": retained}


def canary_status(database: Path, canary_id: str | None) -> dict:
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        if canary_id is None:
            return {
                "canaries": [
                    dict(row)
                    for row in connection.execute(
                        "SELECT c.id, c.status, c.review_id, c.initial_base, "
                        "c.current_base, c.target_epochs, c.completed_epochs, "
                        "c.failure_reason, c.started_at, c.updated_at, c.finished_at, "
                        "x.status AS comparison_status FROM canary_runs c "
                        "LEFT JOIN canary_comparisons x ON x.canary_id=c.id "
                        "ORDER BY c.started_at, c.id"
                    ).fetchall()
                ]
            }
        run = connection.execute(
            "SELECT * FROM canary_runs WHERE id=?", (canary_id,)
        ).fetchone()
        if run is None:
            raise ValueError("unknown canary")
        comparison = connection.execute(
            "SELECT baseline_review_id, status, report_digest, created_at "
            "FROM canary_comparisons WHERE canary_id=?", (canary_id,)
        ).fetchone()
        return {
            **dict(run),
            "comparison": None if comparison is None else dict(comparison),
            "epochs": [
                dict(row)
                for row in connection.execute(
                    "SELECT * FROM canary_epochs WHERE canary_id=? ORDER BY sequence",
                    (canary_id,),
                ).fetchall()
            ],
        }


def frontload_horizon(
    database: Path,
    base: str,
    state_dir: Path,
    slot_root: Path,
    desired_cards: int,
    workers: int,
    validators: int,
    runner,
    validate,
    *,
    plan_guard=None,
    scope_guard=None,
) -> None:
    review_foundations(database, ROOT)
    if scope_guard:
        scope_guard()
    drain_and_validate(database, state_dir, slot_root, workers, validators, runner, validate)
    review_foundations(database, ROOT)
    while verified_card_count(database, base) < desired_cards and proposed_count(database, base):
        plan_root = state_dir / "canary" / "plans"
        plan_root.mkdir(parents=True, exist_ok=True)
        plan_path = Path(tempfile.mkdtemp(prefix="pass-", dir=plan_root)) / "plan.json"
        report = GLOBAL.plan(database, plan_path, slots=workers, base_commit=base)
        if not report["selected"]:
            break
        if plan_guard and not plan_guard(report):
            break
        GLOBAL.activate(database, plan_path)
        if scope_guard:
            scope_guard()
        drain_and_validate(database, state_dir, slot_root, workers, validators, runner, validate)
        review_foundations(database, ROOT)


def drain_and_validate(database, state_dir, slot_root, workers, validators, runner, validate):
    if validate is not default_validation_runner:
        # Custom validation adapters retain their synchronous callback contract.
        drain_implementation(database, state_dir, workers, runner)
        validate(database, state_dir, slot_root, validators, runner)
        return
    if not (status_count(database, "queued", implementation_only=True)
            or status_count(database, "candidate-unverified")):
        return
    runner((sys.executable, str(PIPELINE), str(database), "--state-dir", str(state_dir),
            "--slot-root", str(slot_root), "--workers", str(workers),
            "--validators", str(validators)), ROOT)


def drain_implementation(database: Path, state_dir: Path, workers: int, runner) -> None:
    if status_count(database, "queued", implementation_only=True) == 0:
        return
    command = (
        sys.executable, str(LAUNCH), str(database), "--state-dir", str(state_dir),
        "--workers", str(workers), "--drain", "--split-consumers",
        "--retry-failures", "1",
    )
    try:
        runner(command, ROOT)
    except subprocess.CalledProcessError as error:
        if error.returncode != 4:
            raise
        if not failed_implementation_jobs(database):
            raise ValueError(
                "editor launcher reported terminal failures without durable records"
            ) from error


def failed_implementation_jobs(database: Path) -> list[str]:
    with closing(store.connect(database)) as connection:
        return [
            row["id"]
            for row in connection.execute(
                "SELECT id FROM jobs WHERE kind!='investigation' AND status='failed' "
                "ORDER BY id"
            ).fetchall()
        ]


def default_validation_runner(
    database: Path, state_dir: Path, slot_root: Path, validators: int, runner
) -> None:
    if status_count(database, "candidate-unverified") == 0:
        return
    command = (
        sys.executable, str(VALIDATE), str(database), "--state-dir", str(state_dir),
        "--slot-root", str(slot_root), "--workers", str(validators), "--drain",
        "--retry-failures", "1",
    )
    try:
        runner(command, ROOT)
    except subprocess.CalledProcessError as error:
        if error.returncode != 4:
            raise
        if not failed_validation_jobs(database):
            raise ValueError(
                "validation launcher reported terminal failures without durable records"
            ) from error


def failed_validation_jobs(database: Path) -> list[str]:
    with closing(store.connect(database)) as connection:
        return [
            row["id"]
            for row in connection.execute(
                "SELECT id FROM jobs WHERE status='verification-failed' ORDER BY id"
            ).fetchall()
        ]


def refresh_waiting(
    database: Path,
    epoch_id: str,
    new_base: str,
    staleness: dict,
    state_dir: Path,
    slot_root: Path,
    repo: Path,
    validators: int,
    refresh_workers: int,
    max_cards: int,
    runner,
    validate,
) -> list[dict]:
    replay_dir = state_dir / "canary" / "replays" / epoch_id
    replay_reports = []
    consumed = set()
    while verified_card_count(database, new_base) < max_cards:
        capacity = max_cards - verified_card_count(database, new_base)
        selected = select_classified_candidates(
            database,
            new_base,
            staleness["candidates"],
            capacity,
            excluded=consumed,
        )
        if not selected:
            break
        record_waiting_selection(database, epoch_id, selected, max_cards)
        for candidate in selected:
            disposition = candidate["disposition"]
            candidate_id = candidate["candidate_id"]
            if disposition == "replayable":
                replay_dir.mkdir(parents=True, exist_ok=True)
                replay_reports.append(
                    EPOCH.replay_candidate(
                        database,
                        epoch_id,
                        candidate_id,
                        new_base,
                        repo,
                        replay_dir / f"{candidate_id.replace(':', '-')}.bundle",
                    )
                )
            elif disposition == "absorbed":
                absorption = (
                    state_dir
                    / "canary"
                    / "absorptions"
                    / epoch_id
                    / candidate_id.replace(":", "-")
                    / "report.json"
                )
                replay_reports.append(
                    EPOCH.absorb_candidate(
                        database,
                        epoch_id,
                        candidate_id,
                        new_base,
                        repo,
                        absorption,
                    )
                )
            elif disposition in {"semantic-stale", "text-drift"}:
                queued = REFRESH.enqueue(
                    database, epoch_id, candidate_id, new_base, None
                )
                if queued["status"] != "pending":
                    replay_reports.append(queued)
        consumed.update(candidate["candidate_id"] for candidate in selected)
        run_refreshes_for_epoch(
            database, epoch_id, state_dir, repo, refresh_workers, runner
        )
        validate(database, state_dir, slot_root, validators, runner)
    return replay_reports


def resume_classified_waiting(
    database: Path,
    base: str,
    state_dir: Path,
    slot_root: Path,
    repo: Path,
    validators: int,
    refresh_workers: int,
    max_cards: int,
    runner,
    validate,
) -> list[dict]:
    rows = select_classified_candidates(
        database,
        base,
        resumable_classifications(database, base),
        max_cards,
    )
    reports = []
    refresh_epochs = set()
    for epoch_id in sorted({row["epoch_id"] for row in rows}):
        record_waiting_selection(
            database,
            epoch_id,
            [row for row in rows if row["epoch_id"] == epoch_id],
            max_cards,
        )
    for row in rows:
        epoch_id = row["epoch_id"]
        candidate_id = row["candidate_id"]
        disposition = row["disposition"]
        retained = (
            state_dir
            / "resumed"
            / epoch_id
            / candidate_id.replace(":", "-")
        )
        if disposition == "replayable":
            output = next_retained_path(retained, "candidate", ".bundle")
            reports.append(
                EPOCH.replay_candidate(
                    database, epoch_id, candidate_id, base, repo, output
                )
            )
        elif disposition == "absorbed":
            output = next_retained_path(retained, "absorption", ".json")
            reports.append(
                EPOCH.absorb_candidate(
                    database, epoch_id, candidate_id, base, repo, output
                )
            )
        else:
            if row["refresh_id"] is None:
                queued = REFRESH.enqueue(
                    database, epoch_id, candidate_id, base, None
                )
                if queued["status"] != "pending":
                    reports.append(queued)
                    continue
            refresh_epochs.add(epoch_id)
    for epoch_id in sorted(refresh_epochs):
        run_refreshes_for_epoch(
            database, epoch_id, state_dir, repo, refresh_workers, runner
        )
    if rows:
        validate(database, state_dir, slot_root, validators, runner)
    return reports


def resumable_classifications(database: Path, base: str) -> list[dict]:
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        return [
            dict(row)
            for row in connection.execute(
                "SELECT e.id AS epoch_id, ec.candidate_id, ec.disposition, "
                "r.id AS refresh_id, r.status AS refresh_status "
                "FROM epoch_candidates ec JOIN epochs e ON e.id=ec.epoch_id "
                "JOIN candidates c ON c.id=ec.candidate_id "
                "JOIN jobs j ON j.id=c.job_id "
                "LEFT JOIN refresh_requests r ON r.epoch_id=ec.epoch_id "
                "AND r.job_id=c.job_id "
                "WHERE e.status='completed' AND e.delivery_commit=? "
                "AND j.status='verified-candidate' AND ("
                "(ec.disposition IN ('replayable', 'absorbed') AND ec.replay_count=0) "
                "OR (ec.disposition IN ('semantic-stale', 'text-drift') "
                "AND ec.refresh_count=0)) "
                "ORDER BY (r.id IS NULL), e.epoch_number, ec.position",
                (base,),
            ).fetchall()
        ]


def select_classified_candidates(
    database: Path,
    base: str,
    candidates: list[dict],
    max_cards: int,
    *,
    excluded: set[str] | None = None,
) -> list[dict]:
    if max_cards < 1:
        return []
    excluded = excluded or set()
    eligible = [
        candidate
        for candidate in candidates
        if candidate["candidate_id"] not in excluded
        and candidate["disposition"] in AUTOMATIC_CLASSIFICATIONS
    ]
    if not eligible:
        return []
    with closing(store.connect(database)) as connection:
        contexts = {
            entry["candidate_id"]: EPOCH.candidate_context(
                connection, entry["candidate_id"]
            )
            for entry in eligible
        }
        entries_by_job = {
            contexts[entry["candidate_id"]]["job"]["job_id"]: entry
            for entry in eligible
        }
        job_rows = {
            row["id"]: dict(row)
            for row in connection.execute(
                "SELECT id, kind, status FROM jobs"
            ).fetchall()
        }

        def dependency_closure(entry: dict) -> list[dict] | None:
            ordered = []
            visited = set()
            visiting = set()

            def visit(value: dict) -> bool:
                candidate_id = value["candidate_id"]
                if candidate_id in visited:
                    return True
                if candidate_id in visiting:
                    return False
                context = contexts[candidate_id]
                job_row = job_rows[context["job"]["job_id"]]
                if job_row["status"] != "verified-candidate":
                    return False
                visiting.add(candidate_id)
                for dependency in context["job"]["dependencies"]:
                    dependency_row = job_rows.get(dependency)
                    if dependency_row is None:
                        return False
                    if dependency_row["kind"] == "investigation":
                        continue
                    current = connection.execute(
                        "SELECT 1 FROM candidates WHERE job_id=? AND status='verified' "
                        "AND base_commit=? LIMIT 1",
                        (dependency, base),
                    ).fetchone()
                    if current is not None or dependency_row["status"] in {
                        "promoted", "absorbed"
                    }:
                        continue
                    dependency_entry = entries_by_job.get(dependency)
                    if dependency_entry is None or not visit(dependency_entry):
                        return False
                visiting.remove(candidate_id)
                visited.add(candidate_id)
                ordered.append(value)
                return True

            return ordered if visit(entry) else None

        selected = []
        selected_ids = set()
        card_count = 0
        for entry in eligible:
            if entry["candidate_id"] in selected_ids:
                continue
            closure = dependency_closure(entry)
            if closure is None:
                continue
            additions = [
                value
                for value in closure
                if value["candidate_id"] not in selected_ids
            ]
            addition_count = sum(
                len(contexts[value["candidate_id"]]["job"]["cards"])
                for value in additions
            )
            if card_count + addition_count > max_cards:
                continue
            selected.extend(additions)
            selected_ids.update(value["candidate_id"] for value in additions)
            card_count += addition_count
        return selected


def record_waiting_selection(
    database: Path, epoch_id: str, candidates: list[dict], max_cards: int
) -> None:
    with closing(store.connect(database)) as connection:
        with connection:
            store.record_event(
                connection,
                "epoch",
                epoch_id,
                "waiting-candidates-selected",
                {
                    "candidate_ids": [
                        candidate["candidate_id"] for candidate in candidates
                    ],
                    "card_limit": max_cards,
                },
            )


def next_retained_path(root: Path, stem: str, suffix: str) -> Path:
    attempt = 1
    while True:
        path = root / f"attempt-{attempt:02d}" / f"{stem}{suffix}"
        if not path.exists():
            return path
        attempt += 1


def run_refreshes_for_epoch(
    database: Path,
    epoch_id: str,
    state_dir: Path,
    repo: Path,
    refresh_workers: int,
    runner,
) -> None:
    if refresh_work_count(database, epoch_id) == 0:
        return
    command = (
        sys.executable, str(REFRESH_LAUNCH), str(database), "--state-dir",
        str(state_dir), "--workers", str(refresh_workers), "--repo", str(repo),
        "--epoch-id", epoch_id, "--retry-failures", "1",
    )
    try:
        runner(command, repo)
    except subprocess.CalledProcessError as error:
        if error.returncode != 4:
            raise
        failures = failed_refreshes(database, epoch_id)
        if not failures:
            raise ValueError(
                "refresh launcher reported terminal failures without durable records"
            ) from error
        for refresh_id in failures:
            REFRESH.exhaust(
                database,
                refresh_id,
                "bounded automatic refresh retries exhausted",
                automatic_limit=1,
            )


def failed_refreshes(database: Path, epoch_id: str) -> list[str]:
    with closing(store.connect(database)) as connection:
        return [
            row["id"]
            for row in connection.execute(
                "SELECT id FROM refresh_requests WHERE epoch_id=? AND status='failed' "
                "ORDER BY created_at, id",
                (epoch_id,),
            ).fetchall()
        ]


def require_resumable_epoch(database, base, workflows, retry_failed_build=None, evidence_repair=None):
    with closing(store.connect(database)) as db:
        rows = db.execute(
            "SELECT e.*, (SELECT status FROM epoch_builds WHERE epoch_id=e.id "
            "ORDER BY build_number DESC LIMIT 1) AS build_status, "
            "(SELECT id FROM epoch_builds WHERE epoch_id=e.id ORDER BY build_number DESC LIMIT 1) AS build_id "
            "FROM epochs e WHERE e.status='frozen' ORDER BY e.epoch_number"
        ).fetchall()
    if rows:
        if len(rows) != 1 or rows[0]["base_commit"] != base or json.loads(rows[0]["workflow_versions_json"]) != workflows:
            raise ValueError("pending review epoch requires same-base/workflow recovery before another freeze")
        if retry_failed_build is not None:
            if evidence_repair is None:
                require_focused_retry(database, rows[0], retry_failed_build)
            else:
                if evidence_repair["failed_build_id"] != retry_failed_build:
                    raise ValueError("evidence repair names another failed build")
                contexts, epoch = BUILDER.epoch_context(database, rows[0]["id"])
                foundation_evidence.validate_repair(evidence_repair, epoch, contexts)
                foundation_evidence.require_publication_failure(database, epoch, evidence_repair)
        elif rows[0]["build_status"] not in {"waiting-review", "ready"}:
            from card_agent_epoch_repair import can_resume
            from card_agent_epoch_quarantine import can_resume as can_resume_quarantine
            from card_agent_supervised_review import resumable_enqueue
            with closing(store.connect(database)) as db:
                repaired = (can_resume(db, rows[0]["id"], rows[0]["build_id"])
                            or can_resume_quarantine(db, rows[0]["id"], rows[0]["build_id"])
                            or resumable_enqueue(db, rows[0]["id"], rows[0]["build_id"]))
            if not repaired:
                raise ValueError("unresolved epoch requires explicit disposition; refusing to reset its review lineage")
    elif retry_failed_build is not None:
        raise ValueError("failed-build retry requires its retained frozen epoch")
    return rows


def require_focused_retry(database, epoch, build_id):
    if epoch["build_id"] != build_id or epoch["build_status"] != "failed":
        raise ValueError("retry must name the latest failed build of this epoch")
    with closing(store.connect(database)) as db:
        stage = db.execute(
            "SELECT stage,status FROM epoch_build_stages WHERE build_id=? ORDER BY position DESC LIMIT 1",
            (build_id,),
        ).fetchone()
        reviewed = db.execute(
            "SELECT id FROM jobs WHERE kind='semantic-review' AND json_extract(job_json,'$.lineage_id')=? LIMIT 1",
            (f"epoch-{epoch['id'][:70]}",),
        ).fetchone()
    if reviewed or stage is None or stage["status"] != "failed" or not stage["stage"].startswith("focused:"):
        raise ValueError("explicit retry is limited to focused-check failures before semantic review")


def freeze_or_resume_epoch(database, base, workflows, output, max_cards, retry_failed_build=None, evidence_repair=None):
    rows = require_resumable_epoch(database, base, workflows, retry_failed_build, evidence_repair)
    if rows:
        row = rows[0]
        contexts, _ = BUILDER.epoch_context(database, row["id"])
        count = sum(len(c["job"]["cards"]) for c in contexts)
        if count > max_cards:
            raise ValueError("pending review epoch exceeds this canary's card limit")
        manifest = {
            "contract": "card-edit-epoch-v1", "schema_version": 1,
            "epoch_id": row["id"], "epoch_number": row["epoch_number"],
            "status": "frozen", "base_commit": base, "cutoff_at": row["cutoff_at"],
            "source_digests": json.loads(row["source_digests_json"]),
            "workflow_versions": workflows, "card_count": count,
            "candidates": [EPOCH.epoch_candidate_value(c) for c in contexts],
        }
        output.parent.mkdir(parents=True, exist_ok=True)
        with output.open("x", encoding="utf-8") as stream:
            stream.write(store.pretty_json(manifest))
        return manifest
    selected = select_epoch_candidates(database, base, max_cards)
    if not selected:
        raise ValueError("no verified candidates for canary epoch")
    return EPOCH.freeze_epoch(database, base, workflows, output, candidate_ids=selected, max_cards=max_cards)


def select_epoch_candidates(database: Path, base: str, max_cards: int) -> list[str]:
    with closing(store.connect(database)) as connection:
        rows = connection.execute(
            "SELECT id FROM candidates WHERE status='verified' AND base_commit=? "
            "ORDER BY created_at, id",
            (base,),
        ).fetchall()
        selected = []
        selected_set = set()
        for row in rows:
            closure = EPOCH.select_epoch_candidates(connection, [row["id"]], base, next_epoch(connection))
            combined = [
                *selected,
                *(
                    value["candidate"]["id"]
                    for value in closure
                    if value["candidate"]["id"] not in selected_set
                ),
            ]
            contexts = [EPOCH.candidate_context(connection, candidate_id) for candidate_id in combined]
            count = sum(len(context["job"]["cards"]) for context in contexts)
            if count <= max_cards:
                selected = combined
                selected_set = set(combined)
        return selected


def require_frozen_review(
    database: Path,
    review_id: str,
    base: str,
    repo: Path,
    required_sets: tuple[str, ...] | list[str],
) -> tuple[dict, dict[str, str]]:
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        review = connection.execute(
            "SELECT r.*, review_artifact.uri AS review_uri, "
            "x.rebased_commit, x.report_digest AS rebase_report_digest, "
            "rebase_artifact.uri AS rebase_report_uri FROM workflow_reviews r "
            "LEFT JOIN artifacts review_artifact ON review_artifact.digest=r.review_digest "
            "LEFT JOIN workflow_reconciliations x ON x.review_id=r.id "
            "LEFT JOIN artifacts rebase_artifact ON rebase_artifact.digest=x.report_digest "
            "WHERE r.id=?",
            (review_id,),
        ).fetchone()
        if review is None or review["status"] != "frozen":
            raise ValueError("canary requires a frozen workflow retrospective")
        workflows = json.loads(review["workflow_versions_json"] or "{}")
        if not workflows:
            raise ValueError("frozen review lacks workflow versions")
        if review["rebased_commit"] is None:
            raise ValueError("frozen review lacks the required Dark rebase analysis")
        review_value = dict(review)
        review_value["sets"] = [
            row["set_code"]
            for row in connection.execute(
                "SELECT set_code FROM workflow_review_sets WHERE review_id=? ORDER BY set_code",
                (review_id,),
            ).fetchall()
        ]
    normalized_required = set(required_sets)
    if (
        not normalized_required
        or any(re.fullmatch(r"[A-Z0-9]{3}", value) is None for value in normalized_required)
    ):
        raise ValueError("canary requires valid retrospective set codes")
    missing = sorted(normalized_required - set(review_value["sets"]))
    if missing:
        raise ValueError(
            "frozen workflow retrospective is missing required sets: " + ", ".join(missing)
        )
    verify_retained_artifact(
        review_value["review_uri"], review_value["review_digest"], "workflow review"
    )
    verify_retained_artifact(
        review_value["rebase_report_uri"],
        review_value["rebase_report_digest"],
        "Dark rebase analysis",
    )
    if review_value["rebased_commit"] != base:
        raise ValueError("canary base must be the exact analyzed Dark rebase")
    return review_value, workflows


def verify_retained_artifact(uri: object, digest: object, label: str) -> None:
    if not isinstance(uri, str) or not isinstance(digest, str):
        raise ValueError(f"{label} artifact is not registered")
    path = Path(uri)
    if not path.is_file() or store.sha256(path) != digest:
        raise ValueError(f"{label} artifact is absent or changed")


def require_execution_checkout(
    repo: Path, base_commit: str, *, allow_external: bool, workflow_commit: str | None = None
) -> None:
    if not allow_external and repo != ROOT:
        raise ValueError("invoke the canary script from the checkout it will coordinate")
    head = subprocess.run(
        ("git", "rev-parse", "--verify", "HEAD^{commit}"),
        cwd=repo,
        check=True,
        text=True,
        stdout=subprocess.PIPE,
    ).stdout.strip()
    pin = workflow_commit or base_commit
    if re.fullmatch(r"[0-9a-f]{40}", pin) is None:
        raise ValueError("canary requires an exact workflow commit")
    if head != pin:
        raise ValueError("canary coordinator checkout does not match its exact base")
    if subprocess.run(("git", "merge-base", "--is-ancestor", base_commit, pin),
                      cwd=repo, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode:
        raise ValueError("workflow checkout must retain the reviewed source base in its history")
    status = subprocess.run(
        ("git", "status", "--porcelain"),
        cwd=repo,
        check=True,
        text=True,
        stdout=subprocess.PIPE,
    ).stdout.strip()
    if status:
        raise ValueError("canary coordinator checkout is not clean")


def publication_target(repo: Path, epoch_base: str, requested: str) -> str:
    resolved = subprocess.run(
        ("git", "rev-parse", "--verify", f"{requested}^{{commit}}"),
        cwd=repo,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
        check=True,
    ).stdout.strip()
    if subprocess.run(
        ("git", "merge-base", "--is-ancestor", epoch_base, resolved),
        cwd=repo,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    ).returncode != 0:
        return epoch_base
    return resolved


def start_canary(database: Path, config: dict) -> str:
    digest = hashlib.sha256(
        (store.canonical_json(config) + store.now()).encode("utf-8")
    ).hexdigest()[:16]
    canary_id = f"canary-{digest}"
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        connection.execute("BEGIN IMMEDIATE")
        try:
            if connection.execute(
                "SELECT 1 FROM canary_runs WHERE status='running'"
            ).fetchone() is not None:
                raise ValueError("another canary is already running")
            store.acquire_lease_authority(connection, canary_id)
            stamp = store.now()
            connection.execute(
                "INSERT INTO canary_runs(id, status, review_id, initial_base, current_base, "
                "target_epochs, config_json, started_at, updated_at) "
                "VALUES(?, 'running', ?, ?, ?, ?, ?, ?, ?)",
                (
                    canary_id, config["review_id"], config["base_commit"], config["base_commit"],
                    config["target_epochs"], store.canonical_json(config), stamp, stamp,
                ),
            )
            store.record_event(connection, "canary", canary_id, "canary-started", config)
            connection.commit()
        except Exception:
            connection.rollback()
            raise
    return canary_id


def record_canary_epoch(database: Path, canary_id: str, sequence: int, epoch_id: str) -> None:
    with closing(store.connect(database)) as connection:
        with connection:
            connection.execute(
                "INSERT INTO canary_epochs(canary_id, sequence, epoch_id, status) "
                "VALUES(?, ?, ?, 'building')", (canary_id, sequence, epoch_id),
            )


def finish_canary_epoch(
    database: Path, canary_id: str, sequence: int, build_id: str, delivery: str
) -> None:
    with closing(store.connect(database)) as connection:
        with connection:
            connection.execute(
                "UPDATE canary_epochs SET build_id=?, delivery_commit=?, status='completed' "
                "WHERE canary_id=? AND sequence=? AND status='building'",
                (build_id, delivery, canary_id, sequence),
            )
            connection.execute(
                "UPDATE canary_runs SET current_base=?, completed_epochs=?, updated_at=? "
                "WHERE id=? AND status='running'",
                (delivery, sequence, store.now(), canary_id),
            )


def finish_canary(database: Path, canary_id: str, report_path: Path, report: dict) -> None:
    with closing(store.connect(database)) as connection:
        with connection:
            connection.execute("BEGIN IMMEDIATE")
            authority = connection.execute("SELECT lease_authority FROM queue_control WHERE singleton=1").fetchone()[0]
            if authority != canary_id:
                raise ValueError("canary no longer owns the queue")
            if report["status"] == "failed":
                # The canary owns the entire queue. Stop claims and revoke its
                # outstanding work before releasing authority. Mac heartbeats
                # then stop the child; late uploads cannot pass attempt fencing.
                connection.execute(
                    "UPDATE queue_control SET leasing_paused=1,reason=?,updated_at=? WHERE singleton=1",
                    (f"Canary {canary_id} stopped; retained boundaries can resume", store.now()),
                )
                connection.execute("UPDATE jobs SET lease_expires_at='2000-01-01T00:00:00+00:00' WHERE status='leased'")
                connection.execute("UPDATE jobs SET validation_lease_expires_at='2000-01-01T00:00:00+00:00' WHERE status='validating'")
                connection.execute("UPDATE validations SET lease_expires_at='2000-01-01T00:00:00+00:00' WHERE status='leased'")
                connection.execute("UPDATE refresh_requests SET lease_expires_at='2000-01-01T00:00:00+00:00' WHERE status='leased'")
                reclaimed = store.reclaim_expired_leases(connection)
                for attempt in connection.execute(
                    "SELECT id FROM attempts WHERE stage IN (?, ?, ?, ?, ?)", tuple(sorted(store.LIVE_ATTEMPT_STATES))
                ).fetchall():
                    store.fail_attempt_if_live(connection, attempt["id"], f"Canary {canary_id} stopped")
                store.record_event(connection, "canary", canary_id, "canary-leases-revoked", reclaimed)
            digest = store.register_artifact(connection, report_path, "application/json")
            if report["status"] == "failed":
                connection.execute(
                    "UPDATE canary_epochs SET status='failed' "
                    "WHERE canary_id=? AND status='building'",
                    (canary_id,),
                )
            changed = connection.execute(
                "UPDATE canary_runs SET status=?, current_base=?, completed_epochs=?, "
                "report_digest=?, failure_reason=?, updated_at=?, finished_at=? "
                "WHERE id=? AND status='running'",
                (
                    report["status"], report["current_base"], report["completed_epochs"],
                    digest, report["reason"] or None, store.now(), store.now(), canary_id,
                ),
            ).rowcount
            if changed != 1:
                raise ValueError("canary state changed before completion")
            store.record_event(
                connection, "canary", canary_id, "canary-finished",
                {"status": report["status"], "report_digest": digest},
            )
            store.release_lease_authority(connection, canary_id)


def queue_summary(database: Path) -> dict:
    with closing(store.connect(database)) as connection:
        return {
            "jobs": [dict(row) for row in connection.execute(
                "SELECT status, COUNT(*) AS count FROM jobs GROUP BY status ORDER BY status"
            ).fetchall()],
            "sets": [dict(row) for row in connection.execute(
                "SELECT set_code, total_cards, implemented_cards FROM set_inventory ORDER BY set_code"
            ).fetchall()],
            "refreshes": [dict(row) for row in connection.execute(
                "SELECT status, COUNT(*) AS count FROM refresh_requests GROUP BY status ORDER BY status"
            ).fetchall()],
        }


def manual_interventions(database: Path, canary_id: str) -> list[dict]:
    with closing(store.connect(database)) as connection:
        run = connection.execute(
            "SELECT started_at FROM canary_runs WHERE id=?", (canary_id,)
        ).fetchone()
        if run is None:
            raise ValueError("unknown canary")
        rows = connection.execute(
            "SELECT remote_request_id, action, target_type, target_id, actor, "
            "remote_created_at, imported_at, applied_at FROM remote_operator_requests "
            "WHERE status='applied' AND applied_at>=? ORDER BY applied_at, remote_request_id",
            (run["started_at"],),
        ).fetchall()
        return [
            {
                **dict(row),
                "request_latency_seconds": round(
                    seconds(row["remote_created_at"], row["applied_at"]), 3
                ),
            }
            for row in rows
        ]


def performance_metrics(
    database: Path,
    canary_id: str,
    state_dir: Path,
    report: dict,
    build_reports: list[dict],
    replay_reports: list[dict],
    workers: int,
    validators: int,
) -> dict:
    with closing(store.connect(database)) as connection:
        run = connection.execute(
            "SELECT started_at FROM canary_runs WHERE id=?", (canary_id,)
        ).fetchone()
        attempts = connection.execute(
            "SELECT id, job_id, kind, started_at, finished_at FROM attempts "
            "WHERE started_at>=?",
            (run["started_at"],),
        ).fetchall()
        validations = connection.execute(
            "SELECT created_at, finished_at FROM validations WHERE created_at>=?",
            (run["started_at"],),
        ).fetchall()
        waits = [
            seconds(row["created_at"], row["started_at"])
            for row in connection.execute(
                "SELECT j.created_at, MIN(a.started_at) AS started_at FROM jobs j "
                "JOIN attempts a ON a.job_id=j.id WHERE a.started_at>=? GROUP BY j.id",
                (run["started_at"],),
            ).fetchall()
            if row["started_at"] is not None
        ]
        refresh_count = int(connection.execute(
            "SELECT COUNT(*) FROM refresh_requests WHERE created_at>=?", (run["started_at"],)
        ).fetchone()[0])
        selected_count = int(connection.execute(
            "SELECT COUNT(*) FROM canary_epochs ce JOIN epoch_candidates ec "
            "ON ec.epoch_id=ce.epoch_id WHERE ce.canary_id=? AND ec.disposition='selected'",
            (canary_id,),
        ).fetchone()[0])
        card_counts = connection.execute(
            "SELECT COALESCE(SUM(json_array_length(j.job_json, '$.cards')), 0) "
            "AS delivered_cards, COALESCE(SUM(CASE WHEN origin.created_at>=? "
            "THEN json_array_length(j.job_json, '$.cards') ELSE 0 END), 0) "
            "AS fresh_cards "
            "FROM canary_epochs ce JOIN epoch_candidates ec ON ec.epoch_id=ce.epoch_id "
            "JOIN candidates c ON c.id=ec.candidate_id JOIN jobs j ON j.id=c.job_id "
            "JOIN candidate_lifecycle l ON l.candidate_id=c.id "
            "JOIN candidates origin ON origin.id=l.origin_candidate_id "
            "WHERE ce.canary_id=? AND ec.disposition='selected'",
            (run["started_at"], canary_id),
        ).fetchone()
        card_count = int(card_counts["delivered_cards"])
        fresh_card_count = int(card_counts["fresh_cards"])
    elapsed = max(seconds(run["started_at"], store.now()), 0.001)
    model_seconds = sum(
        seconds(row["started_at"], row["finished_at"] or store.now()) for row in attempts
    )
    validation_seconds = sum(
        seconds(row["created_at"], row["finished_at"] or store.now()) for row in validations
    )
    token_usage = goal_token_usage(state_dir, attempts)
    instructions = sum(
        int(stage.get("time_instructions_retired", 0))
        for build_report in build_reports
        for stage in build_report["stages"]
    )
    return {
        "throughput_scope": "queue-start-to-green-delivery-v1",
        "elapsed_seconds": round(elapsed, 3),
        "cards": card_count,
        "fresh_cards": fresh_card_count,
        "preexisting_cards": card_count - fresh_card_count,
        "cards_per_hour": round(fresh_card_count * 3600 / elapsed, 3),
        "delivered_cards_per_hour": round(card_count * 3600 / elapsed, 3),
        "candidate_count": selected_count,
        "refresh_count": refresh_count,
        "refresh_rate": round(refresh_count / max(selected_count, 1), 4),
        "model_slot_utilization": round(model_seconds / (elapsed * workers), 4),
        "validator_utilization": round(validation_seconds / (elapsed * validators), 4),
        "queue_wait_p50_seconds": round(percentile(waits, 0.50), 3),
        "queue_wait_p95_seconds": round(percentile(waits, 0.95), 3),
        "model_tokens_observed": token_usage["total"],
        "model_token_files": token_usage["files"],
        "superseded_model_tokens_observed": token_usage["superseded"],
        "git_replay_count": sum(
            value["disposition"] == "replayed" for value in replay_reports
        ),
        "git_replay_seconds": round(
            sum(
                value["elapsed_seconds"]
                for value in replay_reports
                if value["disposition"] == "replayed"
            ),
            3,
        ),
        "absorbed_candidate_count": sum(
            value["disposition"] == "absorbed" for value in replay_reports
        ),
        "deterministic_update_seconds": round(
            sum(value["elapsed_seconds"] for value in replay_reports), 3
        ),
        "gate_instructions_retired": instructions,
        "cache_size_bytes": cache_size_bytes(),
    }


def goal_token_usage(state_dir: Path, attempts) -> dict:
    total = 0
    superseded = 0
    files = 0
    for row in attempts:
        attempt_id = row["id"]
        job_id = row["job_id"]
        if row["kind"] == "candidate-refresh":
            refresh_id = attempt_id.rsplit("-a", 1)[0]
            path = (
                state_dir / "refreshes" / refresh_id / "attempts" / attempt_id / "goal.json"
            )
        else:
            path = state_dir / "attempts" / attempt_id / "jobs" / job_id / "goal.json"
        if not path.is_file():
            continue
        try:
            value = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, json.JSONDecodeError):
            continue
        tokens = extract_total_tokens(value)
        if tokens is None:
            continue
        files += 1
        total += tokens
        # Refresh and replay generations expose supersession in their retained
        # goal payload or candidate context. Count an explicit marker only; do
        # not guess cost from the job's eventual status.
        if row["kind"] == "candidate-refresh" or contains_truthy_key(
            value, {"superseded", "replayed_from", "refresh_id"}
        ):
            superseded += tokens
    return {"total": total, "superseded": superseded, "files": files}


def extract_total_tokens(value: object) -> int | None:
    if isinstance(value, dict):
        for key in ("total_tokens", "tokens_used", "token_usage"):
            item = value.get(key)
            if isinstance(item, int) and item >= 0:
                return item
        for item in value.values():
            found = extract_total_tokens(item)
            if found is not None:
                return found
    elif isinstance(value, list):
        for item in value:
            found = extract_total_tokens(item)
            if found is not None:
                return found
    return None


def contains_truthy_key(value: object, keys: set[str]) -> bool:
    if isinstance(value, dict):
        return any(key in keys and bool(item) for key, item in value.items()) or any(
            contains_truthy_key(item, keys) for item in value.values()
        )
    if isinstance(value, list):
        return any(contains_truthy_key(item, keys) for item in value)
    return False


def percentile(values: list[float], fraction: float) -> float:
    if not values:
        return 0.0
    ordered = sorted(values)
    index = min(len(ordered) - 1, max(0, int((len(ordered) - 1) * fraction + 0.5)))
    return ordered[index]


def seconds(start: str, end: str) -> float:
    return max(0.0, (datetime.fromisoformat(end) - datetime.fromisoformat(start)).total_seconds())


def cache_size_bytes() -> int:
    paths = {
        Path(value).resolve()
        for key in ("VIZIER_CARD_AGENT_EPOCH_TARGET_DIR", "CARGO_TARGET_DIR")
        if (value := os.environ.get(key))
    }
    total = 0
    for path in paths:
        if not path.is_dir():
            continue
        process = subprocess.run(
            ("du", "-sk", str(path)), text=True, stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL, check=False,
        )
        if process.returncode == 0:
            try:
                total += int(process.stdout.split()[0]) * 1024
            except (IndexError, ValueError):
                pass
    return total


def verified_card_count(database: Path, base: str) -> int:
    with closing(store.connect(database)) as connection:
        return int(connection.execute(
            "SELECT COALESCE(SUM(json_array_length(j.job_json, '$.cards')), 0) "
            "FROM candidates c JOIN jobs j ON j.id=c.job_id "
            "WHERE c.status='verified' AND c.base_commit=?", (base,),
        ).fetchone()[0])


def proposed_count(database: Path, base: str) -> int:
    with closing(store.connect(database)) as connection:
        return int(connection.execute(
            "SELECT COUNT(*) FROM jobs WHERE status='proposed' "
            "AND json_extract(job_json, '$.base_ref')=?", (base,),
        ).fetchone()[0])


def status_count(database: Path, status: str, *, implementation_only: bool = False) -> int:
    with closing(store.connect(database)) as connection:
        suffix = " AND kind!='investigation'" if implementation_only else ""
        return int(connection.execute(
            f"SELECT COUNT(*) FROM jobs WHERE status=?{suffix}", (status,)
        ).fetchone()[0])


def refresh_work_count(database: Path, epoch_id: str) -> int:
    with closing(store.connect(database)) as connection:
        return int(connection.execute(
            "SELECT COUNT(*) FROM refresh_requests r JOIN jobs j ON j.id=r.job_id "
            "WHERE r.epoch_id=? AND (r.status='pending' OR "
            "(r.status='failed' AND j.status='verified-candidate'))",
            (epoch_id,),
        ).fetchone()[0])


def next_epoch(connection) -> int:
    return int(connection.execute("SELECT COALESCE(MAX(epoch_number), 0) + 1 FROM epochs").fetchone()[0])


def require_tools(repo: Path, runner=None) -> None:
    command = (str(repo / "scripts" / "check-tools.sh"), "all")
    try:
        if runner is None:
            bounded_run(command, cwd=repo, env=build_environment(), timeout=120, check=True)
            from card_agent_sandbox import require_sandbox
            require_sandbox(repo)
        else:
            runner(command, repo)
    except (OSError, subprocess.CalledProcessError) as error:
        raise OperationalFailure("toolchain", command, str(error)) from error


def run_checked(command: tuple[str, ...], cwd: Path) -> None:
    subprocess.run(command, cwd=cwd, check=True)


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, json.JSONDecodeError, sqlite3.Error, subprocess.CalledProcessError) as error:
        print(f"card-agent canary failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
