"""Read-only queue export; also sent over SSH without installing remote code."""

from __future__ import annotations

from contextlib import closing
from datetime import datetime, timezone
import json
import hashlib
import math
from pathlib import Path
import sqlite3
import sys


# Explicit fields keep filesystem locations, prompts and command payloads out
# of the browser. Missing historical tables/columns remain distinguishable.
FIELDS = {
    "jobs": "id wave_id kind route status job_json worker lease_expires_at validation_worker validation_lease_expires_at failure_reason created_at updated_at",
    "attempts": "id job_id attempt_number kind stage worker state_json started_at updated_at finished_at",
    "validations": "id candidate_id worker status failure_reason created_at updated_at finished_at",
    "candidates": "id job_id status created_at updated_at",
    "dependencies": "job_id dependency_id",
    "events": "id entity_type entity_id event_type payload_json created_at",
    "epochs": "id epoch_number status base_commit delivery_commit created_at updated_at",
    "epoch_builds": "id epoch_id status executor failure_reason started_at updated_at finished_at",
    "epoch_build_stages": "build_id position stage status metrics_json",
    "canary_runs": "id status completed_epochs target_epochs failure_reason started_at updated_at finished_at",
    "card_worksets": "source_id review_job_id implementation_job_id base_commit status reason created_at updated_at",
    "pipeline_lanes": "id base_commit generation phase pause_reason active_epoch_id ready_build_id created_at updated_at",
    "lane_jobs": "job_id lane_id generation role",
    "lane_epochs": "epoch_id lane_id generation",
    "candidate_quarantine": "id epoch_id candidate_id job_id failed_build_id review_id supervisor_job_id status reason finding_digests_json created_at resolved_at",
    "card_identities": "oracle_id name implementation_status created_at updated_at",
    "card_sets": "oracle_id set_code",
    "queue_control": "leasing_paused reason updated_at",
}

# The inventory holds every card of every imported set (about 32,000 since the
# whole-corpus import). The page lists a card only once it is verified or a job
# has touched it; the rest are counted per set and status, not shipped as rows.
LISTED_IDENTITIES = ("implementation_status='verified' "
                     "OR oracle_id IN (SELECT oracle_id FROM job_cards)")
# Campaign and canary events carry whole intake manifests, about 400 MB between
# them, and nothing on the page reads them; skip their payloads in SQL so the
# reader never loads those pages.
COLUMN_EXPRESSIONS = {
    ("events", "payload_json"): ("CASE WHEN entity_type IN ('optimistic-campaign','optimistic-canary') "
                                 "THEN NULL ELSE payload_json END AS payload_json"),
}
TABLE_FILTERS = {
    "card_identities": LISTED_IDENTITIES,
    "card_sets": f"oracle_id IN (SELECT oracle_id FROM card_identities WHERE {LISTED_IDENTITIES})",
}


def inventory(connection, tables) -> dict | None:
    """Card counts by set and implementation status for the whole inventory."""
    if not {"card_identities", "card_sets"} <= tables:
        return None
    counts: dict = {}
    for set_code, status, count in connection.execute(
            "SELECT s.set_code, i.implementation_status, COUNT(DISTINCT i.oracle_id) "
            "FROM card_sets s JOIN card_identities i ON i.oracle_id=s.oracle_id "
            "GROUP BY s.set_code, i.implementation_status"):
        counts.setdefault(set_code, {})[status or "unknown"] = count
    statuses = dict(connection.execute(
        "SELECT COALESCE(implementation_status, 'unknown'), COUNT(*) FROM card_identities GROUP BY 1"))
    return {"sets": counts, "statuses": statuses}


JOB_EVENT_STATES = {
    "job-leased": "leased", "job-verified": "verified-candidate",
    "job-verification-failed": "verification-failed", "job-failed": "failed",
    "job-promoted": "promoted", "candidate-needs-review": "needs_review",
    "expired-candidate-requeued": "queued", "validation-retried": "candidate-unverified",
    "review-enqueued": "queued",
}


def decoded(value: str | None) -> dict:
    try:
        result = json.loads(value or "{}")
        return result if isinstance(result, dict) else {}
    except (ValueError, TypeError):
        return {}


def decision_fact(entity, kind, payload):
    """Allowlist event facts before SSH export; never send plans or stop proofs."""
    def obj(value):
        return value if isinstance(value, dict) else {}
    def string(value):
        return value[:200] if isinstance(value, str) else None
    def number(value):
        return value if type(value) in (int, float) and math.isfinite(value) and value >= 0 else None
    def owner(value):
        return hashlib.sha256(json.dumps(value, sort_keys=True, separators=(',', ':')).encode()).hexdigest() if isinstance(value, dict) else None
    def resource(value):
        value = obj(value)
        return {'token': string(value.get('token')), 'owner_digest': owner(value.get('owner'))}
    if entity == 'fleet-resource' and kind in {'reserved', 'released'}:
        return resource(payload)
    if entity != 'optimistic-reassessment':
        return None
    result = {'attempt': string(payload.get('attempt'))}
    if kind == 'approved':
        budget, plan = obj(payload.get('budget')), obj(payload.get('plan'))
        cards = plan.get('cards')
        result.update(max_attempts=number(budget.get('max_attempts')),
            cards=[{'name': string(c.get('name')), 'oracle_id': string(c.get('oracle_id'))}
                   for c in (cards if isinstance(cards, list) else [])[:16] if isinstance(c, dict)])
    elif kind == 'started':
        job = obj(payload.get('job'))
        result.update(resource(payload.get('reservation')))
        result.update(number=number(payload.get('number')), profile=string(job.get('execution_profile')))
    elif kind == 'registered':
        result['host'] = string(obj(payload.get('runner')).get('host'))
    elif kind == 'finished':
        execution = obj(obj(obj(payload.get('payload')).get('receipt')).get('execution'))
        usage = obj(payload.get('usage'))
        result.update(status=string(payload.get('status')), model=string(execution.get('model')),
                      effort=string(execution.get('reasoning_effort')),
                      wall_seconds=number(obj(obj(payload.get('payload')).get('receipt')).get('wall_seconds')),
                      usage={'status': string(usage.get('status')), **{k: number(usage.get(k)) for k in ('estimated_usd', 'input_tokens', 'output_tokens')}})
    elif kind == 'resource-released':
        result.update(resource(payload.get('release')))
    else:
        return None
    return result


def read(database: Path) -> dict:
    uri = database.resolve().as_uri() + "?mode=ro"
    with closing(sqlite3.connect(uri, uri=True, timeout=5)) as connection:
        connection.row_factory = sqlite3.Row
        connection.execute("PRAGMA query_only=ON")
        connection.execute("BEGIN")
        tables = {
            r[0]
            for r in connection.execute(
                "SELECT name FROM sqlite_master WHERE type='table'"
            )
        }
        if "jobs" not in tables:
            raise ValueError("not a card coordinator database (jobs table missing)")
        output = {"read_at": datetime.now(timezone.utc).isoformat(), "tables": {}}
        for table, fields in FIELDS.items():
            if table not in tables:
                output["tables"][table] = None
                continue
            columns = {r[1] for r in connection.execute(f"PRAGMA table_info({table})")}
            selected = [field for field in fields.split() if field in columns]
            where = TABLE_FILTERS.get(table) if "job_cards" in tables else None
            rows = [
                dict(row)
                for row in connection.execute(
                    f"SELECT {','.join(COLUMN_EXPRESSIONS.get((table, field), field) for field in selected)} "
                    f"FROM {table}" + (f" WHERE {where}" if where else "")
                )
            ]
            for row in rows:
                if table == "jobs":
                    job = decoded(row.pop("job_json", None))
                    row["set_code"] = job.get("set_code")
                    row["profile"] = job.get("execution_profile")
                    row["cards"] = [
                        {key: card.get(key) for key in ("name", "oracle_id")}
                        for card in job.get("cards", [])
                    ]
                    row["subject"] = job.get("subject")
                    row["cost_cards"] = []
                    row["cost_candidate_ids"] = []
                    row["cost_source_job_ids"] = []
                    if job.get("job_kind") == "supervisor":
                        for evidence in job.get("evidence", []):
                            if evidence.get("label") == "foundation-context":
                                source = decoded(evidence.get("content")).get("source_id")
                                if isinstance(source, str):
                                    row["cost_source_job_ids"].append(source)
                            if evidence.get("label") == "retirement-context":
                                sources = decoded(evidence.get("content")).get("source_job_ids", [])
                                if isinstance(sources, list):
                                    row["cost_source_job_ids"].extend(source for source in sources if isinstance(source, str))
                            if evidence.get("label") == "workset-assignment":
                                row["cost_cards"].extend(
                                    {key: card.get(key) for key in ("name", "oracle_id")}
                                    for card in decoded(evidence.get("content")).get("cards", []))
                            if evidence.get("label") == "batch-context":
                                row["cost_cards"].extend(
                                    {key: card.get(key) for key in ("name", "oracle_id")}
                                    for card in decoded(evidence.get("content")).get("cards", []))
                        row["cost_candidate_ids"] = [
                            decoded(e.get("content"))["candidate_id"]
                            for e in job.get("evidence", []) if e.get("label", "").startswith("candidate-")
                            and isinstance(decoded(e.get("content")).get("candidate_id"), str)
                        ]
                    if job.get("job_kind") == "semantic-review":
                        for evidence in job.get("evidence", []):
                            checks = decoded(evidence.get("content")).get("checks", {})
                            if isinstance(checks, dict):
                                row["cost_candidate_ids"].extend(
                                    value for value in checks.get("candidate_ids", []) if isinstance(value, str))
                                source = checks.get("job", {})
                                row["cost_cards"].extend(
                                    {key: card.get(key) for key in ("name", "oracle_id")}
                                    for card in source.get("cards", []) if isinstance(card, dict))
                if table == "attempts":
                    state = decoded(row.pop("state_json", None))
                    row["execution"] = {
                        key: state.get(key)
                        for key in (
                            "model",
                            "reasoning_effort",
                            "profile",
                            "host",
                            "wall_seconds",
                            "cpu_seconds",
                            "input_tokens",
                            "output_tokens",
                        )
                    }
                    usage = state.get("usage")
                    if isinstance(usage, dict):
                        row["execution"]["usage"] = {
                            key: usage.get(key) for key in (
                                "contract", "status", "price_version", "estimated_usd",
                                "input_tokens", "cached_input_tokens", "cache_write_input_tokens",
                                "output_tokens", "reasoning_output_tokens", "unpriced_requests")}
                        row["execution"]["usage"]["models"] = [
                            {key: model.get(key) for key in ("model", "reasoning_effort",
                             "estimated_usd", "input_tokens", "cached_input_tokens",
                             "cache_write_input_tokens", "output_tokens", "reasoning_output_tokens")}
                            for model in usage.get("models", []) if isinstance(model, dict)]
                if table == "events":
                    payload = decoded(row.pop("payload_json", None))
                    fact = decision_fact(row.get('entity_type'), row.get('event_type'), payload)
                    if fact is not None:
                        row['decision_fact'] = fact
                    row["transition"] = {
                        key: payload[key] for key in ("from", "to") if key in payload
                    }
                    kind = row.get("event_type")
                    if row["entity_type"] == "job" and not row["transition"].get("to"):
                        target = JOB_EVENT_STATES.get(kind)
                        if kind == "job-finished":
                            target = payload.get("status")
                        elif kind in {"job-retried", "job-lease-released", "validation-lease-released", "job-lease-expired"}:
                            target = payload.get("target")
                        if isinstance(target, str):
                            row["transition"]["to"] = target
                    if row["entity_type"] == "epoch" and kind == "epoch-completed":
                        row["promoted_jobs"] = payload.get("promoted_jobs", [])
                    if row["entity_type"] == "validation" and kind == "validation-leased":
                        row["transition"] = {"to": "validating"}
                    if row["entity_type"] == "epoch-build" and kind in {"epoch-build-step-started", "epoch-build-step-finished"}:
                        row["build_step"] = {
                            key: payload.get(key) for key in ("step_id", "step", "mode", "status")
                        }
                    if row["entity_type"] == "lane" and kind in {
                            "lane-repair-ownership-wait", "lane-repair-ownership-cleared"}:
                        row["ownership_wait"] = {key: payload.get(key) for key in (
                            "generation", "epoch_id", "job_id", "claim_key", "claim_owner",
                            "reservation_owner", "retry_after_seconds")}
                if table == "epoch_build_stages":
                    metrics = decoded(row.pop("metrics_json", None))
                    row["metrics"] = {
                        key: metrics.get(key)
                        for key in ("wall_seconds", "cpu_seconds", "elapsed_seconds")
                    }
                if table == "candidate_quarantine":
                    row["finding_digests"] = json.loads(row.pop("finding_digests_json"))
            output["tables"][table] = rows
        imported = {
            row["entity_id"]
            for row in output["tables"].get("events") or []
            if row["entity_type"] == "attempt"
            and row["event_type"] == "attempt-imported"
        }
        for attempt in output["tables"].get("attempts") or []:
            # The legacy importer used file mtime for all three timestamps.
            # That is an observation, not evidence of a zero-duration run.
            attempt["timing_source"] = "recorded"
            if attempt["id"] in imported:
                attempt["timing_source"] = "legacy-file-mtime"
                attempt["observed_at"] = attempt.get("updated_at")
                attempt["started_at"] = attempt["finished_at"] = None
        for validation in output["tables"].get("validations") or []:
            if validation.get("worker") == "legacy" and validation["id"].endswith(":legacy-v1"):
                # The import timestamp is not the original verification time.
                validation["timing_source"] = "legacy-import-time"
                validation["observed_at"] = validation.get("created_at")
                validation["created_at"] = validation["finished_at"] = None
        connection.rollback()
        output["inventory"] = inventory(connection, tables)
        return output


if __name__ == "__main__":
    print(json.dumps(read(Path(sys.argv[1])), separators=(",", ":")))
