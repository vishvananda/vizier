"""Derive card and worker metrics from a consistent, read-only queue snapshot."""

from __future__ import annotations

from collections import Counter, defaultdict
from datetime import datetime, timezone
import json
import math
from pathlib import Path
from card_agent_usage import totals as usage_totals, PRICE_VERSION, PRICE_SOURCE
from card_agent_dashboard_executions import executions, apply_workset_reviews
from card_agent_dashboard_lanes import memberships, summarize_lanes
from card_agent_dashboard_reassessment import summarize as summarize_reassessment


SUPPORTED = Path(__file__).resolve().parents[1] / "fixtures/cards/supported-playtest.jsonl"
_PUBLISHED: dict = {}


GENERATED_TAG = '"class:generated"'
_GENERATED: dict = {}


def generated_cards(root: Path | None = None) -> dict:
    """Cards verified by generated class cases, with the time their cases landed.

    The bulk class promotion verifies cards with no packet, so no staging
    delivery records them. Read the generated cases this checkout holds, map
    each to its card through the set's candidates, and date it by the commit
    that added its first generated case. Cached by the checkout's commit.
    """
    import re
    import subprocess
    root = root or Path(__file__).resolve().parents[1]
    try:
        head = subprocess.run(["git", "-C", str(root), "rev-parse", "HEAD"], capture_output=True,
                              text=True, check=True, timeout=10).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return {}
    if _GENERATED.get("head") == head:
        return _GENERATED["cards"]
    added = {}
    try:
        log = subprocess.run(["git", "-C", str(root), "log", "--diff-filter=A", "--format=%x00%cI", "--name-only",
                              "--", "compliance/cases/sets"], capture_output=True, text=True, check=True,
                             timeout=60).stdout
    except (OSError, subprocess.SubprocessError):
        return {}
    for chunk in log.split("\0")[1:]:
        lines = [line for line in chunk.splitlines() if line.strip()]
        if lines:
            for name in lines[1:]:
                added[name] = lines[0]  # git log is newest first; keep the earliest addition
    names: dict = {}
    found = {}
    for path in sorted((root / "compliance/cases/sets").glob("*/*.mtg")):
        text = path.read_text(encoding="utf-8")
        if GENERATED_TAG not in text:
            continue
        set_code = path.parent.name
        card = re.search(r'^\s*card "([^"]+)"', text, re.M)
        if card is None:
            continue
        if set_code not in names:
            names[set_code] = {}
            candidates = root / "fixtures/cards/sets" / set_code / "candidates.jsonl"
            if candidates.is_file():
                for line in candidates.read_text(encoding="utf-8").splitlines():
                    if line.strip():
                        row = json.loads(line)
                        names[set_code][row["name"]] = row["oracle_id"]
        oracle = names[set_code].get(card.group(1))
        landed = added.get(str(path.relative_to(root)))
        if oracle is None or landed is None:
            continue
        entry = found.setdefault(oracle, {"name": card.group(1), "sets": set(), "closed_at": landed})
        entry["sets"].add(set_code)
        entry["closed_at"] = min(entry["closed_at"], landed)
    _GENERATED.clear()
    _GENERATED.update(head=head, cards=found)
    return found


def published_oracles(path: Path | None = None) -> frozenset:
    """Oracle ids publication has verified, read from the published supported cards and cached by file identity."""
    path = path or SUPPORTED
    try:
        stat = path.stat()
    except OSError:
        return frozenset()
    key = (str(path), stat.st_mtime_ns, stat.st_size)
    if _PUBLISHED.get("key") != key:
        found = set()
        with path.open(encoding="utf-8") as stream:
            for line in stream:
                if line.strip():
                    value = json.loads(line).get("oracle_id")
                    if isinstance(value, str):
                        found.add(value)
        _PUBLISHED.clear()
        _PUBLISHED.update(key=key, oracles=frozenset(found))
    return _PUBLISHED["oracles"]


PHASES = [
    "Unscheduled",
    "Queued",
    "Review",
    "Editing",
    "Blocked",
    "Validation",
    "Consolidation",
    "Closed",
    "Baseline",
]
ACTIVE = {"leased", "editing", "prepared", "correcting-result"}
BLOCKED = {
    "needs_foundation",
    "needs_review",
    "needs-review",
    "refused",
    "failed",
    "agent-failed",
    "executor-failed",
    "verification-failed",
    "semantic-conflict",
    "stale",
    "refresh-required",
}
RETIRED = {"superseded", "cancelled", "absorbed", "retired"}


def stamp(value: str | None) -> float | None:
    try:
        return (
            datetime.fromisoformat(value.replace("Z", "+00:00")).timestamp()
            if value
            else None
        )
    except (ValueError, TypeError):
        return None


def elapsed(start: str | None, end: str | None) -> float | None:
    a, b = stamp(start), stamp(end)
    return max(0, b - a) if a is not None and b is not None else None


def stats(values: list[float]) -> dict:
    ordered = sorted(values)

    def percentile(fraction: float) -> float | None:
        if not ordered:
            return None
        position = (len(ordered) - 1) * fraction
        low, high = math.floor(position), math.ceil(position)
        return ordered[low] + (ordered[high] - ordered[low]) * (position - low)

    return {
        "n": len(values),
        "p50": percentile(0.5),
        "p95": percentile(0.95),
        "total": sum(values) if values else None,
    }


def phase(status: str) -> str:
    if status in RETIRED:
        return "Retired"
    if status == "promoted":
        return "Closed"
    if status in ACTIVE:
        return "Editing"
    if status in BLOCKED or "fail" in status:
        return "Blocked"
    if status in {"candidate-unverified", "validating"}:
        return "Validation"
    if status in {"verified-candidate", "investigated"}:
        return "Consolidation"
    if status == "reviewed":
        return "Consolidation"
    return "Queued"


UNRECORDED = "Unrecorded model"
# An attempt the coordinator created and failed before its executor launched anything: a claim that
# refused to prepare, or a lease that expired or was released while it was still only leased.
NOT_LAUNCHED = "No model (failed before launch)"
IMPORTED = "Unrecorded model (imported history)"
LAUNCHED = {"editing", "prepared", "correcting-result", "verifying"}


def launched_attempts(events: list[dict]) -> set:
    """Attempts whose executor started: they moved past the lease into a working stage."""
    return {row["entity_id"] for row in events if row["entity_type"] == "attempt"
            and (row.get("transition") or {}).get("to") in LAUNCHED}


def attempt_model(attempt: dict, launched: set | None) -> str:
    """The model an attempt ran, or why it names none.

    An executor records its model when it prepares an attempt. The
    coordinator also records an attempt it fails before that: nine such
    attempts on 2026-09-08 to 11 (supervisor, typed-foundation and
    compiler-cluster jobs) failed at claim preparation or lost their lease
    while still leased, and ran no model. An imported legacy attempt never
    recorded one.
    """
    execution = attempt.get("execution") or {}
    if execution.get("model"):
        return execution["model"]
    if attempt.get("timing_source") == "legacy-file-mtime":
        return IMPORTED
    if (launched is not None and attempt.get("finished_at") and not execution.get("usage")
            and attempt["id"] not in launched):
        return NOT_LAUNCHED
    return UNRECORDED


def summarize(snapshot: dict) -> dict:
    tables = snapshot["tables"]
    rows = lambda table: tables.get(table) or []
    now = snapshot["read_at"]
    jobs = {row["id"]: dict(row) for row in rows("jobs")}
    job_lanes = memberships(tables, "job")
    dependencies = defaultdict(list)
    for row in rows("dependencies"):
        if jobs.get(row["dependency_id"], {}).get("status") not in {
            "verified-candidate",
            "promoted",
            "investigated",
        }:
            dependencies[row["job_id"]].append(row["dependency_id"])
    attempts = defaultdict(list)
    for row in rows("attempts"):
        attempts[row["job_id"]].append(row)
    candidates = {row["id"]: row for row in rows("candidates")}
    validations = defaultdict(list)
    for row in rows("validations"):
        owner = candidates.get(row["candidate_id"], {}).get("job_id")
        if owner:
            validations[owner].append(row)
    transitions = defaultdict(list)
    validation_owners = {row["id"]: candidates.get(row["candidate_id"], {}).get("job_id") for row in rows("validations")}
    for row in rows("events"):
        if row["entity_type"] == "job" and row.get("transition", {}).get("to"):
            transitions[row["entity_id"]].append(row)
        if row["entity_type"] == "validation" and row.get("transition", {}).get("to"):
            owner = validation_owners.get(row["entity_id"])
            if owner:
                transitions[owner].append(row)
        for job_id in row.get("promoted_jobs", []):
            transitions[job_id].append({**row, "transition": {"to": "promoted"}})
    for job_id, job in jobs.items():
        if job_id in job_lanes:
            job["lane"] = job_lanes[job_id]
        history = sorted(
            transitions[job_id], key=lambda row: (row["created_at"], row["id"])
        )
        # Integration time is only known from a recorded transition. updated_at
        # can change after promotion, so it is not a substitute.
        closed = [
            row["created_at"]
            for row in history
            if row["transition"]["to"] == "promoted"
        ]
        job["closed_at"] = closed[0] if closed else None
        job["closure_seconds"] = elapsed(job.get("created_at"), job["closed_at"])
        job["phase"] = phase(job["status"])
        if job["phase"] == "Editing" and job["kind"] in {"supervisor", "semantic-review"}:
            job["phase"] = "Review"
        job["waiting_on"] = dependencies[job_id]
        if job["status"] == "queued" and dependencies[job_id]:
            job["phase"] = "Blocked"
        job["attempts"] = attempts[job_id]
        for attempt in job["attempts"]:
            attempt["duration_seconds"] = elapsed(
                attempt.get("started_at"), attempt.get("finished_at")
            )
        job["validations"] = validations[job_id]
        job["retry_count"] = (
            max(0, len(attempts[job_id]) - 1)
            if tables.get("attempts") is not None
            else None
        )
        job["age_seconds"] = elapsed(job.get("created_at"), job["closed_at"] or now)
        job["phase_seconds"] = (
            elapsed(history[-1]["created_at"], now) if history else None
        )
        job["phase_durations"] = dict.fromkeys(PHASES, None)
        # Only intervals with two observed endpoints (or a current transition)
        # are reported. No reconstruction from the present status alone.
        for index, event in enumerate(history):
            end = history[index + 1]["created_at"] if index + 1 < len(history) else now
            bucket = phase(event["transition"]["to"])
            if bucket == "Editing" and job["kind"] in {"supervisor", "semantic-review"}:
                bucket = "Review"
            duration = elapsed(event["created_at"], end)
            if bucket not in {"Closed", "Retired"} and duration is not None:
                job["phase_durations"][bucket] = (
                    job["phase_durations"][bucket] or 0
                ) + duration
        lease = job.get("validation_lease_expires_at" if job["status"] == "validating" else "lease_expires_at")
        job["expired_lease"] = (job["status"] in {"leased", "validating"}
                                and stamp(lease) is not None and stamp(lease) < stamp(now))
    cards = {}
    for row in rows("card_identities"):
        cards[row["oracle_id"]] = {
            "id": row["oracle_id"],
            "name": row["name"],
            "sets": [],
            "jobs": [],
            "inventory_status": row["implementation_status"],
        }
    for row in rows("card_sets"):
        if row["oracle_id"] in cards:
            cards[row["oracle_id"]]["sets"].append(row["set_code"])
    for job in jobs.values():
        for source in job.get("cards", []):
            key = source.get("oracle_id") or f"{job.get('set_code')}:{source['name']}"
            card = cards.setdefault(
                key,
                {
                    "id": key,
                    "name": source["name"],
                    "sets": [],
                    "jobs": [],
                    "inventory_status": None,
                },
            )
            card["jobs"].append(job["id"])
            if job.get("set_code"):
                card["sets"].append(job["set_code"])
    for card in cards.values():
        history = sorted(
            (jobs[key] for key in card["jobs"]),
            key=lambda row: row.get("created_at") or "",
        )
        live = [
            job
            for job in history
            if job["status"] not in RETIRED and job["kind"] != "investigation"
        ]
        current = live[-1] if live else None
        card["job_id"] = current["id"] if current else None
        card["phase"] = current["phase"] if current else "Unscheduled"
        if card["phase"] != "Closed" and (
            card["inventory_status"] == "verified"
            or any(job["status"] == "absorbed" for job in history)
        ):
            card["phase"] = "Baseline"
        card["sets"] = sorted(set(card["sets"]))
        card["closed_at"] = (
            current["closed_at"] if current and card["phase"] == "Closed" else None
        )
        card["closure_seconds"] = (
            elapsed(history[0].get("created_at"), card["closed_at"])
            if history and card["phase"] != "Baseline"
            else None
        )
        card["shared_batch"] = bool(current and len(current.get("cards", [])) > 1)
        card["age_seconds"] = (
            elapsed(history[0].get("created_at"), card["closed_at"] or now)
            if history and card["phase"] != "Baseline"
            else None
        )
    apply_workset_reviews(cards, jobs, rows("card_worksets"))
    worker_groups = defaultdict(
        lambda: {"attempts": [], "durations": [], "failed": 0, "active": 0}
    )
    workers = []
    launched = launched_attempts(rows("events")) if tables.get("events") is not None else None
    for job in jobs.values():
        for attempt in job["attempts"]:
            execution = attempt.get("execution") or {}
            role = execution.get("profile") or job["kind"]
            model = attempt_model(attempt, launched)
            group = worker_groups[(role, model)]
            group["attempts"].append(attempt["id"])
            duration = attempt["duration_seconds"]
            if duration is not None:
                group["durations"].append(duration)
            group["failed"] += int(
                "fail" in attempt["stage"] or "timeout" in attempt["stage"]
            )
            group["active"] += int(
                not attempt.get("finished_at")
                and attempt.get("timing_source") != "legacy-file-mtime"
                and job["status"] == "leased"
            )
        for role, key, lease in (
            ("editor", "worker", "lease_expires_at"),
            ("validator", "validation_worker", "validation_lease_expires_at"),
        ):
            if (
                job.get(key)
                and job["status"] == ("validating" if role == "validator" else "leased")
                and job.get(lease)
            ):
                workers.append(
                    {
                        "worker": job[key],
                        "role": ({"semantic-review": "reviewer", "supervisor": "supervisor"}.get(job["kind"], role)
                                 if role == "editor" else role),
                        "job": job["id"],
                        "expires": job[lease],
                        "expired": job["expired_lease"],
                    }
                )
        for validation in job["validations"]:
            group = worker_groups[("validation", "Deterministic")]
            group["attempts"].append(validation["id"])
            duration = elapsed(
                validation.get("created_at"), validation.get("finished_at")
            )
            if duration is not None:
                group["durations"].append(duration)
            group["failed"] += int(validation["status"] == "failed")
            group["active"] += int(validation["status"] in {"leased", "validating"} and not validation.get("finished_at"))
    daily = Counter(
        card["closed_at"][:10] for card in cards.values() if card["closed_at"]
    )
    model_metrics = [
        {
            "role": role,
            "model": model,
            "attempts": len(group["attempts"]),
            "failed": group["failed"],
            "active": group["active"],
            **stats(group["durations"]),
        }
        for (role, model), group in sorted(worker_groups.items())
    ]
    cost_models = defaultdict(lambda: {"estimated_usd": 0, "input_tokens": 0, "output_tokens": 0})
    cost_roles = defaultdict(lambda: {"attempts": 0, "estimated_usd": 0, "input_tokens": 0, "output_tokens": 0})
    assigned_costs = defaultdict(list)
    unallocated = []
    all_usage = []
    for job in jobs.values():
        receipts = [(attempt.get("execution") or {}).get("usage") for attempt in job["attempts"]]
        job["cost"] = usage_totals(receipts)
        all_usage.extend(receipts)
        sources = list(job.get("cards", [])) + list(job.get("cost_cards", []))
        for source_id in job.get("cost_source_job_ids", []):
            sources.extend(jobs.get(source_id, {}).get("cards", []))
        for candidate_id in job.get("cost_candidate_ids", []):
            owner = candidates.get(candidate_id, {}).get("job_id")
            sources.extend(jobs.get(owner, {}).get("cards", []))
        beneficiaries = {c.get("oracle_id") or f"{job.get('set_code')}:{c['name']}" for c in sources}
        job["cost_card_ids"] = sorted(beneficiaries)
        if beneficiaries:
            for card_id in beneficiaries:
                assigned_costs[card_id].append({**job["cost"],
                    "estimated_usd": job["cost"]["estimated_usd"] / len(beneficiaries)
                    if job["cost"]["estimated_usd"] is not None else None})
        else:
            unallocated.extend(receipts)
        for receipt in receipts:
            for model in (receipt or {}).get("models", []):
                group = cost_models[model.get("model") or UNRECORDED]
                for key in group:
                    group[key] += model.get(key, 0)
        for attempt in job["attempts"]:
            execution = attempt.get("execution") or {}
            group = cost_roles[(execution.get("profile") or job["kind"], attempt_model(attempt, launched),
                                execution.get("reasoning_effort"))]
            group["attempts"] += 1
            for model in (execution.get("usage") or {}).get("models", []):
                for key in ("estimated_usd", "input_tokens", "output_tokens"):
                    group[key] += model.get(key) or 0
    for card in cards.values():
        shares = assigned_costs[card["id"]]
        known = [share["estimated_usd"] for share in shares if share["estimated_usd"] is not None]
        card["cost"] = {"estimated_usd": sum(known) if known else None,
                        "unknown_attempts": sum(s["unknown_attempts"] for s in shares),
                        "partial_attempts": sum(s["partial_attempts"] for s in shares)}
    current_executions = executions(tables, jobs, workers)
    return {
        "read_at": now,
        "phases": PHASES,
        "cards": list(cards.values()),
        # Every inventoried card by set and status; cards only counted there are not listed above.
        "inventory": snapshot.get("inventory"),
        "jobs": list(jobs.values()),
        "workers": workers,
        "executions": current_executions,
        "reassessments": summarize_reassessment(tables.get('events'), now),
        "lanes": summarize_lanes(tables, current_executions),
        "worksets": rows("card_worksets"),
        "canary": max(rows("canary_runs"), key=lambda r: r.get("started_at") or "", default=None),
        "worker_metrics": model_metrics,
        "cost": {**usage_totals(all_usage), "unallocated": usage_totals(unallocated),
                 "models": [{"model": model, **value} for model, value in sorted(cost_models.items())],
                 "roles": [{"role": role, "model": model, "effort": effort, "route": "earlier", **value}
                           for (role, model, effort), value in sorted(cost_roles.items(), key=str)],
                 "price_version": PRICE_VERSION, "price_source": PRICE_SOURCE},
        "closure": stats(
            [
                card["closure_seconds"]
                for card in cards.values()
                if card["closure_seconds"] is not None
            ]
        ),
        "daily": [{"day": day, "cards": count} for day, count in sorted(daily.items())],
        "epochs": rows("epochs"),
        "builds": rows("epoch_builds"),
        "build_stages": rows("epoch_build_stages"),
        "quarantine": rows("candidate_quarantine"),
        "control": rows("queue_control"),
        "coverage": {
            key: tables.get(key) is not None
            for key in (
                "attempts",
                "validations",
                "events",
                "card_identities",
                "epoch_builds",
            )
        },
        "notes": [
            "Closed means promoted into an integration branch, not deployed.",
            "Baseline cards were already verified or historically delivered. They do not count as new closures.",
            "Cards are deduplicated by Oracle identity. Batch timings are shared, not divided by card count.",
            "Worker duration is attempt wall time, not model CPU time. Missing historical timings remain unknown.",
            "Scope is this coordinator's inventory and jobs; it is not the entire MTG catalog.",
            "Costs use pinned Standard API rates for Codex and Claude Code's reported API-equivalent cost for Claude, not subscription charges; infrastructure and untracked operator chats are excluded.",
            "Split each attempt evenly among its assigned cards (reviews and supervisor plans use the selected candidates). Include failed, retired and retried work. Unassigned workflow work remains overhead.",
            "Cost totals cover recorded usage only. Unknown attempts and missing request splits remain explicit; reasoning tokens are already included in output.",
            "Quarantined candidates retain their failure evidence and claims; they are excluded from cohort selection until explicitly superseded.",
        ],
    }
