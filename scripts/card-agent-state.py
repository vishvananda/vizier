#!/usr/bin/env python3
"""Migrate, inspect, back up, and restore card-agent coordinator state."""

from __future__ import annotations

import argparse
from contextlib import closing
from datetime import datetime, timezone
import json
from pathlib import Path
import shutil
import sqlite3
import subprocess
import sys

import card_agent_store as store
import card_agent_retirement as retirement


ARTIFACT_TYPES = {
    "agent.log": "text/plain",
    "candidate.bundle": "application/x-git-bundle",
    "candidate.json": "application/json",
    "dossier.txt": "text/plain",
    "goal.json": "application/json",
    "prompt.txt": "text/plain",
    "result.json": "application/json",
    "result-correction.log": "text/plain",
    "result-correction.txt": "text/plain",
    "thread.json": "application/json",
    "tool-state.json": "application/json",
    "verification.json": "application/json",
}

RECOVERABLE_TERMINAL_JOB_STATES = frozenset(
    {
        "candidate-unverified",
        "failed",
        "investigated",
        "needs_foundation",
        "needs_review",
        "promoted",
        "split",
        "verification-failed",
        "verified-candidate",
    }
)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)
    migrate_parser = subparsers.add_parser(
        "migrate", help="import a quiescent legacy state directory into SQLite"
    )
    migrate_parser.add_argument("database", type=Path)
    migrate_parser.add_argument("--state-dir", required=True, type=Path)
    parity_parser = subparsers.add_parser(
        "parity", help="compare exported attempt state with SQLite"
    )
    parity_parser.add_argument("database", type=Path)
    parity_parser.add_argument("--state-dir", required=True, type=Path)
    backup_parser = subparsers.add_parser(
        "backup", help="back up a paused, quiescent queue and its artifacts"
    )
    backup_parser.add_argument("database", type=Path)
    backup_parser.add_argument("--state-dir", required=True, type=Path)
    backup_parser.add_argument("--output", required=True, type=Path)
    restore_parser = subparsers.add_parser(
        "restore", help="restore a queue backup to new paths"
    )
    restore_parser.add_argument("backup", type=Path)
    restore_parser.add_argument("--database", required=True, type=Path)
    restore_parser.add_argument("--state-dir", required=True, type=Path)
    prepare_retirement = subparsers.add_parser(
        "prepare-retirement", help="draft a reviewed retirement of duplicate legacy candidates",
        description="Verify historical cohort evidence and draft a review without retiring jobs. "
        "Repeat --job-id for the explicit duplicate subset, then inspect the draft and fill reviewed_by/reason.",
    )
    prepare_retirement.add_argument("database", type=Path)
    prepare_retirement.add_argument("--job-id", action="append", required=True)
    prepare_retirement.add_argument("--cohort-report", type=Path, required=True)
    prepare_retirement.add_argument("--cohort-manifest", type=Path, required=True)
    prepare_retirement.add_argument("--cohort-log", type=Path, required=True)
    prepare_retirement.add_argument("--delivery-commit", required=True, help="exact 40-character checked commit SHA")
    prepare_retirement.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
    prepare_retirement.add_argument("--output", type=Path, required=True)
    apply_retirement = subparsers.add_parser(
        "apply-retirement", help="apply an exact legacy retirement review to paused, quiescent state",
        description="Retire the reviewed duplicate generations in one transaction. Requires paused, "
        "quiescent state; preserves bundles and records historical delivery without claiming new promotions. "
        "Reapplying the same review is a no-op.",
    )
    apply_retirement.add_argument("database", type=Path)
    apply_retirement.add_argument("review", type=Path)
    apply_retirement.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
    arguments = parser.parse_args()
    if arguments.command == "migrate":
        print(json.dumps(import_legacy(arguments.database, arguments.state_dir), indent=2))
    elif arguments.command == "parity":
        report = parity_report(arguments.database, arguments.state_dir)
        print(json.dumps(report, indent=2, sort_keys=True))
        return 0 if report["status"] == "passed" else 4
    elif arguments.command == "backup":
        print(backup(arguments.database, arguments.state_dir, arguments.output))
    elif arguments.command == "prepare-retirement":
        review = retirement.prepare(
            arguments.database, arguments.job_id, arguments.cohort_report,
            arguments.cohort_manifest, arguments.cohort_log, arguments.delivery_commit, arguments.repo,
        )
        with arguments.output.open("x", encoding="utf-8") as output:
            output.write(json.dumps(review, indent=2, sort_keys=True) + "\n")
        print(arguments.output)
    elif arguments.command == "apply-retirement":
        print(json.dumps(retirement.apply(arguments.database, arguments.review, arguments.repo), indent=2))
    else:
        restore(arguments.backup, arguments.database, arguments.state_dir)
        print(arguments.database.resolve())
    return 0


def import_legacy(database: Path, state_dir: Path) -> dict:
    connection = store.connect(database)
    try:
        return import_legacy_connection(connection, state_dir)
    finally:
        connection.close()


def import_legacy_connection(
    connection: sqlite3.Connection, state_dir: Path
) -> dict:
    state_dir = state_dir.resolve()
    store.create_schema(connection)
    if not store.leasing_paused(connection):
        raise ValueError("legacy import requires paused leases")
    live_jobs = connection.execute(
        "SELECT id FROM jobs WHERE status IN ('leased', 'validating') ORDER BY id"
    ).fetchall()
    if live_jobs:
        raise ValueError("legacy import requires a quiescent queue")
    imported_attempts = 0
    imported_candidates = 0
    imported_artifacts: set[str] = set()
    with connection:
        for state_path in legacy_state_paths(state_dir):
            job, job_row, state = legacy_attempt_projection(connection, state_path)
            job_id = job["job_id"]
            stage = state["stage"]
            attempt_id = legacy_attempt_id(state_dir, state_path, job_id)
            existing = connection.execute(
                "SELECT stage, state_json FROM attempts WHERE id=?", (attempt_id,)
            ).fetchone()
            if existing is None:
                number = connection.execute(
                    "SELECT COALESCE(MAX(attempt_number), 0) + 1 FROM attempts "
                    "WHERE job_id=?",
                    (job_id,),
                ).fetchone()[0]
                stamp = datetime.fromtimestamp(
                    state_path.stat().st_mtime, timezone.utc
                ).isoformat()
                connection.execute(
                    "INSERT INTO attempts(id, job_id, attempt_number, kind, stage, "
                    "worker, base_commit, state_json, started_at, updated_at, finished_at) "
                    "VALUES(?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    (
                        attempt_id,
                        job_id,
                        number,
                        job.get("job_kind", job_row["kind"]),
                        stage,
                        job_row["worker"] or "legacy",
                        job.get("base_commit", job.get("base_ref", "")),
                        store.canonical_json(state),
                        stamp,
                        stamp,
                        stamp,
                    ),
                )
                store.record_event(
                    connection,
                    "attempt",
                    attempt_id,
                    "attempt-imported",
                    {"job_id": job_id, "stage": stage},
                )
                imported_attempts += 1
            elif (
                existing["stage"] != stage
                or json.loads(existing["state_json"]) != state
            ):
                raise ValueError(f"legacy attempt changed after import: {attempt_id}")
            for artifact_path in state_path.parent.iterdir():
                media_type = ARTIFACT_TYPES.get(artifact_path.name)
                if media_type is not None and artifact_path.is_file():
                    imported_artifacts.add(
                        store.register_artifact(connection, artifact_path, media_type)
                    )
            candidate_path = state_path.parent / "candidate.json"
            if candidate_path.is_file():
                candidate = relocated_candidate(read_object(candidate_path), candidate_path)
                existing_candidate = connection.execute(
                    "SELECT id FROM candidates WHERE job_id=? AND commit_hash=?",
                    (job_id, candidate.get("commit")),
                ).fetchone()
                if existing_candidate is None:
                    store.record_candidate(connection, job_id, attempt_id, candidate)
                    imported_candidates += 1
        imported_candidates += import_job_candidates(connection, state_dir)
        imported_phases = import_phase_checkpoints(connection, state_dir)
    return {
        "attempts": imported_attempts,
        "candidates": imported_candidates,
        "artifacts": len(imported_artifacts),
        "phases": imported_phases,
    }


def import_job_candidates(connection: sqlite3.Connection, state_dir: Path) -> int:
    imported = 0
    rows = connection.execute(
        "SELECT id, status, candidate_json, verification_json FROM jobs "
        "WHERE candidate_json IS NOT NULL ORDER BY id"
    ).fetchall()
    for row in rows:
        candidate = json.loads(row["candidate_json"])
        stored = connection.execute(
            "SELECT * FROM candidates WHERE job_id=? AND commit_hash=?",
            (row["id"], candidate.get("commit")),
        ).fetchone()
        if stored is None:
            candidate = relocated_job_candidate(state_dir, row["id"], candidate)
            attempt = connection.execute(
                "SELECT id FROM attempts WHERE job_id=? AND stage='candidate' "
                "ORDER BY attempt_number DESC LIMIT 1",
                (row["id"],),
            ).fetchone()
            candidate_id = store.record_candidate(
                connection,
                row["id"],
                attempt["id"] if attempt is not None else None,
                candidate,
            )
            stored = connection.execute(
                "SELECT * FROM candidates WHERE id=?", (candidate_id,)
            ).fetchone()
            imported += 1
        candidate_status = {
            "candidate-unverified": "unverified",
            "validating": "validating",
            "verification-failed": "verification-failed",
            "verified-candidate": "verified",
            "promoted": "promoted",
        }.get(row["status"], stored["status"])
        connection.execute(
            "UPDATE candidates SET status=?, updated_at=? WHERE id=?",
            (candidate_status, store.now(), stored["id"]),
        )
        if row["verification_json"] is not None:
            validation_id = f"{stored['id']}:legacy-v1"
            report = json.loads(row["verification_json"])
            stamp = store.now()
            connection.execute(
                "INSERT OR IGNORE INTO validations(id, candidate_id, validation_number, "
                "worker, status, result_json, created_at, updated_at, finished_at) "
                "VALUES(?, ?, 1, 'legacy', 'passed', ?, ?, ?, ?)",
                (
                    validation_id,
                    stored["id"],
                    store.canonical_json(report),
                    stamp,
                    stamp,
                    stamp,
                ),
            )
    return imported


def relocated_job_candidate(state_dir: Path, job_id: str, candidate: dict) -> dict:
    bundle = Path(candidate["bundle"])
    if bundle.is_file():
        return candidate
    for path in sorted(state_dir.glob(f"attempts/*/jobs/{job_id}/candidate.json")):
        value = read_object(path)
        if value.get("commit") == candidate.get("commit"):
            return relocated_candidate(value, path)
    return candidate


def relocated_candidate(candidate: dict, candidate_path: Path) -> dict:
    bundle = Path(candidate["bundle"])
    if bundle.is_file():
        return candidate
    local_bundle = candidate_path.parent / bundle.name
    if not local_bundle.is_file():
        return candidate
    relocated = dict(candidate)
    relocated["bundle"] = str(local_bundle.resolve())
    return relocated


def legacy_state_paths(state_dir: Path) -> list[Path]:
    return sorted(
        path
        for path in state_dir.glob("attempts/*/jobs/*/state.json")
        if path.is_file()
    )


def legacy_attempt_id(state_dir: Path, state_path: Path, job_id: str) -> str:
    relative = state_path.relative_to(state_dir)
    parts = relative.parts
    if len(parts) >= 5 and parts[0] == "attempts" and parts[2] == "jobs":
        return parts[1]
    stamp = state_path.stat().st_mtime_ns
    return f"legacy-{job_id}-{stamp}"


def legacy_attempt_projection(
    connection: sqlite3.Connection, state_path: Path
) -> tuple[dict, sqlite3.Row, dict]:
    state = read_object(state_path)
    job_path = state_path.parent / "job.json"
    if not job_path.is_file():
        raise ValueError(f"legacy attempt has no job envelope: {state_path}")
    job = read_object(job_path)
    job_id = job.get("job_id")
    if not isinstance(job_id, str):
        raise ValueError(f"legacy attempt has no job id: {job_path}")
    job_row = connection.execute(
        "SELECT kind, status, worker, lease_expires_at, validation_worker, "
        "validation_lease_expires_at FROM jobs WHERE id=?",
        (job_id,),
    ).fetchone()
    if job_row is None:
        raise ValueError(f"legacy attempt has no queued job: {job_id}")
    state = recover_terminal_legacy_attempt(state_path, state, job_row)
    stage = state.get("stage")
    if stage in store.LIVE_ATTEMPT_STATES:
        raise ValueError(f"legacy attempt is still live: {state_path}")
    if stage not in store.TERMINAL_ATTEMPT_STATES:
        raise ValueError(f"legacy attempt has an unknown terminal stage: {state_path}")
    return job, job_row, state


def recover_terminal_legacy_attempt(
    state_path: Path, state: dict, job_row: sqlite3.Row
) -> dict:
    stage = state.get("stage")
    if stage not in store.LIVE_ATTEMPT_STATES:
        return state
    leased = any(
        job_row[key] is not None
        for key in (
            "worker",
            "lease_expires_at",
            "validation_worker",
            "validation_lease_expires_at",
        )
    )
    if job_row["status"] not in RECOVERABLE_TERMINAL_JOB_STATES or leased:
        return state
    terminal_stage = recovered_attempt_stage(state_path, job_row["kind"])
    recovered = dict(state)
    recovered["stage"] = terminal_stage
    recovered["legacy_recovery"] = {
        "contract": "terminal-job-recovery-v1",
        "from_stage": stage,
        "reason": (
            "terminal-result" if terminal_stage != "executor-failed"
            else "orphaned-live-export"
        ),
    }
    return recovered


def recovered_attempt_stage(state_path: Path, job_kind: str) -> str:
    result_path = state_path.parent / "result.json"
    try:
        result = read_object(result_path)
    except (OSError, ValueError, json.JSONDecodeError):
        return "executor-failed"
    decision = result.get("decision")
    if decision == "needs_foundation":
        return "needs_foundation"
    if decision == "needs_review":
        return "needs_review"
    if decision == "refused":
        return "refused"
    if decision == "completed" and job_kind == "investigation":
        return "investigated"
    if decision == "completed" and (state_path.parent / "candidate.json").is_file():
        return "candidate"
    return "executor-failed"


def import_phase_checkpoints(connection: sqlite3.Connection, state_dir: Path) -> int:
    imported = 0
    for path, value in legacy_phase_checkpoints(state_dir):
        phase_id = f"legacy:{value['phase']}:{value['created_at']}"
        changed = connection.execute(
            "INSERT OR IGNORE INTO phase_runs(id, phase, status, checkpoint_json, "
            "created_at) VALUES(?, ?, ?, ?, ?)",
            (
                phase_id,
                value["phase"],
                value["status"],
                store.canonical_json(value),
                value["created_at"],
            ),
        ).rowcount
        if changed:
            store.record_event(
                connection,
                "phase",
                phase_id,
                "phase-imported",
                {"path": str(path)},
            )
            imported += 1
    return imported


def parity_report(database: Path, state_dir: Path) -> dict:
    connection = store.connect(database)
    compared = {"artifacts": 0, "attempts": 0, "jobs": 0, "phases": 0}
    mismatches = []
    for state_path in legacy_state_paths(state_dir.resolve()):
        job, _, state = legacy_attempt_projection(connection, state_path)
        attempt_id = legacy_attempt_id(state_dir.resolve(), state_path, job["job_id"])
        row = connection.execute(
            "SELECT stage, state_json FROM attempts WHERE id=?", (attempt_id,)
        ).fetchone()
        compared["attempts"] += 1
        if row is None:
            mismatches.append(
                {"kind": "attempt", "id": attempt_id, "reason": "missing"}
            )
        elif row["stage"] != state.get("stage"):
            mismatches.append(
                {
                    "kind": "attempt",
                    "id": attempt_id,
                    "reason": "stage",
                    "file": state.get("stage"),
                    "database": row["stage"],
                }
            )
        elif json.loads(row["state_json"]) != state:
            mismatches.append(
                {"kind": "attempt", "id": attempt_id, "reason": "state"}
            )
    for row in connection.execute(
        "SELECT id, status, job_json, candidate_json, verification_json "
        "FROM jobs ORDER BY id"
    ).fetchall():
        compared["jobs"] += 1
        check_job_projection(connection, row, mismatches)
    for path, value in legacy_phase_checkpoints(state_dir.resolve()):
        compared["phases"] += 1
        phase_id = f"legacy:{value['phase']}:{value['created_at']}"
        row = connection.execute(
            "SELECT checkpoint_json FROM phase_runs WHERE id=?", (phase_id,)
        ).fetchone()
        if row is None:
            mismatches.append(
                {"kind": "phase", "id": phase_id, "reason": "missing"}
            )
        elif json.loads(row["checkpoint_json"]) != value:
            mismatches.append(
                {"kind": "phase", "id": phase_id, "reason": "checkpoint"}
            )
    for row in connection.execute(
        "SELECT digest, uri FROM artifacts ORDER BY digest"
    ).fetchall():
        compared["artifacts"] += 1
        path = Path(row["uri"])
        if not path.is_file() or store.sha256(path) != row["digest"]:
            mismatches.append(
                {"kind": "artifact", "id": row["digest"], "reason": "missing-or-changed"}
            )
    for row in connection.execute("PRAGMA foreign_key_check").fetchall():
        mismatches.append(
            {
                "kind": "foreign-key",
                "id": f"{row[0]}:{row[1]}",
                "reason": f"parent {row[2]} constraint {row[3]}",
            }
        )
    connection.close()
    return {
        "status": "passed" if not mismatches else "failed",
        "compared": sum(compared.values()),
        "compared_by_kind": compared,
        "mismatches": mismatches,
    }


def check_job_projection(connection, row: sqlite3.Row, mismatches: list[dict]) -> None:
    job_id = row["id"]
    try:
        job = json.loads(row["job_json"])
    except json.JSONDecodeError:
        mismatches.append({"kind": "job", "id": job_id, "reason": "job-json"})
        return
    if job.get("contract") == "card-edit-job-v1":
        expected_cards = sorted(
            (card["oracle_id"], job["set_code"]) for card in job["cards"]
        )
        actual_cards = [
            (value["oracle_id"], value["set_code"])
            for value in connection.execute(
                "SELECT oracle_id, set_code FROM job_cards WHERE job_id=? "
                "ORDER BY oracle_id, set_code",
                (job_id,),
            ).fetchall()
        ]
        if actual_cards != expected_cards:
            mismatches.append(
                {"kind": "job", "id": job_id, "reason": "card-projection"}
            )
        expected_requirements = sorted(store.job_requirement_rows(job))
        actual_requirements = [
            (value["claim_key"], value["claim_kind"])
            for value in connection.execute(
                "SELECT claim_key, claim_kind FROM job_requirements WHERE job_id=? "
                "ORDER BY claim_key, claim_kind",
                (job_id,),
            ).fetchall()
        ]
        if actual_requirements != expected_requirements:
            mismatches.append(
                {"kind": "job", "id": job_id, "reason": "requirement-projection"}
            )
    if row["candidate_json"] is None:
        return
    candidate = json.loads(row["candidate_json"])
    stored = connection.execute(
        "SELECT id, status FROM candidates WHERE job_id=? AND commit_hash=?",
        (job_id, candidate.get("commit")),
    ).fetchone()
    if stored is None:
        mismatches.append({"kind": "job", "id": job_id, "reason": "candidate"})
        return
    expected_status = {
        "candidate-unverified": "unverified",
        "validating": "validating",
        "verification-failed": "verification-failed",
        "verified-candidate": "verified",
        "promoted": "promoted",
    }.get(row["status"], stored["status"])
    if stored["status"] != expected_status:
        mismatches.append(
            {"kind": "job", "id": job_id, "reason": "candidate-status"}
        )
    if row["verification_json"] is not None:
        validation = connection.execute(
            "SELECT 1 FROM validations WHERE candidate_id=? AND status='passed'",
            (stored["id"],),
        ).fetchone()
        if validation is None:
            mismatches.append(
                {"kind": "job", "id": job_id, "reason": "validation"}
            )


def legacy_phase_checkpoints(state_dir: Path) -> list[tuple[Path, dict]]:
    checkpoints = []
    for path in sorted(state_dir.rglob("*.json")):
        if "checkpoint" not in path.name and "frontload-batch" not in path.name:
            continue
        try:
            value = read_object(path)
        except (OSError, ValueError, json.JSONDecodeError):
            continue
        if value.get("contract") == "card-agent-phase-checkpoint-v1":
            checkpoints.append((path, value))
    return checkpoints


def backup(database: Path, state_dir: Path, output: Path) -> Path:
    status = store.quiescence(database)
    if not status["quiescent"]:
        raise ValueError("backup requires paused leases and a quiescent queue")
    with closing(store.connect(database)) as connection:
        active = connection.execute(
            "SELECT id FROM epoch_builds WHERE status='building' UNION ALL "
            "SELECT id FROM canary_runs WHERE status='running' LIMIT 1"
        ).fetchone()
    if active is not None:
        raise ValueError("backup requires stopped canaries and epoch builds")
    output = output.resolve()
    if output.exists():
        raise ValueError(f"backup destination already exists: {output}")
    output.mkdir(parents=True)
    database_copy = output / "queue.sqlite"
    source = store.connect(database)
    store.create_schema(source)
    destination = sqlite3.connect(database_copy)
    try:
        source.backup(destination)
    finally:
        destination.close()
        source.close()
    connection = store.connect(database_copy)
    rows = connection.execute(
        "SELECT digest, media_type, size_bytes, uri FROM artifacts ORDER BY digest"
    ).fetchall()
    artifacts = output / "artifacts"
    artifacts.mkdir()
    manifest_artifacts = []
    for row in rows:
        source_path = Path(row["uri"])
        if not source_path.is_file() or store.sha256(source_path) != row["digest"]:
            connection.close()
            raise ValueError(f"artifact is missing or corrupt: {row['digest']}")
        target = artifacts / row["digest"]
        if not target.exists():
            shutil.copy2(source_path, target)
        manifest_artifacts.append(
            {
                "digest": row["digest"],
                "media_type": row["media_type"],
                "size_bytes": row["size_bytes"],
            }
        )
    connection.close()
    manifest = {
        "contract": "card-agent-state-backup-v1",
        "schema_version": 1,
        "created_at": datetime.now(timezone.utc).isoformat(),
        "database": {"path": "queue.sqlite", "sha256": store.sha256(database_copy)},
        "artifacts": manifest_artifacts,
        "source_state_dir": str(state_dir.resolve()),
    }
    (output / "manifest.json").write_text(
        json.dumps(manifest, indent=2, sort_keys=True) + "\n", encoding="utf-8"
    )
    return output


def restore(backup_dir: Path, database: Path, state_dir: Path) -> None:
    backup_dir = backup_dir.resolve()
    database = database.resolve()
    state_dir = state_dir.resolve()
    if database.exists() or state_dir.exists():
        raise ValueError("restore destinations must not exist")
    if database == state_dir or database in state_dir.parents:
        raise ValueError("restore database cannot be a state directory ancestor")
    manifest = read_object(backup_dir / "manifest.json")
    if (
        manifest.get("contract") != "card-agent-state-backup-v1"
        or manifest.get("schema_version") != 1
    ):
        raise ValueError("unsupported card-agent state backup")
    database_source = backup_dir / manifest["database"]["path"]
    if store.sha256(database_source) != manifest["database"]["sha256"]:
        raise ValueError("backup database digest does not match")
    state_dir.mkdir(parents=True)
    database.parent.mkdir(parents=True, exist_ok=True)
    shutil.copy2(database_source, database)
    restored_artifacts = state_dir / "artifacts"
    restored_artifacts.mkdir()
    connection = store.connect(database)
    store.create_schema(connection)
    with connection:
        for artifact in manifest["artifacts"]:
            source = backup_dir / "artifacts" / artifact["digest"]
            if store.sha256(source) != artifact["digest"]:
                raise ValueError(f"backup artifact digest does not match: {source}")
            target = restored_artifacts / artifact["digest"]
            shutil.copy2(source, target)
            connection.execute(
                "UPDATE artifacts SET uri=? WHERE digest=?",
                (str(target), artifact["digest"]),
            )
        for row in connection.execute(
            "SELECT id, bundle_digest, metadata_json FROM candidates"
        ).fetchall():
            metadata = json.loads(row["metadata_json"])
            metadata["bundle"] = str(restored_artifacts / row["bundle_digest"])
            connection.execute(
                "UPDATE candidates SET metadata_json=? WHERE id=?",
                (store.canonical_json(metadata), row["id"]),
            )
    connection.close()


def read_object(path: Path) -> dict:
    value = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(value, dict):
        raise ValueError(f"JSON document is not an object: {path}")
    return value


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, KeyError, json.JSONDecodeError, sqlite3.Error, subprocess.CalledProcessError) as error:
        print(f"card-agent state failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
