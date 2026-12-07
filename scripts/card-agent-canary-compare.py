#!/usr/bin/env python3
"""Compare a completed global card canary with its retained set-local baseline."""

from __future__ import annotations

import argparse
from contextlib import closing
import json
import math
from pathlib import Path
import sqlite3
import sys

import card_agent_store as store


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("database", type=Path)
    parser.add_argument("canary_id")
    parser.add_argument("--output", required=True, type=Path)
    arguments = parser.parse_args()
    report = compare(arguments.database, arguments.canary_id, arguments.output)
    print(store.pretty_json(report), end="")
    return 0 if report["status"] == "passed" else 2


def compare(database: Path, canary_id: str, output: Path) -> dict:
    output = output.resolve()
    if output.exists():
        raise ValueError(f"comparison output already exists: {output}")
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        row = connection.execute(
            "SELECT c.status, c.review_id, c.report_digest, ca.uri AS canary_uri, "
            "r.review_digest, ra.uri AS review_uri "
            "FROM canary_runs c JOIN artifacts ca ON ca.digest=c.report_digest "
            "JOIN workflow_reviews r ON r.id=c.review_id "
            "JOIN artifacts ra ON ra.digest=r.review_digest WHERE c.id=?",
            (canary_id,),
        ).fetchone()
        if row is None or row["status"] != "ready-for-publication":
            raise ValueError("comparison requires a completed publication-ready canary")
        if connection.execute(
            "SELECT 1 FROM canary_comparisons WHERE canary_id=?", (canary_id,)
        ).fetchone() is not None:
            raise ValueError("canary already has a retained baseline comparison")
        values = dict(row)

    canary = load_artifact(Path(values["canary_uri"]), values["report_digest"])
    review = load_artifact(Path(values["review_uri"]), values["review_digest"])
    if (
        canary.get("contract") != "card-agent-canary-report-v1"
        or canary.get("canary_id") != canary_id
        or canary.get("status") != "ready-for-publication"
    ):
        raise ValueError("stored canary report does not match the completed run")
    if (
        review.get("contract") != "card-agent-retrospective-v1"
        or review.get("review_id") != values["review_id"]
    ):
        raise ValueError("stored retrospective does not match the canary baseline")

    baseline = baseline_metrics(review)
    measured = canary_metrics(canary)
    throughput_improved = (
        measured["cards_per_hour"] > baseline["cards_per_hour"]
        if baseline["cards_per_hour"] is not None else None
    )
    intervention_improved = (
        measured["manual_intervention_seconds"]
        <= baseline["manual_intervention_seconds"]
        if baseline["manual_intervention_seconds"] is not None else None
    )
    checks = (throughput_improved, intervention_improved)
    status = "failed" if False in checks else "not-comparable" if None in checks else "passed"
    reasons = []
    if throughput_improved is False:
        reasons.append("verified cards per hour did not improve")
    if intervention_improved is False:
        reasons.append("manual intervention time increased")
    if None in checks:
        reasons.append("historical timing is unknown; this run cannot establish an improvement")
    report = {
        "contract": "card-agent-canary-comparison-v1",
        "schema_version": 1,
        "canary_id": canary_id,
        "baseline_review_id": values["review_id"],
        "status": status,
        "reason": "; ".join(reasons),
        "baseline": baseline,
        "canary": measured,
        "change": {
            "cards_per_hour": round(
                measured["cards_per_hour"] - baseline["cards_per_hour"], 3
            ) if baseline["cards_per_hour"] is not None else None,
            "cards_per_hour_ratio": round(
                measured["cards_per_hour"] / baseline["cards_per_hour"], 4
            ) if baseline["cards_per_hour"] is not None else None,
            "manual_intervention_seconds": round(
                measured["manual_intervention_seconds"]
                - baseline["manual_intervention_seconds"],
                3,
            ) if baseline["manual_intervention_seconds"] is not None else None,
        },
    }
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(store.pretty_json(report), encoding="utf-8")
    with closing(store.connect(database)) as connection:
        store.create_schema(connection)
        connection.execute("BEGIN IMMEDIATE")
        try:
            run = connection.execute(
                "SELECT status, review_id FROM canary_runs WHERE id=?", (canary_id,)
            ).fetchone()
            if (
                run is None
                or run["status"] != "ready-for-publication"
                or run["review_id"] != values["review_id"]
            ):
                raise ValueError("canary changed before comparison was retained")
            digest = store.register_artifact(connection, output, "application/json")
            connection.execute(
                "INSERT INTO canary_comparisons(canary_id, baseline_review_id, status, "
                "report_digest, created_at) VALUES(?, ?, ?, ?, ?)",
                (canary_id, values["review_id"], status, digest, store.now()),
            )
            store.record_event(
                connection,
                "canary",
                canary_id,
                "canary-baseline-compared",
                {"status": status, "report_digest": digest},
            )
            connection.commit()
        except Exception:
            connection.rollback()
            raise
    return report


def load_artifact(path: Path, digest: str) -> dict:
    if not path.is_file() or store.sha256(path) != digest:
        raise ValueError(f"retained artifact is absent or changed: {path}")
    value = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(value, dict):
        raise ValueError(f"retained artifact is not an object: {path}")
    return value


def baseline_metrics(review: dict) -> dict:
    try:
        value = review["measurements"]["throughput"]
        cards = value["verified_cards"]
        elapsed = value["elapsed_seconds"]
        intervention = value["manual_intervention_seconds"]
        scope = value["scope"]
    except (KeyError, TypeError) as error:
        raise ValueError("retrospective lacks a throughput baseline") from error
    require_count(cards, "baseline verified cards")
    if elapsed is not None:
        require_positive(elapsed, "baseline elapsed seconds")
    if intervention is not None:
        require_nonnegative(intervention, "baseline intervention seconds")
    if (elapsed is None or intervention is None) and not str(value.get("timing_limitations") or "").strip():
        raise ValueError("unknown baseline timings require an explanation")
    if scope != "queue-start-to-green-delivery-v1":
        raise ValueError("retrospective throughput scope is incompatible")
    return {
        "scope": scope,
        "verified_cards": cards,
        "elapsed_seconds": round(elapsed, 3) if elapsed is not None else None,
        "cards_per_hour": round(cards * 3600 / elapsed, 3) if elapsed is not None else None,
        "manual_intervention_seconds": round(intervention, 3) if intervention is not None else None,
        "timing_limitations": value.get("timing_limitations"),
    }


def canary_metrics(canary: dict) -> dict:
    try:
        performance = canary["performance"]
        cards = performance["fresh_cards"]
        elapsed = performance["elapsed_seconds"]
        rate = performance["cards_per_hour"]
        scope = performance["throughput_scope"]
        interventions = canary["manual_interventions"]
    except (KeyError, TypeError) as error:
        raise ValueError("canary report lacks performance evidence") from error
    require_count(cards, "canary verified cards")
    require_positive(elapsed, "canary elapsed seconds")
    require_positive(rate, "canary cards per hour")
    if not isinstance(interventions, int) or isinstance(interventions, bool):
        raise ValueError("canary intervention count is invalid")
    if interventions != 0:
        raise ValueError("publication-ready canary reports operator intervention")
    if scope != "queue-start-to-green-delivery-v1":
        raise ValueError("canary throughput scope is incompatible")
    minimum_rate = cards * 3600 / (elapsed + 0.0005)
    maximum_rate = cards * 3600 / max(elapsed - 0.0005, 0.0005)
    if not minimum_rate - 0.001 <= rate <= maximum_rate + 0.001:
        raise ValueError("canary cards-per-hour evidence is inconsistent")
    return {
        "scope": scope,
        "verified_cards": cards,
        "elapsed_seconds": round(elapsed, 3),
        "cards_per_hour": round(rate, 3),
        "manual_intervention_seconds": 0.0,
    }


def require_count(value: object, label: str) -> None:
    if not isinstance(value, int) or isinstance(value, bool) or value < 1:
        raise ValueError(f"{label} must be a positive integer")


def require_positive(value: object, label: str) -> None:
    if (
        not isinstance(value, (int, float))
        or isinstance(value, bool)
        or not math.isfinite(value)
        or value <= 0
    ):
        raise ValueError(f"{label} must be positive")


def require_nonnegative(value: object, label: str) -> None:
    if (
        not isinstance(value, (int, float))
        or isinstance(value, bool)
        or not math.isfinite(value)
        or value < 0
    ):
        raise ValueError(f"{label} must be nonnegative")


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except (OSError, ValueError, json.JSONDecodeError, sqlite3.Error) as error:
        print(f"card-agent canary comparison failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
