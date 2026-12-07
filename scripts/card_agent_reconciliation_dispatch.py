"""Claim only the retained read-only patch approval from a paused lane."""

import json
from pathlib import Path
import subprocess

import card_agent_lanes as lanes
import card_agent_lane_retirement as retirement
import card_agent_lane_retirement_contract as retirement_contract
import card_agent_reconciliation_patch as patch
import card_agent_integration_maintenance as maintenance
import card_agent_store as store
from card_agent_paths import ROOT

def selected(row):
    return json.loads(row["job_json"]).get("contract") in {
        patch.CONTRACT, maintenance.CONTRACT, retirement_contract.CONTRACT,
    }


def _policy(row):
    contract = json.loads(row["job_json"]).get("contract")
    if contract == retirement_contract.CONTRACT:
        return retirement, "retirement must belong to its exact lane review boundary"
    if contract == maintenance.CONTRACT:
        return maintenance, "integration approval requires exact lane review membership"
    if contract == patch.CONTRACT:
        return patch, "integration approval requires exact lane review membership"
    raise ValueError("job is not a retained reconciliation review")


def context(db, job_id, authority):
    member = lanes.job_membership(db, job_id)
    row = db.execute("SELECT job_json FROM jobs WHERE id=?", (job_id,)).fetchone()
    policy, membership_error = _policy(row)
    if not member or member["role"] != "review":
        raise ValueError(membership_error)
    policy.retained_packet(db, job_id, ROOT, authority, member["lane_id"], member["generation"])
    saved = lanes.require_job_lane(db, job_id, member["lane_id"], member["generation"], authority, include_paused=True)
    return {"id": saved["id"], "generation": saved["generation"], "authority": authority,
            "base_commit": saved["base_commit"]}


def ready(db, row, authority, *, lane_id=None, generation=None):
    if store.leasing_paused(db) or db.execute("SELECT 1 FROM attempts WHERE job_id=?", (row["id"],)).fetchone():
        return False
    try:
        current = context(db, row["id"], authority)
        if lane_id is not None and (current["id"], current["generation"]) != (lane_id, generation):
            return False
        from card_agent_workset_claim import background_astra_available
        return background_astra_available(db)
    except (ValueError, KeyError, TypeError, OSError, subprocess.SubprocessError):
        return False
