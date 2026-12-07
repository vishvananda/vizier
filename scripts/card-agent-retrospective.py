#!/usr/bin/env python3
"""Import and freeze an evidence-backed card workflow retrospective."""

from __future__ import annotations

import argparse
from contextlib import closing
import json
import math
from pathlib import Path
import re
import subprocess

import card_agent_store as store
from card_agent_paths import ROOT


COMMIT = re.compile(r"[0-9a-f]{40}")
FINDING_ID = re.compile(r"[a-z0-9][a-z0-9._-]{2,95}")
CLASSES = frozenset(
    {
        "build-validation-waste",
        "engine-structure",
        "job-grouping",
        "merge-repair",
        "missed-reuse",
        "prompt-helper-failure",
        "shared-owner-contention",
    }
)
DECISIONS = frozenset({"accepted", "follow-up", "pending", "rejected"})
FINAL_DECISIONS = DECISIONS - {"pending"}
REBASE_OUTCOMES = frozenset({"changed", "confirmed", "not-observed"})


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    subparsers = parser.add_subparsers(dest="command", required=True)
    ingest_parser = subparsers.add_parser("ingest")
    ingest_parser.add_argument("database", type=Path)
    ingest_parser.add_argument("review", type=Path)
    ingest_parser.add_argument("--repo", type=Path, default=ROOT)
    ingest_parser.add_argument("--require-pending", action="store_true")
    decide_parser = subparsers.add_parser("decide")
    decide_parser.add_argument("database", type=Path)
    decide_parser.add_argument("review_id")
    decide_parser.add_argument("finding_id")
    decide_parser.add_argument("--decision", choices=sorted(FINAL_DECISIONS), required=True)
    decide_parser.add_argument("--reason", required=True)
    decide_parser.add_argument("--owner", required=True)
    decide_parser.add_argument("--adopted-version")
    reconcile_parser = subparsers.add_parser("reconcile")
    reconcile_parser.add_argument("database", type=Path)
    reconcile_parser.add_argument("review_id")
    reconcile_parser.add_argument("report", type=Path)
    reconcile_parser.add_argument("--repo", type=Path, default=ROOT)
    freeze_parser = subparsers.add_parser("freeze")
    freeze_parser.add_argument("database", type=Path)
    freeze_parser.add_argument("review_id")
    freeze_parser.add_argument("--workflow", action="append", required=True)
    freeze_parser.add_argument("--output", required=True, type=Path)
    status_parser = subparsers.add_parser("status")
    status_parser.add_argument("database", type=Path)
    arguments = parser.parse_args()
    if arguments.command == "ingest":
        result = ingest(
            arguments.database,
            arguments.review,
            arguments.repo,
            require_pending=arguments.require_pending,
        )
    elif arguments.command == "decide":
        result = decide(
            arguments.database,
            arguments.review_id,
            arguments.finding_id,
            arguments.decision,
            arguments.reason,
            arguments.owner,
            arguments.adopted_version,
        )
    elif arguments.command == "reconcile":
        result = reconcile(
            arguments.database,
            arguments.review_id,
            arguments.report,
            arguments.repo,
        )
    elif arguments.command == "freeze":
        result = freeze(
            arguments.database,
            arguments.review_id,
            assignments(arguments.workflow),
            arguments.output,
        )
    else:
        result = status(arguments.database)
    print(store.pretty_json(result), end="")
    return 0


def ingest(
    database: Path,
    review_path: Path,
    repo: Path = ROOT,
    *,
    require_pending: bool = False,
) -> dict:
    review_path = review_path.resolve()
    repo = repo.resolve()
    review = parse_review(json.loads(review_path.read_text(encoding="utf-8")))
    if require_pending and any(
        finding["decision"] != "pending" for finding in review["findings"]
    ):
        raise ValueError("independent analysis requires pending findings")
    verify_range(repo, review["start_commit"], review["end_commit"])
    evidence = validate_evidence(review_path.parent, review["findings"])
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        connection.execute("BEGIN IMMEDIATE")
        try:
            review_digest = store.register_artifact(connection, review_path, "application/json")
            existing = connection.execute(
                "SELECT review_digest FROM workflow_reviews WHERE id=?", (review["review_id"],)
            ).fetchone()
            if existing is not None:
                if existing["review_digest"] != review_digest:
                    raise ValueError("review identity already names different content")
                expected_sets = sorted(review["sets"])
                stored_sets = review_sets(connection, review["review_id"])
                if stored_sets and stored_sets != expected_sets:
                    raise ValueError("stored review set scope differs from its artifact")
                if not stored_sets:
                    connection.executemany(
                        "INSERT INTO workflow_review_sets(review_id, set_code) VALUES(?, ?)",
                        (
                            (review["review_id"], set_code)
                            for set_code in expected_sets
                        ),
                    )
                    store.record_event(
                        connection,
                        "workflow-review",
                        review["review_id"],
                        "workflow-review-scope-restored",
                        {"sets": expected_sets},
                    )
                    connection.commit()
                else:
                    connection.rollback()
                return review_summary(connection, review["review_id"])
            stamp = store.now()
            connection.execute(
                "INSERT INTO workflow_reviews(id, start_commit, end_commit, review_digest, "
                "status, created_at, updated_at) VALUES(?, ?, ?, ?, 'reviewed', ?, ?)",
                (
                    review["review_id"], review["start_commit"], review["end_commit"],
                    review_digest, stamp, stamp,
                ),
            )
            connection.executemany(
                "INSERT INTO workflow_review_sets(review_id, set_code) VALUES(?, ?)",
                ((review["review_id"], set_code) for set_code in sorted(review["sets"])),
            )
            for finding in review["findings"]:
                connection.execute(
                    "INSERT INTO workflow_findings(id, source, finding_class, summary, "
                    "evidence_digest, decision, reason, owner, adopted_version, created_at, "
                    "updated_at) VALUES(?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                    (
                        finding["id"], review["review_id"], finding["class"], finding["summary"],
                        review_digest, finding["decision"], finding["reason"], finding["owner"],
                        finding.get("adopted_version"), stamp, stamp,
                    ),
                )
                for item, digest in evidence[finding["id"]]:
                    artifact_digest = store.register_artifact(
                        connection, review_path.parent / item["path"], item["media_type"]
                    )
                    if artifact_digest != digest:
                        raise ValueError(f"evidence changed while importing {finding['id']}")
                    connection.execute(
                        "INSERT INTO workflow_finding_evidence(finding_id, artifact_digest, "
                        "label) VALUES(?, ?, ?)",
                        (finding["id"], artifact_digest, item["label"]),
                    )
            store.record_event(
                connection,
                "workflow-review",
                review["review_id"],
                "workflow-review-imported",
                {
                    "start_commit": review["start_commit"],
                    "end_commit": review["end_commit"],
                    "findings": len(review["findings"]),
                },
            )
            connection.commit()
        except Exception:
            connection.rollback()
            raise
    with closing(store.connect(database)) as connection:
        return review_summary(connection, review["review_id"])


def decide(
    database: Path,
    review_id: str,
    finding_id: str,
    decision: str,
    reason: str,
    owner: str,
    adopted_version: str | None = None,
) -> dict:
    if decision not in FINAL_DECISIONS:
        raise ValueError("finding decision must be final")
    if not reason.strip() or not owner.strip():
        raise ValueError("finding decision requires a reason and owner")
    if decision == "accepted" and not adopted_version:
        raise ValueError("accepted finding requires an adopted version")
    if decision != "accepted" and adopted_version:
        raise ValueError("only an accepted finding may name an adopted version")
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        connection.execute("BEGIN IMMEDIATE")
        try:
            review = connection.execute(
                "SELECT status FROM workflow_reviews WHERE id=?", (review_id,)
            ).fetchone()
            if review is None or review["status"] != "reviewed":
                raise ValueError("only a reviewed retrospective can be analyzed")
            changed = connection.execute(
                "UPDATE workflow_findings SET decision=?, reason=?, owner=?, "
                "adopted_version=?, updated_at=? WHERE id=? AND source=? "
                "AND decision='pending'",
                (
                    decision,
                    reason.strip(),
                    owner.strip(),
                    adopted_version,
                    store.now(),
                    finding_id,
                    review_id,
                ),
            ).rowcount
            if changed != 1:
                raise ValueError("finding is missing, belongs to another review, or is decided")
            result = {
                "review_id": review_id,
                "finding_id": finding_id,
                "decision": decision,
                "reason": reason.strip(),
                "owner": owner.strip(),
                "adopted_version": adopted_version,
            }
            store.record_event(
                connection,
                "workflow-finding",
                finding_id,
                "workflow-finding-decided",
                result,
            )
            connection.commit()
        except Exception:
            connection.rollback()
            raise
    return result


def reconcile(
    database: Path,
    review_id: str,
    report_path: Path,
    repo: Path = ROOT,
) -> dict:
    report_path = report_path.resolve()
    repo = repo.resolve()
    report = parse_reconciliation(
        json.loads(report_path.read_text(encoding="utf-8"))
    )
    if report["review_id"] != review_id:
        raise ValueError("rebase analysis names another workflow review")
    verify_reconciliation_range(repo, report)
    evidence = validate_reconciliation_evidence(report_path.parent, report["evidence"])
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        connection.execute("BEGIN IMMEDIATE")
        try:
            digest = store.sha256(report_path)
            existing = connection.execute(
                "SELECT report_digest FROM workflow_reconciliations WHERE review_id=?",
                (review_id,),
            ).fetchone()
            if existing is not None:
                if existing["report_digest"] != digest:
                    raise ValueError("workflow review already has another rebase analysis")
                connection.rollback()
                return reconciliation_summary(connection, review_id)
            review = connection.execute(
                "SELECT * FROM workflow_reviews WHERE id=?", (review_id,)
            ).fetchone()
            if review is None or review["status"] != "reviewed":
                raise ValueError("rebase analysis requires a reviewed retrospective")
            if report["review_end_commit"] != review["end_commit"]:
                raise ValueError("rebase analysis does not target the reviewed delivery")
            findings = connection.execute(
                "SELECT id, decision FROM workflow_findings WHERE source=? ORDER BY id",
                (review_id,),
            ).fetchall()
            if not findings or any(row["decision"] == "pending" for row in findings):
                raise ValueError("decide every retrospective finding before rebase analysis")
            if {row["id"] for row in findings} != {
                row["finding_id"] for row in report["finding_outcomes"]
            }:
                raise ValueError("rebase analysis must address every retrospective finding")
            retained_digest = store.register_artifact(
                connection, report_path, "application/json"
            )
            if retained_digest != digest:
                raise ValueError("rebase analysis changed while importing")
            connection.execute(
                "INSERT INTO workflow_reconciliations(review_id, rebase_base_commit, "
                "dark_base_commit, dark_head_commit, rebased_commit, report_digest, "
                "measurements_json, created_at) VALUES(?, ?, ?, ?, ?, ?, ?, ?)",
                (
                    review_id,
                    report["rebase_base_commit"],
                    report["dark_base_commit"],
                    report["dark_head_commit"],
                    report["rebased_commit"],
                    digest,
                    store.canonical_json(report["measurements"]),
                    store.now(),
                ),
            )
            for item, artifact_digest in evidence:
                retained = store.register_artifact(
                    connection,
                    report_path.parent / item["path"],
                    item["media_type"],
                )
                if retained != artifact_digest:
                    raise ValueError("rebase evidence changed while importing")
                connection.execute(
                    "INSERT INTO workflow_reconciliation_evidence(review_id, "
                    "artifact_digest, label) VALUES(?, ?, ?)",
                    (review_id, retained, item["label"]),
                )
            store.record_event(
                connection,
                "workflow-review",
                review_id,
                "dark-rebase-analyzed",
                {
                    "rebased_commit": report["rebased_commit"],
                    "report_digest": digest,
                },
            )
            connection.commit()
        except Exception:
            connection.rollback()
            raise
    with closing(store.connect(database)) as connection:
        return reconciliation_summary(connection, review_id)


def freeze(database: Path, review_id: str, workflow_versions: dict[str, str], output: Path) -> dict:
    if not workflow_versions:
        raise ValueError("freeze requires workflow versions")
    output = output.resolve()
    if output.exists():
        raise ValueError(f"freeze output already exists: {output}")
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        connection.execute("BEGIN IMMEDIATE")
        try:
            review = connection.execute(
                "SELECT * FROM workflow_reviews WHERE id=?", (review_id,)
            ).fetchone()
            if review is None or review["status"] != "reviewed":
                raise ValueError("only one reviewed retrospective can be frozen")
            findings = connection.execute(
                "SELECT * FROM workflow_findings WHERE source=? ORDER BY id", (review_id,)
            ).fetchall()
            if not findings:
                raise ValueError("retrospective has no measured findings")
            for finding in findings:
                if finding["decision"] == "pending":
                    raise ValueError(f"finding awaits independent analysis: {finding['id']}")
                if finding["decision"] == "accepted" and not finding["adopted_version"]:
                    raise ValueError(f"accepted finding has no adopted version: {finding['id']}")
                evidence_count = connection.execute(
                    "SELECT COUNT(*) FROM workflow_finding_evidence WHERE finding_id=?",
                    (finding["id"],),
                ).fetchone()[0]
                if evidence_count == 0:
                    raise ValueError(f"finding has no retained evidence: {finding['id']}")
            reconciliation = connection.execute(
                "SELECT * FROM workflow_reconciliations WHERE review_id=?", (review_id,)
            ).fetchone()
            if reconciliation is None:
                raise ValueError("workflow review lacks the required Dark rebase analysis")
            result = {
                "contract": "card-agent-retrospective-freeze-v1",
                "schema_version": 1,
                "review_id": review_id,
                "start_commit": review["start_commit"],
                "end_commit": review["end_commit"],
                "review_digest": review["review_digest"],
                "review_sets": review_sets(connection, review_id),
                "rebase_analysis": {
                    "report_digest": reconciliation["report_digest"],
                    "rebase_base_commit": reconciliation["rebase_base_commit"],
                    "dark_head_commit": reconciliation["dark_head_commit"],
                    "rebased_commit": reconciliation["rebased_commit"],
                    "measurements": json.loads(reconciliation["measurements_json"]),
                },
                "workflow_versions": workflow_versions,
                "findings": [
                    {
                        "id": finding["id"],
                        "class": finding["finding_class"],
                        "decision": finding["decision"],
                        "owner": finding["owner"],
                        "adopted_version": finding["adopted_version"],
                    }
                    for finding in findings
                ],
            }
            connection.execute(
                "UPDATE workflow_reviews SET status='frozen', workflow_versions_json=?, "
                "updated_at=? WHERE id=? AND status='reviewed'",
                (store.canonical_json(workflow_versions), store.now(), review_id),
            )
            store.record_event(
                connection, "workflow-review", review_id, "workflow-review-frozen", result
            )
            connection.commit()
        except Exception:
            connection.rollback()
            raise
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(store.pretty_json(result), encoding="utf-8")
    return result


def status(database: Path) -> dict:
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        return {
            "reviews": [
                {
                    **dict(row),
                    "sets": review_sets(connection, row["id"]),
                    "workflow_versions": json.loads(row["workflow_versions_json"] or "{}"),
                    "workflow_versions_json": None,
                    "rebase_analysis": reconciliation_status(connection, row["id"]),
                    "findings": [
                        dict(finding) for finding in connection.execute(
                            "SELECT id, finding_class, decision, owner, adopted_version "
                            "FROM workflow_findings WHERE source=? ORDER BY id", (row["id"],)
                        ).fetchall()
                    ],
                }
                for row in connection.execute(
                    "SELECT * FROM workflow_reviews ORDER BY created_at, id"
                ).fetchall()
            ]
        }


def parse_review(value: object) -> dict:
    if not isinstance(value, dict) or value.get("contract") != "card-agent-retrospective-v1" or value.get("schema_version") != 1:
        raise ValueError("unsupported retrospective contract")
    if set(value) != {
        "contract", "schema_version", "review_id", "start_commit", "end_commit",
        "sets", "measurements", "findings",
    }:
        raise ValueError("retrospective fields do not match the contract")
    if not FINDING_ID.fullmatch(str(value.get("review_id", ""))):
        raise ValueError("invalid review ID")
    if not COMMIT.fullmatch(str(value.get("start_commit", ""))) or not COMMIT.fullmatch(str(value.get("end_commit", ""))):
        raise ValueError("retrospective requires exact start and end commits")
    sets = value.get("sets")
    if not isinstance(sets, list) or not sets or len(sets) != len(set(sets)) or any(re.fullmatch(r"[A-Z0-9]{3}", str(item)) is None for item in sets):
        raise ValueError("retrospective requires set codes")
    measurements = value.get("measurements")
    required_measurements = {
        "card_counts", "failed_checks", "manual_interventions", "merge_repairs",
        "repeated_checks", "route_counts", "timing_reports", "throughput",
    }
    if not isinstance(measurements, dict) or set(measurements) != required_measurements:
        raise ValueError("retrospective measurements are incomplete")
    throughput = measurements["throughput"]
    throughput_fields = {
        "verified_cards", "elapsed_seconds", "manual_intervention_seconds", "scope"
    }
    if not isinstance(throughput, dict) or set(throughput) not in (
        throughput_fields, throughput_fields | {"timing_limitations"}
    ):
        raise ValueError("retrospective throughput measurement is incomplete")
    limitations = throughput.get("timing_limitations")
    missing_time = any(throughput[key] is None for key in (
        "elapsed_seconds", "manual_intervention_seconds"
    ))
    if (
        not isinstance(throughput["verified_cards"], int)
        or isinstance(throughput["verified_cards"], bool)
        or throughput["verified_cards"] < 1
        or (throughput["elapsed_seconds"] is not None
            and not positive_number(throughput["elapsed_seconds"]))
        or (throughput["manual_intervention_seconds"] is not None
            and not nonnegative_number(throughput["manual_intervention_seconds"]))
        or (missing_time and (not isinstance(limitations, str) or not limitations.strip()))
        or (limitations is not None and (not isinstance(limitations, str) or len(limitations) > 2000))
        or throughput["scope"] != "queue-start-to-green-delivery-v1"
    ):
        raise ValueError("retrospective throughput values are invalid")
    findings = value.get("findings")
    if not isinstance(findings, list) or not findings:
        raise ValueError("retrospective requires findings")
    seen = set()
    for finding in findings:
        if not isinstance(finding, dict) or set(finding) not in (
            {"id", "class", "summary", "decision", "reason", "owner", "evidence"},
            {"id", "class", "summary", "decision", "reason", "owner", "adopted_version", "evidence"},
        ) or not FINDING_ID.fullmatch(str(finding.get("id", ""))) or finding["id"] in seen:
            raise ValueError("retrospective finding IDs are invalid or repeated")
        seen.add(finding["id"])
        if finding.get("class") not in CLASSES or finding.get("decision") not in DECISIONS:
            raise ValueError(f"finding has invalid class or decision: {finding['id']}")
        for key in ("summary", "reason", "owner"):
            if not isinstance(finding.get(key), str) or not finding[key].strip():
                raise ValueError(f"finding lacks {key}: {finding['id']}")
        if finding["decision"] == "accepted" and not isinstance(finding.get("adopted_version"), str):
            raise ValueError(f"accepted finding lacks adopted version: {finding['id']}")
        evidence = finding.get("evidence")
        if not isinstance(evidence, list) or not evidence:
            raise ValueError(f"finding lacks evidence: {finding['id']}")
    return value


def parse_reconciliation(value: object) -> dict:
    expected = {
        "contract",
        "schema_version",
        "review_id",
        "review_end_commit",
        "rebase_base_commit",
        "dark_base_commit",
        "dark_head_commit",
        "rebased_commit",
        "measurements",
        "finding_outcomes",
        "evidence",
    }
    if (
        not isinstance(value, dict)
        or set(value) != expected
        or value.get("contract") != "card-agent-rebase-analysis-v1"
        or value.get("schema_version") != 1
        or not FINDING_ID.fullmatch(str(value.get("review_id", "")))
    ):
        raise ValueError("unsupported Dark rebase analysis contract")
    for field in (
        "review_end_commit",
        "rebase_base_commit",
        "dark_base_commit",
        "dark_head_commit",
        "rebased_commit",
    ):
        if not COMMIT.fullmatch(str(value.get(field, ""))):
            raise ValueError(f"rebase analysis has invalid {field}")
    measurements = value.get("measurements")
    expected_measurements = {
        "absorbed_candidates",
        "gate_elapsed_seconds",
        "gate_instructions_retired",
        "gate_maximum_resident_kib",
        "gate_status",
        "gate_system_seconds",
        "gate_user_seconds",
        "manual_repair_seconds",
        "manual_repairs",
        "stale_dependencies",
        "textual_conflicts",
    }
    if not isinstance(measurements, dict) or set(measurements) not in (
        expected_measurements, expected_measurements | {"timing_limitations"}
    ):
        raise ValueError("rebase analysis measurements are incomplete")
    missing = any(measurements[field] is None for field in ("gate_instructions_retired", "manual_repair_seconds"))
    limitation = measurements.get("timing_limitations")
    if ((missing and not limitation) or
            (limitation is not None and (not isinstance(limitation, str) or not limitation.strip() or len(limitation) > 2000))):
        raise ValueError("unmeasured rebase timing requires timing_limitations")
    for field in (
        "absorbed_candidates",
        "gate_instructions_retired",
        "gate_maximum_resident_kib",
        "manual_repairs",
        "stale_dependencies",
        "textual_conflicts",
    ):
        if field == "gate_instructions_retired" and measurements[field] is None:
            continue
        if (
            not isinstance(measurements[field], int)
            or isinstance(measurements[field], bool)
            or measurements[field] < 0
        ):
            raise ValueError(f"rebase analysis has invalid {field}")
    for field in (
        "gate_user_seconds",
        "gate_system_seconds",
        "manual_repair_seconds",
    ):
        if field == "manual_repair_seconds" and measurements[field] is None:
            continue
        if not nonnegative_number(measurements[field]):
            raise ValueError(f"rebase analysis has invalid {field}")
    if not positive_number(measurements["gate_elapsed_seconds"]):
        raise ValueError("rebase analysis has invalid gate_elapsed_seconds")
    if measurements["gate_status"] != "passed":
        raise ValueError("Dark rebase production gate did not pass")
    outcomes = value.get("finding_outcomes")
    if not isinstance(outcomes, list) or not outcomes:
        raise ValueError("rebase analysis lacks finding outcomes")
    seen = set()
    for outcome in outcomes:
        if (
            not isinstance(outcome, dict)
            or set(outcome) != {"finding_id", "outcome", "reason"}
            or not FINDING_ID.fullmatch(str(outcome.get("finding_id", "")))
            or outcome["finding_id"] in seen
            or outcome.get("outcome") not in REBASE_OUTCOMES
            or not isinstance(outcome.get("reason"), str)
            or not outcome["reason"].strip()
        ):
            raise ValueError("rebase analysis finding outcomes are invalid")
        seen.add(outcome["finding_id"])
    evidence = value.get("evidence")
    if not isinstance(evidence, list) or not evidence:
        raise ValueError("rebase analysis lacks retained evidence")
    return value


def positive_number(value: object) -> bool:
    return nonnegative_number(value) and value > 0


def nonnegative_number(value: object) -> bool:
    return (
        isinstance(value, (int, float))
        and not isinstance(value, bool)
        and math.isfinite(value)
        and value >= 0
    )


def validate_evidence(root: Path, findings: list[dict]) -> dict[str, list[tuple[dict, str]]]:
    result = {}
    for finding in findings:
        values = []
        for item in finding["evidence"]:
            if not isinstance(item, dict) or set(item) != {"label", "media_type", "path", "sha256"}:
                raise ValueError(f"invalid evidence entry: {finding['id']}")
            path = (root / item["path"]).resolve()
            try:
                path.relative_to(root.resolve())
            except ValueError as error:
                raise ValueError("evidence path escapes review directory") from error
            if not path.is_file() or store.sha256(path) != item["sha256"]:
                raise ValueError(f"missing or changed evidence: {item['path']}")
            values.append((item, item["sha256"]))
        result[finding["id"]] = values
    return result


def validate_reconciliation_evidence(
    root: Path, evidence: list[dict]
) -> list[tuple[dict, str]]:
    result = []
    resolved_root = root.resolve()
    for item in evidence:
        if not isinstance(item, dict) or set(item) != {
            "label", "media_type", "path", "sha256"
        }:
            raise ValueError("invalid rebase analysis evidence entry")
        path = (resolved_root / item["path"]).resolve()
        try:
            path.relative_to(resolved_root)
        except ValueError as error:
            raise ValueError("rebase analysis evidence escapes its directory") from error
        if (
            not isinstance(item["label"], str)
            or not item["label"].strip()
            or not isinstance(item["media_type"], str)
            or not item["media_type"].strip()
            or not isinstance(item["path"], str)
            or not re.fullmatch(r"[0-9a-f]{64}", str(item["sha256"]))
            or not path.is_file()
            or store.sha256(path) != item["sha256"]
        ):
            raise ValueError("rebase analysis evidence is absent or invalid")
        result.append((item, item["sha256"]))
    return result


def verify_range(repo: Path, start: str, end: str) -> None:
    for commit in (start, end):
        subprocess.run(("git", "cat-file", "-e", f"{commit}^{{commit}}"), cwd=repo, check=True)
    if subprocess.run(
        ("git", "merge-base", "--is-ancestor", start, end), cwd=repo,
        stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
    ).returncode != 0:
        raise ValueError("retrospective commit range is not ancestral")


def verify_reconciliation_range(repo: Path, report: dict) -> None:
    commits = (
        report["review_end_commit"],
        report["rebase_base_commit"],
        report["dark_base_commit"],
        report["dark_head_commit"],
        report["rebased_commit"],
    )
    for commit in commits:
        subprocess.run(
            ("git", "cat-file", "-e", f"{commit}^{{commit}}"), cwd=repo, check=True
        )
    ancestry = (
        (report["review_end_commit"], report["rebase_base_commit"]),
        (report["dark_base_commit"], report["dark_head_commit"]),
        (report["rebase_base_commit"], report["rebased_commit"]),
    )
    for ancestor, descendant in ancestry:
        if subprocess.run(
            ("git", "merge-base", "--is-ancestor", ancestor, descendant),
            cwd=repo,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        ).returncode != 0:
            raise ValueError("rebase analysis commit relationships are invalid")


def review_summary(connection, review_id: str) -> dict:
    review = connection.execute("SELECT * FROM workflow_reviews WHERE id=?", (review_id,)).fetchone()
    return {
        "review_id": review_id,
        "status": review["status"],
        "start_commit": review["start_commit"],
        "end_commit": review["end_commit"],
        "review_digest": review["review_digest"],
        "sets": review_sets(connection, review_id),
        "findings": connection.execute(
            "SELECT COUNT(*) FROM workflow_findings WHERE source=?", (review_id,)
        ).fetchone()[0],
    }


def review_sets(connection, review_id: str) -> list[str]:
    return [
        row["set_code"]
        for row in connection.execute(
            "SELECT set_code FROM workflow_review_sets WHERE review_id=? ORDER BY set_code",
            (review_id,),
        ).fetchall()
    ]


def reconciliation_summary(connection, review_id: str) -> dict:
    row = connection.execute(
        "SELECT rebase_base_commit, dark_base_commit, dark_head_commit, "
        "rebased_commit, report_digest, measurements_json, created_at "
        "FROM workflow_reconciliations WHERE review_id=?",
        (review_id,),
    ).fetchone()
    if row is None:
        raise ValueError("workflow review has no rebase analysis")
    return {
        "review_id": review_id,
        "rebase_base_commit": row["rebase_base_commit"],
        "dark_base_commit": row["dark_base_commit"],
        "dark_head_commit": row["dark_head_commit"],
        "rebased_commit": row["rebased_commit"],
        "report_digest": row["report_digest"],
        "measurements": json.loads(row["measurements_json"]),
        "created_at": row["created_at"],
    }


def reconciliation_status(connection, review_id: str) -> dict | None:
    row = connection.execute(
        "SELECT rebased_commit, report_digest, measurements_json, created_at "
        "FROM workflow_reconciliations WHERE review_id=?",
        (review_id,),
    ).fetchone()
    if row is None:
        return None
    return {
        "rebased_commit": row["rebased_commit"],
        "report_digest": row["report_digest"],
        "measurements": json.loads(row["measurements_json"]),
        "created_at": row["created_at"],
    }


def assignments(values: list[str]) -> dict[str, str]:
    result = {}
    for value in values:
        key, separator, item = value.partition("=")
        if not separator or not key or not item or key in result:
            raise ValueError(f"invalid workflow version: {value}")
        result[key] = item
    return dict(sorted(result.items()))


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, json.JSONDecodeError, subprocess.CalledProcessError) as error:
        print(f"card-agent retrospective failed: {error}")
        raise SystemExit(2) from error
