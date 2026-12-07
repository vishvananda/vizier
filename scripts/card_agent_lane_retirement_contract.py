"""Astra may park one failed lineage, never implement, publish or grant retries."""

import json
import re

from card_agent_review import bounded_text, digest, parse_readonly_job
from card_agent_review_evidence import decode_attachment

CONTRACT = "card-lane-retirement-job-v1"
POLICY = "card-lane-retirement-v1"
PROMPT = "card-agent-lane-retirement-prompt-v1.txt"
GUIDANCE = (
    "Decide only whether to permanently park the complete failed lineage in retirement-snapshot. "
    "It is incomplete and unpublished; this is not semantic acceptance, a compatibility waiver, "
    "a replacement plan or another repair attempt. Read the original selected assignment, rejecting "
    "review, admitted amended manifest, compatibility decision, terminal editor feedback and history. "
    "A park decision must account for EVERY held claim: release every non-Oracle key and retain every "
    "Oracle key as a permanent failed-card tombstone. Do not select only today's conflicting paths. "
    "Preserve all candidate bundles, manifests, receipts, attempts, memberships, historical deliveries "
    "and consumed budgets. No source edit, new assignment, retry, publication or revived candidate is "
    "authorized. Return decision park or refused, a summary, the exact snapshot_digest, claims with "
    "claim_key/owner/disposition/reason, and evidence containing both supplied labels. Refuse if "
    "retirement would discard evidence, hide delivered work or bypass a live owner."
)


def context(plan):
    items = {item["label"]: item for item in plan["evidence"]}
    return (json.loads(items["retirement-context"]["content"]),
            json.loads(decode_attachment(items["retirement-snapshot"])[1]))


def claim_dispositions(snapshot):
    return [{"claim_key": row["claim_key"], "owner": row["job_id"],
             "disposition": "retain-oracle" if row["claim_kind"] == "oracle" else "release"}
            for row in snapshot["claims"]]


def parse_job(value):
    parse_readonly_job(value, CONTRACT, "astra-supervise", "supervisor")
    if [item["label"] for item in value["evidence"]] != ["retirement-context", "retirement-snapshot"]:
        raise ValueError("retirement requires its exact context and complete snapshot")
    try:
        header, saved = context(value)
        if (set(header) != {"policy", "lane_id", "generation", "authority", "epoch_id", "snapshot_digest",
                           "source_job_ids", "candidate_ids", "workflow_commit", "tree_binding", "guidance"}
                or header["policy"] != POLICY or header["guidance"] != GUIDANCE
                or header["snapshot_digest"] != digest(saved)
                or any(header[k] != saved["lane"][v] for k, v in (
                    ("lane_id", "id"), ("generation", "generation"), ("authority", "authority"), ("epoch_id", "active_epoch_id")))
                or header["workflow_commit"] != saved["workflow_commit"]
                or not re.fullmatch(r"[0-9a-f]{40}", header["workflow_commit"])
                or header["source_job_ids"] != [saved["selected"]["job_id"]]
                or header["candidate_ids"] != [saved["selected"]["id"]]
                or value["failure_fingerprint"] != header["snapshot_digest"]
                or value["job_id"] != "lane-retire-" + header["snapshot_digest"][:32]
                or value["lineage_id"] != "retire-" + digest([header["lane_id"], header["generation"]])[:32]
                or header["tree_binding"]["target_commit"] != value["base_ref"]
                or header["tree_binding"]["target_commit"] != saved["review"]["commit"]
                or header["tree_binding"]["target_tree"] != saved["review"]["tree"]
                or json.loads(value["evidence"][1]["content"])["binding"] != header["tree_binding"]):
            raise ValueError("retirement identity, snapshot or exact tree changed")
    except (KeyError, TypeError, json.JSONDecodeError) as error:
        raise ValueError("invalid retirement snapshot") from error
    return value


def parse_result(value, plan):
    parse_job(plan)
    if not isinstance(value, dict) or set(value) != {"decision", "summary", "snapshot_digest", "claims", "evidence"}:
        raise ValueError("retirement result permits no implementation or retry fields")
    header, saved = context(plan)
    bounded_text(value["summary"], "summary", 2000)
    if (value["decision"] not in {"park", "refused"} or not value["summary"].strip()
            or value["snapshot_digest"] != header["snapshot_digest"]
            or not isinstance(value["claims"], list) or len(value["claims"]) > 256
            or value["evidence"] != [item["label"] for item in plan["evidence"]]):
        raise ValueError("retirement decision must bind the entire failed lineage")
    if value["decision"] == "refused":
        if value["claims"]:
            raise ValueError("refused retirement cannot release claims")
        return value
    expected = claim_dispositions(saved)
    if len(value["claims"]) != len(expected):
        raise ValueError("retirement must dispose every held claim, not selected conflicts")
    for actual, before in zip(value["claims"], expected, strict=True):
        if not isinstance(actual, dict) or set(actual) != {"claim_key", "owner", "disposition", "reason"}:
            raise ValueError("invalid retirement claim disposition")
        bounded_text(actual["reason"], "claim reason", 1000)
        if {key: actual[key] for key in before} != before or not actual["reason"].strip():
            raise ValueError("retirement must preserve Oracle tombstones and release only exact owned non-Oracle keys")
    return value


def preserve_result(original, corrected):
    """One format correction cannot turn a refusal into claim-release authority."""
    if not isinstance(original, dict):
        return
    if original.get('decision') in {'park', 'refused'} and original['decision'] != corrected['decision']:
        raise ValueError('retirement correction changed its substantive decision')
    if 'snapshot_digest' in original and original['snapshot_digest'] != corrected['snapshot_digest']:
        raise ValueError('retirement correction changed its snapshot binding')
    old = original.get('claims')
    if isinstance(old, list):
        new = corrected['claims']
        if len(old) != len(new):
            raise ValueError('retirement correction changed claim coverage')
        for before, after in zip(old, new, strict=True):
            if isinstance(before, dict) and any(key in before and before[key] != after.get(key)
                    for key in ('claim_key', 'owner', 'disposition')):
                raise ValueError('retirement correction changed a substantive claim disposition')
