"""Read-only lane display; membership is recorded, never inferred from names."""


def memberships(tables, entity):
    lanes = {row["id"]: row for row in tables.get("pipeline_lanes") or []}
    result = {}
    for row in tables.get(f"lane_{entity}s") or []:
        lane = lanes.get(row["lane_id"])
        current = (row.get("generation") == lane["generation"]
                   if lane and lane.get("generation") is not None and row.get("generation") is not None else None)
        result[row[f"{entity}_id"]] = {
            "id": row["lane_id"], "generation": row.get("generation"),
            "role": row.get("role"), "current": current,
        }
    return result


def summarize_lanes(tables, executions):
    if tables.get("pipeline_lanes") is None:
        return None
    result = []
    latest = {}
    for event in tables.get("events") or []:
        wait = event.get("ownership_wait")
        if event.get("entity_type") != "lane" or not isinstance(wait, dict):
            continue
        key = (event["entity_id"], wait.get("generation"), wait.get("epoch_id"))
        if event.get("id", 0) > latest.get(key, {}).get("id", -1):
            latest[key] = event
    owners = memberships(tables, "job")
    for row in sorted(tables["pipeline_lanes"], key=lambda row: row["id"]):
        phase = row.get("phase") or "unknown"
        event = latest.get((row["id"], row.get("generation"), row.get("active_epoch_id")), {})
        wait = None
        if phase == "repairing" and event.get("event_type") == "lane-repair-ownership-wait":
            wait = {**event["ownership_wait"], "since": event.get("created_at")}
            wait["owner_lanes"] = sorted({owners[owner]["id"] for owner in (
                wait.get("claim_owner"), wait.get("reservation_owner")) if owner in owners})
        owned = [execution["lane"] for execution in executions
                 if execution.get("lane", {}).get("id") == row["id"]]
        result.append({
            **row,
            "status": "paused" if row.get("pause_reason") else "waiting-claims" if wait else phase if phase in {"parked", "published", "unknown"} else "open",
            "ownership_wait": wait,
            "execution_count": sum(member["current"] is True for member in owned),
            "stale_execution_count": sum(member["current"] is False for member in owned),
        })
    return result
