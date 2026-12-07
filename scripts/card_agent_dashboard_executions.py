"""Live execution records, separate from queued work and historical leases."""

from __future__ import annotations

from card_agent_dashboard_lanes import memberships


def apply_workset_reviews(cards, jobs, worksets):
    """Count active intake against its source cards, without inventing an editor."""
    for entry in worksets:
        review = jobs.get(entry["review_job_id"], {})
        source = jobs.get(entry["source_id"], {})
        if entry["status"] != "reviewing" or review.get("status") != "leased" or review.get("expired_lease"):
            continue
        for identity in source.get("cards", []):
            key = identity.get("oracle_id") or f"{source.get('set_code')}:{identity['name']}"
            card = cards.get(key)
            if not card or card["phase"] in {"Closed", "Baseline", "Editing", "Validation", "Consolidation"}:
                continue
            card["phase"] = "Review"
            card["job_id"] = review["id"]
            card["jobs"] = list(dict.fromkeys([*card["jobs"], review["id"]]))


def build_progress(tables, build):
    records = [e for e in tables.get("events") or []
               if e.get("entity_type") == "epoch-build" and e.get("entity_id") == build["id"]
               and e.get("build_step")]
    latest = max(records, key=lambda e: e["id"], default=None)
    if latest:
        step = latest["build_step"]
        running = latest["event_type"] == "epoch-build-step-started"
        return {
            "stage": step["step"] if running else f"Current step not recorded · last step: {step['step']} ({step['status']})",
            "stage_started_at": latest["created_at"] if running else None,
            "activity_at": latest["created_at"],
            "model": ("Review wait" if step["mode"] == "review" else "Deterministic") if running else "Coordinator",
        }
    stages = sorted((s for s in tables.get("epoch_build_stages") or [] if s["build_id"] == build["id"]),
                    key=lambda s: s.get("position", 0))
    return {
        "stage": "Current step not recorded" + (f" · last completed: {stages[-1]['stage']} ({stages[-1]['status']})" if stages else ""),
        "stage_started_at": None, "activity_at": None, "model": "Coordinator",
    }


def executions(tables: dict, jobs: dict, workers: list[dict]) -> list[dict]:
    result = []
    for worker in workers:
        job = jobs[worker["job"]]
        validator = worker["role"] == "validator"
        records = job["validations"] if validator else job["attempts"]
        live = [r for r in records if not r.get("finished_at")
                and r.get("worker") == worker["worker"]
                and r.get("timing_source") != "legacy-file-mtime"
                and (r.get("status") in {"leased", "validating"} if validator
                     else r.get("stage") in {"leased", "prepared", "editing", "correcting-result", "verifying"})]
        record = max(live, key=lambda r: r.get("created_at" if validator else "started_at") or "", default={})
        execution = record.get("execution") or {}
        result.append({
            **worker, "id": record.get("id") or job["id"],
            "kind": "validation" if validator else job["kind"],
            "subject": ", ".join(c["name"] for c in job.get("cards", [])) or job.get("subject") or job["id"],
            "stage": ("independent validation" if validator else "intake review" if worker["role"] == "supervisor"
                      else "semantic review" if worker["role"] == "reviewer"
                      else record.get("stage")) if record else "lease acquired; awaiting execution record",
            "model": "Deterministic" if validator else execution.get("model"),
            "effort": execution.get("reasoning_effort"),
            "started_at": record.get("created_at" if validator else "started_at"),
            # A heartbeat proves the worker is alive, not that it made progress.
            "heartbeat_at": job.get("updated_at"),
            "activity_at": record.get("updated_at") if not validator else None,
            **({"lane": job["lane"]} if job.get("lane") else {}),
        })
    epoch_lanes = memberships(tables, "epoch")
    for build in tables.get("epoch_builds") or []:
        if build["status"] != "building" or build.get("finished_at"):
            continue
        result.append({
            "id": build["id"], "job": None, "kind": "epoch-build", "role": "integrator",
            "worker": build.get("executor"), "subject": build["epoch_id"],
            "started_at": build.get("started_at"), "heartbeat_at": None, "expires": None,
            **({"lane": epoch_lanes[build["epoch_id"]]} if build["epoch_id"] in epoch_lanes else {}),
            **build_progress(tables, build),
        })
    return sorted(result, key=lambda r: r.get("started_at") or "")
