"""Read-only intake planning; exact identity and ownership stay coordinator-owned."""

import copy
import json

import card_agent_contract as card
import card_agent_supervisor_contract as repair
from card_agent_review import bounded_text, digest, parse_readonly_job
import card_agent_workset_routing as routing

CONTRACT = "card-workset-review-v1"
POLICY = "card-workset-intake-v1"
PROMPT = "card-agent-workset-prompt-v1.txt"
LEGACY_AUTHORITY = {**copy.deepcopy(repair.AUTHORITY), "version": "card-workset-owners-v2"}
LEGACY_AUTHORITY["existing_source_roots"].append("crates/vizier-content-magic/src/rules_text/")
LEGACY_AUTHORITY["test_roots"].append("crates/vizier-content-magic/src/rules_text/")
AUTHORITY = {**copy.deepcopy(LEGACY_AUTHORITY), "version": "card-workset-owners-v3"}
AUTHORITY["test_roots"].extend([
    "crates/vizier-content-magic-compiler/tests/vizier_content_compiler_",
    "crates/vizier-content-magic/tests/vizier_content_",
])


def parse_job(value):
    return parse_readonly_job(value, CONTRACT, "astra-supervise", "supervisor")


def context(job):
    items = {e["label"]: json.loads(e["content"]) for e in job["evidence"]}
    return items["workset-context"], items["workset-assignment"]


def parse_result(value, job):
    parse_job(job)
    if not isinstance(value, dict) or set(value) not in (
            {"decision", "summary", "assignment"}, {"decision", "summary", "assignment", "risk"}):
        raise ValueError("workset result requires decision, summary and assignment")
    if value["decision"] not in {"admit", "park", "refused"}:
        raise ValueError("invalid workset decision")
    bounded_text(value["summary"], "summary", 2000)
    routing.validate(value.get("risk"))
    if value["decision"] != "admit":
        if value["assignment"] is not None:
            raise ValueError("parked worksets cannot supply assignments")
    else:
        if not isinstance(value["assignment"], dict) or set(value["assignment"]) != repair.ASSIGNMENT_FIELDS:
            raise ValueError("workset planner cannot change cards, base, dependencies or model")
        replacement(job, value["assignment"], value.get("risk"))
    return value


def replacement(plan, assignment, risk=None):
    header, original = context(plan)
    authority = header["authority"]
    if authority not in (repair.AUTHORITY, LEGACY_AUTHORITY, AUTHORITY):
        raise ValueError("unknown recorded workset authority")
    job = repair.replacement_job(plan, {"job": original, "candidate_id": header["source_id"]}, assignment)
    job["job_id"] = "workset-edit-" + digest(header["source_id"])[:24]
    job["base_ref"] = plan["base_ref"]
    job["execution_profile"] = "luna-edit" if job["job_kind"] == "parsed-consumer" else "astra-implement"
    policy = header.get("routing_policy")
    if policy is not None:
        if policy != routing.POLICY:
            raise ValueError("unknown workset routing policy")
        job["execution_profile"] = routing.profile(job, authority, risk)
    if not set(original["path_grant"]["exact"]) <= set(job["path_grant"]["exact"]):
        raise ValueError("worksets must retain the original ownership grant")
    for key in card.CLAIM_KEYS:
        if not set(original["claims"][key]) <= set(job["claims"][key]):
            raise ValueError("worksets cannot drop existing ownership claims")
    return card.parse_job(job)


def checked_assignment(plan, result, repo):
    """Reuse the supervisor's positive path policy and evidence routing."""
    parse_result(result, plan)
    if result["decision"] != "admit":
        raise ValueError("workset is not admitted by its planner")
    header, original = context(plan)
    authority = header["authority"]  # parse_result checked the recorded policy.
    from card_agent_supervisor import evidence
    packet = {**copy.deepcopy(plan), "contract": repair.CONTRACT, "evidence": [
        evidence("repair-context", {"authority": authority, "epoch_id": plan["lineage_id"],
            "failed_build_id": "intake", "review_id": plan["job_id"], "green_base": plan["base_ref"]}),
        evidence("candidate-0", {"candidate_id": header["source_id"], "commit": plan["base_ref"], "job": original}),
    ]}
    repair.manifest(packet, {"decision": "repair", "summary": result["summary"],
        "replacements": [{"candidate_id": header["source_id"], "assignment": result["assignment"]}]}, repo,
        authority=authority)
    return replacement(plan, result["assignment"], result.get("risk"))


def preflight(value, plan, repo):
    """Check the same proposed grant at the executor and coordinator boundaries."""
    result = parse_result(value, plan)
    if result["decision"] == "admit":
        checked_assignment(plan, result, repo)
    return result


def preserve_preflight_result(original, corrected, plan=None, repo=None):
    # Only one read-only plan correction is allowed. checked_assignment still
    # enforces the immutable source's full claims, grants and proof obligations.
    # Do not turn an explicit refusal into an automatic edit authorization.
    if isinstance(original, dict) and original.get("decision") in {"park", "refused"}:
        if corrected["decision"] != original["decision"]:
            raise ValueError("intake correction cannot reverse a refusal or parked decision")


def preserve_result(original, corrected):
    if not isinstance(original, dict):
        return
    if original.get("decision") in {"admit", "park", "refused"} and corrected["decision"] != original["decision"]:
        raise ValueError("workset format correction changed its decision")
    if original.get("risk") != corrected.get("risk"):
        raise ValueError("workset format correction changed its risk assessment")
    old = original.get("assignment")
    if isinstance(old, dict):
        for key in repair.ASSIGNMENT_FIELDS - {"examples"}:
            if key in old and old[key] != (corrected.get("assignment") or {}).get(key):
                raise ValueError("workset format correction changed its substantive assignment")
