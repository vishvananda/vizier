#!/usr/bin/env python3
"""Trusted SSH endpoint for local decision executors; SQLite stays on Ralph.

Each invocation accepts one JSON request on stdin. Use --help for operations.
Install in a reviewed, dedicated coordinator checkout, never an editor worktree.
"""

from __future__ import annotations

import argparse
import base64
from contextlib import closing
import importlib.util
import json
from pathlib import Path
import re
import subprocess
import sys
import uuid

import card_agent_store as store
import card_agent_draft as draft
from card_agent_review import (
    parse_job as parse_review,
    parse_result as parse_review_result,
    digest,
    POLICY,
)
from card_agent_contract import bounded_text
from card_agent_resources import ASTRA_SLOTS, MODEL_SLOTS
from card_agent_profiles import PROFILES, trusted_role_execution, trusted_runtime_execution
from card_agent_paths import ROOT
from card_agent_process import flock

spec = importlib.util.spec_from_file_location(
    "bridge_coordinator", ROOT / "scripts/card_agent_coordinator.py"
)
coordinator = importlib.util.module_from_spec(spec)
spec.loader.exec_module(coordinator)
LIMIT = 64 * 1024 * 1024


def identity(value):
    if (
        not isinstance(value, str)
        or re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]{0,95}", value) is None
    ):
        raise ValueError("invalid bridge identity")
    return value


def owned(db, request):
    return store.require_attempt_lease(
        db, identity(request["job_id"]), identity(request["worker"]), identity(request["attempt_id"])
    )


def dispatch(database: Path, artifacts: Path, request: dict):
    operation = request.get("operation")
    if operation == "preflight":
        if subprocess.check_output(
            ["git", "status", "--porcelain"], cwd=ROOT, text=True
        ).strip():
            raise ValueError("remote coordinator checkout must be clean")
        with closing(store.connect(database)) as db:
            version = db.execute(
                "SELECT MAX(version) FROM schema_migrations"
            ).fetchone()[0]
            if version != store.SCHEMA_VERSION:
                raise ValueError(
                    "coordinator schema needs the explicit launch migration first"
                )
        return {
            "contract": "card-agent-bridge-v1",
            "workflow_commit": subprocess.check_output(
                ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True
            ).strip(),
            "profiles": ["astra-review", "astra-supervise", "astra-implement", "astra-optimize"],
        }
    if operation == "enqueue-review":
        job = parse_review(request["job"])
        with closing(store.connect(database)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            import card_agent_lanes as lanes
            if job["job_id"].startswith("catalog-review-"):
                from card_agent_catalog_publication import require_enqueue
                require_enqueue(db, job)
            lane_id, generation = request.get("lane_id"), request.get("generation")
            if (lane_id is None) != (generation is None):
                raise ValueError("review requires both lane identity and generation")
            if lane_id is not None:
                lanes.require_lane(db, lane_id, generation, request.get("authority"))
            elif db.execute("SELECT 1 FROM lane_epochs WHERE ?='epoch-' || substr(epoch_id,1,70)",
                            (job["lineage_id"],)).fetchone():
                raise ValueError("bound epoch review requires explicit lane scope")
            if not db.execute(
                "SELECT id FROM waves WHERE id=?", (request["wave_id"],)
            ).fetchone():
                raise ValueError("review requires an existing integration wave")
            previous = [
                json.loads(row[0])
                for row in db.execute(
                    "SELECT job_json FROM jobs WHERE kind='semantic-review'"
                )
            ]
            if any(
                p["base_ref"] == job["base_ref"]
                and p["subject"] == job["subject"]
                and p["failure_fingerprint"] == job["failure_fingerprint"]
                for p in previous
            ):
                raise ValueError("duplicate owner/revision/failure review")
            prior_ids = sorted(
                p["job_id"] for p in previous if p["lineage_id"] == job["lineage_id"]
            )
            authorization = request.get("owner_authorization")
            continuations = ("metadata_correction_digest", "owner_evidence_digest", "performance_evidence_digest", "reconciliation_patch_digest", "integration_maintenance_digest")
            if sum(request.get(key) is not None for key in continuations) > 1:
                raise ValueError("review cannot combine continuation authorities")
            if request.get("integration_maintenance_digest") is not None:
                from card_agent_integration_maintenance import require_enqueue as require_maintenance_enqueue
                require_maintenance_enqueue(db, job, authorization, request["integration_maintenance_digest"],
                    {"authority": request.get("authority"), "lane_id": lane_id, "generation": generation})
            if request.get("reconciliation_patch_digest") is not None:
                from card_agent_reconciliation_patch import require_enqueue as require_patch_enqueue
                require_patch_enqueue(db, job, authorization, request["reconciliation_patch_digest"],
                    {"authority": request.get("authority"), "lane_id": lane_id, "generation": generation})
            if request.get("metadata_correction_digest") is not None:
                from card_agent_lane_correction import require_enqueue as require_correction_enqueue
                require_correction_enqueue(db, job, authorization, request["metadata_correction_digest"],
                    {"authority": request.get("authority"), "lane_id": lane_id, "generation": generation})
            if request.get("owner_evidence_digest") is not None:
                from card_agent_lane_owner_evidence import require_enqueue
                require_enqueue(db, job, authorization, request["owner_evidence_digest"],
                    {"authority": request.get("authority"), "lane_id": lane_id, "generation": generation})
            if request.get("performance_evidence_digest") is not None:
                from card_agent_epoch_performance import require_enqueue as require_performance_enqueue
                require_performance_enqueue(db, job, authorization, request["performance_evidence_digest"],
                    {"authority": request.get("authority"), "lane_id": lane_id, "generation": generation})
            supervised = False
            if authorization is None and len(prior_ids) >= 2:
                from card_agent_supervised_review import authorization as supervised_authorization
                authorization = supervised_authorization(db, job, prior_ids)
                supervised = authorization is not None
            if authorization is not None:
                if not isinstance(authorization, dict) or set(authorization) != {
                    "approved_by", "reason", "prior_review_ids"
                }:
                    raise ValueError("invalid owner review authorization")
                bounded_text(authorization["approved_by"], "approved_by", 200)
                bounded_text(authorization["reason"], "authorization reason", 2000)
                if not authorization["approved_by"].strip() or not authorization["reason"].strip():
                    raise ValueError("owner authorization requires a named approver and reason")
                if authorization["prior_review_ids"] != prior_ids:
                    raise ValueError("owner authorization must name the current lineage history")
            if len(prior_ids) >= 2 and authorization is None:
                raise ValueError(
                    "lineage review budget exhausted; integration owner must decide"
                )
            now = store.now()
            db.execute(
                "INSERT INTO jobs(id,wave_id,kind,route,priority,status,job_json,created_at,updated_at) VALUES(?,?,'semantic-review','D',5,'queued',?,?,?)",
                (
                    job["job_id"],
                    request["wave_id"],
                    store.canonical_json(job),
                    now,
                    now,
                ),
            )
            if lane_id is not None:
                lanes.bind_jobs(db, lane_id, generation, [job["job_id"]], request.get("authority"), role="review")
            store.record_event(
                db,
                "job",
                job["job_id"],
                "review-enqueued",
                {"lineage_id": job["lineage_id"]},
            )
            if authorization is not None:
                store.record_event(
                    db, "job", job["job_id"],
                    "review-supervisor-authorized" if supervised else "review-owner-authorized",
                    {"lineage_id": job["lineage_id"], "job_digest": digest(job),
                     **authorization},
                )
        return {"job_id": job["job_id"]}
    if operation == "claim":
        worker = identity(request["worker"])
        supported = {"astra-review", "astra-supervise", "astra-implement", "astra-optimize"}
        requested = request.get("profiles", sorted(supported))
        if (not isinstance(requested, list) or not requested or len(requested) != len(set(requested))
                or not set(requested) <= supported or any(name not in PROFILES for name in requested)):
            raise ValueError("claim requires a non-empty supported profile list")
        scope_proposal = request.get("scope_proposal")
        if scope_proposal is not None:
            identity(scope_proposal)
            if request.get("authority") is not None or request.get("follow_canary"):
                raise ValueError("scope maintenance cannot join a parent authority")
        # Local decision claims use this endpoint and lock; ordinary workers
        # only claim roles assigned to their own host.
        artifacts.mkdir(parents=True, exist_ok=True)
        with flock(artifacts / "astra-claim.lock"):
            with closing(store.connect(database)) as db, db:
                db.execute("BEGIN IMMEDIATE")
                authority = request.get("authority")
                if request.get("follow_canary"):
                    authority = db.execute(
                        "SELECT lease_authority FROM queue_control WHERE singleton=1"
                    ).fetchone()[0]
                    if (
                        authority is None
                        or not db.execute(
                            "SELECT id FROM canary_runs WHERE id=? AND status='running'",
                            (authority,),
                        ).fetchone()
                    ):
                        return None
                store.require_lease_authority(db, authority)
                if scope_proposal is None:
                    store.reclaim_expired_leases(db)
                active = db.execute(
                    "SELECT COUNT(*) FROM jobs WHERE status='leased' AND json_extract(job_json,'$.execution_profile') LIKE 'astra-%'"
                ).fetchone()[0]
                if (
                    db.execute(
                        "SELECT COUNT(*) FROM jobs WHERE status='leased'"
                    ).fetchone()[0]
                    >= MODEL_SLOTS
                ):
                    return None
            claim_profiles = ("astra-supervise",) if scope_proposal is not None else tuple(requested)
            if scope_proposal is not None and "astra-supervise" not in requested:
                raise ValueError("scope proposal requires the configured supervisor profile")
            for profile in claim_profiles:
                if profile.startswith("astra-") and active >= ASTRA_SLOTS:
                    continue
                scoped = {"job_ids": [scope_proposal], "scope_proposal": scope_proposal} if scope_proposal is not None else {}
                staged = None
                from card_agent_lanes import list_lanes
                with closing(store.connect(database)) as db:
                    lane_mode = bool(list_lanes(db, authority))
                if profile in {"astra-implement", "astra-optimize"} and not lane_mode:
                    from card_agent_prefill import claim_scope, repair_scope
                    from card_agent_staging import astra_claim
                    from card_agent_workset_claim import claim_scope as workset_scope
                    with closing(store.connect(database)) as db:
                        selection = claim_scope(db, authority)
                        if selection is not None:
                            staged = astra_claim(db, authority, profile)
                            workset = workset_scope(db, authority, profile)
                            repair = repair_scope(db)
                            selection = repair or selection
                            if not selection[0]:
                                if staged is None and workset is None:
                                    continue
                                scoped = None
                            else:
                                scoped = {"job_ids": selection[0]}
                            if repair is None and scoped is not None:
                                scoped["base_commit"] = selection[1]
                                config = json.loads(db.execute("SELECT config_json FROM canary_runs WHERE id=?", (authority,)).fetchone()[0])
                                scoped["job_digests"] = config["initial_prefill"]["jobs"]
                            # Reviewed repairs retain ordinary dependency rules;
                            # frozen siblings need not already be promoted.
                job = coordinator.claim_job(
                    database,
                    worker,
                    None,
                    3600,
                    execution_profile=profile,
                    authority=authority,
                    **scoped,
                ) if scoped is not None else None
                if job is None and staged is not None:
                    job = coordinator.claim_job(database, worker, None, 3600,
                                                execution_profile=profile, authority=authority, **staged)
                if job is None and profile in {"astra-implement", "astra-optimize"} and not lane_mode:
                    from card_agent_workset_claim import claim_scope as workset_scope
                    with closing(store.connect(database)) as db:
                        workset = workset_scope(db, authority, profile)
                    if workset:
                        job = coordinator.claim_job(database, worker, None, 3600,
                                                    execution_profile=profile, authority=authority, **workset)
                if job:
                    attempt_id = f"{job['job_id'][:50]}-{uuid.uuid4().hex}"
                    started = False
                    try:
                        store.start_attempt(
                            database,
                            job["job_id"],
                            worker,
                            attempt_id,
                            kind=job["job_kind"],
                            base_commit=job["base_ref"],
                        )
                        started = True
                        envelope = {
                            "job": job,
                            "attempt_id": attempt_id,
                            "authority": authority,
                        }
                        continuation = coordinator.retained_draft_continuation(
                            database, job["job_id"], worker, attempt_id
                        )
                        if continuation is not None:
                            envelope["draft_continuation"] = continuation
                        # Serialization is part of preparation, before any
                        # executor can receive this newly recorded lease.
                        json.dumps(envelope)
                        return envelope
                    except BaseException as error:
                        phase = "claim-prepare" if started else "attempt-start"
                        # An interruption can arrive after start_attempt commits
                        # but before its caller records a successful return.
                        with closing(store.connect(database)) as db:
                            recorded = db.execute("SELECT 1 FROM attempts WHERE id=? AND job_id=? AND worker=?",
                                                  (attempt_id, job["job_id"], worker)).fetchone() is not None
                        coordinator.fail_job(
                            database,
                            job["job_id"],
                            worker,
                            f"operational:{phase}: {type(error).__name__}: {error}"[:2000],
                            attempt_id=attempt_id if recorded else None,
                        )
                        raise
        return None
    with closing(store.connect(database)) as db:
        row = owned(db, request)
    job = json.loads(row["job_json"])
    directory = artifacts / identity(request["attempt_id"])
    if operation == "heartbeat":
        store.renew_lease(
            database,
            "job",
            job["job_id"],
            request["worker"],
            3600,
            authority=request.get("authority"),
            attempt_id=request["attempt_id"],
            attempt_state=request.get("state"),
        )
        return {"renewed": True}
    if operation == "put":
        name = request["name"]
        if name not in {
            "result.json",
            "candidate.json",
            "candidate.bundle",
            "review.json",
            "state.json",
            "executor.log",
            "agent.log",
            "draft-checkpoint.json",
        }:
            raise ValueError("unsupported artifact name")
        data = base64.b64decode(request["data"], validate=True)
        import hashlib

        if len(data) > LIMIT or hashlib.sha256(data).hexdigest() != request["sha256"]:
            raise ValueError("artifact size/digest mismatch")
        if name == "draft-checkpoint.json":
            if len(data) > draft.MAX_ARTIFACT_BYTES:
                raise ValueError("draft checkpoint exceeds transfer bound")
            draft.validate_checkpoint(json.loads(data), job, request["attempt_id"])
        with closing(store.connect(database)) as db, db:
            db.execute("BEGIN IMMEDIATE")
            owned(db, request)
            directory.mkdir(parents=True, exist_ok=True)
            target = directory / name
            if target.exists():
                if target.read_bytes() != data:
                    raise ValueError("immutable artifact already exists with different content")
            else:
                with target.open("xb") as output:
                    output.write(data)
            if name == "draft-checkpoint.json":
                store.register_artifact(db, target, draft.MEDIA_TYPE)
        return {"sha256": request["sha256"]}
    if operation == "finish":
        if job["job_kind"] in {"semantic-review", "supervisor"}:
            import card_agent_supervisor_contract as supervisor
            import card_agent_workset_contract as workset
            import card_agent_workset_batch_contract as batch
            import card_agent_foundation_intake_contract as foundation
            import card_agent_lane_retirement_contract as retirement
            import card_agent_reconciliation_patch as reconciliation
            import card_agent_integration_maintenance as maintenance
            intake = job.get("contract") in {workset.CONTRACT, batch.CONTRACT, foundation.CONTRACT,
                                             retirement.CONTRACT, reconciliation.CONTRACT, maintenance.CONTRACT}
            if intake:
                supervisor = (maintenance if job["contract"] == maintenance.CONTRACT else
                              reconciliation if job["contract"] == reconciliation.CONTRACT else
                              retirement if job["contract"] == retirement.CONTRACT else
                              foundation if job["contract"] == foundation.CONTRACT else
                              batch if job["contract"] == batch.CONTRACT else workset)
            planning = job["job_kind"] == "supervisor"
            receipt = json.loads((directory / "review.json").read_text())
            if (
                receipt.get("job_digest") != digest(job)
                or receipt.get("commit") != job["base_ref"]
                or receipt.get("policy") != (supervisor.POLICY if planning else POLICY)
            ):
                raise ValueError("review receipt does not match leased job")
            execution = receipt.get("execution", {})
            state_path = directory / "state.json"
            state = json.loads(state_path.read_text()) if state_path.is_file() else None
            if (not trusted_role_execution(job["execution_profile"], execution)
                    or not trusted_runtime_execution(job["execution_profile"], state)):
                raise ValueError("incorrect review lane or runtime binding")
            result = (supervisor.parse_result if planning else parse_review_result)(receipt["result"], job)
            accepted = (result["decision"] in {"approve", "admit", "park", "refused", "planned"} if intake else
                        result["decision"] in {"repair", "quarantine"}
                        if planning else result["decision"] == "approve")
            status = ("investigated" if planning else "reviewed") if accepted else "needs_review"
            with closing(store.connect(database)) as db, db:
                db.execute("BEGIN IMMEDIATE")
                owned(db, request)
                store.update_attempt_in_transaction(
                    db, request["attempt_id"],
                    "investigated" if status in {"reviewed", "investigated"} else "needs_review",
                    {**state, "wall_seconds": receipt["wall_seconds"]},
                )
                artifact_digest = store.register_artifact(
                    db, directory / "review.json", "application/json"
                )
                changed = db.execute(
                    "UPDATE jobs SET status=?,result_json=?,worker=NULL,lease_expires_at=NULL,updated_at=? WHERE id=? AND status='leased' AND worker=?",
                    (
                        status,
                        store.canonical_json(receipt),
                        store.now(),
                        job["job_id"],
                        request["worker"],
                    ),
                ).rowcount
                if changed != 1:
                    raise ValueError("review lease changed")
                store.record_event(
                    db,
                    "job",
                    job["job_id"],
                    "supervisor-finished" if planning else "semantic-review-finished",
                    {
                        "from": "leased",
                        "to": status,
                        "receipt_digest": digest(receipt),
                        "artifact_digest": artifact_digest,
                    },
                )
            return {"status": status}
        candidate_path = directory / "candidate.json"
        if candidate_path.exists():
            candidate = json.loads(candidate_path.read_text())
            candidate["bundle"] = str((directory / "candidate.bundle").resolve())
            # Transport address is not part of the immutable bundle digest.
            candidate_path = directory / "received-candidate.json"
            candidate_path.write_text(store.canonical_json(candidate))
        else:
            candidate_path = None
        state = json.loads((directory / "state.json").read_text())
        if state.get("draft_checkpoint"):
            checkpoint = directory / "draft-checkpoint.json"
            if store.sha256(checkpoint) != state["draft_checkpoint"]["sha256"]:
                raise ValueError("received draft differs from terminal checkpoint")
            state["draft_checkpoint"]["path"] = str(checkpoint.resolve())
        coordinator.finish_job(
            database,
            job["job_id"],
            request["worker"],
            directory / "result.json",
            candidate_path,
            request["attempt_id"],
            attempt_state=state,
        )
        return {"status": "received-for-independent-validation"}
    if operation == "fail":
        reason = str(request["reason"])[:2000]
        checkpoint = directory / "draft-checkpoint.json"
        if checkpoint.is_file():
            coordinator.retain_failed_draft(
                database, job["job_id"], request["worker"], request["attempt_id"], checkpoint
            )
        coordinator.fail_job(database, job["job_id"], request["worker"], reason, request["attempt_id"])
        return {"status": "failed"}
    raise ValueError("unknown bridge operation")


def main():
    parser = argparse.ArgumentParser(
        description=__doc__,
        epilog="JSON operations: preflight, enqueue-review (job,wave_id; optional owner_authorization with approved_by, reason, sorted prior_review_ids for one extra review), claim (worker), heartbeat, put, finish, fail. Lease operations require job_id, worker and attempt_id. No command execution or arbitrary filesystem API.",
    )
    parser.add_argument("--database", required=True, type=Path)
    parser.add_argument("--artifacts", required=True, type=Path)
    args = parser.parse_args()
    if (
        not args.database.is_file()
        or not args.database.is_absolute()
        or not args.artifacts.is_absolute()
    ):
        parser.error(
            "existing absolute coordinator database and absolute artifact directory required"
        )
    payload = sys.stdin.buffer.read(LIMIT * 2 + 1)
    if len(payload) > LIMIT * 2:
        raise ValueError("bridge request exceeds limit")
    print(json.dumps(dispatch(args.database, args.artifacts, json.loads(payload))))


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, KeyError) as error:
        print(f"bridge rejected request: {error}", file=sys.stderr)
        sys.exit(2)
