#!/usr/bin/env python3
"""Reconstruct and independently verify one immutable card candidate."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import resource
import subprocess
import sys
import tempfile
import time

import card_agent_contract as contract
import card_agent_provenance as provenance
import card_agent_reports as reports
import card_agent_validation_publication as validation_publication
from card_agent_resources import maximum_resident_kib, timed_command, verification_environment
from card_agent_resources import exclusive_check_lock, require_capacity
from card_agent_process import OperationalFailure, OPERATIONAL_EXIT, bounded_run
from card_agent_snapshots import materialize as materialize_snapshots
from card_agent_cache_cleanup import record_slot_use
from card_agent_process import git
import card_agent_store as store
from card_agent_paths import ROOT


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--slot", required=True, type=Path)
    parser.add_argument("--job", required=True, type=Path)
    parser.add_argument("--candidate", required=True, type=Path)
    parser.add_argument("--report", required=True, type=Path)
    parser.add_argument("--database", type=Path)
    parser.add_argument("--validation-id")
    parser.add_argument("--worker")
    arguments = parser.parse_args()
    if arguments.report.exists() or arguments.report.with_suffix(".log").exists():
        raise ValueError("verification report and log must be new paths")
    arguments.report.parent.mkdir(parents=True, exist_ok=True)
    report = verify(
        arguments.slot.resolve(), arguments.job, arguments.candidate,
        log_path=arguments.report.with_suffix(".log"),
        database=arguments.database, validation_id=arguments.validation_id, worker=arguments.worker,
    )
    arguments.report.write_text(store.pretty_json_ascii(report), encoding="utf-8")
    print(arguments.report)
    return 0


def verify(slot: Path, job_path: Path, candidate_path: Path, *, log_path: Path | None = None,
           database: Path | None = None, validation_id: str | None = None,
           worker: str | None = None) -> dict:
    if any(value is not None for value in (database, validation_id, worker)) and not all(
        value is not None for value in (database, validation_id, worker)
    ):
        raise ValueError("validation authority requires database, validation ID and worker")
    job = json.loads(job_path.read_text(encoding="utf-8"))
    if job.get("contract") != contract.JOB_CONTRACT or job.get("base_commit") is None:
        raise ValueError("verifier requires the runner-resolved card-edit job")
    candidate = json.loads(candidate_path.read_text(encoding="utf-8"))
    validate_candidate(candidate, job)
    require_capacity(ROOT, slot)
    slot.mkdir(parents=True, exist_ok=True)
    lock_path = slot / "slot.lock"
    with exclusive_check_lock(lock_path), record_slot_use(slot):
        worktree = prepare_slot(slot, job["base_commit"], candidate)
        link_snapshots(worktree)
        if log_path is None:
            log_path = Path(tempfile.mkdtemp(prefix="verification-", dir=slot)) / "verification.log"
        retained = []
        started = time.monotonic()
        before = resource.getrusage(resource.RUSAGE_CHILDREN)
        with log_path.open("w", encoding="utf-8") as log:
            run_checked(
                (
                    sys.executable,
                    str(ROOT / "scripts" / "card-agent-tools.py"),
                    "candidate-audit",
                ),
                worktree,
                log,
                job_path,
            )
            run_checked(
                (sys.executable, str(ROOT / "scripts" / "card-agent-tools.py"), "check"),
                worktree,
                log,
                job_path,
            )
            require_unchanged_candidate(worktree, candidate)
            if job["job_kind"] == "compiler-cluster":
                run_checked(
                    (
                        "cargo",
                        "clippy",
                        "--locked",
                        "-p",
                        "vizier-content-magic",
                        "-p",
                        "vizier-content-magic-compiler",
                        "--all-targets",
                        "--all-features",
                        "--",
                        "-D",
                        "warnings",
                    ),
                    worktree,
                    log,
                    job_path,
                )
            elif job["job_kind"] == "typed-foundation":
                from card_agent_validation_authority import resolver
                with validation_publication.prepared(
                    worktree, log_path.parent, candidate,
                    lambda command: run_checked(command, worktree, log, job_path),
                    jobs=[job],
                    resolve_characterization_authority=resolver(
                        database, validation_id, worker, worktree, job, candidate),
                ) as publication_artifacts:
                    command = reports.gate_command(log_path.parent, fast=True)
                    run_checked(command, worktree, log, job_path)
                    retained.extend([*publication_artifacts, reports.gate_report(command, required=True)])
                    for command in performance_commands(
                        worktree, log_path.parent, job["evidence"]["performance_workloads"]
                    ):
                        run_checked(command, worktree, log, job_path)
                        if "--output" in command:
                            retained.append(reports.describe(Path(command[command.index("--output") + 1])))
        require_unchanged_candidate(worktree, candidate)
        after = resource.getrusage(resource.RUSAGE_CHILDREN)
        return {
            "contract": "card-edit-verification-v1",
            "schema_version": 1,
            "job_id": job["job_id"],
            "base_commit": job["base_commit"],
            "candidate_commit": candidate["commit"],
            "candidate_tree": candidate["tree"],
            "bundle_sha256": candidate["bundle_sha256"],
            "slot": str(slot),
            "status": "passed",
            "elapsed_seconds": round(time.monotonic() - started, 3),
            "child_user_seconds": round(after.ru_utime - before.ru_utime, 3),
            "child_system_seconds": round(after.ru_stime - before.ru_stime, 3),
            "maximum_resident_kib": maximum_resident_kib(after),
            "log_sha256": store.sha256(log_path),
            "retained_artifacts": [reports.describe(log_path), *retained],
        }


def require_unchanged_candidate(worktree: Path, candidate: dict) -> None:
    """Checks may not repair the submitted tree and credit its original bundle."""
    if (git(worktree, *("rev-parse", "--abbrev-ref", "HEAD")) != "HEAD"
            or git(worktree, *("rev-parse", "HEAD")) != candidate["commit"]
            or git(worktree, *("rev-parse", "HEAD^{tree}")) != candidate["tree"]
            or git(worktree, *("write-tree",)) != candidate["tree"]
            or git(worktree, *("status", "--porcelain", "--untracked-files=all"))):
        raise ValueError("validation changed the immutable candidate HEAD, tree, index or files; slot retained")


def validate_candidate(candidate: dict, job: dict) -> None:
    from card_agent_profiles import resolve as resolve_profile, trusted_role_execution
    role = job.get("execution_profile", "luna-edit")
    resolve_profile(role)
    execution = candidate.get("execution")
    if execution is not None or role != "luna-edit":
        # The validator checks the recorded binding, not its own host's selection.
        if not trusted_role_execution(role, execution):
            raise ValueError("candidate execution does not match its trusted model profile")
    if (
        candidate.get("contract") != "card-edit-candidate-v1"
        or candidate.get("job_id") != job["job_id"]
        or candidate.get("base_commit") != job["base_commit"]
    ):
        raise ValueError("candidate metadata does not match its resolved job")
    if job.get("executor_provenance") is not None and (
        candidate.get("executor_provenance") != job["executor_provenance"]
    ):
        raise ValueError("candidate provenance does not match its resolved job")
    provenance.validate(candidate.get("executor_provenance"), ROOT, job["job_kind"])
    bundle = Path(candidate["bundle"])
    if not bundle.is_file() or store.sha256(bundle) != candidate["bundle_sha256"]:
        raise ValueError("candidate bundle is missing or corrupt")


def performance_commands(
    worktree: Path, slot: Path, workloads: list[str]
) -> list[tuple[str, ...]]:
    if not workloads:
        return []
    binary = worktree / "target" / "release" / "runtime_perf"
    commands: list[tuple[str, ...]] = [
        (
            "cargo",
            "build",
            "--locked",
            "--release",
            "-p",
            "vizier-magic",
            "--features",
            "performance-harness",
            "--bin",
            "runtime_perf",
        )
    ]
    for workload in workloads:
        commands.append(
            (
                sys.executable,
                str(ROOT / "scripts" / "runtime_performance.py"),
                "--source-root",
                str(worktree),
                "--binary",
                str(binary),
                "--quick",
                "--enforce-budgets",
                "--workload",
                workload,
                "--output",
                str(slot / f"performance-{workload}.json"),
            )
        )
    return commands


def prepare_slot(slot: Path, base: str, candidate: dict) -> Path:
    worktree = slot / "worktree"
    if not worktree.exists():
        git(ROOT, *("worktree", "add", "--detach", str(worktree), base))
    elif git(worktree, *("status", "--short")):
        raise ValueError("validation slot contains uncommitted files")
    git(worktree, *("switch", "--detach", base))
    git(worktree, *("fetch", candidate["bundle"], candidate["commit"]))
    require_candidate_topology(worktree, candidate["commit"], base)
    git(worktree, *("switch", "--detach", candidate["commit"]))
    if git(worktree, *("rev-parse", "HEAD^{tree}")) != candidate["tree"]:
        raise ValueError("reconstructed candidate tree has the wrong digest")
    return worktree


def require_candidate_topology(worktree: Path, candidate: str, base: str) -> None:
    topology = git(worktree, *("rev-list", "--parents", "-n", "1", candidate))
    if topology.split() != [candidate, base]:
        raise ValueError("candidate must be one trusted commit directly above its base")


def link_snapshots(worktree: Path) -> None:
    materialize_snapshots(ROOT, worktree, "validator")


def run_checked(
    command: tuple[str, ...],
    worktree: Path,
    log,
    job_path: Path,
) -> None:
    measured = timed_command(command) if command[0] == "cargo" else command
    environment = verification_environment(job_path)
    process = bounded_run(
        measured,
        cwd=worktree,
        env=environment,
        text=True,
        stdout=log,
        stderr=subprocess.STDOUT,
    )
    if process.returncode != 0:
        raise subprocess.CalledProcessError(process.returncode, command)


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except OperationalFailure as error:
        print(f"card candidate verification paused: {error}", file=sys.stderr)
        raise SystemExit(OPERATIONAL_EXIT) from error
    except (OSError, ValueError, KeyError, json.JSONDecodeError, subprocess.CalledProcessError) as error:
        print(f"card candidate verification failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
