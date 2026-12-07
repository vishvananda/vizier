"""Bounded, card-independent semantic review contracts and exact-tree gate."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path
import re

from card_agent_contract import BOUNDARY_CHECK, validate_paths, bounded_text, JOB_ID
from card_agent_profiles import trusted_role_execution

CONTRACT = "card-semantic-review-job-v1"
POLICY = "card-semantic-review-v1"


def canonical(value: object) -> str:
    """The existing review digest encoding as canonical ASCII JSON."""
    return json.dumps(value, sort_keys=True, separators=(",", ":"), ensure_ascii=True)


def canonical_bytes(value: object) -> bytes:
    """The existing review digest encoding, including ASCII JSON escapes."""
    return canonical(value).encode("utf-8")


def digest(value: object) -> str:
    return hashlib.sha256(canonical_bytes(value)).hexdigest()


def parse_job(value: dict) -> dict:
    return parse_readonly_job(value, CONTRACT, "astra-review", "semantic-review")


def runner_attestation(state_path: Path) -> dict:
    """The checks the runner's retained state says its review applied, for the packet review record.

    The runner records `boundary_check` once `audit` applied the serialized-boundary rule to the final tree
    (2026-09-26); a record without it is a review from before that rule, which the handoff grandfathers.
    """
    try:
        state = json.loads(Path(state_path).read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return {}
    return {BOUNDARY_CHECK: True} if isinstance(state, dict) and state.get(BOUNDARY_CHECK) is True else {}


def parse_readonly_job(value: dict, contract: str, profile: str, kind: str) -> dict:
    required = {
        "contract",
        "job_id",
        "base_ref",
        "execution_profile",
        "job_kind",
        "subject",
        "scope",
        "questions",
        "evidence",
        "lineage_id",
        "failure_fingerprint",
    }
    if (
        not isinstance(value, dict)
        or set(value) != required
        or value["contract"] != contract
    ):
        raise ValueError("invalid semantic review job contract")
    if (
        value["execution_profile"] != profile
        or value["job_kind"] != kind
    ):
        raise ValueError(f"{kind} requires {profile}")
    if not JOB_ID.fullmatch(value["job_id"]) or not JOB_ID.fullmatch(
        value["lineage_id"]
    ):
        raise ValueError("invalid review job/lineage identifier")
    if not re.fullmatch(r"[0-9a-f]{40}", value["base_ref"]):
        raise ValueError("review requires an immutable commit")
    bounded_text(value["subject"], "subject", 400)
    bounded_text(value["failure_fingerprint"], "failure_fingerprint", 200)
    validate_paths(value["scope"], "scope", maximum=32)
    if (
        not value["scope"]
        or not isinstance(value["questions"], list)
        or not 1 <= len(value["questions"]) <= 8
    ):
        raise ValueError("review needs a scope and 1–8 questions")
    for question in value["questions"]:
        bounded_text(question, "question", 1000)
    if not isinstance(value["evidence"], list) or not 1 <= len(value["evidence"]) <= 16:
        raise ValueError("review needs 1–16 retained evidence items")
    for item in value["evidence"]:
        if not isinstance(item, dict) or set(item) != {"label", "content", "sha256"}:
            raise ValueError("invalid review evidence")
        bounded_text(item["label"], "evidence label", 200)
        bounded_text(item["content"], "evidence content", 32000)
        if hashlib.sha256(item["content"].encode()).hexdigest() != item["sha256"]:
            raise ValueError("review evidence digest mismatch")
    return value


SUMMARY_LIMIT = 8000
NARRATIVE_LIMIT = 2000


def clipped(value: object) -> object:
    """Narrative past its bound is clipped, never a reason to lose a review."""
    if not isinstance(value, dict):
        return value
    result = dict(value)
    if isinstance(result.get("summary"), str):
        result["summary"] = result["summary"][:SUMMARY_LIMIT]
    findings = result.get("findings")
    if isinstance(findings, list):
        result["findings"] = [{**finding, **{key: finding[key][:NARRATIVE_LIMIT]
                                             for key in ("counterexample", "repair")
                                             if isinstance(finding.get(key), str)}}
                              if isinstance(finding, dict) else finding for finding in findings]
    return result


def parse_result(value: dict, job: dict) -> dict:
    if not isinstance(value, dict) or set(value) != {
        "decision",
        "summary",
        "findings",
        "evidence",
    }:
        raise ValueError("invalid semantic review result")
    if value["decision"] not in {"approve", "repair", "owner-review", "refused"}:
        raise ValueError("invalid semantic review decision")
    bounded_text(value["summary"], "summary", SUMMARY_LIMIT)
    if not isinstance(value["findings"], list) or len(value["findings"]) > 16:
        raise ValueError("too many review findings")
    for finding in value["findings"]:
        if not isinstance(finding, dict) or set(finding) != {
            "owner",
            "severity",
            "counterexample",
            "repair",
        }:
            raise ValueError("invalid finding")
        validate_paths([finding["owner"]], "owner", maximum=1)
        if finding["severity"] not in {"blocking", "follow-up"}:
            raise ValueError("invalid finding severity")
        bounded_text(finding["counterexample"], "counterexample", 2000)
        bounded_text(finding["repair"], "repair", 2000)
    if not isinstance(value["evidence"], list) or any(
        not isinstance(e, str) for e in value["evidence"]
    ):
        raise ValueError("invalid evidence list")
    if value["decision"] == "approve":
        if any(f["severity"] == "blocking" for f in value["findings"]):
            raise ValueError("approval contains blocking findings")
        if set(value["evidence"]) != {e["label"] for e in job["evidence"]}:
            raise ValueError("approval must account for every retained evidence item")
    return value


def gate(job: dict, receipt: dict, target_commit: str, target_tree: str) -> None:
    parse_job(job)
    if (
        receipt.get("policy") != POLICY
        or receipt.get("job_digest") != digest(job)
        or receipt.get("commit") != target_commit
        or job["base_ref"] != target_commit
        or receipt.get("tree") != target_tree
    ):
        raise ValueError("semantic review is stale for this exact tree/evidence/policy")
    result = parse_result(receipt.get("result"), job)
    if result["decision"] != "approve":
        raise ValueError("semantic review did not approve this tree")
    if not trusted_role_execution("astra-review", receipt.get("execution")):
        raise ValueError("semantic review used the wrong lane contract")
