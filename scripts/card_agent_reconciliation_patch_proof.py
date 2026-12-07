"""Read-only checkpoint, history, ownership and Rust test-region proofs."""

import json
from pathlib import PurePosixPath
import re
import subprocess

import card_agent_contract as card
import card_agent_epoch_checkpoint as checkpoints
import card_agent_epoch_repair as repair
import card_agent_foundation_authority as foundation
import card_agent_lane_observation as observation
import card_agent_lanes as lanes
import card_agent_publish as publisher
import card_agent_review as review
import card_agent_store as store
import card_agent_supervisor_contract as supervisor

def rows(db, query, *args):
    return [dict(row) for row in db.execute(query, args)]


def compact(row):
    return {key: {"sha256": review.digest(value)} if key.endswith("_json") and value is not None else value
            for key, value in dict(row).items()}


def history(db, epoch_id):
    return sorted(row[0] for row in db.execute("SELECT id FROM jobs WHERE kind='semantic-review' "
        "AND json_extract(job_json,'$.lineage_id')=?", (f"epoch-{epoch_id[:70]}",)))


def _state(db, epoch_id, scope):
    saved = lanes.require_lane(db, **scope, epoch_id=epoch_id, include_paused=True)
    from card_agent_lane_retirement import require_not_retired
    require_not_retired(db, scope["lane_id"], scope["generation"])
    epoch = dict(db.execute("SELECT * FROM epochs WHERE id=?", (epoch_id,)).fetchone())
    if (epoch["status"] != "frozen" or saved["phase"] != "validating"
            or epoch["base_commit"] != saved["base_commit"] or repair.pending(db, epoch_id)):
        raise ValueError("reconciliation patch requires its frozen validating lane without pending candidate repair")
    if db.execute("SELECT 1 FROM lane_publications WHERE lane_id=? AND status='leased'", (saved["id"],)).fetchone() or db.execute(
        "SELECT 1 FROM events e JOIN epoch_builds b ON b.id=e.entity_id WHERE b.epoch_id=? "
        "AND e.event_type='publication-intended'", (epoch_id,)).fetchone():
        raise ValueError("reconciliation patch cannot supersede publisher ownership or intent")
    selected = rows(db, "SELECT * FROM epoch_candidates WHERE epoch_id=? ORDER BY position,candidate_id", epoch_id)
    ids = [row["candidate_id"] for row in selected if row["disposition"] == "selected"]
    if not 1 <= len(ids) <= 8:
        raise ValueError("reconciliation patch requires a bounded unchanged selected cohort")
    candidates, jobs, claims, paths, attempts, lifetimes, validations, memberships = [], [], [], [], [], [], [], []
    for candidate_id in ids:
        candidate = dict(db.execute("SELECT * FROM candidates WHERE id=?", (candidate_id,)).fetchone())
        job = dict(db.execute("SELECT * FROM jobs WHERE id=?", (candidate["job_id"],)).fetchone())
        lanes.require_job_lane(db, job["id"], **scope, include_paused=True)
        repair.require_quiescent_jobs(db, [job["id"]])
        if candidate["status"] != "verified" or job["status"] != "verified-candidate":
            raise ValueError("reconciliation patch cannot change candidate validation or execution state")
        owned = rows(db, "SELECT * FROM claims WHERE job_id=? ORDER BY claim_key", job["id"])
        if {(row["claim_key"], row["claim_kind"]) for row in owned} != set(store.job_requirement_rows(json.loads(job["job_json"]))):
            raise ValueError("reconciliation patch lost exact selected candidate claims")
        candidates.append(candidate)
        jobs.append(compact(job))
        memberships.append(lanes.job_membership(db, job["id"]))
        claims.extend(owned)
        paths.extend(rows(db, "SELECT * FROM candidate_paths WHERE candidate_id=? ORDER BY path", candidate_id))
        attempts.extend(compact(row) for row in rows(db, "SELECT * FROM attempts WHERE job_id=? ORDER BY id", job["id"]))
        lifetimes.extend(rows(db, "SELECT * FROM candidate_lifecycle WHERE candidate_id=?", candidate_id))
        validations.extend(compact(row) for row in rows(db, "SELECT * FROM validations WHERE candidate_id=? ORDER BY id", candidate_id))
    return {"scope": scope, "epoch": epoch, "selection": selected, "candidate_ids": ids,
            "candidates": candidates, "jobs": jobs, "claims": claims, "paths": paths,
            "attempts": attempts, "lifetimes": lifetimes, "validations": validations, "memberships": memberships,
            "lane": {key: saved[key] for key in ("id", "generation", "authority", "base_commit", "source_digests_json", "active_epoch_id")},
            "parent_base": lanes._parent(db, scope["authority"], include_paused=True)["current_base"]}


def _quiescent(db, lane_id, excluded_job=None):
    # This exact read-only proposal may lease while its immutable subject is
    # checked. No editor, validator, refresh or build receives that exception.
    jobs = [row[0] for row in db.execute("SELECT job_id FROM lane_jobs WHERE lane_id=? AND job_id<>?",
                                      (lane_id, excluded_job or ""))]
    repair.require_quiescent_jobs(db, jobs)
    if db.execute("SELECT 1 FROM jobs j JOIN lane_jobs m ON m.job_id=j.id WHERE m.lane_id=? "
                  "AND j.id<>? AND j.status IN ('queued','proposed','blocked-base')",
                  (lane_id, excluded_job or "")).fetchone():
        raise ValueError("reconciliation patch cannot supersede queued lane work")
    if db.execute("SELECT 1 FROM epoch_builds b JOIN lane_epochs e ON e.epoch_id=b.epoch_id "
                  "WHERE e.lane_id=? AND b.status='building'", (lane_id,)).fetchone():
        raise ValueError("reconciliation patch requires quiescent lane builds")


def _reconciliation(db, state):
    saved = lanes.lane(db, state["scope"]["lane_id"])
    records = rows(db, "SELECT * FROM events WHERE entity_type='lane' AND entity_id=? "
        "AND event_type='lane-reconciliation-started' AND json_extract(payload_json,'$.generation')=?",
        saved["id"], saved["generation"])
    if len(records) != 1:
        raise ValueError("reconciliation patch requires exactly one observed main")
    retained = json.loads(records[0]["payload_json"])
    observed = observation.require_observation(db, retained["observation_digest"], saved, retained["expected_main"])
    if observed["parent_base"] != state["parent_base"]:
        raise ValueError("reconciliation patch accepted parent changed")
    return {"event": records[0], "observation": observed}


def _failure_excerpt(path):
    selected, following = [], 0
    with path.open(errors="replace") as stream:
        for line in stream:
            if re.search(r"panicked at|^error:|^failures:|FAILED|AssertionError|^architecture debt:", line):
                following = 5
            if following:
                selected.append(line[:500])
                following -= 1
                if sum(map(len, selected)) >= 4000:
                    break
    return "".join(selected)[:4000]


def subject(db, epoch_id, scope, *, proposal_id=None):
    return _subject(db, epoch_id, scope, proposal_id=proposal_id,
                    review_limit=supervisor.AUTHORITY["max_epoch_reviews"])


def _subject(db, epoch_id, scope, *, proposal_id=None, review_limit,
             event_prefix="reconciliation-patch-", stage_failure=False):
    """Read the immutable failed checkpoint; do not acquire a global barrier."""
    state = _state(db, epoch_id, scope)
    _quiescent(db, scope["lane_id"], proposal_id)
    builds = rows(db, "SELECT * FROM epoch_builds WHERE epoch_id=? ORDER BY build_number", epoch_id)
    if not builds or builds[-1]["status"] != "failed":
        raise ValueError("reconciliation patch requires the latest terminal failed build")
    failed = builds[-1]
    reconciliation = _reconciliation(db, state)
    observed = reconciliation["observation"]["observed_main"]
    retained = repair.event(db, epoch_id, "review-boundary-retained")
    if not retained:
        raise ValueError("reconciliation patch requires a retained checkpoint")
    checksum = json.loads(retained["payload_json"])["digest"]
    checkpoint = json.loads(checkpoints.artifact(db, checksum).read_text())
    report = json.loads(checkpoints.artifact(db, failed["report_digest"]).read_text())
    if (checkpoint.get("epoch_id") != epoch_id or checkpoint.get("candidate_ids") != state["candidate_ids"]
            or checkpoint.get("publication_base") != observed or checkpoint.get("rebase_count") != 1
            or report.get("contract") != "card-agent-epoch-build-report-v1" or report.get("schema_version") != 1
            or report.get("status") != "failed" or report.get("build_id") != failed["id"]
            or report.get("epoch_id") != epoch_id or report.get("candidate_ids") != state["candidate_ids"]
            or report.get("publication_base") != observed or report.get("rebase_count") != 1
            or report.get("frozen_base") != state["epoch"]["base_commit"] or report.get("reason") != failed["failure_reason"]):
        raise ValueError("reconciliation patch failure differs from the exact retained checkpoint")
    stages = report.get("stages", [])
    prefix = checkpoint.get("stages", [])
    gates = [stage for stage in stages if stage.get("stage") == "rebase-production-gate" and stage.get("status") == "failed"]
    if (not prefix or any(stage.get("status") != "passed" for stage in prefix) or stages[:len(prefix)] != prefix
            or len(gates) != 1 or not gates[0].get("gate_report")
            or report.get("operational_failure")):
        raise ValueError("reconciliation patch requires a retained deterministic exact-tree production gate failure")
    gate_path = publisher.describe_registered(db, gates[0]["gate_report"])
    gate = json.loads(gate_path.read_text())
    gate_stages = gate.get("stages", [])
    if isinstance(gate_stages, dict):
        gate_stages = list(gate_stages.values())
    if (gate.get("schema_version") != 1 or gate.get("verification_lane") != "production-integration"
            or not (gate.get("failures") or stage_failure and any(
                isinstance(stage, dict) and isinstance(stage.get("result_code"), int)
                and not isinstance(stage["result_code"], bool) and stage["result_code"] != 0
                for stage in gate_stages))
            or gate.get("git", {}).get("commit") != checkpoint["target"]
            or gate.get("worktree_changed") is not False or gate.get("budgets_enforced") is not True):
        raise ValueError("reconciliation patch gate is missing, operational, dirty or from another tree")
    approvals = [proof for proof in report.get("semantic_reviews", [])
                 if (proof.get("commit"), proof.get("tree")) == (checkpoint["target"], checkpoint["tree"])]
    if not approvals:
        raise ValueError("reconciliation patch requires the original exact-tree semantic approval")
    proof = approvals[-1]
    row = db.execute("SELECT * FROM jobs WHERE id=?", (proof["job_id"],)).fetchone()
    receipt = json.loads(row["result_json"] or "{}") if row else {}
    if (not row or row["status"] != "reviewed" or review.digest(receipt) != proof["receipt_digest"]
            or json.loads(row["job_json"])["lineage_id"] != f"epoch-{epoch_id[:70]}"):
        raise ValueError("reconciliation patch lost its historical semantic receipt")
    review.gate(json.loads(row["job_json"]), receipt, checkpoint["target"], checkpoint["tree"])
    previous = history(db, epoch_id)
    if len(previous) >= review_limit:
        raise ValueError("reconciliation patch semantic review budget exhausted")
    prior_reviews = [compact(row) for row in rows(db, "SELECT * FROM jobs WHERE kind='semantic-review' "
        "AND json_extract(job_json,'$.lineage_id')=? ORDER BY id", f"epoch-{epoch_id[:70]}")]
    # Digests retain complete prior receipts/attempts/tickets without expanding
    # every old serialized job into an unbounded model attachment.
    prior_events = [compact(row) for row in rows(db, "SELECT * FROM events WHERE entity_type='epoch' "
        "AND entity_id=? AND event_type NOT LIKE ? ORDER BY id", epoch_id, event_prefix + "%")]
    prior_jobs = rows(db, "SELECT j.* FROM jobs j JOIN lane_jobs m ON m.job_id=j.id "
        "WHERE m.lane_id=? AND m.generation=? AND j.id<>? ORDER BY j.id",
        scope["lane_id"], scope["generation"], proposal_id or "")
    prior_attempts = [compact(attempt) for job in prior_jobs
        for attempt in rows(db, "SELECT * FROM attempts WHERE job_id=? ORDER BY id", job["id"])]
    artifacts = sorted({checksum, checkpoint["bundle_digest"], failed["report_digest"], report["log_sha256"],
                        gates[0]["gate_report"]["sha256"]})
    for checksum in artifacts:
        checkpoints.artifact(db, checksum)
    failure_summary = {"gate_failures": gate["failures"], "log_digest": report["log_sha256"],
                       "log_excerpt": _failure_excerpt(checkpoints.artifact(db, report["log_sha256"]))}
    return {"state": state, "builds": [compact(row) for row in builds], "failed_build": failed,
            "reconciliation": reconciliation, "checkpoint_digest": json.loads(retained["payload_json"])["digest"],
            "checkpoint": checkpoint, "failed_report": report, "artifacts": artifacts,
            "prior_review_ids": previous, "prior_reviews": prior_reviews, "prior_events": prior_events,
            "prior_jobs": [compact(job) for job in prior_jobs], "prior_attempts": prior_attempts,
            "failure_summary": failure_summary}


def _mask_rust(source):
    """Mask literals/comments before checking braces; never parse runtime facts."""
    result, index = list(source), 0
    while index < len(source):
        start = index
        if source.startswith("//", index):
            index = source.find("\n", index)
            if index < 0:
                index = len(source)
        elif source.startswith("/*", index):
            depth, index = 1, index + 2
            while depth and index < len(source):
                if source.startswith("/*", index):
                    depth, index = depth + 1, index + 2
                elif source.startswith("*/", index):
                    depth, index = depth - 1, index + 2
                else:
                    index += 1
            if depth:
                raise ValueError("unterminated Rust comment in test-only proof")
        else:
            raw = re.match(r'(?:br|cr|r)(#{0,255})"', source[index:])
            if raw and (index == 0 or not (source[index - 1].isalnum() or source[index - 1] == "_")):
                end = source.find('"' + raw[1], index + len(raw[0]))
                if end < 0:
                    raise ValueError("unterminated Rust raw string in test-only proof")
                index = end + 1 + len(raw[1])
            elif source[index] == '"':
                index += 1
                while index < len(source) and source[index] != '"':
                    index += 2 if source[index] == "\\" else 1
                if index >= len(source):
                    raise ValueError("unterminated Rust string in test-only proof")
                index += 1
            elif (character := re.match(r"'(?:\\(?:u\{[0-9A-Fa-f_]+\}|x[0-9A-Fa-f]{2}|.)|[^'\\\n])'", source[index:])):
                index += len(character[0])
            else:
                index += 1
                continue
        result[start:index] = ["\n" if char == "\n" else " " for char in source[start:index]]
    return "".join(result)


def _test_region(source):
    """Exact trailing inline cfg(test) module, not a filename heuristic."""
    marker = "#[cfg(test)]\nmod tests {"
    masked = _mask_rust(source)
    positions = list(re.finditer(r"(?m)^" + re.escape(marker), masked))
    if len(positions) != 1:
        raise ValueError("patch requires one existing trailing cfg(test) module")
    start = positions[0].end()
    tokens = masked[start:]
    depth = 1
    for index, token in enumerate(tokens):
        depth += (token == "{") - (token == "}")
        if depth == 0:
            if tokens[index + 1:].strip():
                raise ValueError("patch cannot escape its cfg(test) module")
            return source[:start]
    raise ValueError("test-only module is not balanced")


def _external_test_module(repo, parent, commit, path):
    """Prove one direct external cfg(test) module; reject alternate inclusion."""
    parts = PurePosixPath(path).parts
    if (len(parts) != 4 or parts[0] != "crates" or parts[2] != "src"
            or not re.fullmatch(r"[a-z][a-z0-9_]*\.rs", parts[3]) or parts[3] in {"lib.rs", "main.rs"}):
        raise ValueError("external test proof requires a direct crate/src module")
    root, leaf = "/".join(parts[:2]), PurePosixPath(path).stem
    owner = root + "/src/lib.rs"
    declaration = "#[cfg(test)]\nmod " + leaf + ";"
    parent_blobs = []
    for revision in (parent, commit):
        if not re.fullmatch(r"100644 blob [0-9a-f]{40}\t" + re.escape(owner), publisher.git(repo, "ls-tree", revision, "--", owner)):
            raise ValueError("external test module needs a regular unchanged crate lib.rs")
        source = publisher.git(repo, "show", f"{revision}:{owner}")
        parent_blobs.append(publisher.git(repo, "rev-parse", f"{revision}:{owner}"))
        masked = _mask_rust(source)
        if len(re.findall(r"(?m)^" + re.escape(declaration) + r"$", masked)) != 1:
            raise ValueError("external module lacks its exact cfg(test) declaration")
        # Examine every literal/module reference in the repository, including
        # alternate Cargo targets and #[path] aliases outside the owning crate.
        matches = publisher.git(repo, "grep", "-l", "-F", leaf, revision, "--", "*.rs", "*.toml").splitlines()
        for match in matches:
            name = match.partition(":")[2]
            if name == path:
                continue  # Its whole body is excluded by the proved parent.
            text = publisher.git(repo, "show", f"{revision}:{name}")
            if parts[3] in text:
                raise ValueError("external test module has an alternate path or Cargo inclusion")
            mentions = re.findall(r"\bmod\s+" + re.escape(leaf) + r"\s*[;{]", _mask_rust(text)) if name.endswith(".rs") else []
            if mentions and (name != owner or mentions != ["mod " + leaf + ";"]):
                raise ValueError("external test module has ambiguous or production inclusion")
        # Do not guess dynamically composed include! paths in this crate.
        result = subprocess.run(("git", "grep", "-l", "-E", r"include[[:space:]]*!", revision, "--", root + "/*.rs"),
            cwd=repo, env=publisher.environment(), text=True, capture_output=True, timeout=60)
        if result.returncode not in {0, 1}:
            raise ValueError("external test inclusion scan failed")
        if result.returncode == 0:
            raise ValueError("external test proof rejects ambiguous include! in its crate")
    if parent_blobs[0] != parent_blobs[1]:
        raise ValueError("external test module parent changed")
    return {"kind": "external-cfg-test-module", "parent": owner, "parent_blob": parent_blobs[0], "declaration": declaration}


def patch_proof(repo, saved, commit, tests):
    card.validate_strings(tests, "required tests", minimum=1, maximum=8)
    from card_agent_rust_test import parse
    for test in tests:
        parse(test)
    if tests != sorted(set(tests)):
        raise ValueError("reconciliation tests must be unique and sorted")
    return _patch_proof(repo, saved, commit, tests, _rust_file_proof,
                        "existing-cfg-test-module-v1")


def _rust_file_proof(repo, parent, commit, path, before, after):
    delegated_owner = path.startswith(foundation.rust_roots(foundation.VERSION))
    if not (delegated_owner and "/src/" in path and path.endswith(".rs")):
        raise ValueError("reconciliation pilot grants only existing delegated Rust test owners")
    if re.search(r"(?m)^#\[cfg\(test\)\]\nmod tests \{", _mask_rust(before)):
        if _test_region(before) != _test_region(after):
            raise ValueError("reconciliation patch changes production source outside cfg(test)")
        return {}
    return {"test_module": _external_test_module(repo, parent, commit, path)}


def _patch_proof(repo, saved, commit, tests, file_proof, capability):
    """Exact Git identity and ownership common to explicitly scoped policies."""
    parent = saved["checkpoint"]["target"]
    tree = publisher.exact_commit(repo, commit)
    if publisher.git(repo, "show", "-s", "--format=%P", commit) != parent:
        raise ValueError("reconciliation patch must have the exact checkpoint as sole parent")
    if publisher.exact_commit(repo, parent) != saved["checkpoint"]["tree"]:
        raise ValueError("reconciliation checkpoint tree changed")
    publisher.git(repo, "merge-base", "--is-ancestor", saved["reconciliation"]["observation"]["observed_main"], parent)
    paths = publisher.git(repo, "diff", "--name-only", parent, commit).splitlines()
    card.validate_paths(paths, "patch paths", minimum=1, maximum=4)
    if set(paths) & {row["path"] for row in saved["state"]["paths"]}:
        raise ValueError("reconciliation patch overlaps a selected candidate path")
    files = {}
    for path in paths:
        for revision in (parent, commit):
            if not re.fullmatch(r"100644 blob [0-9a-f]{40}\t" + re.escape(path), publisher.git(repo, "ls-tree", revision, "--", path)):
                raise ValueError("reconciliation patch requires unchanged regular file modes")
        before, after = (publisher.git(repo, "show", f"{revision}:{path}") for revision in (parent, commit))
        proof = file_proof(repo, parent, commit, path, before, after)
        files[path] = {"before": publisher.git(repo, "rev-parse", f"{parent}:{path}"),
                       "after": publisher.git(repo, "rev-parse", f"{commit}:{path}"), **proof}
    return {"commit": commit, "parent": parent, "tree": tree, "files": files, "tests": tests,
            "compatibility": "unchanged", "capability": capability}


def _claims(db, patch, owner=None):
    for path in patch["files"]:
        key = "path:" + path
        if db.execute("SELECT 1 FROM claims WHERE claim_key=?", (key,)).fetchone():
            raise ValueError("reconciliation patch path has an existing global owner")
        row = db.execute("SELECT * FROM owner_reservations WHERE claim_key=?", (key,)).fetchone()
        if row is not None and (owner is None or row["owner"] != owner or row["expires_epoch"] is not None):
            raise ValueError("reconciliation patch path has a foreign owner reservation")
        if owner is not None and row is None:
            raise ValueError("reconciliation patch lost its exact owner reservation")
