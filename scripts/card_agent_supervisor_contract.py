"""Read-only repair planning. The coordinator supplies identity and authority."""

import copy
from pathlib import PurePosixPath
import re

import card_agent_contract as card
from card_agent_review import bounded_text, digest, parse_readonly_job

CONTRACT = "card-supervisor-job-v1"
POLICY = "card-supervisor-v2"
CONTEXT_LABEL = "repair-context"
MAX_EVIDENCE_BYTES = 32000
AUTHORITY = {
    "version": POLICY,
    "max_replacements": 8,
    "max_added_paths": 12,
    "max_total_paths": 48,
    "max_plans_per_failure": 1,
    "max_epoch_reviews": 6,
    "existing_source_roots": [
        "crates/vizier-magic/src/game/",
        "crates/vizier-content-magic-compiler/src/compiler/",
    ],
    "existing_source_patterns": [r"crates/vizier-content-magic-compiler/src/compiler(?:_[a-z0-9_]+)?\.rs"],
    "review_routed_source_patterns": [
        r"crates/vizier-magic-state/src/state/characteristics\.rs",
        r"crates/vizier-magic-state/src/state/characteristics/[a-z0-9_]+\.rs",
    ],
    "test_roots": ["crates/vizier-magic/src/game/", "crates/vizier-content-magic-compiler/src/"],
    "foundation_root": "compliance/cases/foundation/",
    "protected_name_parts": ["hash", "codec", "snapshot", "persist", "schema", "wire", "migration"],
    "compatibility": "No new serialized state, public contracts, stable tags or version changes.",
}
ASSIGNMENT_FIELDS = {
    "job_kind", "route", "delivery_scope", "capability_id", "contract_spec",
    "claims", "path_grant", "evidence", "examples",
}


def parse_job(value):
    return parse_readonly_job(value, CONTRACT, "astra-supervise", "supervisor")


def context(job):
    import json
    from card_agent_review_evidence import decode_attachment
    items = {}
    for entry in job["evidence"]:
        decoded = decode_attachment(entry) if entry["label"] == CONTEXT_LABEL else None
        if decoded:
            # An attached context is still bound to this exact reviewed target.
            binding = json.loads(entry["content"]).get("binding")
            if not isinstance(binding, dict) or binding.get("target_commit") != job["base_ref"]:
                raise ValueError("planning context attachment names another target")
        items[entry["label"]] = json.loads(decoded[1] if decoded else entry["content"])
    header = items.pop(CONTEXT_LABEL)
    return header, list(items.values())


def parse_result(value, job):
    parse_job(job)
    if (not isinstance(value, dict)
            or set(value) - {"compatibility"} not in ({"decision", "summary", "replacements"},
                                  {"decision", "summary", "replacements", "quarantines"})):
        raise ValueError("invalid supervisor result")
    if value["decision"] not in {"repair", "quarantine", "defer", "owner-review", "refused"}:
        raise ValueError("invalid supervisor decision")
    bounded_text(value["summary"], "summary", 2000)
    replacements = value["replacements"]
    if not isinstance(replacements, list) or len(replacements) > AUTHORITY["max_replacements"]:
        raise ValueError("invalid supervisor replacement count")
    if bool(replacements) != (value["decision"] == "repair"):
        raise ValueError("only a repair decision supplies replacements")
    header, candidates = context(job)
    if "scope_amendment" in header and value["decision"] == "repair" and "compatibility" not in value:
        # Scope approval cannot reconsider compatibility. The retained decision
        # is authoritative; an omitted duplicate is not another model decision.
        value = {**value, "compatibility": copy.deepcopy(header["scope_amendment"]["compatibility"])}
    from card_agent_foundation_authority import delegated, requires_decision, validate
    foundation = delegated(header["authority"])
    if "compatibility" in value and not foundation:
        raise ValueError("legacy supervisor has no delegated compatibility authority")
    sources = {c["candidate_id"]: c for c in candidates}
    seen = set()
    jobs = []
    for item in replacements:
        if not isinstance(item, dict) or set(item) != {"candidate_id", "assignment"}:
            raise ValueError("invalid supervisor assignment")
        key = item["candidate_id"]
        if not isinstance(key, str) or key not in sources or key in seen:
            raise ValueError("assignment must name a distinct selected candidate")
        seen.add(key)
        if not isinstance(item["assignment"], dict) or set(item["assignment"]) != ASSIGNMENT_FIELDS:
            raise ValueError("supervisor cannot change source, identity, model or dependencies")
        jobs.append(replacement_job(job, sources[key], item["assignment"], value.get("compatibility")))
    if foundation:
        if requires_decision(jobs) and (not value.get("compatibility") or not any(j["claims"]["serialized_boundaries"] for j in jobs)):
            raise ValueError("foundation boundary edits require explicit claims and compatibility proof")
        validate(value.get("compatibility"), jobs)
    quarantines = value.get("quarantines", [])
    if not isinstance(quarantines, list) or len(quarantines) > AUTHORITY["max_replacements"]:
        raise ValueError("invalid supervisor quarantine count")
    if bool(quarantines) != (value["decision"] == "quarantine"):
        raise ValueError("only a quarantine decision names quarantined candidates")
    blocking = {
        digest(finding): finding
        for finding in header.get("findings", {}).get("findings", [])
        if finding.get("severity") == "blocking"
    }
    attributed = set()
    quarantine_ids = set()
    for item in quarantines:
        if not isinstance(item, dict) or set(item) != {"candidate_id", "finding_digests"}:
            raise ValueError("invalid supervisor quarantine")
        candidate_id = item["candidate_id"]
        findings = item["finding_digests"]
        if (candidate_id not in sources or candidate_id in quarantine_ids
                or not isinstance(findings, list) or not findings
                or len(findings) != len(set(findings))):
            raise ValueError("quarantine must name a distinct selected candidate and findings")
        quarantine_ids.add(candidate_id)
        grant = set(sources[candidate_id]["job"]["path_grant"]["exact"])
        for finding_digest in findings:
            if (not isinstance(finding_digest, str) or finding_digest not in blocking
                    or finding_digest in attributed
                    or blocking[finding_digest].get("owner") not in grant):
                raise ValueError("quarantine finding is not uniquely attributable to the candidate")
            attributed.add(finding_digest)
    if quarantines and attributed != set(blocking):
        raise ValueError("quarantine must account for every blocking finding")
    if "replan" in header:
        from card_agent_repair_replan import validate_result
        validate_result(value, job)
    if "scope_amendment" in header:
        from card_agent_repair_scope_proposal import validate_result
        validate_result(value, job)
    return value


def replacement_job(plan, source, assignment, compatibility=None):
    if plan["contract"] == CONTRACT and "scope_amendment" in context(plan)[0]:
        from card_agent_repair_scope_proposal import replacement_job as amendment_job
        return amendment_job(plan, source, assignment, compatibility)
    header = context(plan)[0] if plan["contract"] == CONTRACT else None
    return proposed_job(source["job"], assignment,
        "repair-" + digest([plan["job_id"], source["candidate_id"]])[:32],
        header["green_base"] if header is not None else source["job"]["base_ref"],
        authority=header["authority"] if header is not None else AUTHORITY, compatibility=compatibility)


def proposed_job(original, assignment, job_id, base_commit, *, authority, compatibility=None):
    """Build a proposal without granting execution, ownership or retry authority."""
    if not isinstance(assignment, dict) or set(assignment) != ASSIGNMENT_FIELDS:
        raise ValueError("supervisor cannot change source, identity, model or dependencies")
    job = {**copy.deepcopy(original), **copy.deepcopy(assignment),
           "job_id": job_id, "base_ref": base_commit, "execution_profile": "astra-implement"}
    if compatibility is not None:
        import json
        from card_agent_foundation_authority import normalize
        job["contract_spec"] += card.COMPATIBILITY_SUFFIX + json.dumps(normalize(compatibility), sort_keys=True, separators=(",", ":"))
    card.parse_job(job)
    from card_agent_foundation_authority import delegated
    foundation = delegated(authority)
    if job["job_kind"] == "investigation" or (job["claims"]["serialized_boundaries"] and not foundation):
        raise ValueError("supervisor cannot grant serialized contracts or investigations")
    for field in card.EVIDENCE_KEYS:
        if not set(original["evidence"][field]) <= set(job["evidence"][field]):
            raise ValueError("supervisor cannot drop existing evidence")
    if not set(original["path_grant"]["required"]) <= set(job["path_grant"]["required"]):
        raise ValueError("supervisor cannot weaken required paths")
    return job


def source_owner_kind(path, *, authority=None):
    """Use one production-owner boundary for admission and evidence routing."""
    authority = AUTHORITY if authority is None else authority
    from card_agent_foundation_authority import delegated, owner_kind
    if delegated(authority):
        return owner_kind(path, authority["version"])
    if not path.endswith(".rs") or path.endswith("_tests.rs"):
        return None
    if (path.startswith(tuple(authority["existing_source_roots"]))
            or any(re.fullmatch(pattern, path) for pattern in authority["existing_source_patterns"])
            or any(re.fullmatch(pattern, path) for pattern in authority["review_routed_source_patterns"])):
        return "compiler" if path.startswith(("crates/vizier-content-magic-compiler/", "crates/vizier-content-magic/")) else "runtime"
    return None


def allowed_path(path, original, repo, target, review_owners=(), *, authority=None):
    """Positive allowlist; names are a second defense, not the authority source."""
    from card_agent_semantic_gate import git
    authority = AUTHORITY if authority is None else authority
    if (not isinstance(path, str) or not path or "\\" in path or "\0" in path
            or PurePosixPath(path).is_absolute() or PurePosixPath(path).as_posix() != path
            or ".." in PurePosixPath(path).parts):
        return False
    name = PurePosixPath(path).name
    from card_agent_foundation_authority import delegated, allowed_path as foundation_path
    if delegated(authority):
        if not foundation_path(path, original, authority["version"]):
            return False
        # New typed helpers are allowed; existing symlinks/submodules are not.
        for parent in (PurePosixPath(path), *PurePosixPath(path).parents):
            if str(parent) == ".":
                break
            entry = git(repo, "ls-tree", target, "--", str(parent)).split()
            if entry and entry[0] not in ("100644", "040000"):
                return False
        return True
    if path.startswith(authority["foundation_root"]) and name.endswith((".mtg", ".check")):
        return True
    # Other cards' canonical tests and support records remain outside this job.
    if path in original["path_grant"]["exact"] and path.startswith(("compliance/cases/sets/", "fixtures/card-support/", "fixtures/cardpacks/")):
        return True
    # A replacement must reproduce the complete selected candidate. Preserve
    # an already granted Rust test even when its filename contains a protected
    # production-boundary word such as `checkpoint`; this does not grant a new
    # owner or a new file. The exact base entry check still rejects symlinks.
    if path in original["path_grant"]["exact"] and path.startswith("crates/") and name.endswith("_tests.rs"):
        from card_agent_semantic_gate import git
        entry = git(repo, "ls-tree", target, "--", path).split()
        return bool(entry) and entry[0] == "100644" and entry[-1] == path
    if any(part in name.lower() for part in authority["protected_name_parts"]):
        return False
    if name.endswith("_tests.rs") and path.startswith(tuple(authority["test_roots"])):
        return True
    ordinary_owner = (path.startswith(tuple(authority["existing_source_roots"]))
                      or any(re.fullmatch(pattern, path)
                             for pattern in authority["existing_source_patterns"]))
    routed_owner = (path in review_owners
                    and any(re.fullmatch(pattern, path)
                            for pattern in authority["review_routed_source_patterns"]))
    if source_owner_kind(path, authority=authority) is None or not (ordinary_owner or routed_owner):
        return False
    # Do not automatically create a second runtime owner or grant a symlink.
    entry = git(repo, "ls-tree", target, "--", path).split()
    return bool(entry) and entry[0] == "100644" and entry[-1] == path


def require_assignment_paths(job, original, repo, target, *, authority, review_owners=()):
    """Apply the shared positive path policy and production-owner proof routing."""
    grant = set(job["path_grant"]["exact"])
    denied = sorted(p for p in grant if not allowed_path(p, original, repo, target, review_owners, authority=authority))
    if denied:
        raise ValueError(f"supervisor path grant exceeds authority policy: {denied[0]}")
    owners = {source_owner_kind(p, authority=authority) for p in grant}
    if "runtime" in owners:
        if job["job_kind"] != "typed-foundation":
            raise ValueError("runtime repairs require typed-foundation evidence")
    elif "compiler" in owners:
        if job["job_kind"] not in {"compiler-cluster", "typed-foundation"}:
            raise ValueError("compiler repairs require compiler and roundtrip evidence")
    return grant


def manifest(plan, result, repo, *, authority=None):
    authority = AUTHORITY if authority is None else authority
    result = parse_result(result, plan)
    if result["decision"] != "repair":
        raise ValueError("supervisor did not propose a repair")
    header, candidates = context(plan)
    if header["authority"] != authority:
        raise ValueError("supervisor authority policy changed")
    sources = {c["candidate_id"]: c for c in candidates}
    review_owners = {
        finding["owner"]
        for finding in header.get("findings", {}).get("findings", [])
        if finding["severity"] == "blocking"
    }
    replacements, paths, added, claims = [], set(), set(), set()
    import card_agent_store as store
    for item in result["replacements"]:
        source = sources[item["candidate_id"]]
        job = replacement_job(plan, source, item["assignment"], result.get("compatibility"))
        grant = require_assignment_paths(job, source["job"], repo, plan["base_ref"],
                                         authority=authority, review_owners=review_owners)
        requirements = {key for key, _ in store.job_requirement_rows(job)}
        if claims & requirements:
            raise ValueError("repair assignments overlap; defer for shared-owner consolidation")
        claims.update(requirements)
        paths.update(grant)
        previous = source["job"]
        if "scope_amendment" in header:
            previous = next(old["job"] for old in header["scope_amendment"]["manifest"]["replacements"]
                            if old["candidate_id"] == item["candidate_id"])
        added.update(grant - set(previous["path_grant"]["exact"]))
        replacements.append({"candidate_id": item["candidate_id"], "commit": source["commit"], "job": job})
    added_budget = header.get("scope_amendment", authority)["max_added_paths"]
    if len(paths) > authority["max_total_paths"] or len(added) > added_budget:
        raise ValueError("supervisor exceeds the repair path budget")
    return {"contract": "card-epoch-repair-v1", "epoch_id": header["epoch_id"],
            "failed_build_id": header["failed_build_id"], "review_id": header["review_id"],
            "reviewed_by": f"supervisor:{plan['job_id']}", "reason": result["summary"],
            "replacements": replacements}
