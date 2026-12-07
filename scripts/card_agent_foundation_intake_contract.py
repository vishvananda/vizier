"""Read-only terminal-source foundation proposals, without implementation authority."""

import json
import re

import card_agent_contract as card
import card_agent_foundation_authority as foundation
import card_agent_supervisor_contract as supervisor
from card_agent_review import bounded_text, digest, parse_readonly_job
from card_agent_review_evidence import decode_attachment

CONTRACT = "card-foundation-reassessment-v1"
POLICY = "card-foundation-reassessment-v1"
PROMPT = "card-agent-foundation-reassessment-prompt-v1.txt"
AUTHORITY = foundation.authority(supervisor.AUTHORITY)
LANE_FIELDS = {"id", "generation", "authority", "base_commit", "source_digests"}
BUDGET_FIELDS = {"reviews_per_source", "reviews_per_lane_generation", "pending_reviews", "max_cards", "reserved_cards", "available_cards",
                 "target_epochs", "completed_epochs", "edit_retries", "validation_retries"}


def context(job):
    items = {item["label"]: item for item in job["evidence"]}
    header = json.loads(items["foundation-context"]["content"])
    snapshot = json.loads(decode_attachment(items["terminal-source"])[1])
    return header, snapshot


def parse_job(value):
    parse_readonly_job(value, CONTRACT, "astra-supervise", "supervisor")
    labels = [item["label"] for item in value["evidence"]]
    if len(labels) != len(set(labels)) or set(labels) != {"foundation-context", "terminal-source", "existing-owners"}:
        raise ValueError("foundation reassessment requires its exact source and owner evidence")
    try:
        header, snapshot = context(value)
        original = card.parse_job(json.loads(snapshot["job"]["job_json"]))
        owners = json.loads(decode_attachment(next(item for item in value["evidence"] if item["label"] == "existing-owners"))[1])
        if (set(header) != {"authority", "source_id", "source_digest", "owners_digest", "workflow_commit",
                           "tree_binding", "lane", "budget", "implementation_authorized"}
                or header["implementation_authorized"] is not False
                or header["authority"] != AUTHORITY or header["source_id"] != original["job_id"]
                or snapshot["job"]["id"] != original["job_id"]
                or header["source_digest"] != digest(snapshot) or header["owners_digest"] != digest(owners)
                or not isinstance(owners, dict) or set(owners) != {"claims", "reservations"}
                or not isinstance(header["lane"], dict) or not isinstance(header["budget"], dict)
                or set(header["lane"]) != LANE_FIELDS or set(header["budget"]) != BUDGET_FIELDS
                or not re.fullmatch(r"[0-9a-f]{40}", header["workflow_commit"])
                or header["lane"]["base_commit"] != value["base_ref"]
                or header["tree_binding"]["target_commit"] != value["base_ref"]
                or type(header["lane"]["generation"]) is not int or header["lane"]["generation"] < 1
                or any(type(value) is not int or value < 0 for value in header["budget"].values())
                or header["budget"]["reviews_per_source"] != 1
                or header["budget"]["reviews_per_lane_generation"] not in {1, header["budget"]["max_cards"]}
                or header["budget"]["pending_reviews"] != 2 or not 1 <= header["budget"]["max_cards"] <= 24
                or not len(original["cards"]) <= header["budget"]["available_cards"] <= header["budget"]["max_cards"]
                or header["budget"]["completed_epochs"] >= header["budget"]["target_epochs"]
                or value["job_id"] != "foundation-review-" + digest(original["job_id"])[:24]
                or value["lineage_id"] != "foundation-source-" + digest(original["job_id"])[:24]
                or value["failure_fingerprint"] != header["source_digest"]
                or original["job_kind"] != "typed-foundation" or not original["claims"]["serialized_boundaries"]):
            raise ValueError("foundation reassessment source or authority binding changed")
        for item in value["evidence"]:
            if item["label"] != "foundation-context":
                binding = json.loads(item["content"])["binding"]
                if binding != header["tree_binding"]:
                    raise ValueError("foundation attachment changed its exact tree binding")
    except (KeyError, TypeError, json.JSONDecodeError) as error:
        raise ValueError("invalid foundation reassessment evidence") from error
    return value


def proposal(plan, result):
    header, snapshot = context(plan)
    original = json.loads(snapshot["job"]["job_json"])
    job = supervisor.proposed_job(original, result["assignment"],
        "foundation-proposal-" + digest(plan)[:24], plan["base_ref"],
        authority=header["authority"], compatibility=result["compatibility"])
    if not set(original["path_grant"]["exact"]) <= set(job["path_grant"]["exact"]):
        raise ValueError("foundation reassessment cannot drop original grants")
    for key in card.CLAIM_KEYS:
        if not set(original["claims"][key]) <= set(job["claims"][key]):
            raise ValueError("foundation reassessment cannot drop original claims")
    foundation.validate(result["compatibility"], [job])
    return job


def parse_result(value, plan):
    parse_job(plan)
    if not isinstance(value, dict) or set(value) != {"decision", "summary", "assignment", "compatibility"}:
        raise ValueError("foundation result requires decision, summary, assignment and compatibility")
    if value["decision"] not in {"planned", "park", "refused"}:
        raise ValueError("foundation reassessment cannot authorize admission")
    bounded_text(value["summary"], "summary", 2000)
    if not value["summary"].strip():
        raise ValueError("foundation decision requires a reason")
    if value["decision"] != "planned":
        if value["assignment"] is not None or value["compatibility"] is not None:
            raise ValueError("parked foundation decisions cannot supply a proposal")
    else:
        if value["compatibility"] is None:
            raise ValueError("foundation proposal requires its compatibility decision")
        proposal(plan, value)
    return value


def preflight(value, plan, repo):
    result = parse_result(value, plan)
    if result["decision"] == "planned":
        header, snapshot = context(plan)
        original = json.loads(snapshot["job"]["job_json"])
        job = proposal(plan, result)
        grant = supervisor.require_assignment_paths(job, original, repo, plan["base_ref"], authority=header["authority"])
        if (len(grant) > header["authority"]["max_total_paths"] or
                len(grant - set(original["path_grant"]["exact"])) > header["authority"]["max_added_paths"]):
            raise ValueError("foundation proposal exceeds the retained path budget")
    return result


def preserve_preflight_result(original, corrected, plan=None, repo=None):
    if not isinstance(original, dict):
        return
    if original.get("decision") in {"planned", "park", "refused"} and original["decision"] != corrected["decision"]:
        raise ValueError("foundation correction changed its decision")
    if original.get("compatibility") != corrected.get("compatibility"):
        raise ValueError("foundation correction changed its compatibility decision")
    old = original.get("assignment")
    if isinstance(old, dict):
        for key in supervisor.ASSIGNMENT_FIELDS - {"examples"}:
            if key in old and old[key] != (corrected.get("assignment") or {}).get(key):
                raise ValueError("foundation correction changed its substantive assignment")
