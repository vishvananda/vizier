#!/usr/bin/env python3
"""Plan and lease isolated card-agent work from a durable SQLite queue."""

from __future__ import annotations

import argparse
from collections import Counter
from contextlib import closing
from datetime import datetime, timedelta, timezone
import gzip
import hashlib
import json
import os
from pathlib import Path
import re
import sqlite3
import subprocess
import sys
import tempfile
import unicodedata

import card_agent_contract as contract
from card_agent_dossier import active_rust_files
import card_agent_store as store
from card_agent_store import pretty_json as canonical_json, sha256
import card_agent_reports as reports
from card_agent_process import git
from card_agent_paths import ROOT


DEFAULT_QUESTIONS = [
    "Can the complete Oracle text lower to existing typed owners, or what smallest reusable contract is missing?",
    "Which exact compiler, verifier, evaluator, resolver, and test files own the behavior?",
    "Does the typed representation change, and therefore require semantic-hash, artifact-codec, rules-text renderer/decoder, version, and roundtrip work?",
    "Which identity-independent foundation cases and canonical set cases prove the result?",
]


def main() -> int:
    parser = argument_parser()
    arguments = parser.parse_args()
    if arguments.command == "plan":
        manifest = plan_set(
            arguments.set_code.upper(),
            arguments.base_ref,
            arguments.output,
            fresh_audit=arguments.fresh_audit,
        )
        print(json.dumps(manifest["counts"], indent=2, sort_keys=True))
    elif arguments.command == "init":
        initialize_queue(
            arguments.database,
            arguments.manifest,
            green_report=arguments.green_report,
            investigation_only=arguments.investigation_only,
        )
        show_status(arguments.database)
    elif arguments.command == "draft":
        job = draft_implementation(arguments.job, arguments.result)
        arguments.output.parent.mkdir(parents=True, exist_ok=True)
        arguments.output.write_text(store.pretty_json(job), encoding="utf-8")
        print(arguments.output)
    elif arguments.command == "draft-ready":
        print(
            draft_ready(
                arguments.database,
                arguments.output_dir,
                set_code=arguments.set_code,
            )
        )
    elif arguments.command == "plan-edit-batch":
        manifest, report = plan_edit_batch(
            arguments.database,
            arguments.manifest,
            arguments.output,
            arguments.slots,
            arguments.job,
        )
        print(
            json.dumps(
                {
                    "manifest": str(manifest),
                    "report": str(report),
                },
                indent=2,
            )
        )
    elif arguments.command == "split-review":
        jobs = split_review(arguments.database, arguments.job_id, arguments.output_dir)
        print(json.dumps({"created": [job["job_id"] for job in jobs]}, indent=2))
    elif arguments.command == "split-ready":
        split = split_ready_reviews(arguments.database, arguments.output_dir)
        print(json.dumps(split, indent=2, sort_keys=True))
    elif arguments.command == "split-consumer-ready":
        split = split_ready_consumers(arguments.database, arguments.output_dir)
        print(json.dumps(split, indent=2, sort_keys=True))
    elif arguments.command == "plan-promotion":
        manifest = plan_promotion(
            arguments.database,
            arguments.output,
            arguments.max_cards,
            arguments.foundation_evidence,
            arguments.job,
        )
        print(json.dumps({"jobs": len(manifest["jobs"]), "cards": manifest["card_count"]}, indent=2))
    elif arguments.command == "finish-promotion":
        finish_promotion(arguments.database, arguments.report)
    elif arguments.command == "admit":
        admit_job(arguments.database, arguments.job)
    elif arguments.command == "admit-batch":
        admit_batch(arguments.database, arguments.manifest)
    elif arguments.command == "prove-base":
        prove_base(arguments.database, arguments.green_report)
    elif arguments.command == "claim":
        claimed = claim_job(
            arguments.database,
            arguments.worker,
            arguments.kind,
            arguments.lease_seconds,
            authority=os.environ.get("VIZIER_CARD_QUEUE_AUTHORITY"),
            execution_profile=arguments.execution_profile,
            job_ids=arguments.job_id,
            base_commit=arguments.base_commit,
            lane_id=arguments.lane_id,
            generation=arguments.lane_generation,
        )
        if claimed is None:
            return 3
        arguments.output.write_text(store.pretty_json(claimed), encoding="utf-8")
        print(arguments.output)
    elif arguments.command == "claim-validation":
        claimed = claim_validation(
            arguments.database,
            arguments.worker,
            arguments.lease_seconds,
            authority=os.environ.get("VIZIER_CARD_QUEUE_AUTHORITY"),
            lane_id=arguments.lane_id,
            generation=arguments.lane_generation,
        )
        if claimed is None:
            return 3
        arguments.output.write_text(store.pretty_json(claimed), encoding="utf-8")
        print(arguments.output)
    elif arguments.command == "finish":
        finish_job(
            arguments.database,
            arguments.job_id,
            arguments.worker,
            arguments.result,
            arguments.candidate,
            arguments.attempt_id,
        )
    elif arguments.command == "fail":
        fail_job(
            arguments.database,
            arguments.job_id,
            arguments.worker,
            arguments.reason,
            arguments.attempt_id,
        )
    elif arguments.command == "start-attempt":
        store.start_attempt(
            arguments.database,
            arguments.job_id,
            arguments.worker,
            arguments.attempt_id,
            kind=arguments.kind,
            base_commit=arguments.base_commit,
        )
    elif arguments.command == "finish-validation":
        finish_validation(
            arguments.database, arguments.job_id, arguments.worker, arguments.report,
            validation_id=arguments.validation_id,
        )
    elif arguments.command == "fail-validation":
        fail_validation(
            arguments.database, arguments.job_id, arguments.worker, arguments.reason,
            logs=arguments.log, artifacts=arguments.artifact,
            validation_id=arguments.validation_id,
        )
    elif arguments.command == "release":
        release_lease(
            arguments.database,
            arguments.job_id,
            arguments.worker,
            validation=arguments.validation,
            validation_id=arguments.validation_id,
        )
    elif arguments.command == "retry":
        retry_job(
            arguments.database,
            arguments.job_id,
            automatic_limit=arguments.automatic_limit,
            resume_candidate=arguments.resume_candidate,
            validation_id=arguments.validation_id,
            reason=arguments.reason,
            scope_amendment=arguments.scope_amendment,
        )
    elif arguments.command == "retry-validation":
        retry_validation(
            arguments.database,
            arguments.job_id,
            automatic_limit=arguments.automatic_limit,
        )
    elif arguments.command == "retry-terminal":
        retry_terminal(arguments.database, arguments.job_id, arguments.reason)
    elif arguments.command == "retry-invalid-investigation":
        retry_invalid_investigation(arguments.database, arguments.job_id)
    elif arguments.command == "pause-leases":
        store.set_leasing_paused(arguments.database, True, arguments.reason)
    elif arguments.command == "resume-leases":
        store.set_leasing_paused(arguments.database, False, "")
    elif arguments.command == "quiescence":
        print(json.dumps(store.quiescence(arguments.database), indent=2, sort_keys=True))
    elif arguments.command == "reclaim-expired":
        connection = connect(arguments.database)
        create_schema(connection)
        with connection:
            reclaimed = store.reclaim_expired_leases(connection)
        connection.close()
        print(json.dumps(reclaimed, indent=2, sort_keys=True))
    elif arguments.command == "status":
        show_status(arguments.database)
    return 0


def argument_parser() -> argparse.ArgumentParser:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)
    plan = subparsers.add_parser("plan", help="write a deterministic set wave")
    plan.add_argument("set_code")
    plan.add_argument("--base-ref", default="HEAD")
    plan.add_argument("--output", required=True, type=Path)
    plan.add_argument(
        "--fresh-audit",
        action="store_true",
        help="recompute the set audit from the pinned Oracle snapshot at the wave base",
    )
    init = subparsers.add_parser("init", help="initialize a queue from a wave manifest")
    init.add_argument("database", type=Path)
    init.add_argument("manifest", type=Path)
    init.add_argument("--green-report", type=Path)
    init.add_argument(
        "--investigation-only",
        action="store_true",
        help="allow read-only investigations without a green base report",
    )
    draft = subparsers.add_parser(
        "draft", help="turn one completed investigation into a reviewable implementation job"
    )
    draft.add_argument("job", type=Path)
    draft.add_argument("result", type=Path)
    draft.add_argument("--output", required=True, type=Path)
    draft_ready_parser = subparsers.add_parser(
        "draft-ready", help="materialize every valid completed investigation for review"
    )
    draft_ready_parser.add_argument("database", type=Path)
    draft_ready_parser.add_argument("--output-dir", required=True, type=Path)
    draft_ready_parser.add_argument(
        "--set-code", help="select one set when the database contains several waves"
    )
    edit_batch = subparsers.add_parser(
        "plan-edit-batch",
        help="stage a conflict-free reviewed editor batch without admitting it",
    )
    edit_batch.add_argument("database", type=Path)
    edit_batch.add_argument("manifest", type=Path)
    edit_batch.add_argument("--output", required=True, type=Path)
    edit_batch.add_argument("--slots", type=int, default=12)
    edit_batch.add_argument(
        "--job",
        action="append",
        default=[],
        help="select an exact reviewed draft job; repeat for multiple jobs",
    )
    split = subparsers.add_parser(
        "split-review",
        help="replace one mixed reviewed or failed cluster with one-card investigations",
    )
    split.add_argument("database", type=Path)
    split.add_argument("job_id")
    split.add_argument("--output-dir", required=True, type=Path)
    split_ready_parser = subparsers.add_parser(
        "split-ready",
        help="split every unsplit multi-card review into one-card investigations",
    )
    split_ready_parser.add_argument("database", type=Path)
    split_ready_parser.add_argument("--output-dir", required=True, type=Path)
    split_consumer_parser = subparsers.add_parser(
        "split-consumer-ready",
        help="split multi-card parsed consumers that need foundation review",
    )
    split_consumer_parser.add_argument("database", type=Path)
    split_consumer_parser.add_argument("--output-dir", required=True, type=Path)
    promotion = subparsers.add_parser(
        "plan-promotion", help="write an immutable cohort from verified candidates"
    )
    promotion.add_argument("database", type=Path)
    promotion.add_argument("--output", required=True, type=Path)
    promotion.add_argument("--max-cards", type=int, default=16)
    promotion.add_argument(
        "--foundation-evidence",
        type=Path,
        help=(
            "reviewed JSON object mapping each parsed-card Oracle ID to existing "
            "foundation case IDs"
        ),
    )
    promotion.add_argument(
        "--job",
        action="append",
        default=[],
        help="select an exact verified candidate; repeat for multiple jobs",
    )
    promotion_finish = subparsers.add_parser(
        "finish-promotion", help="record a passing cohort without publishing it"
    )
    promotion_finish.add_argument("database", type=Path)
    promotion_finish.add_argument("--report", required=True, type=Path)
    admit = subparsers.add_parser("admit", help="add a reviewed implementation job")
    admit.add_argument("database", type=Path)
    admit.add_argument("job", type=Path)
    admit_batch_parser = subparsers.add_parser(
        "admit-batch", help="admit one explicitly reviewed immutable draft batch"
    )
    admit_batch_parser.add_argument("database", type=Path)
    admit_batch_parser.add_argument("manifest", type=Path)
    prove = subparsers.add_parser("prove-base", help="attach a passing global-gate report")
    prove.add_argument("database", type=Path)
    prove.add_argument("green_report", type=Path)
    claim = subparsers.add_parser("claim", help="atomically lease one runnable job")
    claim.add_argument("database", type=Path)
    claim.add_argument("--worker", required=True)
    claim.add_argument("--kind", choices=sorted(contract.JOB_KINDS))
    claim.add_argument("--lease-seconds", type=int, default=1800)
    claim.add_argument("--job-id", action="append", help="restrict intake to these exact jobs")
    claim.add_argument("--base-commit", help="restrict intake to this exact source base")
    claim.add_argument("--lane-id", help="restrict intake to this lane")
    claim.add_argument("--lane-generation", type=int)
    claim.add_argument("--execution-profile", default="luna-edit")
    claim.add_argument("--output", required=True, type=Path)
    validation = subparsers.add_parser(
        "claim-validation", help="atomically lease one unverified candidate"
    )
    validation.add_argument("database", type=Path)
    validation.add_argument("--worker", required=True)
    validation.add_argument("--lease-seconds", type=int, default=3600)
    validation.add_argument("--output", required=True, type=Path)
    validation.add_argument("--lane-id", help="restrict validation to this lane")
    validation.add_argument("--lane-generation", type=int)
    finish = subparsers.add_parser("finish", help="record a terminal result")
    finish.add_argument("database", type=Path)
    finish.add_argument("job_id")
    finish.add_argument("--worker", required=True)
    finish.add_argument("--result", required=True, type=Path)
    finish.add_argument("--candidate", type=Path)
    finish.add_argument("--attempt-id")
    fail = subparsers.add_parser("fail", help="record an executor failure")
    fail.add_argument("database", type=Path)
    fail.add_argument("job_id")
    fail.add_argument("--worker", required=True)
    fail.add_argument("--reason", required=True)
    fail.add_argument("--attempt-id")
    start_attempt_parser = subparsers.add_parser(
        "start-attempt", help="record one leased worker attempt"
    )
    start_attempt_parser.add_argument("database", type=Path)
    start_attempt_parser.add_argument("job_id")
    start_attempt_parser.add_argument("--worker", required=True)
    start_attempt_parser.add_argument("--attempt-id", required=True)
    start_attempt_parser.add_argument("--kind", required=True, choices=sorted(contract.JOB_KINDS))
    start_attempt_parser.add_argument("--base-commit", required=True)
    validation_finish = subparsers.add_parser(
        "finish-validation", help="record an independent candidate verification"
    )
    validation_finish.add_argument("database", type=Path)
    validation_finish.add_argument("job_id")
    validation_finish.add_argument("--worker", required=True)
    validation_finish.add_argument("--report", required=True, type=Path)
    validation_finish.add_argument("--validation-id", help="exact leased validation identity")
    validation_fail = subparsers.add_parser(
        "fail-validation", help="record an independent verifier failure"
    )
    validation_fail.add_argument("database", type=Path)
    validation_fail.add_argument("job_id")
    validation_fail.add_argument("--worker", required=True)
    validation_fail.add_argument("--reason", required=True)
    validation_fail.add_argument("--validation-id", help="exact leased validation identity")
    validation_fail.add_argument("--log", type=Path, action="append", default=[])
    validation_fail.add_argument("--artifact", type=Path, action="append", default=[])
    release = subparsers.add_parser(
        "release", help="return one exactly owned live lease to its prior queue"
    )
    release.add_argument("database", type=Path)
    release.add_argument("job_id")
    release.add_argument("--worker", required=True)
    release.add_argument("--validation", action="store_true")
    release.add_argument("--validation-id", help="exact validation identity; required for a lane validation")
    retry = subparsers.add_parser(
        "retry", help="clear one failed edit attempt and queue it from a clean base"
    )
    retry.add_argument("database", type=Path)
    retry.add_argument("job_id")
    retry.add_argument("--automatic-limit", type=int)
    retry.add_argument("--resume-candidate", help="retain this exact failed candidate as unverified edit context")
    retry.add_argument("--validation-id", help="latest failed validation authorizing the reviewed candidate continuation")
    retry.add_argument("--reason", help="bounded operator diagnosis for --resume-candidate; current authorized grants, evidence and budgets apply")
    retry.add_argument("--scope-amendment", type=Path, help="explicit owner-approved exact test-only scope addition for --resume-candidate")
    retry_validation_parser = subparsers.add_parser(
        "retry-validation", help="requeue one failed validation of the same candidate"
    )
    retry_validation_parser.add_argument("database", type=Path)
    retry_validation_parser.add_argument("job_id")
    retry_validation_parser.add_argument("--automatic-limit", type=int)
    retry_terminal_parser = subparsers.add_parser(
        "retry-terminal",
        help="discard a terminal classification after a confirmed executor fault",
    )
    retry_terminal_parser.add_argument("database", type=Path)
    retry_terminal_parser.add_argument("job_id")
    retry_terminal_parser.add_argument("--reason", required=True)
    retry_invalid = subparsers.add_parser(
        "retry-invalid-investigation",
        help="requeue a legacy investigated result that cannot form an editor job",
    )
    retry_invalid.add_argument("database", type=Path)
    retry_invalid.add_argument("job_id")
    pause = subparsers.add_parser(
        "pause-leases", help="stop editor and validator leases before cutover"
    )
    pause.add_argument("database", type=Path)
    pause.add_argument("--reason", required=True)
    resume = subparsers.add_parser("resume-leases", help="allow new worker leases")
    resume.add_argument("database", type=Path)
    quiescence_parser = subparsers.add_parser(
        "quiescence", help="report whether a paused queue has drained"
    )
    quiescence_parser.add_argument("database", type=Path)
    reclaim_parser = subparsers.add_parser(
        "reclaim-expired", help="close expired attempt leases and requeue their work"
    )
    reclaim_parser.add_argument("database", type=Path)
    status = subparsers.add_parser("status", help="summarize the queue")
    status.add_argument("database", type=Path)
    return parser


def plan_set(
    set_code: str, base_ref: str, output: Path, *, fresh_audit: bool = False
) -> dict:
    if contract.SET_CODE.fullmatch(set_code) is None:
        raise ValueError("invalid set code")
    base_commit = git(ROOT, *("rev-parse", "--verify", f"{base_ref}^{{commit}}"))
    output = output.resolve()
    output.mkdir(parents=True, exist_ok=True)
    audit_path = ROOT / "fixtures" / "cards" / "sets" / set_code / "audit.json"
    candidates_path = ROOT / "fixtures" / "cards" / "sets" / set_code / "candidates.jsonl"
    if fresh_audit:
        fresh_path = output / "inputs" / "audit.json"
        generate_fresh_audit(set_code, base_commit, fresh_path)
        audit = json.loads(fresh_path.read_text(encoding="utf-8"))
        audit_origin = "fresh-pinned-oracle"
    else:
        audit = json.loads(git(ROOT, *("show", f"{base_commit}:{audit_path.relative_to(ROOT)}")))
        audit_origin = "checked"
    candidates = [
        json.loads(line)
        for line in git(ROOT, *("show", f"{base_commit}:{candidates_path.relative_to(ROOT)}")).splitlines()
    ]
    by_id = load_set_sources(set_code)
    by_id.update({row["oracle_id"]: row for row in candidates})
    audited = {row["oracle_id"]: row for row in audit["cards"]}
    verified = verified_set_oracle_ids(set_code, base_commit, by_id)
    jobs = parsed_jobs(set_code, base_commit, audited, by_id, verified)
    jobs.extend(investigation_jobs(set_code, base_commit, audit, audited, by_id))
    for job in jobs:
        contract.parse_job(job)
    jobs_directory = output / "jobs"
    jobs_directory.mkdir(parents=True, exist_ok=True)
    entries = []
    for job in jobs:
        path = jobs_directory / f"{job['job_id']}.json"
        path.write_text(store.pretty_json(job), encoding="utf-8")
        entries.append(
            {
                "job_id": job["job_id"],
                "job_kind": job["job_kind"],
                "route": job["route"],
                "path": str(path.relative_to(output)),
                "sha256": store.sha256(path),
            }
        )
    counts: dict[str, int] = {}
    for job in jobs:
        counts[job["job_kind"]] = counts.get(job["job_kind"], 0) + 1
    manifest = {
        "contract": "card-edit-wave-v1",
        "schema_version": 1,
        "set_code": set_code,
        "base_commit": base_commit,
        "audit_origin": audit_origin,
        "audit_sha256": store.sha256_bytes(store.pretty_json(audit).encode()),
        "candidate_source_sha256": store.sha256_bytes(
            git(ROOT, *("show", f"{base_commit}:{candidates_path.relative_to(ROOT)}")).encode()
        ),
        "oracle_source_sha256": store.sha256(ROOT / "research/snapshots/default-cards.jsonl.gz"),
        "counts": counts,
        "jobs": entries,
    }
    (output / "wave.json").write_text(store.pretty_json(manifest), encoding="utf-8")
    return manifest


def generate_fresh_audit(set_code: str, base_commit: str, output: Path) -> None:
    source = Path(os.environ.get("VIZIER_ORACLE_GRAMMAR_SOURCE") or
                  ROOT / "research/snapshots/oracle-grammar-source.jsonl.gz").resolve()
    faces = Path(os.environ.get("VIZIER_ORACLE_FACES") or
                 ROOT / "research/snapshots/oracle-faces.jsonl.gz").resolve()
    if not source.is_file() or not faces.is_file():
        raise ValueError("fresh audit requires the pinned Oracle Grammar source and face archives")
    output.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(prefix="vizier-card-plan-", dir=ROOT.parent) as directory:
        worktree = Path(directory) / "worktree"
        git(ROOT, *("worktree", "add", "--detach", str(worktree), base_commit))
        try:
            inventory = output.parent / "source-inventory.json"
            subprocess.run(
                (
                    sys.executable,
                    "scripts/manage-card-set.py",
                    "--set-code",
                    set_code,
                    "source-inventory",
                    str(inventory),
                ),
                cwd=worktree,
                check=True,
            )
            environment = os.environ.copy()
            environment["CARGO_TARGET_DIR"] = str(ROOT / "target" / "card-agent-planner")
            subprocess.run(
                (
                    sys.executable,
                    "scripts/card_set_refresh.py",
                    "--published-faces",
                    str(faces),
                    str(source),
                    str(inventory),
                    str(Path(directory) / "candidates.jsonl"),
                    str(output),
                ),
                cwd=worktree,
                env=environment,
                check=True,
            )
        finally:
            git(ROOT, *("worktree", "remove", "--force", str(worktree)))


def parsed_jobs(
    set_code: str,
    base: str,
    audited: dict[str, dict],
    sources: dict[str, dict],
    verified: set[str] | None = None,
) -> list[dict]:
    verified = verified or set()
    cards = [
        row
        for row in audited.values()
        if row["status"] == "parsed" and row["oracle_id"] not in verified
    ]
    cards.sort(key=lambda row: (parsed_signature(sources[row["oracle_id"]]), row["name"]))
    return [
        {
            "contract": contract.JOB_CONTRACT,
            "schema_version": 1,
            "job_id": f"{set_code.lower()}-parsed-{index:02d}",
            "base_ref": base,
            "set_code": set_code,
            "job_kind": "parsed-consumer",
            "route": "A",
            "delivery_scope": "card-local",
            "cards": [card_packet(set_code, audited[row["oracle_id"]], sources[row["oracle_id"]]) for row in batch],
            "examples": [],
            "capability_id": f"{set_code.lower()}.parsed.{index:02d}",
            "contract_spec": "Add canonical set evidence for cards that already compile into the checked typed representation. Do not change semantics.",
            "claims": {
                "semantic": [],
                "source_domains": [f"compliance.set.{set_code}.{index:02d}"],
                "serialized_boundaries": [],
            },
            "path_grant": parsed_path_grant(set_code, batch),
            "evidence": {
                "compiler_tests": [],
                "foundation_cases": [],
                "set_cases": [card_packet(set_code, audited[row["oracle_id"]], sources[row["oracle_id"]])["case_id"] for row in batch],
                "roundtrip_tests": [],
                "runtime_tests": [],
                "performance_workloads": [],
            },
            "dependencies": [],
        }
        for index, batch in enumerate(chunks(cards, 4), start=1)
    ]


def verified_set_oracle_ids(
    set_code: str, base: str, sources: dict[str, dict]
) -> set[str]:
    prefix = f"fixtures/card-support/{set_code}/cards"
    result = subprocess.run(
        (
            "git",
            "grep",
            "-l",
            '"verification_status": "verified"',
            base,
            "--",
            prefix,
        ),
        cwd=ROOT,
        text=True,
        stdout=subprocess.PIPE,
    )
    if result.returncode not in {0, 1}:
        result.check_returncode()
    paths = [line.removeprefix(f"{base}:") for line in result.stdout.splitlines()]
    verified = set()
    for path in paths:
        if not path.endswith(".json"):
            continue
        value = json.loads(git(ROOT, *("show", f"{base}:{path}")))
        oracle_id = value.get("oracle_id")
        source = sources.get(oracle_id)
        if source is None or value.get("verification_status") != "verified":
            continue
        expected_case = f"set.{set_code}.{slugify(source['name'])}"
        if expected_case in value.get("set_cases", []):
            verified.add(oracle_id)
    return verified


def investigation_jobs(
    set_code: str,
    base: str,
    audit: dict,
    audited: dict[str, dict],
    sources: dict[str, dict],
) -> list[dict]:
    unsupported = {row["oracle_id"] for row in audited.values() if row["status"] != "parsed"}
    assigned: set[str] = set()
    jobs = []
    ordinal = 1
    for cluster in sorted(audit["semantic_clusters"], key=lambda row: row["rank"]):
        card_ids = [
            row["oracle_id"]
            for row in cluster["blocked_cards"]
            if row["oracle_id"] in unsupported and row["oracle_id"] not in assigned
        ]
        batch_size = 1 if cluster_is_generic(cluster) else 6
        for batch in chunks(card_ids, batch_size):
            assigned.update(batch)
            jobs.append(
                investigation_job(set_code, base, ordinal, cluster, batch, audited, sources)
            )
            ordinal += 1
    for oracle_id in sorted(unsupported - assigned, key=lambda value: audited[value]["name"]):
        card = audited[oracle_id]
        blockers = card.get("blockers", [])
        cluster = {
            "rank": 10_000 + ordinal,
            "semantic_fragments": sorted({item for row in blockers for item in row.get("semantic_fragments", [])}),
            "ability_clauses": sorted({row.get("ability_clause", "") for row in blockers if row.get("ability_clause")}),
            "likely_primitives": sorted({item for row in blockers for item in row.get("likely_primitives", [])}),
            "provisional_route": card["provisional_route"],
        }
        jobs.append(investigation_job(set_code, base, ordinal, cluster, [oracle_id], audited, sources))
        ordinal += 1
    return jobs


def cluster_is_generic(cluster: dict) -> bool:
    return (
        cluster.get("semantic_fragments") == ["ability:unsupported_syntax"]
        and not cluster.get("likely_primitives")
    )


def investigation_job(
    set_code: str,
    base: str,
    ordinal: int,
    cluster: dict,
    oracle_ids: list[str],
    audited: dict[str, dict],
    sources: dict[str, dict],
) -> dict:
    selected_blockers = [
        blocker
        for oracle_id in oracle_ids
        for blocker in audited[oracle_id].get("blockers", [])
        if blocker.get("ability_clause") in set(cluster["ability_clauses"])
    ]
    selected_clauses = sorted(
        {blocker["ability_clause"] for blocker in selected_blockers}
    ) or cluster["ability_clauses"]
    selected_fragments = sorted(
        {item for blocker in selected_blockers for item in blocker.get("semantic_fragments", [])}
    ) or cluster["semantic_fragments"]
    selected_primitives = sorted(
        {item for blocker in selected_blockers for item in blocker.get("likely_primitives", [])}
    ) or cluster["likely_primitives"]
    return {
        "contract": contract.JOB_CONTRACT,
        "schema_version": 1,
        "job_id": f"{set_code.lower()}-investigate-{ordinal:03d}",
        "base_ref": base,
        "set_code": set_code,
        "job_kind": "investigation",
        "route": cluster["provisional_route"],
        "delivery_scope": "review",
        "cards": [card_packet(set_code, audited[value], sources[value]) for value in oracle_ids],
        "examples": [],
        "cluster": {
            "rank": cluster["rank"],
            "semantic_fragments": selected_fragments,
            "ability_clauses": selected_clauses,
            "likely_primitives": selected_primitives,
        },
        "questions": DEFAULT_QUESTIONS,
    }


FACE_SEPARATORS = {"mana_cost": " // ", "oracle_text": "\n//\n"}


def printed(source: dict, key: str):
    """A printing's value for key, joined across faces when only the faces carry it.

    Double-faced, modal, flip and other multi-face printings keep their mana
    cost and rules text on each face; the printing itself has none.
    """
    value = source.get(key)
    faces = source.get("card_faces")
    if value is None and key in FACE_SEPARATORS and isinstance(faces, list):
        parts = [face[key] for face in faces if isinstance(face, dict) and isinstance(face.get(key), str) and face[key]]
        if parts:
            return FACE_SEPARATORS[key].join(parts)
    return value


def card_packet(set_code: str, audit: dict, source: dict) -> dict:
    slug = slugify(source["name"])
    oracle = printed(source, "oracle_text") or ""
    proof = (
        f"Prove every clause of this canonical Oracle text: {oracle}"
        if oracle
        else f"Prove {source['name']} has its canonical type and {source.get('power')}/{source.get('toughness')} characteristics."
    )
    return {
        "name": source["name"],
        "oracle_id": source["oracle_id"],
        "case_id": f"set.{set_code}.{slug}",
        "case_path": f"compliance/cases/sets/{set_code}/{slug}.mtg",
        "proof": proof[:700],
        "source": {
            key: set_code if key == "set" else oracle if key == "oracle_text" else printed(source, key)
            for key in (
                "set",
                "collector_number",
                "mana_cost",
                "type_line",
                "oracle_text",
                "power",
                "toughness",
                "keywords",
            )
        },
        "blockers": audit.get("blockers", []),
    }


def parsed_signature(source: dict) -> tuple:
    text = source.get("oracle_text") or ""
    return (
        not bool(text),
        tuple(source.get("keywords") or []),
        bool(":" in text),
        source.get("type_line") or "",
    )


def load_set_sources(set_code: str) -> dict[str, dict]:
    source = ROOT / "research" / "snapshots" / "default-cards.jsonl.gz"
    selected: dict[str, dict] = {}
    with gzip.open(source, "rt", encoding="utf-8") as stream:
        for line in stream:
            value = json.loads(line)
            if value.get("set", "").upper() != set_code or value.get("lang") != "en":
                continue
            selected.setdefault(value["oracle_id"], value)
    if not selected:
        raise ValueError(f"pinned source contains no {set_code} cards")
    return selected


def parsed_path_grant(set_code: str, cards: list[dict]) -> dict:
    paths = []
    for card in cards:
        oracle_id = card["oracle_id"]
        case_path = f"compliance/cases/sets/{set_code}/{slugify(card['name'])}.mtg"
        paths.extend(
            [
                case_path,
                str(Path(case_path).with_suffix(".check")),
                f"fixtures/card-support/{set_code}/cards/{oracle_id[:2]}/{oracle_id}.json",
            ]
        )
    evidence = (
        "fixtures/cardpacks/unlimited-playtest.evidence"
        if set_code == "2ED"
        else f"fixtures/cardpacks/sets/{set_code}-playtest.evidence"
    )
    paths = sorted(set(paths + [evidence]))
    required = [path for path in paths if path.endswith((".mtg", ".check"))]
    return {"exact": paths, "required": required, "max_changed_files": len(paths)}


def initialize_queue(
    database: Path,
    manifest_path: Path,
    *,
    green_report: Path | None,
    investigation_only: bool,
) -> None:
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    if manifest.get("contract") != "card-edit-wave-v1" or manifest.get("schema_version") != 1:
        raise ValueError("unsupported wave manifest")
    green = validate_green_report(green_report, manifest["base_commit"])
    if not green and not investigation_only:
        raise ValueError("a matching passing global-gate report is required")
    connection = connect(database)
    create_schema(connection)
    wave_id = f"{manifest['set_code'].lower()}-{manifest['base_commit'][:12]}"
    with connection:
        connection.execute(
            "INSERT INTO waves(id, set_code, base_commit, green_base, created_at) VALUES(?, ?, ?, ?, ?)",
            (wave_id, manifest["set_code"], manifest["base_commit"], int(green), now()),
        )
        store.record_event(
            connection,
            "wave",
            wave_id,
            "wave-created",
            {
                "set_code": manifest["set_code"],
                "base_commit": manifest["base_commit"],
                "green_base": green,
            },
        )
        for entry in manifest["jobs"]:
            path = manifest_path.parent / entry["path"]
            if store.sha256(path) != entry["sha256"]:
                raise ValueError(f"job hash mismatch: {entry['job_id']}")
            job = contract.parse_job(json.loads(path.read_text(encoding="utf-8")))
            insert_job(connection, wave_id, job)
            if investigation_only and not green and job["job_kind"] != "investigation":
                connection.execute(
                    "UPDATE jobs SET status='blocked-base' WHERE id=?", (job["job_id"],)
                )
    connection.close()


def validate_green_report(path: Path | None, base_commit: str) -> bool:
    if path is None:
        return False
    report = json.loads(path.read_text(encoding="utf-8"))
    if (
        report.get("contract") != "card-edit-green-base-report-v1"
        or report.get("schema_version") != 1
        or report.get("base_commit") != base_commit
        or report.get("status") != "passed"
        or re.fullmatch(r"[0-9a-f]{40}", report.get("base_tree", "")) is None
        or re.fullmatch(r"[0-9a-f]{64}", report.get("log_sha256", "")) is None
        or re.fullmatch(r"[0-9a-f]{64}", report.get("verify_sha256", "")) is None
    ):
        raise ValueError("global-gate report does not prove the wave base")
    return True


def draft_implementation(job_path: Path, result_path: Path) -> dict:
    raw_job = json.loads(job_path.read_text(encoding="utf-8"))
    raw_result = json.loads(result_path.read_text(encoding="utf-8"))
    return draft_implementation_values(raw_job, raw_result)


def draft_implementation_values(raw_job: dict, raw_result: dict) -> dict:
    if "base_commit" in raw_job:
        expected = contract.INVESTIGATION_KEYS | {
            "base_commit",
            "allowed_paths",
            "prompt_version",
            "runner_version",
            "model",
            "reasoning_effort",
            "executor_provenance",
            "result_contract",
        }
        if set(raw_job) - {"execution", "runtime", "execution_profile"} != expected or raw_job["base_commit"] != raw_job["base_ref"]:
            raise ValueError("resolved investigation job has invalid runner metadata")
        raw_job = {key: raw_job[key] for key in contract.INVESTIGATION_KEYS}
    investigation = contract.parse_job(raw_job)
    if investigation["job_kind"] != "investigation":
        raise ValueError("draft requires an investigation job")
    result = contract.parse_result(raw_result, investigation)
    if result["decision"] != "completed":
        raise ValueError("only a completed Route A-C investigation can be drafted")
    if result["dependencies"]:
        raise ValueError(
            "dependent implementations require foundation promotion and a fresh wave base"
        )
    proposed = validate_proposed_paths(
        result["proposed_changed_paths"], investigation["set_code"], result["route"]
    )
    validate_serialization_paths(result["serialization"], proposed)
    validate_foundation_case_paths(result, proposed)
    validate_performance_workloads(result, proposed)
    validate_compiler_test_paths(result, proposed)
    card_paths = implementation_card_paths(investigation)
    exact = sorted(set(proposed + card_paths))
    newly_created = [
        path
        for path in proposed
        if git_status(("cat-file", "-e", f"{investigation['base_ref']}:{path}"), ROOT) != 0
    ]
    required = sorted(set(card_paths + newly_created))
    serialization_claims = serialization_claims_for(result["serialization"])
    identifier = re.sub(r"[^a-z0-9]+", "-", result["capability_id"].lower()).strip("-")
    implementation_id = implementation_job_id(
        investigation["set_code"],
        result["implementation_kind"],
        identifier,
        investigation["job_id"],
    )
    drafted = {
        "contract": contract.JOB_CONTRACT,
        "schema_version": 1,
        "job_id": implementation_id,
        "base_ref": investigation["base_ref"],
        "set_code": investigation["set_code"],
        "job_kind": result["implementation_kind"],
        "route": result["route"],
        "delivery_scope": "card-local" if result["route"] == "A" else "engine-local",
        "cards": investigation["cards"],
        "examples": result["existing_owner_paths"][:8],
        "capability_id": result["capability_id"],
        "contract_spec": result["contract_spec"],
        "claims": {
            "semantic": [result["capability_id"]],
            "source_domains": result["source_domains"],
            "serialized_boundaries": serialization_claims,
        },
        "path_grant": {
            "exact": exact,
            "required": required,
            "max_changed_files": len(exact),
        },
        "evidence": result["evidence"],
        "dependencies": [investigation["job_id"]],
    }
    return contract.parse_job(drafted)


def implementation_job_id(
    set_code: str, implementation_kind: str, identifier: str, investigation_id: str
) -> str:
    suffix = hashlib.sha256(investigation_id.encode()).hexdigest()[:8]
    limit = 96 - len(suffix) - 1
    prefix = f"{set_code.lower()}-{implementation_kind}-{identifier}"[:limit].rstrip("-")
    return f"{prefix}-{suffix}"


def draft_ready(
    database: Path, output_dir: Path, *, set_code: str | None = None
) -> Path:
    output_dir = output_dir.resolve()
    if output_dir.exists():
        raise ValueError("draft batch output directory already exists")
    connection = connect(database)
    create_schema(connection)
    if set_code is None:
        waves = connection.execute("SELECT * FROM waves ORDER BY created_at").fetchall()
    else:
        waves = connection.execute(
            "SELECT * FROM waves WHERE set_code=? ORDER BY created_at",
            (set_code.upper(),),
        ).fetchall()
    if len(waves) != 1:
        connection.close()
        raise ValueError("draft-ready requires one selected wave")
    rows = connection.execute(
        "SELECT * FROM jobs WHERE wave_id=? AND kind='investigation' "
        "AND status='investigated' ORDER BY id",
        (waves[0]["id"],),
    ).fetchall()
    connection.close()
    if not rows:
        raise ValueError("no completed investigations are ready to draft")
    jobs_dir = output_dir / "jobs"
    jobs_dir.mkdir(parents=True)
    drafted_entries = []
    rejected_entries = []
    for row in rows:
        try:
            drafted = draft_implementation_values(
                json.loads(row["job_json"]), json.loads(row["result_json"])
            )
            path = jobs_dir / f"{drafted['job_id']}.json"
            if path.exists():
                raise ValueError(f"duplicate drafted job ID: {drafted['job_id']}")
            path.write_text(store.pretty_json(drafted), encoding="utf-8")
            drafted_entries.append(
                {
                    "investigation_job_id": row["id"],
                    "job_id": drafted["job_id"],
                    "job_kind": drafted["job_kind"],
                    "route": drafted["route"],
                    "card_count": len(drafted["cards"]),
                    "path": f"jobs/{path.name}",
                    "sha256": store.sha256(path),
                }
            )
        except (KeyError, TypeError, ValueError, json.JSONDecodeError) as error:
            rejected_entries.append({"investigation_job_id": row["id"], "reason": str(error)})
    manifest = {
        "contract": "card-edit-draft-batch-v1",
        "schema_version": 1,
        "set_code": waves[0]["set_code"],
        "base_commit": waves[0]["base_commit"],
        "drafts": drafted_entries,
        "rejected": rejected_entries,
    }
    manifest_path = output_dir / "draft-batch.json"
    manifest_path.write_text(store.pretty_json(manifest), encoding="utf-8")
    return manifest_path


def plan_edit_batch(
    database: Path,
    manifest_path: Path,
    output: Path,
    slots: int,
    requested_job_ids: list[str],
) -> tuple[Path, Path]:
    if not 1 <= slots <= 12:
        raise ValueError("editor slots must be from 1 through 12")
    manifest_path = manifest_path.resolve()
    output = output.resolve()
    if output.parent != manifest_path.parent:
        raise ValueError("edit-batch manifest must stay beside its draft manifest")
    report_path = output.with_name(f"{output.stem}-report.json")
    if output.exists() or report_path.exists():
        raise ValueError("edit-batch output already exists")
    manifest, drafts = load_draft_jobs(manifest_path)
    if manifest["rejected"]:
        raise ValueError("cannot stage a draft manifest with rejected handoffs")

    connection = connect(database)
    waves = connection.execute(
        "SELECT set_code, base_commit FROM waves ORDER BY created_at"
    ).fetchall()
    if (
        len(waves) != 1
        or waves[0]["set_code"] != manifest["set_code"]
        or waves[0]["base_commit"] != manifest["base_commit"]
    ):
        connection.close()
        raise ValueError("edit-batch manifest does not match the queued wave")
    implementation_rows = connection.execute(
        "SELECT id, kind, status FROM jobs WHERE kind != 'investigation' "
        "ORDER BY priority, id"
    ).fetchall()
    reserved_rows = [
        row
        for row in implementation_rows
        if row["status"] in {"blocked-base", "queued", "leased"}
    ]
    connection.close()
    if len(reserved_rows) >= slots:
        raise ValueError("existing editor jobs already fill every requested slot")
    available = slots - len(reserved_rows)

    admitted_ids = {row["id"] for row in implementation_rows}
    drafts = [
        (entry, job) for entry, job in drafts if job["job_id"] not in admitted_ids
    ]
    if not drafts:
        raise ValueError("no unadmitted implementation drafts remain")
    by_id = {job["job_id"]: (entry, job) for entry, job in drafts}
    if len(by_id) != len(drafts):
        raise ValueError("draft manifest contains duplicate job IDs")
    if requested_job_ids:
        if len(requested_job_ids) != len(set(requested_job_ids)):
            raise ValueError("requested edit jobs contain duplicates")
        missing = sorted(set(requested_job_ids) - set(by_id))
        if missing:
            raise ValueError("requested edit jobs are absent: " + ", ".join(missing))
        selected_jobs = [by_id[job_id][1] for job_id in requested_job_ids]
        if len(selected_jobs) > available:
            raise ValueError("requested edit jobs exceed available worker slots")
        ensure_jobs_do_not_conflict(selected_jobs)
    else:
        selected_jobs = recommend_edit_jobs([job for _, job in drafts], available)
    selected_ids = {job["job_id"] for job in selected_jobs}
    selected_entries = [entry for entry, job in drafts if job["job_id"] in selected_ids]
    selected_entries.sort(key=lambda entry: entry["job_id"])

    selected_claims = {
        job["job_id"]: implementation_claim_keys(job) for job in selected_jobs
    }
    deferred = []
    for _, job in drafts:
        if job["job_id"] in selected_ids:
            continue
        blockers = sorted(
            {
                claim
                for selected in selected_jobs
                for claim in implementation_claim_keys(job)
                & selected_claims[selected["job_id"]]
            }
        )
        deferred.append(
            {
                "job_id": job["job_id"],
                "job_kind": job["job_kind"],
                "card_count": len(job["cards"]),
                "selected_conflicts": blockers[:8],
            }
        )
    claim_counts = Counter(
        claim for _, job in drafts for claim in implementation_claim_keys(job)
    )
    hot_claims = [
        {"claim": claim, "job_count": count}
        for claim, count in sorted(
            claim_counts.items(), key=lambda value: (-value[1], value[0])
        )
        if count > 1
    ][:32]
    staged = {
        **manifest,
        "drafts": selected_entries,
        "rejected": [],
    }
    report = {
        "contract": "card-edit-review-schedule-v1",
        "schema_version": 1,
        "set_code": manifest["set_code"],
        "base_commit": manifest["base_commit"],
        "draft_manifest_sha256": store.sha256(manifest_path),
        "worker_slots": slots,
        "reserved_jobs": [dict(row) for row in reserved_rows],
        "available_draft_slots": available,
        "selection_mode": "explicit" if requested_job_ids else "recommended",
        "selected": [
            {
                "job_id": job["job_id"],
                "job_kind": job["job_kind"],
                "card_count": len(job["cards"]),
            }
            for job in selected_jobs
        ],
        "deferred": deferred,
        "hot_claims": hot_claims,
        "admitted": False,
    }
    output.write_text(store.pretty_json(staged), encoding="utf-8")
    report_path.write_text(store.pretty_json(report), encoding="utf-8")
    return output, report_path


def load_draft_jobs(manifest_path: Path) -> tuple[dict, list[tuple[dict, dict]]]:
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    if not isinstance(manifest, dict) or set(manifest) != {
        "contract",
        "schema_version",
        "set_code",
        "base_commit",
        "drafts",
        "rejected",
    }:
        raise ValueError("draft batch manifest has invalid keys")
    if (
        manifest["contract"] != "card-edit-draft-batch-v1"
        or manifest["schema_version"] != 1
        or contract.SET_CODE.fullmatch(manifest["set_code"]) is None
        or re.fullmatch(r"[0-9a-f]{40}", manifest["base_commit"]) is None
        or not isinstance(manifest["drafts"], list)
        or not manifest["drafts"]
        or not isinstance(manifest["rejected"], list)
    ):
        raise ValueError("unsupported or empty draft batch manifest")
    expected_keys = {
        "investigation_job_id",
        "job_id",
        "job_kind",
        "route",
        "card_count",
        "path",
        "sha256",
    }
    drafts = []
    seen: set[str] = set()
    for entry in manifest["drafts"]:
        if not isinstance(entry, dict) or set(entry) != expected_keys:
            raise ValueError("draft batch entry has invalid keys")
        path = (manifest_path.parent / entry["path"]).resolve()
        if not path.is_relative_to(manifest_path.parent) or not path.is_file():
            raise ValueError(f"draft batch path is missing or unsafe: {entry['path']}")
        if store.sha256(path) != entry["sha256"]:
            raise ValueError(f"draft batch job hash changed: {entry['job_id']}")
        job = contract.parse_job(json.loads(path.read_text(encoding="utf-8")))
        if (
            job["job_id"] != entry["job_id"]
            or job["job_kind"] != entry["job_kind"]
            or job["route"] != entry["route"]
            or len(job["cards"]) != entry["card_count"]
            or job["base_ref"] != manifest["base_commit"]
            or job["set_code"] != manifest["set_code"]
            or job["job_id"] in seen
        ):
            raise ValueError(f"draft batch metadata differs from job: {entry['job_id']}")
        seen.add(job["job_id"])
        drafts.append((entry, job))
    return manifest, drafts


def implementation_claim_keys(job: dict) -> set[str]:
    return {key for key, _ in store.job_requirement_rows(job)}


def ensure_jobs_do_not_conflict(jobs: list[dict]) -> None:
    occupied: dict[str, str] = {}
    for job in jobs:
        for claim in implementation_claim_keys(job):
            if claim in occupied:
                raise ValueError(
                    f"edit jobs conflict on {claim}: {occupied[claim]}, {job['job_id']}"
                )
            occupied[claim] = job["job_id"]


def recommend_edit_jobs(jobs: list[dict], available: int) -> list[dict]:
    if available <= 0:
        return []
    claims = {job["job_id"]: implementation_claim_keys(job) for job in jobs}
    degrees = {
        job["job_id"]: sum(
            bool(claims[job["job_id"]] & claims[other["job_id"]])
            for other in jobs
            if other["job_id"] != job["job_id"]
        )
        for job in jobs
    }
    compilers = sorted(
        (job for job in jobs if job["job_kind"] == "compiler-cluster"),
        key=lambda job: (
            degrees[job["job_id"]],
            -len(job["cards"]),
            len(claims[job["job_id"]]),
            job["job_id"],
        ),
    )
    foundations = sorted(
        (job for job in jobs if job["job_kind"] == "typed-foundation"),
        key=lambda job: (-len(job["cards"]), len(claims[job["job_id"]]), job["job_id"]),
    )
    options: list[list[dict]] = []
    for foundation in [None, *foundations]:
        selected = [] if foundation is None else [foundation]
        occupied = set() if foundation is None else set(claims[foundation["job_id"]])
        for job in compilers:
            if len(selected) >= available:
                break
            if occupied.isdisjoint(claims[job["job_id"]]):
                selected.append(job)
                occupied.update(claims[job["job_id"]])
        options.append(selected)
    return max(
        options,
        key=lambda selected: (
            len(selected),
            any(job["job_kind"] == "typed-foundation" for job in selected),
            sum(len(job["cards"]) for job in selected),
            -sum(len(claims[job["job_id"]]) for job in selected),
        ),
    )


def split_review(database: Path, job_id: str, output_dir: Path) -> list[dict]:
    """Replace a reviewed or failed mixed cluster with one-card investigations."""
    connection = connect(database)
    create_schema(connection)
    row = connection.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    if row is None:
        connection.close()
        raise ValueError(f"unknown review job: {job_id}")
    job = contract.parse_job(json.loads(row["job_json"]))
    if job["job_kind"] != "investigation" or row["status"] not in {
        "needs_review",
        "failed",
    }:
        connection.close()
        raise ValueError("split-review requires a reviewed or failed investigation")
    if row["status"] == "needs_review":
        result = contract.parse_result(json.loads(row["result_json"]), job)
        if result["decision"] != "needs_review":
            connection.close()
            raise ValueError("review result is not a needs_review decision")
    if len(job["cards"]) < 2:
        connection.close()
        raise ValueError("review result does not contain a splittable card cluster")
    children = [split_investigation(job, card, index) for index, card in enumerate(job["cards"], 1)]
    output_dir = output_dir.resolve()
    output_dir.mkdir(parents=True, exist_ok=True)
    for child in children:
        contract.parse_job(child)
        path = output_dir / f"{child['job_id']}.json"
        path.write_text(store.pretty_json(child), encoding="utf-8")
    with connection:
        connection.execute("DELETE FROM claims WHERE job_id=?", (job_id,))
        for child in children:
            insert_job(connection, row["wave_id"], child)
    connection.close()
    return children


def split_ready_reviews(database: Path, output_dir: Path) -> dict:
    """Split each completed multi-card review exactly once at a drain boundary."""
    connection = connect(database)
    create_schema(connection)
    rows = connection.execute(
        "SELECT id, job_json FROM jobs "
        "WHERE kind='investigation' AND status='needs_review' ORDER BY id"
    ).fetchall()
    known_ids = {
        row["id"] for row in connection.execute("SELECT id FROM jobs ORDER BY id").fetchall()
    }
    connection.close()
    parents = []
    children = []
    single_card_reviews = []
    for row in rows:
        job = contract.parse_job(json.loads(row["job_json"]))
        if len(job["cards"]) == 1:
            single_card_reviews.append(row["id"])
            continue
        child_prefix = f"{row['id']}-part-"
        if any(job_id.startswith(child_prefix) for job_id in known_ids):
            continue
        created = split_review(database, row["id"], output_dir)
        parents.append(row["id"])
        children.extend(job["job_id"] for job in created)
    return {
        "parents": parents,
        "created": children,
        "single_card_reviews": single_card_reviews,
    }


def split_investigation(parent: dict, card: dict, index: int) -> dict:
    blockers = card.get("blockers", [])
    routes = [blocker.get("provisional_route") for blocker in blockers]
    route = max((value for value in routes if value in contract.ROUTES), key=route_rank, default=parent["route"])
    prefix = parent["job_id"][: 96 - len(f"-part-{index:02d}")].rstrip("-")
    return {
        **parent,
        "job_id": f"{prefix}-part-{index:02d}",
        "route": route,
        "cards": [card],
        "cluster": {
            "rank": parent["cluster"]["rank"] * 100 + index,
            "semantic_fragments": sorted(
                {value for blocker in blockers for value in blocker.get("semantic_fragments", [])}
            ),
            "ability_clauses": sorted(
                {
                    blocker["ability_clause"]
                    for blocker in blockers
                    if blocker.get("ability_clause")
                }
            ),
            "likely_primitives": sorted(
                {value for blocker in blockers for value in blocker.get("likely_primitives", [])}
            ),
        },
    }


def split_ready_consumers(database: Path, output_dir: Path) -> dict:
    """Split ambiguous multi-card parsed outcomes into independent card jobs."""
    connection = connect(database)
    create_schema(connection)
    rows = connection.execute(
        "SELECT id, job_json, wave_id FROM jobs "
        "WHERE kind='parsed-consumer' AND status IN ('needs_foundation', 'failed') "
        # Deliberate Astra clusters require an owner decision; automatic
        # splitting must not create fresh model budgets for their children.
        "AND COALESCE(json_extract(job_json,'$.execution_profile'),'luna-edit')='luna-edit' ORDER BY id"
    ).fetchall()
    known_ids = {
        row["id"] for row in connection.execute("SELECT id FROM jobs ORDER BY id").fetchall()
    }
    connection.close()
    parents = []
    children = []
    single_card_reviews = []
    for row in rows:
        job = contract.parse_job(json.loads(row["job_json"]))
        if len(job["cards"]) == 1:
            single_card_reviews.append(row["id"])
            continue
        child_prefix = f"{row['id']}-part-"
        if any(job_id.startswith(child_prefix) for job_id in known_ids):
            continue
        created = split_consumer(database, row["id"], output_dir)
        parents.append(row["id"])
        children.extend(job["job_id"] for job in created)
    return {
        "parents": parents,
        "created": children,
        "single_card_reviews": single_card_reviews,
    }


def split_consumer(database: Path, job_id: str, output_dir: Path) -> list[dict]:
    connection = connect(database)
    create_schema(connection)
    row = connection.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    if row is None:
        connection.close()
        raise ValueError(f"unknown parsed consumer: {job_id}")
    parent = contract.parse_job(json.loads(row["job_json"]))
    if parent["job_kind"] != "parsed-consumer" or row["status"] not in {
        "needs_foundation",
        "failed",
    }:
        connection.close()
        raise ValueError("consumer split requires a blocked parsed consumer")
    if len(parent["cards"]) < 2:
        connection.close()
        raise ValueError("parsed consumer does not contain a splittable card cluster")
    if parent["claims"]["semantic"] or parent["claims"]["serialized_boundaries"]:
        connection.close()
        raise ValueError("parsed consumer with shared semantic claims cannot be split")
    shared_evidence = {
        key: values for key, values in parent["evidence"].items() if key != "set_cases" and values
    }
    if shared_evidence:
        connection.close()
        raise ValueError("parsed consumer with shared evidence cannot be split")
    attributable = {
        path
        for card in parent["cards"]
        for path in implementation_card_paths({**parent, "cards": [card]})
    }
    if not set(parent["path_grant"]["exact"]).issubset(attributable):
        connection.close()
        raise ValueError("parsed consumer has shared paths that cannot be split")
    children = [
        split_consumer_job(parent, card, index)
        for index, card in enumerate(parent["cards"], 1)
    ]
    output_dir = output_dir.resolve()
    output_dir.mkdir(parents=True, exist_ok=True)
    for child in children:
        contract.parse_job(child)
        (output_dir / f"{child['job_id']}.json").write_text(
            store.pretty_json(child), encoding="utf-8"
        )
    with connection:
        connection.execute("DELETE FROM claims WHERE job_id=?", (job_id,))
        changed = connection.execute(
            "UPDATE jobs SET status='split', updated_at=? WHERE id=? AND status=?",
            (now(), job_id, row["status"]),
        ).rowcount
        if changed != 1:
            raise ValueError("review changed while it was being split")
        for child in children:
            insert_job(connection, row["wave_id"], child)
    connection.close()
    return children


def split_consumer_job(parent: dict, card: dict, index: int) -> dict:
    suffix = f"part-{index:02d}"
    job_prefix = parent["job_id"][: 96 - len(suffix) - 1].rstrip("-")
    capability_prefix = parent["capability_id"][: 96 - len(suffix) - 1].rstrip(".-")
    owned_paths = set(implementation_card_paths({**parent, "cards": [card]}))
    exact = sorted(set(parent["path_grant"]["exact"]) & owned_paths)
    required = sorted(set(parent["path_grant"]["required"]) & owned_paths)
    child = {
        **parent,
        "job_id": f"{job_prefix}-{suffix}",
        "capability_id": f"{capability_prefix}.{suffix}",
        "cards": [card],
        "claims": {
            **parent["claims"],
            "source_domains": [
                f"{domain}.{suffix}" for domain in parent["claims"]["source_domains"]
            ],
        },
        "path_grant": {
            "exact": exact,
            "required": required,
            "max_changed_files": len(exact),
        },
        "evidence": {**parent["evidence"], "set_cases": [card["case_id"]]},
    }
    return child


def route_rank(value: str) -> int:
    return {"A": 1, "B": 2, "C": 3, "D": 4, "E": 5}[value]


def plan_promotion(
    database: Path,
    output: Path,
    max_cards: int,
    foundation_evidence_path: Path | None = None,
    requested_jobs: list[str] | None = None,
) -> dict:
    if not 1 <= max_cards <= 32:
        raise ValueError("promotion cohort must contain from 1 through 32 cards")
    connection = connect(database)
    create_schema(connection)
    waves = connection.execute("SELECT * FROM waves ORDER BY created_at").fetchall()
    if len(waves) != 1 or not waves[0]["green_base"]:
        connection.close()
        raise ValueError("promotion requires one green wave")
    rows = connection.execute(
        "SELECT * FROM jobs WHERE status='verified-candidate' ORDER BY priority, id"
    ).fetchall()
    requested = requested_jobs or []
    if len(requested) != len(set(requested)):
        connection.close()
        raise ValueError("promotion selection contains duplicate jobs")
    available = {row["id"] for row in rows}
    missing = sorted(set(requested) - available)
    if missing:
        connection.close()
        raise ValueError(f"verified candidate is not ready: {missing[0]}")
    selected_ids = set(requested)
    if selected_ids:
        rows = [row for row in rows if row["id"] in selected_ids]
    selected = []
    card_count = 0
    for row in rows:
        job = contract.parse_job(json.loads(row["job_json"]))
        if card_count + len(job["cards"]) > max_cards:
            continue
        candidate = json.loads(row["candidate_json"])
        verification = json.loads(row["verification_json"])
        if verification.get("status") != "passed" or verification.get("candidate_commit") != candidate.get("commit"):
            connection.close()
            raise ValueError(f"verified candidate metadata is inconsistent: {job['job_id']}")
        selected.append(
            {
                "job": job,
                "result": json.loads(row["result_json"]),
                "candidate": candidate,
                "verification": verification,
            }
        )
        card_count += len(job["cards"])
    connection.close()
    if not selected:
        raise ValueError("no verified candidates are ready for promotion")
    foundation_evidence = load_foundation_evidence(
        foundation_evidence_path, selected
    )
    manifest = {
        "contract": "card-edit-cohort-v1",
        "schema_version": 1,
        "set_code": waves[0]["set_code"],
        "base_commit": waves[0]["base_commit"],
        "card_count": card_count,
        "foundation_evidence": foundation_evidence,
        "jobs": selected,
    }
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(store.pretty_json(manifest), encoding="utf-8")
    return manifest


def load_foundation_evidence(path: Path | None, jobs: list[dict]) -> dict[str, list[str]]:
    if path is None:
        return {}
    value = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(value, dict):
        raise ValueError("foundation evidence must be a JSON object")
    expected = {
        card["oracle_id"]
        for entry in jobs
        if entry["job"]["job_kind"] == "parsed-consumer"
        for card in entry["job"]["cards"]
    }
    if set(value) != expected:
        missing = sorted(expected - set(value))
        extra = sorted(set(value) - expected)
        detail = f"missing {missing[0]}" if missing else f"unexpected {extra[0]}"
        raise ValueError(f"foundation evidence does not match parsed cards: {detail}")
    for oracle_id, cases in value.items():
        if (
            not isinstance(cases, list)
            or not cases
            or any(
                not isinstance(case_id, str)
                or re.fullmatch(r"foundation\.[a-z0-9_.-]+", case_id) is None
                for case_id in cases
            )
            or len(cases) != len(set(cases))
        ):
            raise ValueError(f"invalid foundation evidence for {oracle_id}")
    return {oracle_id: sorted(cases) for oracle_id, cases in sorted(value.items())}


def finish_promotion(database: Path, report_path: Path) -> None:
    report = json.loads(report_path.read_text(encoding="utf-8"))
    if (
        report.get("contract") != "card-edit-cohort-report-v1"
        or report.get("schema_version") != 1
        or report.get("status") != "passed"
        or not isinstance(report.get("job_ids"), list)
        or not report["job_ids"]
        or len(report["job_ids"]) != len(set(report["job_ids"]))
        or re.fullmatch(r"[0-9a-f]{40}", report.get("head_commit", "")) is None
        or re.fullmatch(r"[0-9a-f]{40}", report.get("tree", "")) is None
    ):
        raise ValueError("promotion report is not a passing cohort")
    connection = connect(database)
    create_schema(connection)
    waves = connection.execute("SELECT * FROM waves ORDER BY created_at").fetchall()
    if (
        len(waves) != 1
        or report.get("base_commit") != waves[0]["base_commit"]
        or report.get("set_code") != waves[0]["set_code"]
    ):
        connection.close()
        raise ValueError("promotion report does not match the queued wave")
    with connection:
        report_digest = store.register_artifact(connection, report_path, "application/json")
        reports.register(connection, report.get("retained_artifacts", []))
        for job_id in report["job_ids"]:
            row = connection.execute(
                "SELECT status FROM jobs WHERE id=?", (job_id,)
            ).fetchone()
            if row is None or row["status"] != "verified-candidate":
                raise ValueError(f"cohort job is not a verified candidate: {job_id}")
            changed = connection.execute(
                "UPDATE jobs SET status='promoted', updated_at=? "
                "WHERE id=? AND status='verified-candidate'",
                (now(), job_id),
            ).rowcount
            if changed != 1:
                raise ValueError(f"cohort job changed during promotion: {job_id}")
            stored_candidate = store.latest_candidate(connection, job_id)
            if stored_candidate is not None:
                connection.execute(
                    "UPDATE candidates SET status='promoted', updated_at=? WHERE id=?",
                    (now(), stored_candidate["id"]),
                )
            store.record_event(
                connection,
                "job",
                job_id,
                "job-promoted",
                {"report_digest": report_digest, "head_commit": report["head_commit"]},
            )
    connection.close()


def implementation_card_paths(job: dict) -> list[str]:
    paths = []
    set_code = job["set_code"]
    for card in job["cards"]:
        oracle_id = card["oracle_id"]
        paths.extend(
            [
                card["case_path"],
                str(Path(card["case_path"]).with_suffix(".check")),
                f"fixtures/card-support/{set_code}/cards/{oracle_id[:2]}/{oracle_id}.json",
            ]
        )
    evidence = (
        "fixtures/cardpacks/unlimited-playtest.evidence"
        if set_code == "2ED"
        else f"fixtures/cardpacks/sets/{set_code}-playtest.evidence"
    )
    return sorted(set(paths + [evidence]))


def serialization_claims_for(matrix: dict) -> list[str]:
    claims = []
    if matrix["representation_change"]:
        claims.append("typed-ir")
    mapping = {
        "semantic_hash": "semantic-hash",
        "artifact_codec": "artifact-codec",
        "rules_text_renderer": "rules-text-renderer",
        "rules_text_decoder": "rules-text-decoder",
        "version_migration": "version-migration",
    }
    claims.extend(claim for key, claim in mapping.items() if matrix[key])
    return claims


def validate_proposed_paths(paths: list[str], set_code: str, route: str) -> list[str]:
    compiler_prefix = "crates/vizier-content-magic-compiler/src/"
    allowed_prefixes = (
        "crates/vizier-compliance/src/content/",
        "crates/vizier-content-magic-compiler/src/",
        "crates/vizier-content-magic/src/",
        "crates/vizier-magic/src/",
        "crates/vizier-rules/src/",
        "compliance/cases/foundation/",
        f"compliance/cases/sets/{set_code}/",
    )
    allowed_exact = {
        "crates/vizier-compliance/src/content.rs",
        "crates/vizier-content-magic/src/artifact.rs",
        "crates/vizier-content-magic/src/hash.rs",
        "crates/vizier-content-magic/src/lib.rs",
        "crates/vizier-content-magic/src/model.rs",
        "crates/vizier-content-magic/src/validate.rs",
        "crates/vizier-magic-state/src/state/characteristics.rs",
        "policy/card-scale-architecture.json",
        "policy/compatibility-versions.json",
        "policy/version-migrations.json",
        "policy/vocabulary-budget.json",
    }
    forbidden_prefixes = (
        "crates/vizier-magic/src/game/command",
        "crates/vizier-magic/src/game/in_flight",
        "crates/vizier-magic/src/game/projection",
        "crates/vizier-magic-state/src/state/hash",
        "crates/vizier-magic-wire/",
        "crates/vizier-client-",
        "crates/vizier-protocol/",
        "fixtures/cardpacks/",
        "fixtures/cards/sets/",
        "proto/",
    )
    checked = []
    active = active_rust_files(ROOT / "crates")
    for value in paths:
        normalized = Path(value).as_posix()
        if value.endswith("/"):
            raise ValueError(f"investigation proposed a directory instead of a file: {value}")
        if route == "A" and normalized == "crates/vizier-content-magic-compiler/src/rules_text_tests.rs":
            raise ValueError("Route A proposal uses the shared rules-text test hotspot")
        if route == "A" and not normalized.startswith(compiler_prefix):
            raise ValueError(f"Route A proposal exceeds compiler ownership: {normalized}")
        if normalized.startswith(forbidden_prefixes):
            raise ValueError(f"investigation proposed a systemic/publication path: {normalized}")
        if normalized not in allowed_exact and not normalized.startswith(allowed_prefixes):
            raise ValueError(f"investigation proposed an unowned path: {normalized}")
        local = ROOT / normalized
        if local.suffix == ".rs" and local.is_file() and local not in active:
            raise ValueError(f"investigation proposed an inactive Rust module: {normalized}")
        checked.append(normalized)
    proposed = set(checked)
    for path in checked:
        if path.startswith("compliance/cases/") and path.endswith(".mtg"):
            companion = str(Path(path).with_suffix(".check"))
            if companion not in proposed:
                raise ValueError(f"investigation proposal omits paired check file: {companion}")
    if not any(path.startswith(compiler_prefix) for path in checked):
        raise ValueError("implementation proposal omits Oracle compiler ownership")
    return checked


def validate_compiler_test_paths(result: dict, paths: list[str]) -> None:
    proposed = set(paths)
    missing = []
    for specification in result["evidence"]["compiler_tests"]:
        package, _, test_filter = specification.partition("::")
        if package != "vizier-content-magic-compiler":
            continue
        module_parts = test_filter.split("::")[:-1]
        if not module_parts:
            continue
        if module_parts[-1] == "tests":
            module_parts.pop()
        if not module_parts:
            continue
        relative = "/".join(module_parts)
        candidates = {
            f"crates/vizier-content-magic-compiler/src/{relative}.rs",
            f"crates/vizier-content-magic-compiler/src/{relative}/mod.rs",
        }
        if proposed.isdisjoint(candidates):
            missing.append(specification)
    if missing:
        raise ValueError(
            "investigation omits the editable owner of compiler tests: "
            + ", ".join(missing)
        )


def validate_serialization_paths(matrix: dict, paths: list[str]) -> None:
    if not matrix["representation_change"]:
        return
    required_exact = {
        "crates/vizier-content-magic/src/artifact.rs",
        "crates/vizier-rules/src/ruleset.rs",
        "policy/compatibility-versions.json",
        "policy/version-migrations.json",
    }
    missing_exact = sorted(required_exact - set(paths))
    if missing_exact:
        raise ValueError(
            "typed representation proposal omits required serialization paths: "
            + ", ".join(missing_exact)
        )
    requirements = {
        "typed representation": lambda path: path in {
            "crates/vizier-content-magic-compiler/src/authoring.rs",
            "crates/vizier-content-magic-compiler/src/ability_spec.rs",
            "crates/vizier-content-magic/src/model.rs",
            "crates/vizier-rules/src/model.rs",
        },
        "semantic hash": lambda path: path.startswith(
            ("crates/vizier-content-magic-compiler/src/hash", "crates/vizier-content-magic/src/hash")
        ),
        "artifact codec": lambda path: path.startswith("crates/vizier-content-magic/src/artifact/"),
        "rules-text renderer": lambda path: path.startswith(
            "crates/vizier-content-magic/src/rules_text/"
        )
        and "render" in Path(path).name
        and "decode" not in Path(path).name,
        "rules-text decoder": lambda path: path.startswith(
            "crates/vizier-content-magic/src/rules_text/decode"
        ),
    }
    missing = [label for label, predicate in requirements.items() if not any(predicate(path) for path in paths)]
    if missing:
        raise ValueError("typed representation proposal omits paths for: " + ", ".join(missing))


def validate_foundation_case_paths(result: dict, paths: list[str]) -> None:
    if result["route"] not in {"B", "C"}:
        return
    proposed_cases = [
        path
        for path in paths
        if path.startswith("compliance/cases/foundation/") and path.endswith(".mtg")
    ]
    if not proposed_cases:
        raise ValueError(
            "typed foundation proposal omits an identity-independent foundation case"
        )
    evidence_slugs = {
        case_id.rsplit(".", 1)[-1].replace("-", "_")
        for case_id in result["evidence"]["foundation_cases"]
    }
    unmatched = [
        path
        for path in proposed_cases
        if Path(path).stem.replace("-", "_") not in evidence_slugs
    ]
    if unmatched:
        raise ValueError(
            "proposed foundation case is missing from evidence: " + ", ".join(unmatched)
        )


def validate_performance_workloads(result: dict, paths: list[str]) -> None:
    if result["route"] not in {"B", "C"}:
        return
    required: set[str] = set()
    if any(
        path == "crates/vizier-magic-state/src/state/characteristics.rs"
        or path.startswith("crates/vizier-magic-state/src/state/characteristics/")
        or path == "crates/vizier-magic/src/game/lingering_static.rs"
        or path.startswith("crates/vizier-magic/src/game/lingering_static/")
        for path in paths
    ):
        required.add("l200")
    missing = sorted(required - set(result["evidence"]["performance_workloads"]))
    if missing:
        raise ValueError(
            "typed foundation proposal omits affected performance workloads: "
            + ", ".join(missing)
        )


def create_schema(connection: sqlite3.Connection) -> None:
    store.create_schema(connection)


def insert_job(connection: sqlite3.Connection, wave_id: str, job: dict) -> None:
    priority = {"typed-foundation": 10, "compiler-cluster": 20, "parsed-consumer": 30, "investigation": 40}[job["job_kind"]]
    stamp = now()
    connection.execute(
        "INSERT INTO jobs(id, wave_id, kind, route, priority, status, job_json, created_at, updated_at) VALUES(?, ?, ?, ?, ?, 'queued', ?, ?, ?)",
        (job["job_id"], wave_id, job["job_kind"], job["route"], priority, store.pretty_json(job), stamp, stamp),
    )
    for claim_key, claim_kind in store.job_requirement_rows(job):
        connection.execute(
            "INSERT INTO claims(claim_key, job_id, claim_kind) VALUES(?, ?, ?)",
            (claim_key, job["job_id"], claim_kind),
        )
    if job["job_kind"] != "investigation":
        for dependency in job["dependencies"]:
            connection.execute(
                "INSERT INTO dependencies(job_id, dependency_id) VALUES(?, ?)",
                (job["job_id"], dependency),
            )
    store.record_job_metadata(connection, job)
    store.record_event(
        connection,
        "job",
        job["job_id"],
        "job-created",
        {"wave_id": wave_id, "kind": job["job_kind"], "route": job["route"]},
    )


def admit_job(database: Path, job_path: Path) -> None:
    job = contract.parse_job(json.loads(job_path.read_text(encoding="utf-8")))
    if job["job_kind"] == "investigation":
        raise ValueError("admit accepts reviewed implementation jobs only")
    connection = connect(database)
    create_schema(connection)
    wave = connection.execute(
        "SELECT id, base_commit, green_base FROM waves WHERE set_code=? "
        "AND base_commit=? ORDER BY created_at DESC LIMIT 1",
        (job["set_code"], job["base_ref"]),
    ).fetchone()
    if wave is None or not wave["green_base"]:
        raise ValueError("implementation jobs require a green wave base")
    if job["base_ref"] != wave["base_commit"]:
        raise ValueError("implementation job base differs from the wave")
    with connection:
        transfer_investigation_claims(connection, job)
        insert_job(connection, wave["id"], job)
    connection.close()


def admit_batch(database: Path, manifest_path: Path) -> None:
    manifest_path = manifest_path.resolve()
    manifest, drafts = load_draft_jobs(manifest_path)
    jobs = [job for _, job in drafts]
    connection = connect(database)
    create_schema(connection)
    waves = connection.execute(
        "SELECT id, set_code, base_commit, green_base FROM waves ORDER BY created_at"
    ).fetchall()
    if (
        len(waves) != 1
        or not waves[0]["green_base"]
        or waves[0]["set_code"] != manifest["set_code"]
        or waves[0]["base_commit"] != manifest["base_commit"]
    ):
        connection.close()
        raise ValueError("reviewed draft batch does not match one green wave")
    try:
        with connection:
            connection.execute(
                "DELETE FROM claims WHERE job_id IN ("
                "SELECT id FROM jobs WHERE kind != 'investigation' "
                "AND status NOT IN ('blocked-base', 'queued', 'leased')"
                ")"
            )
            for job in jobs:
                transfer_investigation_claims(connection, job)
                insert_job(connection, waves[0]["id"], job)
    finally:
        connection.close()


def transfer_investigation_claims(connection: sqlite3.Connection, job: dict) -> None:
    dependencies = set(job["dependencies"])
    for card in job["cards"]:
        claim = f"oracle:{card['oracle_id']}"
        row = connection.execute(
            "SELECT c.job_id, j.status, j.kind FROM claims c JOIN jobs j ON j.id=c.job_id WHERE c.claim_key=?",
            (claim,),
        ).fetchone()
        if row is None:
            continue
        if row["job_id"] not in dependencies or row["kind"] != "investigation" or row["status"] != "investigated":
            raise ValueError(f"Oracle claim is not transferable from {row['job_id']}")
        connection.execute("DELETE FROM claims WHERE claim_key=?", (claim,))


def prove_base(database: Path, report_path: Path) -> None:
    connection = connect(database)
    create_schema(connection)
    waves = connection.execute("SELECT id, base_commit FROM waves").fetchall()
    base_commits = {wave["base_commit"] for wave in waves}
    if not waves or len(base_commits) != 1:
        raise ValueError("prove-base requires queued waves from one base")
    base_commit = next(iter(base_commits))
    validate_green_report(report_path, base_commit)
    with connection:
        report_digest = store.register_artifact(connection, report_path, "application/json")
        for wave in waves:
            connection.execute("UPDATE waves SET green_base=1 WHERE id=?", (wave["id"],))
            connection.execute(
                "UPDATE jobs SET status='queued', updated_at=? "
                "WHERE wave_id=? AND status='blocked-base'",
                (now(), wave["id"]),
            )
            store.record_event(
                connection,
                "wave",
                wave["id"],
                "base-proved",
                {"base_commit": base_commit, "report_digest": report_digest},
            )
    connection.close()


def scoped_claim_ready(connection, row, base):
    """Recheck the staging snapshot under the lease transaction."""
    from card_agent_claim_ready import scoped
    return scoped(connection, row, base)


def claim_job(
    database: Path,
    worker: str,
    kind: str | None,
    lease_seconds: int,
    *,
    authority: str | None = None,
    execution_profile: str = "luna-edit",
    job_ids: list[str] | None = None,
    base_commit: str | None = None,
    job_digests: dict[str, str] | None = None,
    staging_event: int | None = None,
    lane_id: str | None = None,
    generation: int | None = None,
    scope_proposal: str | None = None,
) -> dict | None:
    from card_agent_profiles import resolve as resolve_profile
    resolve_profile(execution_profile)
    if not re.fullmatch(r"[A-Za-z0-9._-]{1,80}", worker):
        raise ValueError("invalid worker identifier")
    if not 60 <= lease_seconds <= 7200:
        raise ValueError("lease must be between 60 and 7200 seconds")
    if job_ids is not None and (not isinstance(job_ids, list) or not 1 <= len(job_ids) <= 32
            or any(not isinstance(value, str) or not re.fullmatch(r"[A-Za-z0-9._-]{1,160}", value)
                   for value in job_ids) or len(set(job_ids)) != len(job_ids)):
        raise ValueError("scoped claim requires 1–32 distinct exact job IDs")
    if base_commit is not None and re.fullmatch(r"[0-9a-f]{40}", base_commit) is None:
        raise ValueError("scoped claim requires an exact base SHA")
    if job_digests is not None and (job_ids is None or set(job_digests) != set(job_ids)
            or any(re.fullmatch(r"[0-9a-f]{64}", value) is None for value in job_digests.values())):
        raise ValueError("scoped claim requires exact selected job digests")
    with closing(connect(database)) as connection:
        create_schema(connection)
        stamp = now()
        job = None
        with connection:
            connection.execute("BEGIN IMMEDIATE")
            store.require_lease_authority(connection, authority)
            if scope_proposal is not None:
                if (authority is not None or execution_profile != "astra-supervise"
                        or job_ids != [scope_proposal] or kind not in {None, "supervisor"}
                        or staging_event is not None or base_commit is not None or job_digests is not None
                        or lane_id is not None or generation is not None):
                    raise ValueError("scope maintenance permits only its exact read-only proposal")
                from card_agent_repair_scope_proposal import require_maintenance_claim
                require_maintenance_claim(connection, scope_proposal)
            else:
                store.reclaim_expired_leases(connection, at=stamp)
            import card_agent_lane_claims as lane_claims
            lane_mode = bool(lane_claims.lanes.list_lanes(connection, authority))
            if scope_proposal is not None:
                import card_agent_fleet_resources as fleet
                if not fleet.available(connection, {'model': 1, 'astra': 1}, authority=authority):
                    return None
            if scope_proposal is None:
                lane_claims.selection(connection, authority, lane_id, generation)
                if not lane_claims.capacity(connection, authority, execution_profile):
                    return None
            if scope_proposal is not None or not store.leasing_paused(connection):
                if staging_event is not None:
                    from card_agent_staging import require_astra_claim
                    require_astra_claim(connection, authority, execution_profile, staging_event,
                                        job_ids, base_commit, job_digests)
                if execution_profile in {"luna-edit", "astra-implement"} and authority is not None and not lane_mode:
                    from card_agent_prefill import claim_scope
                    prefill = claim_scope(connection, authority)
                    if prefill is not None and prefill[0]:
                        if not job_ids or not set(job_ids).issubset(prefill[0]) or base_commit != prefill[1]:
                            label = "Luna" if execution_profile == "luna-edit" else "Astra"
                            raise ValueError(f"initial prefill requires an exact scoped {label} claim")
                        config = json.loads(connection.execute("SELECT config_json FROM canary_runs WHERE id=?", (authority,)).fetchone()[0])
                        job_digests = {job_id: config["initial_prefill"]["jobs"][job_id] for job_id in job_ids}
                parameters: list[object] = [execution_profile]
                kind_clause = ""
                if kind:
                    kind_clause = "AND j.kind = ?"
                    parameters.insert(0, kind)
                scope = ""
                if job_ids is not None:
                    scope += " AND j.id IN (" + ",".join("?" for _ in job_ids) + ")"
                    parameters.extend(job_ids)
                if base_commit is not None:
                    scope += " AND json_extract(j.job_json, '$.base_ref') = ?"
                    parameters.append(base_commit)
                rows = connection.execute(
                    f"""
                    SELECT j.* FROM jobs j
                    WHERE j.status = 'queued' {kind_clause}
                      AND COALESCE(json_extract(j.job_json, '$.execution_profile'), 'luna-edit') = ?
                      {scope}
                      AND NOT EXISTS (
                        SELECT 1 FROM dependencies d
                        LEFT JOIN jobs parent ON parent.id = d.dependency_id
                        WHERE d.job_id = j.id AND COALESCE(parent.status, '') NOT IN ('verified-candidate', 'promoted', 'investigated')
                      )
                    ORDER BY j.priority, j.id
                    """,
                    parameters,
                ).fetchall()
                if job_digests is not None:
                    from card_agent_prefill import digest
                    if any(digest(json.loads(value["job_json"])) != job_digests[value["id"]] for value in rows):
                        raise ValueError("initial prefill job changed before claim")
                from card_agent_claim_ready import ready as claim_ready
                row = next((value for value in rows
                            if claim_ready(connection, value, authority, lane_id=lane_id, generation=generation,
                                scope_proposal=scope_proposal,
                                scoped_base=base_commit if job_ids is not None else None)), None)
                if row is not None:
                    expiry = (
                        datetime.now(timezone.utc) + timedelta(seconds=lease_seconds)
                    ).isoformat()
                    changed = connection.execute(
                        "UPDATE jobs SET status='leased', worker=?, lease_expires_at=?, "
                        "updated_at=? WHERE id=? AND status='queued'",
                        (worker, expiry, stamp, row["id"]),
                    ).rowcount
                    if changed != 1:
                        raise ValueError(f"job changed while leasing: {row['id']}")
                    store.record_event(
                        connection,
                        "job",
                        row["id"],
                        "job-leased",
                        {"worker": worker, "lease_expires_at": expiry,
                         **({"lane": lane_claims.context(connection, row["id"])} if lane_mode else {})},
                    )
                    if scope_proposal is not None:
                        store.record_event(connection, "job", row["id"], "scope-maintenance-leased",
                                           {"worker": worker, "queue_remains_paused": True})
                    job = json.loads(row["job_json"])
        return job


def finish_job(
    database: Path,
    job_id: str,
    worker: str,
    result_path: Path,
    candidate_path: Path | None = None,
    attempt_id: str | None = None,
    *,
    attempt_state: dict | None = None,
) -> None:
    with closing(connect(database)) as connection, connection:
        connection.execute("BEGIN IMMEDIATE")
        _finish_job_in_transaction(connection, job_id, worker, result_path, candidate_path, attempt_id, attempt_state)


def retained_draft_continuation(database, job_id, worker, attempt_id):
    from card_agent_draft_queue import retained_draft_continuation as continuation
    return continuation(database, job_id, worker, attempt_id)


def retain_failed_draft(database, job_id, worker, attempt_id, checkpoint_path):
    from card_agent_draft_queue import retain_failed_draft as retain
    return retain(database, job_id, worker, attempt_id, checkpoint_path)


def _finish_job_in_transaction(connection, job_id, worker, result_path, candidate_path, attempt_id, attempt_state):
    if attempt_id is not None:
        store.require_attempt_lease(connection, job_id, worker, attempt_id)
    if attempt_state is not None:
        if attempt_id is None:
            raise ValueError("attempt state requires an attempt identity")
        store.update_attempt_in_transaction(connection, attempt_id, attempt_state["stage"], attempt_state)
    row = connection.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    if row is None or row["status"] != "leased" or row["worker"] != worker:
        raise ValueError("worker does not own this live lease")
    job = json.loads(row["job_json"])
    if attempt_id is not None:
        attempt = connection.execute(
            "SELECT job_id, stage, state_json FROM attempts WHERE id=?", (attempt_id,)
        ).fetchone()
        if attempt is None or attempt["job_id"] != job_id:
            raise ValueError("attempt does not belong to the leased job")
        if attempt["stage"] not in store.TERMINAL_ATTEMPT_STATES:
            raise ValueError("attempt has not reached a terminal stage")
    result = contract.parse_result(json.loads(result_path.read_text(encoding="utf-8")), job)
    if attempt_id is not None:
        state = attempt_state if attempt_state is not None else json.loads(attempt["state_json"])
        if state.get("draft_checkpoint") is not None:
            from card_agent_draft_queue import register_terminal_draft
            register_terminal_draft(connection, {
                "worker": worker, "attempt_id": attempt_id, "draft_checkpoint": state["draft_checkpoint"],
            }, job, result)
    candidate_json = None
    if candidate_path is not None:
        candidate = json.loads(candidate_path.read_text(encoding="utf-8"))
        if (
            candidate.get("contract") != "card-edit-candidate-v1"
            or candidate.get("job_id") != job_id
            or candidate.get("base_commit") != job["base_ref"]
        ):
            raise ValueError("candidate does not match the leased job")
        bundle = Path(candidate["bundle"])
        if not bundle.is_file() or store.sha256(bundle) != candidate["bundle_sha256"]:
            raise ValueError("candidate bundle is missing or has the wrong digest")
        candidate_json = store.pretty_json(candidate)
    if job["job_kind"] != "investigation" and result["decision"] == "completed" and candidate_json is None:
        raise ValueError("completed implementation result requires an immutable candidate")
    status = {
        "completed": "investigated" if job["job_kind"] == "investigation" else "candidate-unverified",
        "needs_foundation": "needs_foundation",
        "needs_review": "needs_review",
        "refused": "refused",
    }[result["decision"]]
    with connection:
        changed = connection.execute(
            "UPDATE jobs SET status=?, result_json=?, candidate_json=?, worker=NULL, "
            "lease_expires_at=NULL, updated_at=? "
            "WHERE id=? AND status='leased' AND worker=?",
            (status, store.pretty_json(result), candidate_json, now(), job_id, worker),
        ).rowcount
        if changed != 1:
            raise ValueError("job changed while recording its result")
        candidate_id = None
        if candidate_path is not None:
            candidate_id = store.record_candidate(connection, job_id, attempt_id, candidate)
        store.register_artifact(connection, result_path, "application/json")
        store.record_event(
            connection,
            "job",
            job_id,
            "job-finished",
            {"status": status, "attempt_id": attempt_id, "candidate_id": candidate_id},
        )
def claim_validation(
    database: Path,
    worker: str,
    lease_seconds: int,
    *,
    authority: str | None = None,
    lane_id: str | None = None,
    generation: int | None = None,
) -> dict | None:
    if re.fullmatch(r"[A-Za-z0-9._-]{1,80}", worker) is None:
        raise ValueError("invalid validation worker identifier")
    if not 60 <= lease_seconds <= 7200:
        raise ValueError("validation lease must be between 60 and 7200 seconds")
    with closing(connect(database)) as connection:
        create_schema(connection)
        stamp = now()
        claimed = None
        with connection:
            connection.execute("BEGIN IMMEDIATE")
            store.require_lease_authority(connection, authority)
            store.reclaim_expired_leases(connection, at=stamp)
            import card_agent_lane_claims as lane_claims
            lane_claims.selection(connection, authority, lane_id, generation)
            if not lane_claims.validation_capacity(connection, authority):
                return None
            if not store.leasing_paused(connection):
                rows = connection.execute(
                    "SELECT * FROM jobs WHERE status='candidate-unverified' "
                    "ORDER BY priority, id"
                ).fetchall()
                row = next((value for value in rows if lane_claims.ready(
                    connection, value, authority, lane_id=lane_id, generation=generation)), None)
                if row is not None:
                    expiry = (
                        datetime.now(timezone.utc) + timedelta(seconds=lease_seconds)
                    ).isoformat()
                    changed = connection.execute(
                        "UPDATE jobs SET status='validating', validation_worker=?, "
                        "validation_lease_expires_at=?, updated_at=? "
                        "WHERE id=? AND status='candidate-unverified'",
                        (worker, expiry, stamp, row["id"]),
                    ).rowcount
                    if changed != 1:
                        raise ValueError(
                            f"job changed while leasing validation: {row['id']}"
                        )
                    candidate = json.loads(row["candidate_json"])
                    job = json.loads(row["job_json"])
                    job["base_commit"] = candidate["base_commit"]
                    job["allowed_paths"] = job["path_grant"]["exact"]
                    validation_id = None
                    stored_candidate = store.latest_candidate(connection, row["id"])
                    if stored_candidate is None and lane_claims.lanes.job_membership(connection, row["id"]):
                        raise ValueError("lane validation requires a durable candidate")
                    if stored_candidate is not None:
                        number = connection.execute(
                            "SELECT COALESCE(MAX(validation_number), 0) + 1 "
                            "FROM validations WHERE candidate_id=?",
                            (stored_candidate["id"],),
                        ).fetchone()[0]
                        validation_id = f"{stored_candidate['id']}:v{number}"
                        connection.execute(
                            "INSERT INTO validations(id, candidate_id, validation_number, "
                            "worker, status, lease_expires_at, created_at, updated_at) "
                            "VALUES(?, ?, ?, ?, 'leased', ?, ?, ?)",
                            (
                                validation_id,
                                stored_candidate["id"],
                                number,
                                worker,
                                expiry,
                                stamp,
                                stamp,
                            ),
                        )
                        store.record_event(
                            connection,
                            "validation",
                            validation_id,
                            "validation-leased",
                            {"candidate_id": stored_candidate["id"], "worker": worker,
                             **({"lane": lane_claims.context(connection, row["id"])}
                                if lane_claims.lanes.job_membership(connection, row["id"]) else {})},
                        )
                        lane_claims.require_validation(connection, row["id"], worker, validation_id, at=stamp)
                    claimed = {
                        "job": job,
                        "candidate": candidate,
                        "validation_id": validation_id,
                    }
        return claimed


def finish_validation(
    database: Path, job_id: str, worker: str, report_path: Path, *, validation_id: str | None = None
) -> None:
    report = json.loads(report_path.read_text(encoding="utf-8"))
    with closing(connect(database)) as connection, connection:
        from card_agent_lane_claims import require_validation
        connection.execute("BEGIN IMMEDIATE")
        validation = require_validation(connection, job_id, worker, validation_id)
        row = connection.execute("SELECT candidate_json FROM jobs WHERE id=?", (job_id,)).fetchone()
        candidate = json.loads(row["candidate_json"])
        if (
            report.get("contract") != "card-edit-verification-v1"
            or report.get("status") != "passed"
            or report.get("job_id") != job_id
            or report.get("candidate_commit") != candidate["commit"]
            or report.get("bundle_sha256") != candidate["bundle_sha256"]
        ):
            raise ValueError("verification report does not prove the leased candidate")
        reports.register(connection, report.get("retained_artifacts", []))
        stamp = now()
        changed = connection.execute(
            "UPDATE jobs SET status='verified-candidate', verification_json=?, "
            "validation_worker=NULL, validation_lease_expires_at=NULL, updated_at=? "
            "WHERE id=? AND status='validating' AND validation_worker=?",
            (store.pretty_json(report), stamp, job_id, worker),
        ).rowcount
        if changed != 1:
            raise ValueError("job changed while recording validation")
        if validation is not None:
            digest = store.register_artifact(connection, report_path, "application/json")
            connection.execute(
                "UPDATE validations SET status='passed', report_digest=?, result_json=?, "
                "lease_expires_at=NULL, updated_at=?, finished_at=? WHERE id=? AND status='leased'",
                (digest, store.pretty_json(report), stamp, stamp, validation["id"]),
            )
            connection.execute(
                "UPDATE candidates SET status='verified', updated_at=? WHERE id=?",
                (stamp, validation["candidate_id"]),
            )
            store.record_event(
                connection, "validation", validation["id"], "validation-passed",
                {"candidate_id": validation["candidate_id"], "report_digest": digest},
            )
        store.record_event(connection, "job", job_id, "job-verified", {
            "worker": worker, **({"validation_id": validation["id"]} if validation else {}),
        })


def fail_validation(
    database: Path, job_id: str, worker: str, reason: str, *, logs: tuple[Path, ...] | list[Path] = (),
    artifacts: tuple[Path, ...] | list[Path] = (), validation_id: str | None = None,
) -> None:
    if not 1 <= len(reason) <= 2000:
        raise ValueError("validation failure reason is invalid")
    with closing(connect(database)) as connection, connection:
        connection.execute("BEGIN IMMEDIATE")
        from card_agent_lane_claims import require_validation
        validation = require_validation(connection, job_id, worker, validation_id)
        retained = [store.register_artifact(connection, path, "text/plain") for path in logs]
        retained_artifacts = reports.register(connection, [reports.describe(path) for path in artifacts])
        stamp = now()
        changed = connection.execute(
            "UPDATE jobs SET status='verification-failed', failure_reason=?, "
            "validation_worker=NULL, validation_lease_expires_at=NULL, updated_at=? "
            "WHERE id=? AND status='validating' AND validation_worker=?",
            (reason, stamp, job_id, worker),
        ).rowcount
        if changed != 1:
            raise ValueError("job changed while recording validation failure")
        if validation is not None:
            connection.execute(
                "UPDATE validations SET status='failed', failure_reason=?, "
                "lease_expires_at=NULL, updated_at=?, finished_at=? WHERE id=? AND status='leased'",
                (reason, stamp, stamp, validation["id"]),
            )
            store.record_event(
                connection, "validation", validation["id"], "validation-failed",
                {"reason": reason, "log_artifacts": retained, "retained_artifacts": retained_artifacts},
            )
        store.record_event(
            connection, "job", job_id, "job-verification-failed",
            {"worker": worker, "reason": reason, "log_artifacts": retained,
             "retained_artifacts": retained_artifacts, **({"validation_id": validation["id"]} if validation else {})},
        )


def fail_job(
    database: Path,
    job_id: str,
    worker: str,
    reason: str,
    attempt_id: str | None = None,
) -> None:
    if not 1 <= len(reason) <= 2000:
        raise ValueError("failure reason is invalid")
    with closing(connect(database)) as connection, connection:
        connection.execute("BEGIN IMMEDIATE")
        _fail_job_in_transaction(connection, job_id, worker, reason, attempt_id)


def _fail_job_in_transaction(connection, job_id, worker, reason, attempt_id):
    if attempt_id is not None:
        store.require_attempt_lease(connection, job_id, worker, attempt_id)
    row = connection.execute("SELECT status, worker FROM jobs WHERE id=?", (job_id,)).fetchone()
    if row is None or row["status"] != "leased" or row["worker"] != worker:
        raise ValueError("worker does not own this live lease")
    with connection:
        if attempt_id is not None:
            store.fail_attempt_if_live(connection, attempt_id, reason)
        changed = connection.execute(
            "UPDATE jobs SET status='failed', failure_reason=?, worker=NULL, "
            "lease_expires_at=NULL, updated_at=? "
            "WHERE id=? AND status='leased' AND worker=?",
            (reason, now(), job_id, worker),
        ).rowcount
        if changed != 1:
            raise ValueError("job changed while recording its failure")
        store.record_event(
            connection,
            "job",
            job_id,
            "job-failed",
            {"worker": worker, "attempt_id": attempt_id, "reason": reason},
        )
def release_lease(
    database: Path, job_id: str, worker: str, *, validation: bool = False, validation_id: str | None = None
) -> None:
    if validation_id is not None and not validation:
        raise ValueError("validation identity requires validation release")
    with closing(connect(database)) as connection, connection:
        connection.execute("BEGIN IMMEDIATE")
        _release_lease_in_transaction(connection, job_id, worker, validation, validation_id)


def _release_lease_in_transaction(connection, job_id, worker, validation, validation_id):
    row = connection.execute(
        """
        SELECT j.*, w.green_base FROM jobs j
        JOIN waves w ON w.id=j.wave_id WHERE j.id=?
        """,
        (job_id,),
    ).fetchone()
    status = "validating" if validation else "leased"
    owner_field = "validation_worker" if validation else "worker"
    if row is None or row["status"] != status or row[owner_field] != worker:
        raise ValueError("worker does not own this live lease")
    if validation:
        from card_agent_lanes import job_membership
        lane_tables = connection.execute("SELECT 1 FROM sqlite_master WHERE type='table' AND name='lane_jobs'").fetchone()
        if validation_id is not None or (lane_tables and job_membership(connection, job_id)):
            from card_agent_lane_claims import require_validation_identity
            require_validation_identity(connection, job_id, worker, validation_id)
        target = "candidate-unverified"
        assignments = (
            "status=?, validation_worker=NULL, "
            "validation_lease_expires_at=NULL, updated_at=?"
        )
    else:
        target = (
            "queued"
            if row["kind"] == "investigation" or row["green_base"]
            else "blocked-base"
        )
        assignments = "status=?, worker=NULL, lease_expires_at=NULL, updated_at=?"
    if validation:
        stamp = now()
        validations = connection.execute(
            "SELECT v.id FROM validations v JOIN candidates c ON c.id=v.candidate_id "
            "WHERE c.job_id=? AND v.worker=? AND v.status='leased' AND (? IS NULL OR v.id=?) ORDER BY v.id",
            (job_id, worker, validation_id, validation_id),
        ).fetchall()
        for item in validations:
            connection.execute(
                "UPDATE validations SET status='released', lease_expires_at=NULL, "
                "failure_reason='validation lease released', updated_at=?, "
                "finished_at=? WHERE id=? AND status='leased'",
                (stamp, stamp, item["id"]),
            )
            store.record_event(
                connection,
                "validation",
                item["id"],
                "validation-lease-released",
                {"job_id": job_id, "worker": worker},
            )
    else:
        for attempt in connection.execute(
            "SELECT id FROM attempts WHERE job_id=? AND stage IN (?, ?, ?, ?, ?) "
            "ORDER BY attempt_number",
            (job_id, *sorted(store.LIVE_ATTEMPT_STATES)),
        ).fetchall():
            store.fail_attempt_if_live(
                connection, attempt["id"], "job lease released by operator"
            )
    changed = connection.execute(
        f"UPDATE jobs SET {assignments} "
        f"WHERE id=? AND status=? AND {owner_field}=?",
        (target, now(), job_id, status, worker),
    ).rowcount
    if changed != 1:
        raise ValueError("job changed while releasing its lease")
    store.record_event(
        connection,
        "job",
        job_id,
        "validation-lease-released" if validation else "job-lease-released",
        {"worker": worker, "target": target, **({"validation_id": validation_id} if validation_id else {})},
    )


def retry_job(
    database: Path,
    job_id: str,
    *,
    automatic_limit: int | None = None,
    resume_candidate: str | None = None,
    validation_id: str | None = None,
    reason: str | None = None,
    scope_amendment: Path | None = None,
    repo: Path = ROOT,
) -> None:
    validate_automatic_retry_limit(automatic_limit)
    reviewed_candidate = any(value is not None for value in (resume_candidate, validation_id, reason, scope_amendment))
    if reviewed_candidate and (automatic_limit is not None or not all((resume_candidate, validation_id, reason))):
        raise ValueError("manual candidate retry requires candidate, latest validation and operator reason together")
    connection = connect(database)
    row = connection.execute(
        """
        SELECT j.*, w.green_base FROM jobs j
        JOIN waves w ON w.id=j.wave_id WHERE j.id=?
        """,
        (job_id,),
    ).fetchone()
    retryable_status = {"failed", "verification-failed"} | ({"candidate-unverified"} if reviewed_candidate else set())
    if row is None or row["status"] not in retryable_status:
        connection.close()
        raise ValueError("only failed jobs can be retried")
    if automatic_limit is not None and connection.execute(
            "SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? AND event_type='candidate-retry-authorized'",
            (job_id,)).fetchone():
        connection.close()
        raise ValueError("reviewed candidate continuation cannot authorize another automatic editor retry")
    prepared = None
    if reviewed_candidate:
        from card_agent_draft_queue import prepare_candidate_retry
        try:
            arguments = (connection, job_id, resume_candidate, validation_id, reason, repo, database.parent / "candidate-retries")
            prepared = prepare_candidate_retry(*arguments, scope_amendment=scope_amendment) if scope_amendment is not None else prepare_candidate_retry(*arguments)
        except BaseException:
            connection.close()
            raise
    target = (
        "queued"
        if row["kind"] == "investigation" or row["green_base"]
        else "blocked-base"
    )
    with connection:
        if prepared is not None:
            from card_agent_draft_queue import authorize_candidate_retry
            connection.execute("BEGIN IMMEDIATE")
            authorize_candidate_retry(connection, job_id, prepared, repo)
        automatic_assignment = (
            ", automatic_edit_retries=automatic_edit_retries+1"
            if automatic_limit is not None
            else ""
        )
        automatic_predicate = (
            " AND automatic_edit_retries<?" if automatic_limit is not None else ""
        )
        validation_assignment = ", automatic_validation_retries=0" if automatic_limit is not None else ""
        parameters = [target, now(), job_id, row["status"]]
        if automatic_limit is not None:
            parameters.append(automatic_limit)
        changed = connection.execute(
            f"""
            UPDATE jobs SET status=?, worker=NULL, lease_expires_at=NULL,
              result_json=NULL, candidate_json=NULL, failure_reason=NULL,
              validation_worker=NULL, validation_lease_expires_at=NULL,
              verification_json=NULL,
              updated_at=?{automatic_assignment}{validation_assignment} WHERE id=? AND status=?
              {automatic_predicate}
            """,
            parameters,
        ).rowcount
        if changed != 1:
            raise ValueError("automatic edit retry budget is exhausted")
        store.record_event(
            connection,
            "job",
            job_id,
            "job-retried",
            {"target": target, "automatic": automatic_limit is not None},
        )
    connection.close()


def retry_validation(
    database: Path,
    job_id: str,
    *,
    automatic_limit: int | None = None,
) -> None:
    validate_automatic_retry_limit(automatic_limit)
    connection = connect(database)
    row = connection.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    if (
        row is None
        or row["status"] != "verification-failed"
        or row["candidate_json"] is None
    ):
        connection.close()
        raise ValueError("only a failed validation with a candidate can be retried")
    with connection:
        automatic_assignment = (
            ", automatic_validation_retries=automatic_validation_retries+1"
            if automatic_limit is not None
            else ""
        )
        automatic_predicate = (
            " AND automatic_validation_retries<?"
            if automatic_limit is not None
            else ""
        )
        parameters = [now(), job_id]
        if automatic_limit is not None:
            parameters.append(automatic_limit)
        changed = connection.execute(
            f"""
            UPDATE jobs SET status='candidate-unverified', failure_reason=NULL,
              validation_worker=NULL, validation_lease_expires_at=NULL,
              verification_json=NULL, updated_at=?{automatic_assignment}
              WHERE id=? AND status='verification-failed'
              {automatic_predicate}
            """,
            parameters,
        ).rowcount
        if changed != 1:
            raise ValueError("automatic validation retry budget is exhausted")
        store.record_event(
            connection,
            "job",
            job_id,
            "validation-retried",
            {"automatic": automatic_limit is not None},
        )
    connection.close()


def validate_automatic_retry_limit(value: int | None) -> None:
    if value is not None and not 1 <= value <= 3:
        raise ValueError("automatic retry limit must be from 1 through 3")


def retry_terminal(database: Path, job_id: str, reason: str) -> None:
    if not 1 <= len(reason.strip()) <= 500:
        raise ValueError("terminal retry reason is invalid")
    connection = connect(database)
    try:
        with connection:
            connection.execute("BEGIN IMMEDIATE")
            store.require_lease_authority(connection, None)
            if not store.leasing_paused(connection) or store.live_lease_count(connection):
                raise ValueError("terminal retry requires a paused, quiescent queue")
            row = connection.execute(
                "SELECT j.*, w.green_base FROM jobs j JOIN waves w ON w.id=j.wave_id WHERE j.id=?",
                (job_id,),
            ).fetchone()
            if row is None or row["status"] not in {"needs_foundation", "needs_review", "refused", "failed"}:
                raise ValueError("only a terminal classification can be retried")
            if connection.execute("SELECT 1 FROM candidates WHERE job_id=?", (job_id,)).fetchone():
                raise ValueError("terminal retry cannot replace a candidate")
            if connection.execute("SELECT 1 FROM events WHERE entity_type='job' AND entity_id=? "
                                  "AND event_type='terminal-retry-authorized'", (job_id,)).fetchone():
                raise ValueError("terminal retry budget exhausted")
            target = "queued" if row["kind"] == "investigation" or row["green_base"] else "blocked-base"
            store.record_event(connection, "job", job_id, "terminal-retry-authorized", {
                "reason": reason, "prior_job": dict(row), "target": target,
            })
            connection.execute(
                """
                UPDATE jobs SET status=?, worker=NULL, lease_expires_at=NULL,
                  result_json=NULL, candidate_json=NULL, failure_reason=NULL,
                  validation_worker=NULL, validation_lease_expires_at=NULL,
                  verification_json=NULL, updated_at=? WHERE id=? AND status=?
                """,
                (target, now(), job_id, row["status"]),
            )
    finally:
        connection.close()


def retry_invalid_investigation(database: Path, job_id: str) -> None:
    connection = connect(database)
    row = connection.execute("SELECT * FROM jobs WHERE id=?", (job_id,)).fetchone()
    if row is None or row["kind"] != "investigation" or row["status"] != "investigated":
        connection.close()
        raise ValueError("retry-invalid requires an investigated legacy handoff")
    try:
        draft_implementation_values(
            json.loads(row["job_json"]), json.loads(row["result_json"])
        )
    except (KeyError, TypeError, ValueError, json.JSONDecodeError):
        pass
    else:
        connection.close()
        raise ValueError("investigation handoff is still materializable")
    with connection:
        connection.execute(
            """
            UPDATE jobs SET status='queued', worker=NULL, lease_expires_at=NULL,
              result_json=NULL, candidate_json=NULL, failure_reason=NULL,
              validation_worker=NULL, validation_lease_expires_at=NULL,
              verification_json=NULL, updated_at=?
              WHERE id=? AND status='investigated'
            """,
            (now(), job_id),
        )
    connection.close()


def show_status(database: Path) -> None:
    connection = connect(database)
    create_schema(connection)
    rows = connection.execute(
        "SELECT kind, status, COUNT(*) AS count FROM jobs GROUP BY kind, status ORDER BY kind, status"
    ).fetchall()
    if not rows:
        print("queue is empty")
    for row in rows:
        print(f"{row['kind']:20} {row['status']:18} {row['count']:4}")
    connection.close()


def connect(path: Path) -> sqlite3.Connection:
    return store.connect(path)


def chunks(values: list, size: int) -> list[list]:
    return [values[index : index + size] for index in range(0, len(values), size)]


def slugify(value: str) -> str:
    normalized = unicodedata.normalize("NFKD", value).encode("ascii", "ignore").decode()
    return re.sub(r"[^a-z0-9]+", "-", normalized.lower()).strip("-")


def git_status(arguments: tuple[str, ...], cwd: Path = ROOT) -> int:
    return subprocess.run(
        ("git", *arguments),
        cwd=cwd,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    ).returncode


def now() -> str:
    return datetime.now(timezone.utc).isoformat()


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, KeyError, json.JSONDecodeError, sqlite3.Error, subprocess.CalledProcessError) as error:
        print(f"card-agent coordinator failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
