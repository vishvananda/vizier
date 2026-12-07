"""Route reviewed work by its semantic risk, independently of the card route."""

import card_agent_supervisor_contract as repair
from card_agent_contract import bounded_text, validate_paths, validate_strings

POLICY = "card-workset-routing-v1"
HAZARDS = {"ownership", "lifetime", "replay", "hidden-information", "nested-decisions",
           "departure", "shared-foundation", "duplicate-owner", "measured-regression"}


def validate(risk):
    if risk is None:
        return
    if not isinstance(risk, dict) or set(risk) != {"kind", "hazards", "owners", "reason"}:
        raise ValueError("risk requires kind, hazards, owners and reason")
    if risk["kind"] not in {"existing-semantics", "bounded-compiler", "specified-leaf", "shared-foundation"}:
        raise ValueError("unknown semantic risk kind")
    validate_strings(risk["hazards"], "risk hazards", maximum=len(HAZARDS))
    if set(risk["hazards"]) - HAZARDS:
        raise ValueError("unknown semantic risk hazard")
    validate_paths(risk["owners"], "risk owners", maximum=16)
    bounded_text(risk["reason"], "risk reason", 1000)
    if not risk["reason"].strip():
        raise ValueError("risk assessment requires a reason")


def profile(job, authority, risk=None):
    validate(risk)
    owners = {path: repair.source_owner_kind(path, authority=authority)
              for path in job["path_grant"]["exact"]}
    owners = {path: kind for path, kind in owners.items() if kind is not None}
    if risk is not None and set(risk["owners"]) != set(owners):
        raise ValueError("risk assessment must cover every granted production owner")
    if job["claims"]["serialized_boundaries"] or risk and (
            risk["hazards"] or risk["kind"] == "shared-foundation"):
        return "astra-implement"
    if "runtime" in owners.values():
        # A leaf needs an affirmative, exact-owner Astra assessment and the
        # full typed-foundation proof. Missing assessment stays conservative.
        leaf = (risk is not None and risk["kind"] == "specified-leaf"
                and job["job_kind"] == "typed-foundation" and job["examples"]
                and job["evidence"]["runtime_tests"] and job["evidence"]["foundation_cases"])
        return "luna-edit" if leaf else "astra-implement"
    if risk and risk["kind"] == "specified-leaf":
        raise ValueError("specified runtime leaf has no granted runtime owner")
    return "luna-edit"
