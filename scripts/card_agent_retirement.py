"""Retire duplicate legacy candidates against reviewed historical delivery evidence."""

from __future__ import annotations

from contextlib import closing
import hashlib
import json
from pathlib import Path
import re
import subprocess

import card_agent_reports as reports
import card_agent_store as store
from card_agent_process import bounded_run
from card_agent_supersession import digest, require_ids, require_text, snapshot as job_snapshot
from card_agent_process import git


CONTRACT = "card-legacy-retirement-v1"
EVENT = "legacy-candidates-retired"
COMMIT = re.compile(r"[0-9a-f]{40}")
ORACLE = re.compile(r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}")


def snapshot(connection, job_id: str) -> dict:
    return {
        **job_snapshot(connection, job_id),
        "candidate_paths": [dict(row) for row in connection.execute(
            "SELECT p.* FROM candidate_paths p JOIN candidates c ON c.id=p.candidate_id "
            "WHERE c.job_id=? ORDER BY p.candidate_id,p.path", (job_id,),
        )],
    }


def prepare(
    database: Path, job_ids: list[str], cohort_report: Path, cohort_manifest: Path,
    cohort_log: Path, delivery_commit: str, repo: Path,
) -> dict:
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        return prepare_connection(
            connection, job_ids, cohort_report, cohort_manifest, cohort_log, delivery_commit, repo,
        )


def prepare_connection(
    connection, job_ids: list[str], cohort_report: Path, cohort_manifest: Path,
    cohort_log: Path, delivery_commit: str, repo: Path,
) -> dict:
    require_ids(job_ids, "retired jobs")
    proof = historical_proof(cohort_report, cohort_manifest, cohort_log, delivery_commit, repo)
    archived = {entry["job"]["job_id"]: entry["job"] for entry in proof.pop("jobs")}
    jobs = []
    for job_id in sorted(job_ids):
        saved = snapshot(connection, job_id)
        current = json.loads(saved["job"]["job_json"])
        if (
            saved["job"]["status"] != "verified-candidate"
            or current.get("job_kind") != "parsed-consumer"
            or current.get("delivery_scope") != "card-local"
            or current.get("set_code") != proof["set_code"]
        ):
            raise ValueError(f"retirement requires a verified card-local consumer: {job_id}")
        if saved["claims"]:
            raise ValueError(f"retirement cannot release retained claims: {job_id}")
        if job_id not in archived or card_mapping(current) != card_mapping(archived[job_id]):
            raise ValueError(f"archived job does not match queued Oracle identities and cases: {job_id}")
        if not saved["candidates"] or saved["candidates"][-1]["status"] != "verified":
            raise ValueError(f"job does not retain its verified candidate: {job_id}")
        if any(candidate["status"] in {"promoted", "absorbed"} for candidate in saved["candidates"]):
            raise ValueError(f"job already contains a delivered candidate: {job_id}")
        if connection.execute(
            "SELECT 1 FROM refresh_requests WHERE job_id=? AND status='pending'", (job_id,),
        ).fetchone() or connection.execute(
            "SELECT 1 FROM epoch_candidates e JOIN epochs p ON p.id=e.epoch_id "
            "JOIN candidates c ON c.id=e.candidate_id WHERE c.job_id=? AND p.status='frozen' "
            "AND e.disposition='selected'", (job_id,),
        ).fetchone():
            raise ValueError(f"candidate belongs to a pending refresh or frozen epoch: {job_id}")
        paths = delivered_paths(current, proof["head_commit"], delivery_commit, repo)
        for candidate in saved["candidates"]:
            artifact = connection.execute(
                "SELECT uri FROM artifacts WHERE digest=?", (candidate["bundle_digest"],),
            ).fetchone()
            if not artifact or reports.describe(Path(artifact[0]))["sha256"] != candidate["bundle_digest"]:
                raise ValueError(f"retained candidate bundle is missing or corrupt: {candidate['id']}")
            changed = {row[0] for row in connection.execute(
                "SELECT path FROM candidate_paths WHERE candidate_id=?", (candidate["id"],),
            )}
            if not changed or not changed <= {entry["path"] for entry in paths}:
                raise ValueError(f"retained candidate changed files outside its delivered cases/shards: {candidate['id']}")
        jobs.append({
            "job_id": job_id, "snapshot_sha256": digest(saved),
            "cards": card_mapping(current), "delivered_paths": paths,
            "retired_candidates": [
                {key: candidate[key] for key in ("id", "commit_hash", "bundle_digest")}
                for candidate in saved["candidates"]
            ],
        })
    return {
        "contract": CONTRACT, "schema_version": 1, "reviewed_by": "", "reason": "",
        "delivery_commit": delivery_commit, "delivery_tree": git(repo, "rev-parse", f"{delivery_commit}^{{tree}}"),
        "historical_delivery": proof, "jobs": jobs,
    }


def historical_proof(
    report_path: Path, manifest_path: Path, log_path: Path, delivery: str, repo: Path,
) -> dict:
    report = json.loads(report_path.read_text(encoding="utf-8"))
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    if (
        report.get("contract") != "card-edit-cohort-report-v1" or report.get("schema_version") != 1
        or report.get("status") != "passed" or not isinstance(report.get("job_ids"), list)
        or not 1 <= len(report["job_ids"]) <= 32 or len(set(report["job_ids"])) != len(report["job_ids"])
        or manifest.get("contract") != "card-edit-cohort-v1" or manifest.get("schema_version") != 1
        or manifest.get("base_commit") != report.get("base_commit")
        or manifest.get("set_code") != report.get("set_code")
        or re.fullmatch(r"[A-Z0-9]{3}", report.get("set_code", "")) is None
        or not isinstance(manifest.get("jobs"), list)
        or [entry["job"]["job_id"] for entry in manifest["jobs"]] != report["job_ids"]
    ):
        raise ValueError("historical report and reviewed manifest must describe the same passing cohort")
    for commit in (delivery, report.get("head_commit", ""), report.get("base_commit", "")):
        if COMMIT.fullmatch(commit) is None or git(repo, "rev-parse", f"{commit}^{{commit}}") != commit:
            raise ValueError("historical retirement requires exact existing commits")
    if git(repo, "rev-parse", f"{report['head_commit']}^{{tree}}") != report.get("tree"):
        raise ValueError("historical delivery tree does not match its report")
    git(repo, "merge-base", "--is-ancestor", report["base_commit"], report["head_commit"])
    git(repo, "merge-base", "--is-ancestor", report["head_commit"], delivery)
    log = reports.describe(log_path)
    if log["sha256"] != report.get("log_sha256"):
        raise ValueError("historical verification log does not match its report digest")
    return {
        "head_commit": report["head_commit"], "tree": report["tree"],
        "base_commit": report["base_commit"], "set_code": report["set_code"],
        "report": reports.describe(report_path), "manifest": reports.describe(manifest_path), "log": log,
        "jobs": manifest["jobs"],
    }


def card_mapping(job: dict) -> list[dict]:
    cards = job.get("cards", [])
    if not isinstance(cards, list) or not 1 <= len(cards) <= 32:
        raise ValueError("historical job requires a bounded card list")
    result = []
    for card in cards:
        oracle = card.get("oracle_id", "")
        case_id = card.get("case_id", "")
        path = card.get("case_path", "")
        code = re.escape(job["set_code"])
        if (
            ORACLE.fullmatch(oracle) is None
            or re.fullmatch(rf"set\.{code}\.[a-z0-9_.-]+", case_id) is None
            or re.fullmatch(rf"compliance/cases/sets/{code}/[a-z0-9_.-]+\.mtg", path) is None
        ):
            raise ValueError("historical card identity or set case is invalid")
        result.append({"oracle_id": oracle, "case_id": case_id, "case_path": path})
    if len({card["oracle_id"] for card in result}) != len(result):
        raise ValueError("historical job repeats an Oracle identity")
    return sorted(result, key=lambda card: card["oracle_id"])


def delivered_paths(job: dict, historical: str, delivery: str, repo: Path) -> list[dict]:
    paths = set()
    for card in card_mapping(job):
        oracle = card["oracle_id"]
        support = f"fixtures/card-support/{job['set_code']}/cards/{oracle[:2]}/{oracle}.json"
        shard = json.loads(git(repo, "show", f"{historical}:{support}"))
        if (
            shard.get("oracle_id") != oracle or shard.get("import_status") != "compiled"
            or shard.get("verification_status") != "verified" or card["case_id"] not in shard.get("set_cases", [])
        ):
            raise ValueError(f"historical delivery does not verify assigned card: {oracle}")
        case = git(repo, "show", f"{historical}:{card['case_path']}")
        if re.search(r'(?m)^id\s*=\s*"' + re.escape(card["case_id"]) + r'"\s*;', case) is None:
            raise ValueError(f"historical case does not declare its assigned identity: {oracle}")
        paths.update((support, card["case_path"], str(Path(card["case_path"]).with_suffix(".check"))))
    paths.add(
        "fixtures/cardpacks/unlimited-playtest.evidence"
        if job["set_code"] == "2ED"
        else f"fixtures/cardpacks/sets/{job['set_code']}-playtest.evidence"
    )
    result = []
    for path in sorted(paths):
        blob = git(repo, "rev-parse", f"{historical}:{path}")
        if blob != git(repo, "rev-parse", f"{delivery}:{path}"):
            raise ValueError(f"delivered case/support changed since the passing cohort: {path}")
        result.append({"path": path, "blob": blob})
    return result


def apply(database: Path, review_path: Path, repo: Path) -> dict:
    encoded = review_path.read_bytes()
    review = json.loads(encoded)
    if review.get("contract") != CONTRACT or review.get("schema_version") != 1:
        raise ValueError("unsupported legacy retirement review")
    require_text(review.get("reviewed_by"), "reviewer", 120)
    require_text(review.get("reason"), "review reason", 2000)
    job_ids = [entry["job_id"] for entry in review["jobs"]]
    require_ids(job_ids, "retired jobs")
    review_digest = hashlib.sha256(encoded).hexdigest()
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        connection.execute("BEGIN IMMEDIATE")
        try:
            previous = [connection.execute(
                "SELECT payload_json FROM events WHERE entity_type='job' AND entity_id=? "
                "AND event_type=? ORDER BY id DESC LIMIT 1", (job_id, EVENT),
            ).fetchone() for job_id in job_ids]
            if any(previous):
                if not all(row and json.loads(row[0])["review_digest"] == review_digest for row in previous):
                    raise ValueError("job already has a different historical retirement")
                connection.rollback()
                return {"status": "already-applied", "review_digest": review_digest, "retired_jobs": job_ids}
            store.require_lease_authority(connection, None)
            if not store.leasing_paused(connection) or store.live_lease_count(connection):
                raise ValueError("historical retirement requires a paused, quiescent queue")
            proof = review["historical_delivery"]
            current = prepare_connection(
                connection, job_ids, Path(proof["report"]["path"]), Path(proof["manifest"]["path"]),
                Path(proof["log"]["path"]), review["delivery_commit"], repo,
            )
            current.update(reviewed_by=review["reviewed_by"], reason=review["reason"])
            if current != review:
                raise ValueError("historical retirement inputs or candidate state changed since review")
            reports.register(connection, [proof[key] for key in ("report", "manifest", "log")])
            if store.register_artifact(connection, review_path, "application/json") != review_digest:
                raise ValueError("historical retirement review changed during application")
            stamp = store.now()
            for entry in review["jobs"]:
                saved = snapshot(connection, entry["job_id"])
                connection.execute("UPDATE jobs SET status='absorbed', updated_at=? WHERE id=?", (stamp, entry["job_id"]))
                connection.execute("UPDATE candidates SET status='absorbed', updated_at=? WHERE job_id=?", (stamp, entry["job_id"]))
                store.record_event(connection, "job", entry["job_id"], EVENT, {
                    "review_digest": review_digest, "historical_delivery": proof["head_commit"],
                    "checked_delivery": review["delivery_commit"], "previous": saved,
                    "retired_candidates": entry["retired_candidates"], "fresh_cards": 0,
                })
            connection.commit()
        except Exception:
            connection.rollback()
            raise
    return {"status": "applied", "review_digest": review_digest, "retired_jobs": job_ids}
