#!/usr/bin/env python3
"""Build and prove one reviewed card cohort without pushing it."""

from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import resource
import subprocess
import sys
import time

from card_agent_process import git
import card_agent_provenance as provenance
import card_agent_reports as reports
from card_agent_resources import maximum_resident_kib
from card_agent_snapshots import materialize as materialize_snapshots
import card_agent_store as store
from card_agent_paths import ROOT


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", type=Path)
    parser.add_argument("--worktree", required=True, type=Path)
    parser.add_argument("--branch", required=True)
    parser.add_argument("--report", required=True, type=Path)
    arguments = parser.parse_args()
    try:
        report = build_cohort(
            arguments.manifest.resolve(),
            arguments.worktree.resolve(),
            arguments.branch,
            arguments.report.resolve(),
        )
    except Exception as error:
        print(f"card cohort failed: {error}", file=sys.stderr)
        return 2
    print(json.dumps(report, indent=2, sort_keys=True))
    return 0


def build_cohort(manifest_path: Path, worktree: Path, branch: str, report_path: Path) -> dict:
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    validate_manifest(manifest)
    if re.fullmatch(r"card-agent/[a-z0-9][a-z0-9._/-]{2,100}", branch) is None:
        raise ValueError("cohort branch must be a card-agent/* branch")
    if worktree.exists() or report_path.exists() or report_path.with_suffix(".log").exists():
        raise ValueError("cohort worktree, report and log must be new paths")
    if git_status(("show-ref", "--verify", f"refs/heads/{branch}"), ROOT) == 0:
        raise ValueError("cohort branch already exists")
    worktree.parent.mkdir(parents=True, exist_ok=True)
    report_path.parent.mkdir(parents=True, exist_ok=True)
    log_path = report_path.with_suffix(".log")
    started = time.monotonic()
    before = resource.getrusage(resource.RUSAGE_CHILDREN)
    job_ids: list[str] = []
    promotions: list[dict] = []
    retained = []
    try:
        git(ROOT, *("worktree", "add", "-b", branch, str(worktree), manifest["base_commit"]))
        link_snapshots(worktree)
        link_build_cache(worktree)
        with log_path.open("w", encoding="utf-8") as log:
            foundation_evidence = manifest["foundation_evidence"]
            for entry in manifest["jobs"]:
                current_promotions = job_promotions(entry["job"], foundation_evidence)
                apply_candidate(
                    entry,
                    worktree,
                    report_path.parent,
                    log,
                    promotions,
                    current_promotions,
                )
                job_ids.append(entry["job"]["job_id"])
                promotions.extend(current_promotions)
            run_checked(("scripts/update-publication-artifacts.sh",), worktree, log)
            command = reports.gate_command(report_path.parent)
            try:
                run_checked(command, worktree, log)
            finally:
                gate_report = reports.gate_report(command, required=False)
                if gate_report is not None:
                    retained.append(gate_report)
            reports.gate_report(command, required=True)
            unlink_build_cache(worktree)
            run_checked(("git", "diff", "--check", "HEAD"), worktree, log)
            if git(worktree, *("status", "--porcelain")):
                run_checked(("git", "add", "--all"), worktree, log)
                run_checked(
                    (
                        "git",
                        "-c",
                        "user.name=Vizier Card Agent",
                        "-c",
                        "user.email=card-agent@vizier.invalid",
                        "commit",
                        "-m",
                        f"Publish {manifest['set_code']} card cohort",
                    ),
                    worktree,
                    log,
                )
        status = "passed"
        reason = ""
    except Exception as error:
        status = "failed"
        reason = str(error)[:2000]
    finally:
        unlink_build_cache(worktree)
    after = resource.getrusage(resource.RUSAGE_CHILDREN)
    report = {
        "contract": "card-edit-cohort-report-v1",
        "schema_version": 1,
        "status": status,
        "reason": reason,
        "set_code": manifest["set_code"],
        "base_commit": manifest["base_commit"],
        "job_ids": job_ids,
        "branch": branch,
        "worktree": str(worktree),
        "head_commit": git(worktree, *("rev-parse", "HEAD")) if worktree.exists() else "",
        "tree": git(worktree, *("rev-parse", "HEAD^{tree}")) if worktree.exists() else "",
        "elapsed_seconds": round(time.monotonic() - started, 3),
        "child_user_seconds": round(after.ru_utime - before.ru_utime, 3),
        "child_system_seconds": round(after.ru_stime - before.ru_stime, 3),
        "maximum_resident_kib": maximum_resident_kib(after),
        "log_sha256": store.sha256(log_path) if log_path.is_file() else "",
        "retained_artifacts": [
            *([reports.describe(log_path)] if log_path.is_file() else []), *retained,
        ],
    }
    report_path.write_text(store.pretty_json(report), encoding="utf-8")
    if status != "passed":
        raise ValueError(f"cohort proof failed; inspect {report_path}")
    return report


def validate_manifest(value: object) -> None:
    if not isinstance(value, dict):
        raise ValueError("cohort manifest must be an object")
    if value.get("contract") != "card-edit-cohort-v1" or value.get("schema_version") != 1:
        raise ValueError("unsupported cohort manifest")
    if not re.fullmatch(r"[A-Z0-9]{3}", value.get("set_code", "")):
        raise ValueError("invalid cohort set code")
    if not re.fullmatch(r"[0-9a-f]{40}", value.get("base_commit", "")):
        raise ValueError("invalid cohort base")
    jobs = value.get("jobs")
    if not isinstance(jobs, list) or not 1 <= len(jobs) <= 32:
        raise ValueError("cohort needs from one through 32 jobs")
    seen: set[str] = set()
    parsed_cards: set[str] = set()
    for entry in jobs:
        if not isinstance(entry, dict) or set(entry) != {
            "job",
            "result",
            "candidate",
            "verification",
        }:
            raise ValueError("cohort entry has invalid keys")
        job_id = entry.get("job", {}).get("job_id")
        if not isinstance(job_id, str) or job_id in seen:
            raise ValueError("cohort job IDs must be unique")
        seen.add(job_id)
        if entry["job"].get("job_kind") == "parsed-consumer":
            parsed_cards.update(card["oracle_id"] for card in entry["job"]["cards"])
        candidate = entry["candidate"]
        verification = entry["verification"]
        provenance.validate(candidate.get("executor_provenance"), ROOT, entry["job"]["job_kind"])
        if (
            candidate.get("job_id") != job_id
            or candidate.get("base_commit") != value["base_commit"]
            or verification.get("status") != "passed"
            or verification.get("candidate_commit") != candidate.get("commit")
            or verification.get("bundle_sha256") != candidate.get("bundle_sha256")
        ):
            raise ValueError(f"cohort evidence does not match {job_id}")
    foundation_evidence = value.get("foundation_evidence")
    if not isinstance(foundation_evidence, dict) or set(foundation_evidence) != parsed_cards:
        raise ValueError("cohort foundation evidence must cover every parsed card exactly")
    for oracle_id, cases in foundation_evidence.items():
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
            raise ValueError(f"invalid cohort foundation evidence for {oracle_id}")


def link_snapshots(worktree: Path) -> None:
    materialize_snapshots(ROOT, worktree, "cohort")


def link_build_cache(worktree: Path) -> None:
    configured = os.environ.get("VIZIER_CARD_AGENT_COHORT_TARGET_DIR")
    if not configured:
        return
    cache = Path(configured)
    if not cache.is_absolute():
        raise ValueError("cohort target cache must be an absolute path")
    cache.mkdir(parents=True, exist_ok=True)
    target = worktree / "target"
    if target.exists() or target.is_symlink():
        raise ValueError("cohort worktree already has a target path")
    target.symlink_to(cache, target_is_directory=True)


def unlink_build_cache(worktree: Path) -> None:
    target = worktree / "target"
    if target.is_symlink():
        target.unlink()


def apply_candidate(
    entry: dict,
    worktree: Path,
    state: Path,
    log,
    prior_promotions: list[dict],
    current_promotions: list[dict],
) -> None:
    job = entry["job"]
    candidate = entry["candidate"]
    bundle = Path(candidate["bundle"])
    if not bundle.is_file() or store.sha256(bundle) != candidate["bundle_sha256"]:
        raise ValueError(f"candidate bundle is missing or corrupt: {job['job_id']}")
    run_checked(("git", "fetch", str(bundle), candidate["commit"]), worktree, log)
    run_checked(("git", "cherry-pick", candidate["commit"]), worktree, log)
    resolved = {
        **job,
        "base_commit": entry["candidate"]["base_commit"],
        "allowed_paths": job["path_grant"]["exact"],
        "cohort_promotions": [*prior_promotions, *current_promotions],
    }
    job_path = state / f"{job['job_id']}.json"
    job_path.write_text(store.pretty_json(resolved), encoding="utf-8")
    environment = os.environ.copy()
    environment["VIZIER_CARD_AGENT_EXECUTOR"] = "1"
    run_checked(
        (
            sys.executable,
            str(ROOT / "scripts" / "card-agent-tools.py"),
            "--job",
            str(job_path),
            "check",
        ),
        worktree,
        log,
        environment,
    )
    changed_paths = set(git(worktree, *("diff", "--name-only", "HEAD")).splitlines())
    changed_paths.update(
        git(worktree, *("ls-files", "--others", "--exclude-standard")).splitlines()
    )
    if (worktree / "target").is_symlink():
        changed_paths.discard("target")
    allowed_paths = {
        f"fixtures/card-support/{job['set_code']}/cards/{entry['oracle_id'][:2]}/"
        f"{entry['oracle_id']}.json"
        for entry in (*prior_promotions, *current_promotions)
    }
    unexpected = sorted(changed_paths - allowed_paths)
    if unexpected:
        raise ValueError(
            f"candidate recheck changed unexpected output for {job['job_id']}: "
            f"{unexpected[0]}"
        )


def job_promotions(job: dict, foundation_evidence: dict[str, list[str]]) -> list[dict]:
    if 'template_generation' in job:
        from card_agent_class_assignment import promotions
        return [{'oracle_id': identity, 'case_ids': cases} for identity, cases in promotions(job)]
    if job["job_kind"] == "parsed-consumer":
        return [
            {
                "oracle_id": card["oracle_id"],
                "case_ids": [*foundation_evidence[card["oracle_id"]], card["case_id"]],
            }
            for card in job["cards"]
        ]
    case_ids = job["evidence"]["foundation_cases"] + job["evidence"]["set_cases"]
    return [
        {"oracle_id": card["oracle_id"], "case_ids": case_ids}
        for card in job["cards"]
    ]


def run_checked(
    command: tuple[str, ...],
    cwd: Path,
    log,
    environment: dict[str, str] | None = None,
) -> None:
    process = subprocess.run(
        command,
        cwd=cwd,
        env=environment,
        text=True,
        stdout=log,
        stderr=subprocess.STDOUT,
    )
    if process.returncode != 0:
        raise subprocess.CalledProcessError(process.returncode, command)


def git_status(arguments: tuple[str, ...], cwd: Path) -> int:
    return subprocess.run(
        ("git", *arguments), cwd=cwd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL
    ).returncode


if __name__ == "__main__":
    raise SystemExit(main())
