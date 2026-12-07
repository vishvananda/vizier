#!/usr/bin/env python3
"""Freeze, complete, classify, and replay card integration epochs."""

from __future__ import annotations

import argparse
from contextlib import closing, nullcontext
from datetime import datetime, timezone
import hashlib
import json
import os
from pathlib import Path
import re
import sqlite3
import subprocess
import sys
import tempfile
import time

import card_evidence
from card_agent_process import git
import card_agent_store as store
from card_agent_snapshots import materialize as materialize_snapshots
from card_agent_waves import requeue_wave
from card_agent_paths import ROOT


TERMINAL_DISPOSITIONS = frozenset(
    {"absorbed", "semantic-stale", "source-stale", "conflict-review", "expired"}
)


def main() -> int:
    parser = argument_parser()
    arguments = parser.parse_args()
    if arguments.command == "freeze":
        workflows = parse_assignments(arguments.workflow, "workflow version")
        result = freeze_epoch(
            arguments.database,
            arguments.base_commit,
            workflows,
            arguments.output,
            candidate_ids=arguments.candidate,
            max_cards=arguments.max_cards,
            lane_id=arguments.lane_id, generation=arguments.generation, authority=arguments.authority,
        )
    elif arguments.command == "complete":
        result = complete_epoch(
            arguments.database,
            arguments.epoch_id,
            arguments.delivery_commit,
            arguments.repo,
        )
    elif arguments.command == "classify":
        result = classify_waiting(
            arguments.database,
            arguments.epoch_id,
            arguments.new_base,
            arguments.repo,
            arguments.output,
        )
    elif arguments.command == "replay":
        result = replay_candidate(
            arguments.database,
            arguments.epoch_id,
            arguments.candidate_id,
            arguments.new_base,
            arguments.repo,
            arguments.bundle,
        )
    elif arguments.command == "absorb":
        result = absorb_candidate(
            arguments.database,
            arguments.epoch_id,
            arguments.candidate_id,
            arguments.new_base,
            arguments.repo,
            arguments.report,
        )
    else:
        result = epoch_status(arguments.database, arguments.epoch_id)
    print(store.pretty_json(result), end="")
    return 0


def argument_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)
    freeze = subparsers.add_parser("freeze", help="freeze one bounded epoch intake")
    freeze.add_argument("database", type=Path)
    freeze.add_argument("--base-commit", required=True)
    freeze.add_argument("--workflow", action="append", required=True)
    freeze.add_argument("--candidate", action="append", default=[])
    freeze.add_argument("--max-cards", type=int, default=16)
    freeze.add_argument("--output", required=True, type=Path)
    freeze.add_argument("--lane-id")
    freeze.add_argument("--generation", type=int)
    freeze.add_argument("--authority")
    complete = subparsers.add_parser(
        "complete", help="record one gated delivery and capability revisions"
    )
    complete.add_argument("database", type=Path)
    complete.add_argument("epoch_id")
    complete.add_argument("--delivery-commit", required=True)
    complete.add_argument("--repo", type=Path, default=ROOT)
    classify = subparsers.add_parser(
        "classify", help="classify waiting candidates against a new green base"
    )
    classify.add_argument("database", type=Path)
    classify.add_argument("epoch_id")
    classify.add_argument("--new-base", required=True)
    classify.add_argument("--repo", type=Path, default=ROOT)
    classify.add_argument("--output", required=True, type=Path)
    replay = subparsers.add_parser(
        "replay", help="replay one classified candidate without a model call"
    )
    replay.add_argument("database", type=Path)
    replay.add_argument("epoch_id")
    replay.add_argument("candidate_id")
    replay.add_argument("--new-base", required=True)
    replay.add_argument("--repo", type=Path, default=ROOT)
    replay.add_argument("--bundle", required=True, type=Path)
    absorb = subparsers.add_parser(
        "absorb", help="verify and retire one candidate already present in the new base"
    )
    absorb.add_argument("database", type=Path)
    absorb.add_argument("epoch_id")
    absorb.add_argument("candidate_id")
    absorb.add_argument("--new-base", required=True)
    absorb.add_argument("--repo", type=Path, default=ROOT)
    absorb.add_argument("--report", required=True, type=Path)
    status = subparsers.add_parser("status", help="show one epoch and its intake")
    status.add_argument("database", type=Path)
    status.add_argument("epoch_id")
    return parser


def freeze_epoch(
    database: Path,
    base_commit: str,
    workflow_versions: dict[str, str],
    output: Path,
    *,
    candidate_ids: list[str],
    max_cards: int,
    lane_id=None,
    generation=None,
    authority=None,
) -> dict:
    validate_commit(base_commit)
    if not workflow_versions:
        raise ValueError("epoch requires pinned workflow versions")
    if not 1 <= max_cards <= 32:
        raise ValueError("epoch card limit must be from 1 through 32")
    output = output.resolve()
    if output.exists():
        raise ValueError(f"epoch output already exists: {output}")
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        connection.execute("BEGIN IMMEDIATE")
        lane_scope = None
        if lane_id is not None:
            import card_agent_lanes as lanes
            lane_scope = lanes.require_lane(connection, lane_id, generation, authority, base_commit=base_commit)
            if not candidate_ids or lane_scope["active_epoch_id"] is not None:
                raise ValueError("lane freeze requires exact candidates and no active cohort")
            from card_agent_workset_batch import cohort_pending, CohortPending
            if cohort_pending(connection, lane_id, generation):
                raise CohortPending("lane cohort still has retained work or intake to drain")
        elif generation is not None:
            raise ValueError("epoch generation requires a lane")
        epoch_number = connection.execute(
            "SELECT COALESCE(MAX(epoch_number), 0) + 1 FROM epochs"
        ).fetchone()[0]
        candidates = select_epoch_candidates(
            connection, candidate_ids, base_commit, epoch_number, lane_scope=lane_scope
        )
        card_count = sum(len(value["job"]["cards"]) for value in candidates)
        if card_count > max_cards:
            raise ValueError(
                f"epoch dependency closure contains {card_count} cards; limit is {max_cards}"
            )
        sources = {
            row["set_code"]: row["digest"]
            for row in connection.execute(
                "SELECT i.set_code, s.digest FROM set_inventory i "
                "JOIN sources s ON s.id=i.source_id ORDER BY i.set_code"
            ).fetchall()
        }
        if lane_scope is not None:
            sources = lane_scope["source_digests"]
        epoch_id = f"epoch-{epoch_number:04d}"
        cutoff = store.now()
        manifest = {
            "contract": "card-edit-epoch-v1",
            "schema_version": 1,
            "epoch_id": epoch_id,
            "epoch_number": epoch_number,
            "status": "frozen",
            "base_commit": base_commit,
            "cutoff_at": cutoff,
            "source_digests": sources,
            "workflow_versions": workflow_versions,
            "card_count": card_count,
            "candidates": [epoch_candidate_value(value) for value in candidates],
        }
        with connection:
            stamp = store.now()
            connection.execute(
                "INSERT INTO epochs(id, epoch_number, status, base_commit, "
                "source_digests_json, cutoff_at, workflow_versions_json, created_at, "
                "updated_at) VALUES(?, ?, 'frozen', ?, ?, ?, ?, ?, ?)",
                (
                    epoch_id,
                    epoch_number,
                    base_commit,
                    store.canonical_json(sources),
                    cutoff,
                    store.canonical_json(workflow_versions),
                    stamp,
                    stamp,
                ),
            )
            for position, value in enumerate(candidates):
                connection.execute(
                    "INSERT INTO epoch_candidates(epoch_id, candidate_id, position, "
                    "disposition) VALUES(?, ?, ?, 'selected')",
                    (epoch_id, value["candidate"]["id"], position),
                )
            store.record_event(
                connection,
                "epoch",
                epoch_id,
                "epoch-frozen",
                {
                    "base_commit": base_commit,
                    "candidate_ids": [value["candidate"]["id"] for value in candidates],
                },
            )
            if lane_scope is not None:
                lanes.attach_epoch(connection, lane_id, generation, epoch_id, authority)
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(store.pretty_json(manifest), encoding="utf-8")
    return manifest


def select_epoch_candidates(
    connection: sqlite3.Connection,
    requested: list[str],
    base_commit: str,
    epoch_number: int,
    *, lane_scope=None,
) -> list[dict]:
    if len(requested) != len(set(requested)):
        raise ValueError("epoch candidate list contains duplicates")
    if requested:
        selected = set(requested)
    else:
        selected = {
            row["id"]
            for row in connection.execute(
                "SELECT id FROM candidates WHERE status='verified' AND base_commit=? "
                "ORDER BY created_at, id",
                (base_commit,),
            ).fetchall()
        }
    if not selected:
        raise ValueError("no verified candidates are ready for the epoch")
    changed = True
    while changed:
        changed = False
        for candidate_id in list(selected):
            value = candidate_context(connection, candidate_id)
            candidate_number = lane_candidate_number(connection, value, epoch_number, lane_scope)
            require_epoch_candidate(value, base_commit, candidate_number)
            for dependency in value["job"]["dependencies"]:
                dependency_job = connection.execute(
                    "SELECT kind,status FROM jobs WHERE id=?", (dependency,)
                ).fetchone()
                if dependency_job is None or dependency_job["kind"] == "investigation":
                    continue
                if lane_scope is not None and dependency_job["status"] == "promoted":
                    continue  # require_dependencies checked publication in this pin.
                dependency_candidate = connection.execute(
                    "SELECT id FROM candidates WHERE job_id=? AND status='verified' "
                    "AND base_commit=? ORDER BY generation DESC LIMIT 1",
                    (dependency, base_commit),
                ).fetchone()
                if dependency_candidate is None:
                    raise ValueError(
                        f"candidate dependency is not verified at the epoch base: {dependency}"
                    )
                if dependency_candidate["id"] not in selected:
                    selected.add(dependency_candidate["id"])
                    changed = True
    contexts = [candidate_context(connection, value) for value in selected]
    for value in contexts:
        candidate_number = lane_candidate_number(connection, value, epoch_number, lane_scope)
        require_epoch_candidate(value, base_commit, candidate_number)
    return topological_candidates(contexts)


def lane_candidate_number(db, value, epoch_number, scope):
    import card_agent_lanes as lanes
    job = value["job"]
    member = lanes.job_membership(db, job["job_id"])
    if scope is None:
        if member:
            raise ValueError("lane candidate requires an explicit epoch scope")
        return epoch_number
    lanes.require_job_lane(db, job["job_id"], scope["id"], scope["generation"], scope["authority"])
    if member["role"] != "work" or job["base_ref"] != scope["base_commit"]:
        raise ValueError("epoch candidate is outside its lane work baseline")
    lanes.require_dependencies(db, scope["id"], scope["generation"], job)
    from card_agent_worksets import require_source_pins
    require_source_pins(db, job["job_id"], scope["id"], scope["generation"])
    for key, _ in store.job_requirement_rows(job):
        owner = db.execute("SELECT job_id FROM claims WHERE claim_key=?", (key,)).fetchone()
        if not owner or owner[0] != job["job_id"]:
            raise ValueError("epoch candidate no longer holds its global claims")
    age = db.execute("SELECT COUNT(*) FROM lane_epochs m JOIN epochs e ON e.id=m.epoch_id "
                     "WHERE m.lane_id=? AND m.generation=? AND e.epoch_number>=? AND e.id<>COALESCE(?,'')",
                     (scope["id"], scope["generation"], value["lifecycle"]["created_epoch"],
                      scope["active_epoch_id"])).fetchone()[0]
    return value["lifecycle"]["created_epoch"] + age


def require_epoch_candidate(value: dict, base_commit: str, epoch_number: int) -> None:
    candidate = value["candidate"]
    lifecycle = value["lifecycle"]
    if candidate["status"] != "verified":
        raise ValueError(f"candidate is not verified: {candidate['id']}")
    if candidate["base_commit"] != base_commit:
        raise ValueError(f"candidate uses another base: {candidate['id']}")
    if lifecycle["expires_after_epoch"] < epoch_number:
        raise ValueError(f"candidate exceeded its two-epoch lifetime: {candidate['id']}")
    if lifecycle["refresh_generation"] > 2:
        raise ValueError(f"candidate exceeded its refresh generation limit: {candidate['id']}")


def topological_candidates(values: list[dict]) -> list[dict]:
    by_job = {value["job"]["job_id"]: value for value in values}
    remaining = set(by_job)
    ordered = []
    kind_order = {"typed-foundation": 0, "compiler-cluster": 1, "parsed-consumer": 2}
    while remaining:
        ready = [
            by_job[job_id]
            for job_id in remaining
            if not (set(by_job[job_id]["job"]["dependencies"]) & remaining)
        ]
        if not ready:
            raise ValueError("epoch candidate dependencies contain a cycle")
        ready.sort(
            key=lambda value: (
                kind_order.get(value["job"]["job_kind"], 9),
                value["job"]["job_id"],
            )
        )
        ordered.extend(ready)
        remaining.difference_update(value["job"]["job_id"] for value in ready)
    return ordered


def complete_epoch(
    database: Path, epoch_id: str, delivery_commit: str, repo: Path, *,
    _transaction=None, publication_receipt_digest=None,
) -> dict:
    validate_commit(delivery_commit)
    repo = repo.resolve()
    git(repo, *("cat-file", "-e", f"{delivery_commit}^{{commit}}"))
    with (closing(store.connect(database)) if _transaction is None else nullcontext(_transaction)) as connection:
        if _transaction is None:
            store.create_schema(connection)
            connection.execute("BEGIN IMMEDIATE")
        try:
            epoch = connection.execute(
                "SELECT * FROM epochs WHERE id=?", (epoch_id,)
            ).fetchone()
            import card_agent_lanes as lanes
            member = lanes.epoch_membership(connection, epoch_id)
            if member:
                from card_agent_publish import require_completed_receipt
                require_completed_receipt(connection, database, epoch_id, delivery_commit,
                                          publication_receipt_digest, repo)
                if epoch["status"] == "completed" and epoch["delivery_commit"] == delivery_commit:
                    return {"epoch_id": epoch_id, "delivery_commit": delivery_commit}
            if epoch is None or epoch["status"] != "frozen":
                raise ValueError("only a frozen epoch can be completed")
            contexts = verify_epoch_delivery(connection, epoch, delivery_commit, repo)
            changed_capabilities = []
            promoted_jobs = []
            for context in contexts:
                candidate = context["candidate"]
                changed_capabilities.extend(
                    revise_changed_capabilities(
                        connection, epoch_id, context, delivery_commit, repo
                    )
                )
                stamp = store.now()
                connection.execute(
                    "UPDATE candidates SET status='promoted', updated_at=? WHERE id=?",
                    (stamp, candidate["id"]),
                )
                connection.execute(
                    "UPDATE jobs SET status='promoted', updated_at=? "
                    "WHERE id=? AND status='verified-candidate'",
                    (stamp, candidate["job_id"]),
                )
                connection.execute("DELETE FROM claims WHERE job_id=?", (candidate["job_id"],))
                for card in context["job"]["cards"]:
                    connection.execute(
                        "UPDATE card_identities SET implementation_status='verified', "
                        "updated_at=? WHERE oracle_id=?",
                        (stamp, card["oracle_id"]),
                    )
                store.refresh_set_implementation_counts(
                    connection, [context["job"]["set_code"]]
                )
                promoted_jobs.append(candidate["job_id"])
            stamp = store.now()
            connection.execute(
                "UPDATE epochs SET status='completed', integration_head=?, "
                "delivery_commit=?, updated_at=? WHERE id=? AND status='frozen'",
                (delivery_commit, delivery_commit, stamp, epoch_id),
            )
            store.record_event(
                connection,
                "epoch",
                epoch_id,
                "epoch-completed",
                {
                    "delivery_commit": delivery_commit,
                    "promoted_jobs": promoted_jobs,
                    "changed_capabilities": sorted(set(changed_capabilities)),
                },
            )
            if _transaction is None:
                connection.commit()
        except Exception:
            if _transaction is None:
                connection.rollback()
            raise
    return {
        "epoch_id": epoch_id,
        "delivery_commit": delivery_commit,
        "promoted_jobs": promoted_jobs,
        "changed_capabilities": sorted(set(changed_capabilities)),
    }


def verify_epoch_delivery(connection, epoch, delivery_commit, repo):
    """Shared acceptance/completion proof, with no promotion side effects."""
    from card_agent_epoch_repair import pending
    if pending(connection, epoch["id"]):
        raise ValueError("epoch repair is not independently verified yet")
    if subprocess.run(("git", "merge-base", "--is-ancestor", epoch["base_commit"], delivery_commit),
                      cwd=repo, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL).returncode != 0:
        raise ValueError("epoch delivery does not descend from its frozen base")
    selected = connection.execute("SELECT c.id FROM epoch_candidates e JOIN candidates c ON c.id=e.candidate_id "
        "WHERE e.epoch_id=? AND e.disposition='selected' ORDER BY e.position", (epoch["id"],)).fetchall()
    contexts = [candidate_context(connection, row["id"]) for row in selected]
    import card_agent_foundation_evidence as foundation_evidence
    evidence = foundation_evidence.retained_cases(connection, epoch["id"], contexts)
    for context in contexts:
        candidate = context["candidate"]
        if candidate["status"] != "verified":
            raise ValueError(f"epoch candidate is no longer verified: {candidate['id']}")
        verify_candidate_in_delivery(context, delivery_commit, repo, evidence=evidence)
    return contexts


def verify_candidate_in_delivery(
    context: dict, delivery_commit: str, repo: Path, *, evidence: dict | None = None
) -> None:
    import card_agent_foundation_evidence as foundation_evidence
    candidate = context["candidate"]
    candidate_repo = repo
    temporary = None
    if git_object(repo, f"{candidate['commit_hash']}^{{commit}}") is None:
        bundle = Path(context["metadata"].get("bundle", ""))
        if not bundle.is_file() or store.sha256(bundle) != candidate["bundle_digest"]:
            raise ValueError(f"candidate bundle is missing or corrupt: {candidate['id']}")
        temporary = temporary_replay_repo(
            repo, delivery_commit, bundle, candidate["commit_hash"]
        )
        candidate_repo = temporary.__enter__()
    try:
        mismatches = []
        for path in context["paths"]:
            before = git_object(candidate_repo, f"{candidate['commit_hash']}:{path}")
            after = git_object(candidate_repo, f"{delivery_commit}:{path}")
            if before == after:
                continue
            if (before and after and evidence and foundation_evidence.permits_shard_change(
                    context, path, git(candidate_repo, *("show", before)),
                    git(candidate_repo, *("show", after)), evidence)):
                continue
            mismatches.append(path)
    finally:
        if temporary is not None:
            temporary.__exit__(None, None, None)
    if mismatches:
        raise ValueError(
            f"delivery differs from candidate {candidate['id']}: {mismatches[0]}"
        )


def revise_changed_capabilities(
    connection: sqlite3.Connection,
    epoch_id: str,
    context: dict,
    delivery_commit: str,
    repo: Path,
) -> list[str]:
    job = context["job"]
    changed_paths = [
        row["path"]
        for row in connection.execute(
            "SELECT path FROM candidate_paths WHERE candidate_id=? ORDER BY path",
            (context["candidate"]["id"],),
        ).fetchall()
        if shared_owner_path(row["path"])
    ]
    if not changed_paths:
        return []
    tests = sorted(value for values in job["evidence"].values() for value in values)
    changed = []
    for capability_id, claim_kind in store.job_requirement_rows(job):
        if claim_kind not in {"semantic", "source-domain", "serialization"}:
            continue
        current = connection.execute(
            "SELECT current_revision FROM capabilities WHERE id=?", (capability_id,)
        ).fetchone()
        prior = current["current_revision"] if current is not None else None
        digest = revision_digest(repo, delivery_commit, capability_id, changed_paths)
        existing = connection.execute(
            "SELECT revision FROM capability_revisions WHERE capability_id=? AND digest=?",
            (capability_id, digest),
        ).fetchone()
        if existing is None:
            revision = (prior or 0) + 1
            connection.execute(
                "INSERT INTO capability_revisions(capability_id, revision, digest, "
                "owner_json, tests_json, predecessor_revision, created_at) "
                "VALUES(?, ?, ?, ?, ?, ?, ?)",
                (
                    capability_id,
                    revision,
                    digest,
                    store.canonical_json(changed_paths),
                    store.canonical_json(tests),
                    prior,
                    store.now(),
                ),
            )
        else:
            revision = existing["revision"]
        if revision != prior:
            connection.execute(
                "UPDATE capabilities SET current_revision=?, updated_at=? WHERE id=?",
                (revision, store.now(), capability_id),
            )
            connection.execute(
                "INSERT OR REPLACE INTO epoch_capability_changes(epoch_id, capability_id, "
                "from_revision, to_revision) VALUES(?, ?, ?, ?)",
                (epoch_id, capability_id, prior, revision),
            )
            changed.append(capability_id)
    return changed


def classify_waiting(
    database: Path,
    epoch_id: str,
    new_base: str,
    repo: Path,
    output: Path,
) -> dict:
    validate_commit(new_base)
    output = output.resolve()
    if output.exists():
        raise ValueError(f"classification output already exists: {output}")
    repo = repo.resolve()
    git(repo, *("cat-file", "-e", f"{new_base}^{{commit}}"))
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        epoch = connection.execute(
            "SELECT * FROM epochs WHERE id=?", (epoch_id,)
        ).fetchone()
        if epoch is None or epoch["status"] != "completed":
            raise ValueError("candidate classification requires a completed epoch")
        selected = {
            row[0]
            for row in connection.execute(
                "SELECT candidate_id FROM epoch_candidates WHERE epoch_id=?",
                (epoch_id,),
            ).fetchall()
        }
        rows = connection.execute(
            "SELECT c.id FROM candidates c JOIN jobs j ON j.id=c.job_id "
            "WHERE j.status='verified-candidate' AND c.status IN ("
            "'verified', 'replayable', 'absorbed', 'semantic-stale', 'text-drift') "
            "ORDER BY c.created_at, c.id"
        ).fetchall()
        results = []
        for row in rows:
            if row["id"] in selected:
                continue
            context = candidate_context(connection, row["id"])
            if context["candidate"]["base_commit"] == new_base:
                # A caller can admit a fresh candidate after publication. It
                # already targets this tree and needs no replay generation.
                continue
            disposition, details = classify_candidate(
                connection, context, epoch["epoch_number"], new_base, repo
            )
            results.append(
                {
                    "candidate_id": row["id"],
                    "job_id": context["candidate"]["job_id"],
                    "disposition": disposition,
                    "details": details,
                }
            )
        with connection:
            position = connection.execute(
                "SELECT COALESCE(MAX(position), -1) + 1 FROM epoch_candidates "
                "WHERE epoch_id=?",
                (epoch_id,),
            ).fetchone()[0]
            for result in results:
                connection.execute(
                    "INSERT INTO epoch_candidates(epoch_id, candidate_id, position, "
                    "disposition, result_json) VALUES(?, ?, ?, ?, ?)",
                    (
                        epoch_id,
                        result["candidate_id"],
                        position,
                        result["disposition"],
                        store.canonical_json(result["details"]),
                    ),
                )
                connection.execute(
                    "UPDATE candidates SET status=?, updated_at=? WHERE id=?",
                    (result["disposition"], store.now(), result["candidate_id"]),
                )
                apply_classification_transition(
                    connection,
                    result["job_id"],
                    result["candidate_id"],
                    result["disposition"],
                    new_base,
                )
                position += 1
            store.record_event(
                connection,
                "epoch",
                epoch_id,
                "waiting-candidates-classified",
                {"new_base": new_base, "count": len(results)},
            )
    report = {
        "contract": "card-edit-staleness-report-v1",
        "schema_version": 1,
        "epoch_id": epoch_id,
        "new_base": new_base,
        "candidates": results,
    }
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(store.pretty_json(report), encoding="utf-8")
    return report


def apply_classification_transition(
    connection: sqlite3.Connection,
    job_id: str,
    candidate_id: str,
    disposition: str,
    new_base: str,
) -> None:
    if disposition in {"source-stale", "conflict-review"}:
        changed = connection.execute(
            "UPDATE jobs SET status='needs_review', failure_reason=?, updated_at=? "
            "WHERE id=? AND status='verified-candidate'",
            (disposition, store.now(), job_id),
        ).rowcount
        if changed != 1:
            raise ValueError("review candidate job changed during classification")
        store.record_event(
            connection,
            "job",
            job_id,
            "candidate-needs-review",
            {"candidate_id": candidate_id, "disposition": disposition},
        )
        return
    if disposition != "expired":
        return
    row = connection.execute(
        "SELECT job_json FROM jobs WHERE id=? AND status='verified-candidate'",
        (job_id,),
    ).fetchone()
    if row is None:
        raise ValueError("expired candidate job changed during classification")
    job = json.loads(row["job_json"])
    job["base_ref"] = new_base
    job.pop("base_commit", None)
    job.pop("allowed_paths", None)
    job.pop("executor_provenance", None)
    wave_id = requeue_wave(connection, job_id, new_base)
    changed = connection.execute(
        "UPDATE jobs SET wave_id=?, status='proposed', job_json=?, result_json=NULL, "
        "candidate_json=NULL, verification_json=NULL, failure_reason=NULL, "
        "worker=NULL, lease_expires_at=NULL, validation_worker=NULL, "
        "validation_lease_expires_at=NULL, updated_at=? "
        "WHERE id=? AND status='verified-candidate'",
        (wave_id, store.canonical_json(job), store.now(), job_id),
    ).rowcount
    if changed != 1:
        raise ValueError("expired candidate job changed during requeue")
    connection.execute("DELETE FROM claims WHERE job_id=?", (job_id,))
    connection.execute(
        "UPDATE job_planning SET selected_epoch=NULL, available_at=?, score_json=NULL "
        "WHERE job_id=?",
        (store.now(), job_id),
    )
    store.record_event(
        connection,
        "job",
        job_id,
        "expired-candidate-requeued",
        {"candidate_id": candidate_id, "base_commit": new_base},
    )


def classify_candidate(
    connection: sqlite3.Connection,
    context: dict,
    epoch_number: int,
    new_base: str,
    repo: Path,
) -> tuple[str, dict]:
    candidate = context["candidate"]
    lifecycle = context["lifecycle"]
    if lifecycle["expires_after_epoch"] < epoch_number + 1:
        return "expired", {"expires_after_epoch": lifecycle["expires_after_epoch"]}
    source_changes = stale_sources(connection, candidate["id"], context["job"]["set_code"])
    if source_changes:
        return "source-stale", {"sources": source_changes}
    capability_changes = stale_capabilities(connection, candidate["id"])
    if capability_changes:
        return "semantic-stale", {"capabilities": capability_changes}
    return inspect_candidate_replay(context, new_base, repo)


def stale_sources(
    connection: sqlite3.Connection, candidate_id: str, set_code: str
) -> list[dict]:
    current = connection.execute(
        "SELECT s.id, s.digest FROM set_inventory i JOIN sources s ON s.id=i.source_id "
        "WHERE i.set_code=?",
        (set_code,),
    ).fetchone()
    if current is None:
        return []
    return [
        {
            "recorded": row["source_digest"],
            "current": current["digest"],
        }
        for row in connection.execute(
            "SELECT source_digest FROM candidate_sources WHERE candidate_id=?",
            (candidate_id,),
        ).fetchall()
        if row["source_digest"] != current["digest"]
    ]


def stale_capabilities(
    connection: sqlite3.Connection, candidate_id: str
) -> list[dict]:
    return [
        {
            "capability_id": row["capability_id"],
            "recorded_revision": row["revision"],
            "current_revision": row["current_revision"],
        }
        for row in connection.execute(
            "SELECT d.capability_id, d.revision, c.current_revision "
            "FROM candidate_dependencies d JOIN capabilities c ON c.id=d.capability_id "
            "WHERE d.candidate_id=? ORDER BY d.capability_id",
            (candidate_id,),
        ).fetchall()
        if row["revision"] != row["current_revision"]
    ]


def inspect_candidate_replay(
    context: dict, new_base: str, repo: Path
) -> tuple[str, dict]:
    candidate = context["candidate"]
    metadata = context["metadata"]
    bundle = Path(metadata.get("bundle", ""))
    if not bundle.is_file() or store.sha256(bundle) != candidate["bundle_digest"]:
        return "conflict-review", {"reason": "candidate bundle is missing or corrupt"}
    changed_paths = context["paths"]
    try:
        with temporary_replay_repo(repo, new_base, bundle, candidate["commit_hash"]) as replay:
            absorbed = all(
                git_object(replay, f"{candidate['commit_hash']}:{path}")
                == git_object(replay, f"{new_base}:{path}")
                for path in changed_paths
            )
            if changed_paths and absorbed:
                return "absorbed", {"changed_paths": changed_paths}
            process = cherry_pick_with_aggregate_evidence(
                replay, context, new_base, no_commit=True
            )
            if process.returncode == 0:
                replayed_paths = lines(git(replay, *("diff", "HEAD", "--name-only")))
                return "replayable", {"changed_paths": replayed_paths}
            conflicts = lines(git_allow_failure(("diff", "--name-only", "--diff-filter=U"), replay))
    except (OSError, subprocess.CalledProcessError, ValueError) as error:
        return "conflict-review", {"reason": str(error)[:500]}
    if conflicts and all(text_drift_path(path) for path in conflicts):
        return "text-drift", {"conflicts": conflicts}
    return "conflict-review", {"conflicts": conflicts}


def replay_candidate(
    database: Path,
    epoch_id: str,
    candidate_id: str,
    new_base: str,
    repo: Path,
    output_bundle: Path,
) -> dict:
    started = time.monotonic()
    validate_commit(new_base)
    output_bundle = output_bundle.resolve()
    if output_bundle.exists():
        raise ValueError(f"replay bundle already exists: {output_bundle}")
    repo = repo.resolve()
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        epoch_entry = connection.execute(
            "SELECT e.disposition, e.replay_count, p.epoch_number "
            "FROM epoch_candidates e JOIN epochs p ON p.id=e.epoch_id "
            "WHERE e.epoch_id=? AND e.candidate_id=?",
            (epoch_id, candidate_id),
        ).fetchone()
        if (
            epoch_entry is None
            or epoch_entry["disposition"] != "replayable"
            or epoch_entry["replay_count"] != 0
        ):
            raise ValueError("candidate lacks one unused replayable disposition")
        context = candidate_context(connection, candidate_id)
        if context["lifecycle"]["expires_after_epoch"] < epoch_entry["epoch_number"] + 1:
            raise ValueError("candidate expired before deterministic replay")
        bundle = Path(context["metadata"]["bundle"])
        if store.sha256(bundle) != context["candidate"]["bundle_digest"]:
            raise ValueError("candidate bundle is missing or corrupt")
        output_bundle.parent.mkdir(parents=True, exist_ok=True)
        with temporary_replay_repo(
            repo, new_base, bundle, context["candidate"]["commit_hash"]
        ) as replay:
            process = cherry_pick_with_aggregate_evidence(replay, context, new_base)
            if process.returncode != 0:
                raise ValueError("candidate stopped replaying cleanly")
            commit = git(replay, *("rev-parse", "HEAD"))
            tree = git(replay, *("rev-parse", "HEAD^{tree}"))
            changed_paths = lines(git(replay, *("diff", "--name-only", new_base, "HEAD")))
            if not changed_paths:
                disposition = "absorbed"
                result_candidate_id = None
            else:
                git(replay, *("bundle", "create", str(output_bundle), "HEAD", f"^{new_base}"))
                metadata = {
                    **context["metadata"],
                    "base_commit": new_base,
                    "commit": commit,
                    "tree": tree,
                    "bundle": str(output_bundle),
                    "bundle_sha256": store.sha256(output_bundle),
                    "changed_paths": changed_paths,
                    "verification": "deterministic-replay-pending",
                    "replayed_from": candidate_id,
                }
                connection.execute("BEGIN IMMEDIATE")
                try:
                    result_candidate_id = store.record_candidate(
                        connection,
                        context["candidate"]["job_id"],
                        None,
                        metadata,
                    )
                    lifecycle = context["lifecycle"]
                    connection.execute(
                        "UPDATE candidate_lifecycle SET origin_candidate_id=?, "
                        "created_epoch=?, expires_after_epoch=?, refresh_generation=? "
                        "WHERE candidate_id=?",
                        (
                            lifecycle["origin_candidate_id"],
                            lifecycle["created_epoch"],
                            lifecycle["expires_after_epoch"],
                            lifecycle["refresh_generation"],
                            result_candidate_id,
                        ),
                    )
                    connection.execute(
                        "UPDATE candidates SET status='superseded', superseded_by=?, "
                        "updated_at=? WHERE id=?",
                        (result_candidate_id, store.now(), candidate_id),
                    )
                    connection.execute(
                        "UPDATE jobs SET status='candidate-unverified', candidate_json=?, "
                        "verification_json=NULL, updated_at=? WHERE id=?",
                        (
                            store.canonical_json(metadata),
                            store.now(),
                            context["candidate"]["job_id"],
                        ),
                    )
                    disposition = "replayed"
                    elapsed_seconds = round(time.monotonic() - started, 3)
                    finish_replay_record(
                        connection,
                        epoch_id,
                        context,
                        result_candidate_id,
                        disposition,
                        {
                            "base_commit": new_base,
                            "changed_paths": changed_paths,
                            "elapsed_seconds": elapsed_seconds,
                        },
                    )
                    connection.commit()
                except Exception:
                    connection.rollback()
                    raise
                return {
                    "candidate_id": candidate_id,
                    "disposition": disposition,
                    "result_candidate_id": result_candidate_id,
                    "bundle": str(output_bundle),
                    "elapsed_seconds": elapsed_seconds,
                }
        connection.execute("BEGIN IMMEDIATE")
        try:
            connection.execute(
                "UPDATE candidates SET status='absorbed', updated_at=? WHERE id=?",
                (store.now(), candidate_id),
            )
            elapsed_seconds = round(time.monotonic() - started, 3)
            finish_replay_record(
                connection,
                epoch_id,
                context,
                None,
                disposition,
                {
                    "base_commit": new_base,
                    "changed_paths": [],
                    "elapsed_seconds": elapsed_seconds,
                },
            )
            connection.commit()
        except Exception:
            connection.rollback()
            raise
    return {
        "candidate_id": candidate_id,
        "disposition": disposition,
        "result_candidate_id": result_candidate_id,
        "elapsed_seconds": elapsed_seconds,
    }


def absorb_candidate(
    database: Path,
    epoch_id: str,
    candidate_id: str,
    new_base: str,
    repo: Path,
    report_path: Path,
    *,
    check_runner=None,
) -> dict:
    started = time.monotonic()
    validate_commit(new_base)
    repo = repo.resolve()
    report_path = report_path.resolve()
    if report_path.exists():
        raise ValueError(f"absorption report already exists: {report_path}")
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        entry = connection.execute(
            "SELECT e.disposition, e.replay_count, p.status AS epoch_status "
            "FROM epoch_candidates e JOIN epochs p ON p.id=e.epoch_id "
            "WHERE e.epoch_id=? AND e.candidate_id=?",
            (epoch_id, candidate_id),
        ).fetchone()
        if (
            entry is None
            or entry["epoch_status"] != "completed"
            or entry["disposition"] != "absorbed"
            or entry["replay_count"] != 0
        ):
            raise ValueError("candidate lacks one unused absorbed disposition")
        context = candidate_context(connection, candidate_id)
    resolved_job = {
        **context["job"],
        "base_ref": new_base,
        "base_commit": new_base,
        "allowed_paths": context["job"]["path_grant"]["exact"],
    }
    report_path.parent.mkdir(parents=True, exist_ok=True)
    job_path = report_path.with_name("job.json")
    log_path = report_path.with_name("check.log")
    job_path.write_text(store.pretty_json(resolved_job), encoding="utf-8")
    checker = run_absorption_check if check_runner is None else check_runner
    check_metrics = checker(repo, new_base, job_path, log_path)
    result = {
        "contract": "card-edit-absorption-report-v1",
        "schema_version": 1,
        "epoch_id": epoch_id,
        "candidate_id": candidate_id,
        "job_id": context["candidate"]["job_id"],
        "new_base": new_base,
        "disposition": "absorbed",
        "check": check_metrics,
        "elapsed_seconds": round(time.monotonic() - started, 3),
    }
    report_path.write_text(store.pretty_json(result), encoding="utf-8")
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        connection.execute("BEGIN IMMEDIATE")
        try:
            entry = connection.execute(
                "SELECT disposition, replay_count FROM epoch_candidates "
                "WHERE epoch_id=? AND candidate_id=?",
                (epoch_id, candidate_id),
            ).fetchone()
            if (
                entry is None
                or entry["disposition"] != "absorbed"
                or entry["replay_count"] != 0
            ):
                raise ValueError("candidate absorption changed during its evidence gate")
            stamp = store.now()
            changed = connection.execute(
                "UPDATE jobs SET status='absorbed', worker=NULL, lease_expires_at=NULL, "
                "validation_worker=NULL, validation_lease_expires_at=NULL, updated_at=? "
                "WHERE id=? AND status='verified-candidate'",
                (stamp, context["candidate"]["job_id"]),
            ).rowcount
            if changed != 1:
                raise ValueError("absorbed candidate job changed during its evidence gate")
            connection.execute(
                "DELETE FROM claims WHERE job_id=?",
                (context["candidate"]["job_id"],),
            )
            for card in context["job"]["cards"]:
                connection.execute(
                    "UPDATE card_identities SET implementation_status='verified', "
                    "updated_at=? WHERE oracle_id=?",
                    (stamp, card["oracle_id"]),
                )
            store.refresh_set_implementation_counts(
                connection, [context["job"]["set_code"]]
            )
            for path, media_type in (
                (job_path, "application/json"),
                (log_path, "text/plain"),
                (report_path, "application/json"),
            ):
                if path.is_file():
                    store.register_artifact(connection, path, media_type)
            finish_replay_record(
                connection,
                epoch_id,
                context,
                None,
                "absorbed",
                result,
            )
            store.record_event(
                connection,
                "candidate",
                candidate_id,
                "candidate-absorbed",
                {"epoch_id": epoch_id, "new_base": new_base},
            )
            connection.commit()
        except Exception:
            connection.rollback()
            raise
    return result


def run_absorption_check(
    repo: Path, new_base: str, job_path: Path, log_path: Path
) -> dict:
    started = time.monotonic()
    with tempfile.TemporaryDirectory() as directory:
        worktree = Path(directory) / "repo"
        git(repo.parent, *("clone", "--quiet", "--no-checkout", "--shared", str(repo), str(worktree)))
        git(worktree, *("checkout", "--quiet", "--detach", new_base))
        materialize_snapshots(repo, worktree, "candidate absorption")
        environment = os.environ.copy()
        environment.update(
            {
                "VIZIER_CARD_AGENT_EXECUTOR": "1",
                "VIZIER_CARD_AGENT_JOB": str(job_path),
            }
        )
        with log_path.open("w", encoding="utf-8") as log:
            process = subprocess.run(
                (sys.executable, str(ROOT / "scripts" / "card-agent-tools.py"), "check"),
                cwd=worktree,
                env=environment,
                text=True,
                stdout=log,
                stderr=subprocess.STDOUT,
            )
        if process.returncode != 0:
            raise subprocess.CalledProcessError(process.returncode, process.args)
        if git(worktree, *("status", "--short")):
            raise ValueError("absorbed candidate evidence changed the new base")
    return {"status": "passed", "elapsed_seconds": round(time.monotonic() - started, 3)}


def finish_replay_record(
    connection: sqlite3.Connection,
    epoch_id: str,
    context: dict,
    result_candidate_id: str | None,
    disposition: str,
    result: dict,
) -> None:
    candidate_id = context["candidate"]["id"]
    replay_id = f"{epoch_id}:{context['candidate']['job_id']}:deterministic"
    connection.execute(
        "INSERT INTO candidate_replays(id, epoch_id, job_id, candidate_id, "
        "result_candidate_id, kind, disposition, result_json, created_at) "
        "VALUES(?, ?, ?, ?, ?, 'deterministic', ?, ?, ?)",
        (
            replay_id,
            epoch_id,
            context["candidate"]["job_id"],
            candidate_id,
            result_candidate_id,
            disposition,
            store.canonical_json(result),
            store.now(),
        ),
    )
    changed = connection.execute(
        "UPDATE epoch_candidates SET disposition=?, replay_count=1, result_json=? "
        "WHERE epoch_id=? AND candidate_id=? AND replay_count=0",
        (disposition, store.canonical_json(result), epoch_id, candidate_id),
    ).rowcount
    if changed != 1:
        raise ValueError("deterministic replay allowance changed before completion")
    store.record_event(
        connection,
        "candidate",
        candidate_id,
        "candidate-replayed",
        {"epoch_id": epoch_id, "disposition": disposition},
    )


def candidate_context(connection: sqlite3.Connection, candidate_id: str) -> dict:
    candidate = connection.execute(
        "SELECT * FROM candidates WHERE id=?", (candidate_id,)
    ).fetchone()
    if candidate is None:
        raise ValueError(f"unknown candidate: {candidate_id}")
    job_row = connection.execute(
        "SELECT job_json FROM jobs WHERE id=?", (candidate["job_id"],)
    ).fetchone()
    lifecycle = connection.execute(
        "SELECT * FROM candidate_lifecycle WHERE candidate_id=?", (candidate_id,)
    ).fetchone()
    if lifecycle is None:
        raise ValueError(f"candidate has no lifecycle record: {candidate_id}")
    return {
        "candidate": dict(candidate),
        "metadata": json.loads(candidate["metadata_json"]),
        "job": json.loads(job_row["job_json"]),
        "lifecycle": dict(lifecycle),
        "paths": [
            row["path"]
            for row in connection.execute(
                "SELECT path FROM candidate_paths WHERE candidate_id=? ORDER BY path",
                (candidate_id,),
            ).fetchall()
        ],
    }


def epoch_candidate_value(value: dict) -> dict:
    return {
        "candidate_id": value["candidate"]["id"],
        "job_id": value["candidate"]["job_id"],
        "job_kind": value["job"]["job_kind"],
        "set_code": value["job"]["set_code"],
        "generation": value["candidate"]["generation"],
        "commit": value["candidate"]["commit_hash"],
        "tree": value["candidate"]["tree_hash"],
        "bundle_digest": value["candidate"]["bundle_digest"],
        "changed_paths": value["paths"],
    }


def epoch_status(database: Path, epoch_id: str) -> dict:
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        epoch = connection.execute("SELECT * FROM epochs WHERE id=?", (epoch_id,)).fetchone()
        if epoch is None:
            raise ValueError(f"unknown epoch: {epoch_id}")
        candidates = [
            dict(row)
            for row in connection.execute(
                "SELECT candidate_id, position, disposition, replay_count, refresh_count "
                "FROM epoch_candidates WHERE epoch_id=? ORDER BY position",
                (epoch_id,),
            ).fetchall()
        ]
        return {"epoch": dict(epoch), "candidates": candidates}


class temporary_replay_repo:
    def __init__(self, repo: Path, base: str, bundle: Path, commit: str):
        self.repo = repo
        self.base = base
        self.bundle = bundle
        self.commit = commit
        self.temporary: tempfile.TemporaryDirectory | None = None
        self.path: Path | None = None

    def __enter__(self) -> Path:
        self.temporary = tempfile.TemporaryDirectory()
        self.path = Path(self.temporary.name) / "repo"
        git(self.repo.parent, *("clone", "--quiet", "--no-checkout", "--shared", str(self.repo), str(self.path)))
        git(self.path, *("checkout", "--quiet", "--detach", self.base))
        git(self.path, *("fetch", "--quiet", str(self.bundle), self.commit))
        return self.path

    def __exit__(self, exc_type, exc_value, traceback) -> None:
        if self.temporary is not None:
            self.temporary.cleanup()


def cherry_pick(repo: Path, commit: str, *, no_commit: bool = False) -> subprocess.CompletedProcess:
    command = [
        "git",
        "-c",
        "user.name=Vizier Card Agent",
        "-c",
        "user.email=card-agent@vizier.invalid",
        "cherry-pick",
    ]
    if no_commit:
        command.append("--no-commit")
    command.append(commit)
    return subprocess.run(
        command,
        cwd=repo,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
    )


def aggregate_evidence_path(set_code: str) -> str:
    return (
        "fixtures/cardpacks/unlimited-playtest.evidence"
        if set_code == "2ED"
        else f"fixtures/cardpacks/sets/{set_code}-playtest.evidence"
    )


def aggregate_evidence_records(repo: Path, commit: str, path: str) -> dict[str, list[str]]:
    return card_evidence.parse_text(git(repo, "show", f"{commit}:{path}"), f"{commit}:{path}")


def aggregate_evidence_merge(
    repo: Path, context: dict, new_base: str
) -> tuple[str, bytes] | None:
    job = context.get("job")
    if not isinstance(job, dict):
        return None
    path = aggregate_evidence_path(job["set_code"])
    if path not in context["paths"]:
        return None
    candidate = context["candidate"]
    selected = card_evidence.meld_closure(job["set_code"], [card["oracle_id"] for card in job["cards"]], repo)
    parent = aggregate_evidence_records(repo, candidate["base_commit"], path)
    incoming = aggregate_evidence_records(repo, candidate["commit_hash"], path)
    current = aggregate_evidence_records(repo, new_base, path)
    combined = card_evidence.merge_selected(current, parent, incoming, selected)
    return path, card_evidence.assemble_bytes(combined)


def cherry_pick_with_aggregate_evidence(
    repo: Path, context: dict, new_base: str, *, no_commit: bool = False
) -> subprocess.CompletedProcess:
    """Resolve only the assigned Oracle rows when aggregate evidence overlaps."""
    merged = aggregate_evidence_merge(repo, context, new_base)
    commit = context["candidate"]["commit_hash"]
    process = cherry_pick(repo, commit, no_commit=no_commit)
    if process.returncode == 0 or merged is None:
        return process
    conflicts = lines(git_allow_failure(("diff", "--name-only", "--diff-filter=U"), repo))
    path, content = merged
    if conflicts != [path]:
        return process
    destination = repo / path
    destination.parent.mkdir(parents=True, exist_ok=True)
    destination.write_bytes(content)
    git(repo, "add", "--", path)
    if no_commit:
        return subprocess.CompletedProcess(process.args, 0, process.stdout, process.stderr)
    command = [
        "git", "-c", "user.name=Vizier Card Agent", "-c",
        "user.email=card-agent@vizier.invalid", "-c", "core.editor=true",
        "cherry-pick", "--continue",
    ]
    return subprocess.run(
        command, cwd=repo, text=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE
    )


def revision_digest(
    repo: Path, commit: str, capability_id: str, paths: list[str]
) -> str:
    blobs = [(path, git_object(repo, f"{commit}:{path}")) for path in paths]
    return hashlib.sha256(
        store.canonical_json(
            {"capability_id": capability_id, "blobs": blobs}
        ).encode()
    ).hexdigest()


def git_object(repo: Path, specification: str) -> str | None:
    process = subprocess.run(
        ("git", "rev-parse", specification),
        cwd=repo,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
    )
    return process.stdout.strip() if process.returncode == 0 else None


def shared_owner_path(path: str) -> bool:
    return not path.startswith(
        ("compliance/cases/sets/", "fixtures/card-support/", "fixtures/cardpacks/")
    )


def text_drift_path(path: str) -> bool:
    return path.startswith(
        ("compliance/cases/", "fixtures/card-support/", "fixtures/cardpacks/")
    ) or path.endswith((".mtg", ".check", ".json", ".evidence"))


def parse_assignments(values: list[str], label: str) -> dict[str, str]:
    result = {}
    for value in values:
        key, separator, item = value.partition("=")
        if not separator or not key or not item or key in result:
            raise ValueError(f"invalid {label}: {value}")
        result[key] = item
    return result


def validate_commit(value: str) -> None:
    if re.fullmatch(r"[0-9a-f]{40}", value) is None:
        raise ValueError("commit must be a 40-character lowercase hash")


def lines(value: str) -> list[str]:
    return [line for line in value.splitlines() if line]


def git_allow_failure(arguments: tuple[str, ...], cwd: Path) -> str:
    return subprocess.run(
        ("git", *arguments),
        cwd=cwd,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.DEVNULL,
    ).stdout.strip()


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, KeyError, json.JSONDecodeError, sqlite3.Error) as error:
        print(f"card-agent epoch failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
