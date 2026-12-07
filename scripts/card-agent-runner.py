#!/usr/bin/env python3
"""Run one route-aware card job in an isolated detached worktree."""

from __future__ import annotations

import argparse
import collections
import gzip
import hashlib
import json
import os
from pathlib import Path
import shlex
import shutil
import signal
import subprocess
import sys
import threading
import tomllib
import time

import card_agent_backend as backend
import card_corpus
import card_agent_check_status as check_status
import card_agent_contract as contract
import card_agent_serialized_admission as serialized
import card_agent_coordinator as coordinator
import card_agent_draft as draft
from card_agent_dossier import build_dossier
import card_agent_provenance as provenance
from card_agent_snapshots import materialize as materialize_snapshots
import card_agent_store as store
import card_agent_model_group_proof as model_group_proof
from card_agent_resources import build_environment
from card_agent_process import bounded_run, flock, stop_group, OperationalFailure, OPERATIONAL_EXIT
from card_agent_profiles import resolve as resolve_profile, invocation, lane_receipt, logical_host
from card_agent_sandbox import environment_config, require_sandbox
from card_agent_process import git
from card_agent_paths import ROOT


PROMPTS = {
    "investigation": ROOT / "scripts" / "card-agent-investigation-prompt-v1.txt",
    "parsed-consumer": ROOT / "scripts" / "card-agent-consumer-prompt-v1.txt",
    "compiler-cluster": ROOT / "scripts" / "card-agent-compiler-prompt-v1.txt",
    "typed-foundation": ROOT / "scripts" / "card-agent-foundation-prompt-v1.txt",
    provenance.OPEN: ROOT / "scripts" / provenance.PROMPTS[provenance.OPEN],
    provenance.FAMILY: ROOT / "scripts" / provenance.PROMPTS[provenance.FAMILY],
    "discovery-repair": ROOT / "scripts" / provenance.PROMPTS["discovery-repair"],
    "migration": ROOT / "scripts" / provenance.PROMPTS["migration"],
}
GOALS = {
    "investigation": ROOT / "scripts" / "card-agent-investigation-goal-v1.txt",
    "parsed-consumer": ROOT / "scripts" / "card-agent-goal-v1.txt",
    "compiler-cluster": ROOT / "scripts" / "card-agent-compiler-goal-v1.txt",
    "typed-foundation": ROOT / "scripts" / "card-agent-foundation-goal-v1.txt",
    provenance.OPEN: ROOT / "scripts" / provenance.GOALS[provenance.OPEN],
    provenance.FAMILY: ROOT / "scripts" / provenance.GOALS[provenance.FAMILY],
    "discovery-repair": ROOT / "scripts" / provenance.GOALS["discovery-repair"],
    "migration": ROOT / "scripts" / provenance.GOALS["migration"],
}
# An editor now runs the validator's lint, structure and package-test gates
# before it returns, and fixes what they find inside its own turn.
TIMEOUTS = {
    "investigation": 12 * 60,
    "parsed-consumer": 60 * 60,
    "compiler-cluster": 45 * 60,
    "typed-foundation": 60 * 60,
    "discovery-repair": 90 * 60,
    "migration": 60 * 60,
}
RESULT_CORRECTION_TIMEOUT = 3 * 60
# An open-grant editor builds engine support and runs every gate on it.  These
# packets have repeatedly retained valid, nearly finished checkpoints only to
# be killed by the old two-hour ceiling, so leave enough time for a cold build
# and the certifying gates to finish in the same attempt.
OPEN_GRANT_TIMEOUT = 6 * 60 * 60
# The small editor is a first pass, not the finisher: the packet reviewer completes every
# candidate, and an editor that runs out of room hands its draft straight to it. Of the editor
# attempts that produced a candidate through 2026-09-18, 63% were done in 90 minutes; the ones
# that ran longer only postponed the review that finished them.
LUNA_OPEN_GRANT_TIMEOUT = 90 * 60
# One extension, only for a gates run already certifying a passed check.
CLOSING_GATES_GRACE = 30 * 60


def execution_timeout(job):
    profile_name = job.get("execution_profile", "luna-edit")
    seconds = resolve_profile(profile_name).timeout_seconds
    if job.get("path_grant", {}).get("roots"):
        # The foundation editor is its packet's finisher: no model review follows it.
        return LUNA_OPEN_GRANT_TIMEOUT if profile_name == "luna-edit" else max(OPEN_GRANT_TIMEOUT, seconds)
    # Kind limits belong to small-model assignments. Foundation escalation
    # must retain its own allowance for cold builds and focused check repairs.
    return min(TIMEOUTS[job["job_kind"]], seconds) if profile_name == "luna-edit" else seconds


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--state-dir", type=Path)
    parser.add_argument("--base-cache", type=Path)
    parser.add_argument("--database", type=Path)
    subparsers = parser.add_subparsers(dest="command", required=True)
    prepare_parser = subparsers.add_parser("prepare")
    prepare_parser.add_argument("job", type=Path)
    run_parser = subparsers.add_parser("run")
    run_parser.add_argument("job", type=Path)
    run_parser.add_argument("--agent", type=Path, help="Editor wrapper; defaults to the job's recorded backend")
    run_parser.add_argument("--quiet", action="store_true")
    run_parser.add_argument("--keep-worktree", action="store_true")
    run_parser.add_argument("--attempt-id")
    run_parser.add_argument("--resume-draft", type=Path)
    run_parser.add_argument("--guidance-file", type=Path, help="Retained operator retry notes; does not expand the assignment")
    run_parser.add_argument(
        "--seed-candidate",
        type=Path,
        help="Reviewed Luna candidate to stage as the initial uncommitted packet patch",
    )
    run_parser.add_argument(
        "--certify-seed",
        action="store_true",
        help="Run the review's deterministic checks on the seeded candidate with no model turn",
    )
    show_parser = subparsers.add_parser("show")
    show_parser.add_argument("job_id")
    arguments = parser.parse_args()
    state_root = (arguments.state_dir or ROOT.parent / f"{ROOT.name}-card-agent-state").resolve()
    if arguments.command == "prepare":
        print(prepare(arguments.job, state_root, arguments.base_cache)["directory"])
    elif arguments.command == "run":
        print(
            json.dumps(
                run_attempt(
                    arguments.job,
                    state_root,
                    arguments.agent,
                    stream_log=not arguments.quiet,
                    keep_worktree=arguments.keep_worktree,
                    base_cache=arguments.base_cache,
                    attempt_id=arguments.attempt_id,
                    resume_draft=arguments.resume_draft,
                    guidance_path=arguments.guidance_file,
                    seed_candidate_path=arguments.seed_candidate,
                    certify_seed=arguments.certify_seed,
                ),
                indent=2,
            )
        )
    else:
        show_attempt(arguments.job_id, state_root, arguments.database)
    return 0


def prepare(
    job_path: Path, state_root: Path, base_cache: Path | None = None,
    *, attempt_id: str | None = None, no_model: bool = False,
) -> dict[str, Path]:
    source = contract.parse_job(json.loads(job_path.read_text(encoding="utf-8")))
    profile = resolve_profile(source.get("execution_profile", "luna-edit"))
    # A template packet's editor and a foundation packet's no-model review run no model and spend no credential,
    # so they run on the staging host wherever the packet's model role is placed (ralph, the Mac or alpha).
    from card_agent_class_assignment import native as class_native
    if not (no_model or class_native(source)) and profile.placement != logical_host():
        raise ValueError(
            f"{source.get('execution_profile', 'luna-edit')} is assigned to "
            f"{profile.placement}, not this {logical_host()} executor"
        )
    base = git(ROOT, *("rev-parse", "--verify", f"{source['base_ref']}^{{commit}}")).strip()
    cache = (base_cache or state_root / "base-cache").resolve()
    # A corpus-wide packet's cards come from several sets; each must be a loaded set.
    for code in contract.job_sets(source):
        validate_set_suite(code, base)
    verify_card_sources(source, base, cache)
    job = resolve_job(source, base)
    if job["job_kind"] != "investigation":
        job["attempt_id"] = draft.identifier(
            attempt_id or os.environ.get("VIZIER_CARD_AGENT_ATTEMPT_ID") or job["job_id"]
        )
    paths = attempt_paths(state_root, job["job_id"])
    if paths["directory"].exists():
        raise ValueError(f"attempt directory already exists: {paths['directory']}")
    paths["directory"].mkdir(parents=True)
    if job["job_kind"] == "investigation":
        paths["worktree"] = prepare_readonly_base(cache, base)
    else:
        git(ROOT, *("worktree", "add", "--detach", str(paths["worktree"]), base))
        link_snapshots(paths["worktree"])
    paths["analysis"].mkdir()
    paths["job"].write_text(store.pretty_json(job), encoding="utf-8")
    # The helper checks its environment against this, so a forked session that
    # reuses its parent's remembered command fails at once instead of at the end.
    paths["job"].with_name(check_status.ATTEMPT_STATE).write_text(
        str(paths["runtime_tool_state"]) + "\n", encoding="utf-8")
    tool = (
        f"VIZIER_CARD_AGENT_JOB={shlex.quote(str(paths['job']))} "
        f"VIZIER_CARD_AGENT_TOOL_STATE={shlex.quote(str(paths['runtime_tool_state']))} "
        f"python3 {shlex.quote(str(ROOT / 'scripts' / 'card-agent-tools.py'))}"
    )
    template = prompt_path(job).read_text(encoding="utf-8")
    prompt = template.replace("{{CARD_AGENT_TOOL}}", tool)
    if job["job_kind"] == "investigation":
        dossier = build_dossier(paths["worktree"], job)
        paths["dossier"].write_text(dossier, encoding="utf-8")
        prompt = prompt.replace("{{CARD_AGENT_DOSSIER}}", dossier)
    paths["prompt"].write_text(prompt, encoding="utf-8")
    write_state(paths, "prepared")
    return paths


def prompt_path(job: dict) -> Path:
    profile = resolve_profile(job.get("execution_profile", "luna-edit"))
    if job.get("execution_profile") == "opus-packet-review":
        return ROOT / "scripts" / profile.prompt
    if provenance.prompt_kind(job) in (provenance.OPEN, provenance.FAMILY):
        return PROMPTS[provenance.prompt_kind(job)]
    # A model escalation does not turn a card-local proof into a structural repair.
    if job["job_kind"] == "parsed-consumer" or profile.prompt is None:
        return PROMPTS[job["job_kind"]]
    return ROOT / "scripts" / profile.prompt


def resolve_job(source: dict, base: str) -> dict:
    kind = source["job_kind"]
    profile = resolve_profile(source.get("execution_profile", "luna-edit"))
    allowed_paths = [] if kind == "investigation" else source["path_grant"]["exact"]
    allowed_roots = [] if kind == "investigation" else source["path_grant"].get("roots", [])
    return {
        **source,
        "base_commit": base,
        "allowed_paths": allowed_paths,
        **({"allowed_roots": allowed_roots} if allowed_roots else {}),
        "prompt_version": {
            "investigation": "card-investigation-v5",
            "parsed-consumer": "card-agent-v7",
            "compiler-cluster": "card-compiler-v5",
            "typed-foundation": "card-foundation-v5",
            provenance.OPEN: "card-open-v1",
            provenance.FAMILY: "card-family-foundation-v1",
            "discovery-repair": "card-discovery-repair-v1",
            "migration": "card-migration-v1",
        }[provenance.prompt_kind(source)],
        "runner_version": "card-agent-runner-v5",
        "model": profile.model,
        "reasoning_effort": profile.reasoning_effort,
        "runtime": {**invocation(source.get("execution_profile", "luna-edit")),
                    "prompt": prompt_path(source).name},
        "execution": lane_receipt(source.get("execution_profile", "luna-edit"),
                                  prompt=prompt_path(source).name),
        "executor_provenance": provenance.capture(ROOT, provenance.prompt_kind(source)),
        "result_contract": result_contract(kind),
    }


def result_contract(kind: str) -> dict:
    if kind == "investigation":
        return {
            "contract": contract.RESULT_CONTRACT,
            "schema_version": 1,
            "decisions": ["completed", "needs_review", "refused"],
            "shape": {
                "contract": contract.RESULT_CONTRACT,
                "schema_version": 1,
                "job_id": "exact job_id",
                "decision": "completed | needs_review | refused",
                "summary": "string",
                "route": "A | B | C | D | E",
                "capability_id": "stable dotted identifier",
                "implementation_kind": "compiler-cluster | typed-foundation | review-only",
                "contract_spec": "identity-independent typed contract",
                "existing_owner_paths": ["repository path"],
                "source_domains": ["exclusive owner key"],
                "proposed_changed_paths": ["exact repository path"],
                "serialization": {
                    "representation_change": "boolean",
                    "semantic_hash": "boolean",
                    "artifact_codec": "boolean",
                    "rules_text_renderer": "boolean",
                    "rules_text_decoder": "boolean",
                    "version_migration": "boolean",
                },
                "evidence": {
                    "compiler_tests": ["package::exact::test"],
                    "foundation_cases": ["foundation.case_id"],
                    "set_cases": ["set.SET.case_id"],
                    "roundtrip_tests": ["package::exact::test"],
                    "runtime_tests": ["package::exact::test"],
                    "performance_workloads": ["workload id"],
                },
                "dependencies": ["capability or job id"],
                "remaining_clauses": ["unresolved Oracle clause"],
                "reason": "string",
            },
        }
    return {
        "contract": contract.RESULT_CONTRACT,
        "schema_version": 1,
        "decisions": ["completed", "needs_foundation", "needs_review", "refused"],
        "shape": {
            "contract": contract.RESULT_CONTRACT,
            "schema_version": 1,
            "job_id": "exact job_id",
            "decision": "completed | needs_foundation | needs_review | refused",
            "summary": "string",
            "case_ids": ["every exact required case id"],
            "test_filters": ["every exact required Rust test filter"],
            "changed_semantics": ["exact claimed semantic owner"],
            "changed_serialization": ["exact claimed serialized boundary"],
            "remaining_clauses": [],
            "commit_message": "imperative subject, at most 72 characters",
            "reason": "string",
        },
    }


def run_attempt(
    job_path: Path,
    state_root: Path,
    agent: Path | None,
    *,
    stream_log: bool = True,
    keep_worktree: bool = False,
    base_cache: Path | None = None,
    attempt_id: str | None = None,
    resume_draft: Path | None = None,
    guidance_path: Path | None = None,
    seed_candidate_path: Path | None = None,
    certify_seed: bool = False,
) -> dict:
    paths = prepare(job_path, state_root, base_cache, attempt_id=attempt_id, no_model=certify_seed)
    job = json.loads(paths["job"].read_text(encoding="utf-8"))
    try:
        from card_agent_class_assignment import native
        # A foundation-role packet's no-model review certifies its seeded candidate below, a conversion's too.
        if native(job) and not certify_seed:
            if agent is not None or resume_draft is not None or seed_candidate_path is not None:
                raise ValueError('template generation requires a fresh deterministic attempt')
            from card_agent_class_execution import run
            require_executor_tools(job)
            return run(paths, job, sys.modules[__name__], keep_worktree)
        if certify_seed:
            if (seed_candidate_path is None or agent is not None or resume_draft is not None
                    or guidance_path is not None):
                raise ValueError("a no-model review certifies one seeded candidate, with no agent, draft or guidance")
            return certify_seeded(paths, job, seed_candidate_path, keep_worktree)
        conflicted = seed_candidate(paths, job, seed_candidate_path) if seed_candidate_path is not None else None
        if guidance_path is not None:
            append_guidance(paths["prompt"], guidance_path)
        require_executor_tools(job)
        parent_attempt = None
        if resume_draft is not None:
            envelope = json.loads(draft.read_bounded(resume_draft, draft.MAX_ENVELOPE_BYTES))
            continuation = draft.restore(paths, job, envelope)
            with paths["prompt"].open("a", encoding="utf-8") as prompt:
                prompt.write(
                    "\nA previously failed attempt's unverified edits are restored in this worktree. "
                    "Inspect and continue them. Run the helper's draft-notes command for prior "
                    "failure diagnostics. They grant no validation credit; return a fresh "
                    "result and run this attempt's required checks.\n"
                )
                prompt.write(draft.retry_guidance(continuation["authorization"]))
            write_state(paths, "prepared", {"draft_continuation": continuation})
            parent_attempt = continuation["parent_attempt_id"]
        return run_prepared_attempt(
            paths,
            job,
            agent or backend.editor_agent(job),
            stream_log=stream_log,
            keep_worktree=keep_worktree,
            parent_attempt=parent_attempt,
            report_gates=seed_candidate_path is not None or resume_draft is not None,
        )
    except BaseException:
        cleanup_failed_worktree(paths, job, keep_worktree)
        raise


def seed_candidate(paths: dict[str, Path], job: dict, source: Path, *, certify: bool = False) -> bool:
    """Stage one exact Luna candidate for an Opus reviewer-editor.

    The review remains a single candidate. Opus sees and may edit the complete
    packet diff, while the ordinary authority audit, focused checks and final
    bundle still apply to the cumulative result.

    The review's base is the editor's assignment base, or a newer main the
    review was pinned to. Onto a newer base the candidate is carried by a
    three-way squash merge: what main changed meanwhile merges in, and a file both
    sides changed is left with conflict markers for the reviewer, who knows the
    packet, to resolve before anything else.
    """
    if job.get("execution_profile") != ("sol-foundation-edit" if certify else "opus-packet-review"):
        raise ValueError("only an Opus packet review, or a foundation packet's no-model review, may seed a candidate")
    candidate = json.loads(source.read_text(encoding="utf-8"))
    required = {
        "contract", "schema_version", "job_id", "base_commit", "commit", "tree",
        "bundle", "bundle_sha256", "changed_paths", "claims", "verification",
        "executor_provenance", "execution",
    }
    if (not isinstance(candidate, dict) or set(candidate) != required
            or candidate.get("contract") != "card-edit-candidate-v1"
            or candidate.get("schema_version") != 1
            or candidate.get("job_id") != job["job_id"]):
        raise ValueError("seed candidate differs from the packet assignment")
    moved = candidate.get("base_commit") != job["base_commit"]
    if moved and certify:
        raise ValueError("a no-model review certifies a candidate only on its own assignment base")
    if moved and subprocess.run(("git", "merge-base", "--is-ancestor", str(candidate.get("base_commit")),
                                 job["base_commit"]), cwd=ROOT, capture_output=True).returncode != 0:
        raise ValueError("seed candidate is not built on an ancestor of the review base")
    bundle = Path(candidate["bundle"])
    if not bundle.is_file() or store.sha256(bundle) != candidate["bundle_sha256"]:
        raise ValueError("seed candidate bundle changed")
    subprocess.run(("git", "bundle", "verify", str(bundle)), cwd=ROOT, check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    subprocess.run(("git", "fetch", str(bundle), candidate["commit"]), cwd=ROOT, check=True,
                   stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if git(ROOT, *("rev-parse", f"{candidate['commit']}^")) != candidate["base_commit"]:
        raise ValueError("seed candidate is not a direct child of the assignment base")
    if git(ROOT, *("rev-parse", f"{candidate['commit']}^{{tree}}")) != candidate["tree"]:
        raise ValueError("seed candidate tree changed")
    changed = git(ROOT, *("diff", "--no-renames", "--name-only", candidate["base_commit"],
                          candidate["commit"])).splitlines()
    # A candidate recorded before e87b360c3d lists a move by its destination
    # only. It is immutable, so that exact listing is accepted too; the grant
    # below is still checked on every path, a move's source included.
    renamed = git(ROOT, *("diff", "--find-renames", "--name-only", candidate["base_commit"],
                          candidate["commit"])).splitlines()
    if candidate["changed_paths"] not in (changed, renamed):
        raise ValueError("seed candidate changed-path receipt differs from Git")
    grant = job["path_grant"]
    if not changed:
        raise ValueError("seed candidate changes nothing")
    outside = [path for path in changed if not contract.grant_allows(grant, path)]
    if outside:
        raise ValueError("seed candidate exceeds the packet grant: " + ", ".join(outside[:20]))
    if len(changed) > grant["max_changed_files"]:
        raise ValueError(f"seed candidate changes {len(changed)} paths, over its "
                         f"{grant['max_changed_files']} limit")
    missing = sorted(set(grant["required"]) - set(changed))
    if missing and candidate["verification"] != "unverified":
        # An explicitly unverified draft is the needs_review handoff, and it is
        # allowed to omit required card cases: it carries no check credit, and
        # finishing those cases is the reviewer's job. Requiring them here
        # rejected the draft before the reviewer could start, so the one packet
        # shape this path exists to serve could never enter review. The
        # completeness rule still holds where it belongs -- `audit` refuses a
        # result whose changed paths omit an assigned case source.
        raise ValueError("seed candidate omits required paths: " + ", ".join(missing[:20]))
    # A candidate that changes a format the packet never claimed is refused by the reviewer's own `check` and
    # `audit`; say so before the reviewer spends a call on either, so the review ends in needs_foundation.
    try:
        contract.require_declared_boundaries(changed, job)
        serialized.require_obligations(changed, job, serialized.TreeReader(ROOT, candidate["base_commit"],
                                                                           candidate["commit"]))
    except ValueError as error:
        undeclared = str(error)
    else:
        undeclared = None
    patch = subprocess.run(
        ("git", "diff", "--binary", "--full-index", candidate["base_commit"], candidate["commit"]),
        cwd=ROOT, check=True, stdout=subprocess.PIPE,
    ).stdout
    conflicts: list[str] = []
    if moved:
        # A squash merge is a three-way merge that records no merge: a file both sides changed (or
        # both added) keeps the two versions between conflict markers, and nothing is committed.
        subprocess.run(("git", "-c", "user.name=Vizier Card Agent", "-c", "user.email=card-agent@vizier.invalid",
                        "merge", "--squash", "--no-commit", candidate["commit"]), cwd=paths["worktree"],
                       stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        conflicts = git(paths["worktree"], *("diff", "--name-only", "--diff-filter=U")).splitlines()
        # Leave everything as uncommitted work, exactly as an unmoved candidate is left.
        subprocess.run(("git", "reset", "--quiet"), cwd=paths["worktree"], check=True)
        if not git(paths["worktree"], *("status", "--porcelain")).strip():
            raise ValueError("seed candidate could not be carried onto the review base")
        import card_agent_seed_merge as seed_merge
        settled = seed_merge.resolve(paths["worktree"], ROOT, candidate["base_commit"], candidate["commit"], conflicts)
        conflicts = settled["left"]
    else:
        subprocess.run(("git", "apply", "--whitespace=nowarn", "-"), cwd=paths["worktree"],
                       input=patch, check=True)
    with paths["prompt"].open("a", encoding="utf-8") as prompt:
        prompt.write(
            "\nThe executor applied the editor's candidate to this worktree as uncommitted "
            "changes; its new files are untracked.\n"
        )
        if undeclared:
            prompt.write("`check` and `audit` will refuse this candidate as seeded, and a completed result with "
                         "it: " + undeclared + "\n")
        if moved:
            prompt.write(
                f"Main has moved since the editor worked: the candidate was built on {candidate['base_commit'][:12]} "
                f"and this worktree is {job['base_commit'][:12]}. It was carried across by a three-way merge. "
                "Finish on THIS base: where main now has an owner for something the packet added, use main's "
                "and delete the packet's copy.\n"
                + (seed_merge.describe(settled) if any(settled.values())
                   else "It merged without textual conflicts; it may still not compile or pass on this base.\n")
                + ("" if conflicts else "No conflict markers are left; it may still not compile or pass on this base.\n"
                   if any(settled.values()) else "")
            )
    return bool(conflicts)


# The attempt stage a foundation packet's no-model review runs in; the dashboard
# reads it (card_agent_dashboard_staging.NATIVE_REVIEW_ROLES).
NO_MODEL_REVIEW_STAGE = "native-foundation-review"
NO_MODEL_REVIEW_CHECKS = ("check", "gates", "audit")


def certify_seeded(paths: dict[str, Path], job: dict, source: Path, keep_worktree: bool) -> dict:
    """Run a packet review's deterministic sequence on its seeded candidate, with no model turn.

    A foundation-role packet goes from its editor to the integrator without a
    model review (`card_agent_foundation_review`). Everything that review stage
    checks without a model still runs, here: the seed's scope, grant and diff
    checks, then `check`, `gates` and the authority audit on the exact tree,
    which must still be the candidate's own. Any failure fails the review; with
    no model there is nothing to repair it, and no candidate is repackaged.
    """
    seed_candidate(paths, job, source, certify=True)
    require_executor_tools(job)
    environment = agent_environment(paths, job)
    model_group_proof.no_model(model_group_proof.prepare(paths, job))
    write_state(paths, NO_MODEL_REVIEW_STAGE, {"reviewed_without_model": True})
    for command in NO_MODEL_REVIEW_CHECKS:
        run_tools(paths, environment, command)
    persist_tool_state(paths)
    git(paths["worktree"], *("add", "--all"))
    tree = git(paths["worktree"], "write-tree").strip()
    if tree != json.loads(source.read_text(encoding="utf-8"))["tree"]:
        raise ValueError("the certified worktree is not the seeded candidate's tree")
    # `check` and `audit` applied the serialized-boundary rule (card_agent_contract.require_declared_boundaries);
    # the review record says so, and the handoff repeats that rule only under a review that saw it.
    write_state(paths, "certified", {"reviewed_without_model": True, "certified_tree": tree,
                                     "checks": list(NO_MODEL_REVIEW_CHECKS), contract.BOUNDARY_CHECK: True})
    if not keep_worktree:
        remove_worktree(paths["worktree"])
    return {"status": "certified", "job_id": job["job_id"], "tree": tree,
            "checks": list(NO_MODEL_REVIEW_CHECKS)}


def append_guidance(prompt: Path, source: Path) -> None:
    if source.is_symlink() or not source.is_file() or source.stat().st_size > 4096:
        raise ValueError("operator retry guidance requires a bounded regular file")
    guidance = source.read_text(encoding="utf-8")
    if not guidance.strip():
        raise ValueError("operator retry guidance is empty")
    with prompt.open("a", encoding="utf-8") as stream:
        stream.write("\nRetained operator retry guidance follows. It does not expand the exact "
                     "assignment, grant, model budget or acceptance requirements.\n" + guidance + "\n")


def run_prepared_attempt(
    paths: dict[str, Path],
    job: dict,
    agent: Path,
    *,
    stream_log: bool,
    keep_worktree: bool,
    parent_attempt: str | None = None,
    report_gates: bool = False,
) -> dict:
    environment = agent_environment(paths, job, parent_attempt)
    if parent_attempt is not None and job["job_kind"] != "investigation":
        certified = certify_retained(paths, job, environment, keep_worktree)
        if certified is not None:
            model_group_proof.no_model(model_group_proof.prepare(paths, job))
            return certified
    if report_gates:
        report_seeded_gates(paths, environment)
    proof_path = model_group_proof.prepare(paths, job)
    write_state(paths, "editing")
    started = time.monotonic()
    launched_at = time.time()
    last_usage_update = started
    timeout_seconds = execution_timeout(job)
    command = (str(agent), str(paths["job"]), str(paths["result"]))
    timed_out = threading.Event()
    with paths["log"].open("w", encoding="utf-8") as log:
        process = subprocess.Popen(
            command,
            cwd=paths["analysis"] if job["job_kind"] == "investigation" else paths["worktree"],
            env=environment,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            text=True,
            bufsize=1,
            start_new_session=True,
        )
        deadline = Deadline(process, timed_out, timeout_seconds, paths, job)
        deadline.start()
        # A wrapper that rejects the run explains itself on the last lines it
        # writes, and those lines are the whole diagnosis: "completed card
        # result left goal active" cost two operator turns to find in a 53 MB
        # log, because the park recorded only an exit code.
        failure_tail: collections.deque[str] = collections.deque(maxlen=8)
        assert process.stdout is not None
        previous_signal = None
        proof_invocation = None
        if threading.current_thread() is threading.main_thread():
            previous_signal = signal.getsignal(signal.SIGTERM)

            def interrupted(_signum, _frame):
                stop_group(process, grace_seconds=0)
                raise RuntimeError("operational:interrupted: card executor stopped")

            signal.signal(signal.SIGTERM, interrupted)
        try:
            proof_invocation = model_group_proof.started(proof_path, process.pid)
            for line in process.stdout:
                if stream_log:
                    sys.stdout.write(line)
                    sys.stdout.flush()
                if line.strip():
                    failure_tail.append(line.strip()[:400])
                log.write(line)
                log.flush()
                if time.monotonic() - last_usage_update >= 15:
                    write_state(paths, "editing")
                    last_usage_update = time.monotonic()
            return_code = process.wait()
        finally:
            deadline.cancel()
            if process.poll() is None:
                stop_group(process)
            process.stdout.close()
            if previous_signal is not None:
                signal.signal(signal.SIGTERM, previous_signal)
            model_group_proof.finished(proof_path, proof_invocation)
    persist_tool_state(paths)
    write_state(paths, "editing", {"wall_seconds": time.monotonic() - started})
    if timed_out.is_set():
        write_state(paths, "agent-timeout", {"timeout_seconds": timeout_seconds})
        raise subprocess.TimeoutExpired(command, timeout_seconds)
    if return_code != 0:
        # A provider usage limit ends the agent wherever it is. The retained draft is worth as much as any
        # other, but the failure reads as an ordinary non-zero exit, so nothing downstream could tell the two
        # apart and three reviews sat waiting for an operator on 2026-09-21. Say so on the attempt.
        limit = backend.codex_capacity("\n".join(failure_tail)[-4000:])
        if backend.codex_login_replaced(limit, launched_at):
            limit = {**limit, "login_replaced_after_start": True}
        write_state(paths, "agent-failed", {"exit_code": return_code, "output_tail": list(failure_tail),
                                            **({"provider_limit": limit} if limit else {})})
        record_codex_capacity(job, failure_tail, launched_at)
        if return_code == OPERATIONAL_EXIT:
            raise OperationalFailure("sandbox", command, "sandbox preflight failed; inspect agent.log")
        raise subprocess.CalledProcessError(return_code, command)
    result = validate_result_handoff(paths, job, environment)
    if job["job_kind"] == "investigation":
        require_clean(paths["worktree"])
        run_tools(paths, environment, "audit")
        stage = "investigated" if result["decision"] == "completed" else result["decision"]
        write_state(
            paths,
            stage,
            {
                "result": result,
                "shared_source_worktree": str(paths["worktree"]),
            },
        )
        return {"status": stage, "job_id": job["job_id"], "result": result}
    if result["decision"] != "completed":
        retain_draft(paths, job)
        normalize_terminal_index(paths["worktree"], job)
        write_state(
            paths,
            result["decision"],
            {"result": result, "worktree_retained": keep_worktree},
        )
        if not keep_worktree:
            remove_worktree(paths["worktree"])
        return {"status": result["decision"], "job_id": job["job_id"], "result": result}
    return package_completed(paths, job, environment, result, keep_worktree)


def package_completed(
    paths: dict[str, Path], job: dict, environment: dict[str, str], result: dict,
    keep_worktree: bool, extra: dict | None = None, *, executor_checked: bool = False,
) -> dict:
    # The helper records check and gates only for an editor (EXECUTOR=0). A
    # no-model packet's executor ran both itself on this final tree, and either
    # failure raised before packaging, so it has no editor record to show.
    if not executor_checked:
        require_exit_criteria(paths, job, result)
    # Packaging grants no test credit. The independent validator reconstructs
    # this exact bundle and runs all required checks with its own trusted tools.
    write_state(paths, "verifying", {"result": result, "verification": "unverified"})
    run_tools(paths, environment, "audit")
    candidate = commit_candidate(paths, job, result)
    paths["candidate"].write_text(store.pretty_json(candidate), encoding="utf-8")
    # The audit above applied the serialized-boundary rule to this exact tree; a packet review's record carries
    # this attestation, and the handoff repeats the rule only under a review that saw it.
    write_state(
        paths,
        "candidate",
        {"result": result, "candidate": candidate, "worktree_retained": keep_worktree,
         contract.BOUNDARY_CHECK: True, **(extra or {})},
    )
    if not keep_worktree:
        remove_worktree(paths["worktree"])
    return {"status": "candidate", "job_id": job["job_id"], "result": result, "candidate": candidate}


# Stages a parent attempt can end in with a finished result that no later stage
# has judged. A parent that reached `candidate` was retried because something
# downstream asked for different work, so its result is never reused.
UNJUDGED_STAGES = {"editing", "agent-failed", "correcting-result", "exit-criteria-unmet", "verifying"}


def retained_completed_result(paths: dict[str, Path], job: dict) -> dict | None:
    """The parent's own completed result, when it is whole and nothing has judged it."""
    try:
        notes = json.loads(paths["continuation_notes"].read_text(encoding="utf-8"))["notes"]
        state_note, result_note = notes.get("state"), notes.get("result")
        if not state_note or not result_note or state_note["truncated"] or result_note["truncated"]:
            return None
        if json.loads(state_note["text"]).get("stage") not in UNJUDGED_STAGES:
            return None
        result = contract.parse_result(contract.clip_narrative(json.loads(result_note["text"]), job)[0], job)
    except (OSError, ValueError, KeyError, TypeError):
        return None
    return result if result["decision"] == "completed" else None


SEEDED_GATES_TIMEOUT = 1800
SEEDED_GATES_SHOWN = 6000


def report_seeded_gates(paths: dict[str, Path], environment: dict[str, str]) -> None:
    """Run `gates` on the seeded candidate and hand the reviewer what it found.

    Every review's first question is what the deterministic gates say about the
    candidate, and on Sol each run costs the model a dozen polling calls at its
    full context (review abbfde93 spent 208 calls waiting on gates). The runner
    asks first, for machine time only. A pass stays current in the tool state
    for as long as the reviewer leaves the tree alone. This never fails the
    attempt: a fault here only means the reviewer runs gates itself, as before.

    It runs on a tree the seed merge left conflicted too, which is where it is
    worth most: the compiler names every marker and the reviewer starts from
    that list. It was withheld from exactly those trees until 2026-09-21, and
    from every continuation, so 17 of 30 reviews began without it, including
    all 13 of the slowest.
    """
    write_state(paths, "seeded-gates")
    try:
        done = subprocess.run(
            ("python3", str(ROOT / "scripts" / "card-agent-tools.py"), "gates"), cwd=paths["worktree"],
            env={**environment, "VIZIER_CARD_AGENT_EXECUTOR": "1"}, text=True, errors="replace",
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=SEEDED_GATES_TIMEOUT)
    except (subprocess.SubprocessError, OSError):
        return
    persist_tool_state(paths)
    shown = done.stdout[-SEEDED_GATES_SHOWN:]
    with paths["prompt"].open("a", encoding="utf-8") as prompt:
        prompt.write(
            "\nBefore starting you, the runner ran `gates` on the candidate exactly as seeded. It "
            + ("passed; that pass holds until you edit the tree.\n" if done.returncode == 0 else
               "failed. Start from these findings rather than running it again first"
               + (" (the end of its output)" if len(done.stdout) > len(shown) else "") + ":\n" + shown.rstrip() + "\n"))


def record_codex_capacity(job: dict, tail, launched_at: float | None = None) -> None:
    """Hold the Codex channel when the provider, not the work, ended this agent.

    The Claude wrapper records its own holds; a Codex agent's came from nowhere,
    so every worker slot kept launching into a model that was at capacity.
    The staging dispatcher already waits on a held channel. A login refused only
    because the shared login was replaced after this session started holds
    nothing (`backend.codex_login_replaced`); the attempt still records it.
    """
    import card_agent_profiles as profiles
    runtime = job.get("runtime") or {}
    if profiles.uses_claude_harness(runtime.get("backend", "codex")):
        return
    limit = backend.codex_capacity("\n".join(tail)[-4000:])
    if launched_at is not None and backend.codex_login_replaced(limit, launched_at):
        return
    if limit:
        backend.record_capacity_hold(limit, profiles.credential_channel(runtime.get("backend", "codex")) or "openai")


def certify_retained(
    paths: dict[str, Path], job: dict, environment: dict[str, str], keep_worktree: bool
) -> dict | None:
    """Package a restored draft its author had finished, without another model turn.

    An attempt that returned a completed result and then lost it to a terminal
    step (an audit fence, a tool-state defect, a wrapper exit, an interruption)
    left a finished tree behind. Continuing it used to start a new model session
    whose whole job was to rerun the exit sequence: ten reviews of 2026-09-16
    to 09-18 each paid 9 to 40 dollars for that. The runner now runs the same
    sequence itself. The draft earns no credit from its parent: check and gates
    run here, on this tree, under this attempt's tool state, and the ordinary
    packaging path applies the same exit criteria and audit as for a model.
    Any failure declines, tells the model which step failed, and starts it.
    """
    result = retained_completed_result(paths, job)
    if result is None:
        return None
    write_state(paths, "certifying-retained", {"result": result})
    try:
        for command in ("check", "gates"):
            run_tools(paths, environment, command)
        persist_tool_state(paths)
        paths["result"].write_text(json.dumps(result, indent=2), encoding="utf-8")
        return package_completed(paths, job, environment, result, keep_worktree,
                                 {"certified_without_model": True})
    except (subprocess.SubprocessError, ValueError, OSError) as error:
        persist_tool_state(paths)
        paths["result"].unlink(missing_ok=True)
        unmet = check_status.exit_criteria(paths["worktree"], job, path=paths["runtime_tool_state"])
        reason = "; ".join(unmet) or f"{type(error).__name__}: {error}"
        write_state(paths, "prepared", {"certification_declined": reason[:2000]})
        with paths["prompt"].open("a", encoding="utf-8") as prompt:
            prompt.write(
                "\nThe previous attempt returned a completed result for these restored edits. "
                "The runner re-ran the exit sequence on them before starting you, and it did not "
                "pass:\n" + reason[:2000] + "\nStart from that failure.\n"
            )
        return None


def require_exit_criteria(paths: dict[str, Path], job: dict, result: dict) -> None:
    """Refuse a completed result unless the editor's own run met its exit criteria.

    The scoped check and the exit gates must both have passed for this exact
    final tree. The editor's result-check applies the same rule, so an editor
    that followed its tools never reaches this refusal; one that skipped them
    keeps its retained draft for a continuation instead of a candidate.
    """
    unmet = check_status.exit_criteria(paths["worktree"], job, path=paths["runtime_tool_state"])
    if unmet:
        write_state(paths, "exit-criteria-unmet", {"result": result, "exit_criteria": unmet})
        raise ValueError("completed result refused; the editor's exit criteria are unmet: " + "; ".join(unmet))


def cleanup_failed_worktree(paths: dict[str, Path], job: dict, keep_worktree: bool) -> None:
    if job["job_kind"] != "investigation" and paths["worktree"].exists():
        retain_draft(paths, job)
    if job["job_kind"] != "investigation" and not keep_worktree:
        remove_worktree(paths["worktree"])


def retain_draft(paths: dict[str, Path], job: dict) -> None:
    """Best-effort retention must not replace a terminal result or cleanup error."""
    try:
        persist_tool_state(paths)
        checkpoint = draft.retain(paths, job)
        if checkpoint:
            previous = json.loads(paths["state"].read_text())
            write_state(paths, previous["stage"], {"draft_checkpoint": checkpoint})
    except (OSError, ValueError, KeyError, subprocess.SubprocessError) as error:
        print(f"unverified draft not retained: {error}", file=sys.stderr)


def require_executor_tools(job: dict) -> None:
    if job["job_kind"] == "investigation":
        return
    cargo = shutil.which("cargo")
    if cargo is None:
        raise ValueError("card editor host requires cargo on PATH")
    subprocess.run(
        (cargo, "--version"),
        check=True,
        stdout=subprocess.DEVNULL,
        stderr=subprocess.DEVNULL,
    )


NARRATIVE_LIMITS = contract.NARRATIVE_LIMITS["implementation"]
TRUNCATION = contract.NARRATIVE_TRUNCATION


def bound_narrative(value: object, paths: dict[str, Path], job: dict) -> object:
    """Clip only the free-text fields, never a field that carries obligations.

    The unclipped result is retained beside the attempt. The clipped result
    replaces result.json, because a coordinator parses that file again on
    receipt and would reject the original.
    """
    clipped_value, clipped = contract.clip_narrative(value, job)
    if clipped:
        (paths["result"].parent / "result-unclipped.json").write_text(
            json.dumps(value, indent=2), encoding="utf-8"
        )
        paths["result"].write_text(json.dumps(clipped_value, indent=2), encoding="utf-8")
        print(json.dumps({"event": "result-narrative-clipped", "fields": clipped}),
              file=sys.stderr, flush=True)
    return clipped_value


def validate_result_handoff(
    paths: dict[str, Path], job: dict, environment: dict[str, str]
) -> dict:
    """Validate once, then allow one bounded same-thread contract correction."""
    first_error: Exception | None = None
    for correction in range(2):
        try:
            result = contract.parse_result(
                bound_narrative(json.loads(paths["result"].read_text(encoding="utf-8")), paths, job),
                job,
            )
            if job["job_kind"] == "investigation" and result["decision"] == "completed":
                materialize_investigation(paths)
            return result
        except (OSError, ValueError, json.JSONDecodeError) as error:
            if correction or not paths["thread"].is_file():
                if first_error is None:
                    raise
                raise ValueError(
                    f"result correction failed after {first_error}: {error}"
                ) from error
            first_error = error
            correct_result(paths, job, environment, str(error))
    raise AssertionError("unreachable result correction state")


def materialize_investigation(paths: dict[str, Path]) -> None:
    paths["draft"].unlink(missing_ok=True)
    process = subprocess.run(
        (
            sys.executable,
            str(ROOT / "scripts" / "card-agent-coordinator.py"),
            "draft",
            str(paths["job"]),
            str(paths["result"]),
            "--output",
            str(paths["draft"]),
        ),
        cwd=ROOT,
        text=True,
        stdout=subprocess.PIPE,
        stderr=subprocess.STDOUT,
    )
    if process.returncode != 0:
        detail = process.stdout.strip() or f"coordinator exited {process.returncode}"
        raise ValueError(f"implementation handoff cannot be materialized: {detail}")


def correct_result(
    paths: dict[str, Path], job: dict, environment: dict[str, str], error: str
) -> None:
    require_sandbox(paths["worktree"], "read-only", backend=backend.backend_of(job))
    thread = json.loads(paths["thread"].read_text(encoding="utf-8"))["thread_id"]
    prompt = result_correction_prompt(job, error)
    paths["correction_prompt"].write_text(prompt + "\n", encoding="utf-8")
    write_state(paths, "correcting-result", {"validation_error": error})
    command = backend.correction_command(job, paths, thread, environment_config())
    try:
        process = subprocess.run(
            command,
            cwd=paths["analysis"] if job["job_kind"] == "investigation" else paths["worktree"],
            env=environment,
            input=prompt,
            text=True,
            stdout=subprocess.PIPE,
            stderr=subprocess.STDOUT,
            timeout=RESULT_CORRECTION_TIMEOUT,
        )
    except subprocess.TimeoutExpired as timeout:
        output = timeout.stdout or ""
        if isinstance(output, bytes):
            output = output.decode("utf-8", errors="replace")
        paths["correction_log"].write_text(output, encoding="utf-8")
        raise
    paths["correction_log"].write_text(process.stdout, encoding="utf-8")
    if process.returncode != 0:
        raise subprocess.CalledProcessError(process.returncode, command, process.stdout)


def result_correction_prompt(job: dict, error: str) -> str:
    if job["job_kind"] == "investigation":
        return (
            "Your read-only investigation is complete, but deterministic validation "
            f"rejected the terminal JSON:\n{error}\n\n"
            "Return the corrected full JSON object only. Preserve the semantic analysis "
            "unless the error identifies a direct contradiction. Follow the exact result "
            "shape in the job. Every list entry must be a unique string; remaining_clauses "
            "must contain strings, never objects; identifiers allow lowercase letters, "
            "digits, dots, and hyphens only. Route A proposed_changed_paths may contain "
            "only concrete files below crates/vizier-content-magic-compiler/src and must not "
            "contain foundation, content, artifact, runtime, policy, or generated set "
            "paths. For owner::tests::name evidence, use the active owner.rs path; never "
            "substitute a guessed owner_tests.rs file. If a multi-card handoff needs "
            "unrelated owners, return needs_review with whole-card string partitions. "
            "foundation_cases contains only IDs like foundation.effects.case-slug, "
            "never paths, and the final ID segment matches the case filename. "
            "Do not call tools or repeat the investigation."
        )
    cases = sorted(job["evidence"]["set_cases"] + job["evidence"]["foundation_cases"])
    tests = sorted(
        job["evidence"]["compiler_tests"]
        + job["evidence"]["roundtrip_tests"]
        + job["evidence"]["runtime_tests"]
    )
    semantics = sorted(job["claims"]["semantic"])
    serialization = sorted(job["claims"]["serialized_boundaries"])
    keys = sorted(contract.IMPLEMENTATION_RESULT_KEYS)
    return (
        "Your card implementation turn is complete, but deterministic validation "
        f"rejected the terminal JSON:\n{error}\n\n"
        "Return the corrected full JSON object only. Do not call tools, change the "
        "patch, or repeat implementation. Preserve your prior terminal decision and "
        "semantic explanation. The object must contain exactly these keys and no "
        f"others:\n{json.dumps(keys)}\n\n"
        "If decision is completed, copy these exact contract-owned arrays:\n"
        f"case_ids = {json.dumps(cases)}\n"
        f"test_filters = {json.dumps(tests)}\n"
        f"changed_semantics = {json.dumps(semantics)}\n"
        f"changed_serialization = {json.dumps(serialization)}\n"
        "remaining_clauses = []\n"
        "and retain a nonempty imperative commit_message. If decision is "
        "needs_foundation, needs_review, or refused, case_ids, test_filters, "
        "changed_semantics, and changed_serialization must all be []; "
        "commit_message must be an empty string. Always include remaining_clauses, "
        "even when it is an empty array.\n"
        # The one correction has to know every bound it must satisfy.
        "summary and reason are at most 2048 characters each; commit_message is at "
        "most 72 characters on one line; each remaining_clauses entry is at most 500 "
        "characters and they are unique."
    )


def validate_set_suite(set_code: str, base: str) -> None:
    corpus = tomllib.loads(git(ROOT, *("show", f"{base}:compliance/corpus.conf")))
    suite = f"suites/sets/{set_code}.conf"
    if suite in corpus.get("suites", []):
        git(ROOT, *("cat-file", "-e", f"{base}:compliance/{suite}"))
        return
    # The derived compliance corpus (scripts/prepare-compliance-corpus.py)
    # loads a suite for every imported set, so an imported collection is a
    # registered set even when no suite is committed for it.
    try:
        git(ROOT, *("cat-file", "-e", f"{base}:fixtures/card-support/{set_code}/collection.json"))
    except (OSError, ValueError, subprocess.CalledProcessError) as error:
        raise ValueError(f"set {set_code} has no loaded compliance suite at {base[:12]}") from error


def verify_card_sources(job: dict, base: str, cache: Path) -> None:
    """Check each card against the pinned printings and catalog of its own set."""
    for code, cards in contract.cards_by_set(job).items():
        path = f"fixtures/cards/sets/{code}/candidates.jsonl"
        rows = [json.loads(line) for line in git(ROOT, *("show", f"{base}:{path}")).splitlines()]
        by_id = load_set_sources(code, cache)
        for row in rows:
            by_id.setdefault(row["oracle_id"], {})[row["collector_number"]] = row
        for card in cards:
            printings = by_id.get(card["oracle_id"])
            if not printings:
                raise ValueError(f"missing pinned Oracle identity in {code}: {card['name']}")
            expected = card["source"]
            actual = printings.get(expected["collector_number"])
            if actual is None:
                actual = next(iter(printings.values()))
            for key in contract.SOURCE_KEYS:
                if key == "set":
                    actual_value = code
                elif key == "oracle_text":
                    actual_value = coordinator.printed(actual, key) or ""
                else:
                    # The pinned source reads each value as the planner does (`coordinator.card_packet`):
                    # a double-faced printing carries its mana cost and rules text on its faces. Comparing the
                    # printing's own empty field refused every uncompiled transform card before any work
                    # (corpus-fnd-ab03d6f8, layout-transform, 2026-09-26).
                    actual_value = coordinator.printed(actual, key)
                if actual_value != expected[key]:
                    raise ValueError(f"pinned source changed for {card['name']}: {key}")


def load_set_sources(set_code: str, cache: Path) -> dict[str, dict[str, dict]]:
    source = ROOT / "research" / "snapshots" / "default-cards.jsonl.gz"
    stat = source.stat()
    cache_key = hashlib.sha256(
        (
            "printing-index-v3\0"
            f"{source.resolve()}\0{stat.st_size}\0{stat.st_mtime_ns}\0{set_code}"
        ).encode()
    ).hexdigest()
    directory = cache / "source-index"
    directory.mkdir(parents=True, exist_ok=True)
    path = directory / f"{cache_key}.json"
    with flock(directory / f"{cache_key}.lock"):
        if not path.is_file():
            selected: dict[str, dict[str, dict]] = {}
            with gzip.open(source, "rt", encoding="utf-8") as stream:
                for line in stream:
                    value = json.loads(line)
                    if value.get("set", "").upper() == set_code and value.get("lang") == "en":
                        # A reversible card carries its Oracle ID on its faces.
                        identity = card_corpus.printing_identity(value)
                        if identity is None:
                            continue
                        selected.setdefault(identity[0], {})[
                            value["collector_number"]
                        ] = {**value, "oracle_id": identity[0], "name": identity[1]}
            temporary = path.with_suffix(".tmp")
            temporary.write_text(store.pretty_json(selected), encoding="utf-8")
            temporary.replace(path)
        cached = json.loads(path.read_text(encoding="utf-8"))
    if not isinstance(cached, dict):
        raise ValueError("card source cache is invalid")
    return cached


def run_tools(paths: dict[str, Path], environment: dict[str, str], command: str) -> None:
    bounded_run(
        ("python3", str(ROOT / "scripts" / "card-agent-tools.py"), command),
        cwd=paths["worktree"],
        env={**environment, "VIZIER_CARD_AGENT_EXECUTOR": "1"},
        check=True,
        timeout=7200,
    )


def commit_candidate(paths: dict[str, Path], job: dict, result: dict) -> dict:
    worktree = paths["worktree"]
    if git(worktree, *("rev-parse", "HEAD")).strip() != job["base_commit"]:
        raise ValueError("agent changed Git history instead of returning a worktree diff")
    git(worktree, *("add", "--all"))
    git(worktree, *(
            "-c",
            "user.name=Vizier Card Agent",
            "-c",
            "user.email=card-agent@vizier.invalid",
            "commit",
            "-m",
            result["commit_message"],
        ))
    commit = git(worktree, *("rev-parse", "HEAD")).strip()
    tree = git(worktree, *("rev-parse", "HEAD^{tree}")).strip()
    git(worktree, *("bundle", "create", str(paths["bundle"]), "HEAD", f"^{job['base_commit']}"))
    return {
        "contract": "card-edit-candidate-v1",
        "schema_version": 1,
        "job_id": job["job_id"],
        "base_commit": job["base_commit"],
        "commit": commit,
        "tree": tree,
        "bundle": str(paths["bundle"]),
        "bundle_sha256": store.sha256(paths["bundle"]),
        "changed_paths": changed_paths(worktree, job["base_commit"]),
        "claims": job["claims"],
        "verification": "unverified",
        "executor_provenance": job["executor_provenance"],
        "execution": job.get("execution"),
    }


def agent_environment(paths: dict[str, Path], job: dict, parent_attempt: str | None = None) -> dict[str, str]:
    environment = build_environment()
    environment.pop(model_group_proof.ENV, None)
    kind = job["job_kind"]
    environment.update(
        {
            "VIZIER_CARD_AGENT_JOB": str(paths["job"]),
            "VIZIER_CARD_AGENT_PROMPT_PATH": str(paths["prompt"]),
            "VIZIER_CARD_AGENT_THREAD_PATH": str(paths["thread"]),
            "VIZIER_CARD_AGENT_GOAL_STATUS_PATH": str(paths["goal"]),
            "VIZIER_CARD_AGENT_GOAL_FILE": str(
                ROOT / "scripts" / "card-agent-opus-packet-review-goal-v1.txt"
                if job.get("execution_profile") == "opus-packet-review"
                else GOALS[provenance.prompt_kind(job)]
            ),
            "VIZIER_CARD_AGENT_TOOL_STATE": str(paths["runtime_tool_state"]),
            "VIZIER_CARD_AGENT_MODEL": job["model"],
            "VIZIER_CARD_AGENT_REASONING_EFFORT": job["reasoning_effort"],
            "VIZIER_CARD_AGENT_SANDBOX": agent_sandbox(kind),
            "VIZIER_CARD_AGENT_EXECUTOR": "0",
            # The worktree's own target: writable in the sandbox and shared with
            # the helper's check, gates and test builds.
            "CARGO_TARGET_DIR": str(paths["worktree"] / "target"),
        }
    )
    environment.pop("VIZIER_CARD_AGENT_PARENT_ATTEMPT", None)
    if parent_attempt:
        # A draft continuation may fork the parent attempt's model session.
        environment["VIZIER_CARD_AGENT_PARENT_ATTEMPT"] = parent_attempt
    return environment


def agent_sandbox(kind: str) -> str:
    default = "read-only" if kind == "investigation" else "workspace-write"
    override = os.environ.get("VIZIER_CARD_AGENT_SANDBOX_OVERRIDE")
    if override is None or kind == "investigation":
        return default
    if override not in {"workspace-write", "danger-full-access"}:
        raise ValueError("invalid card-agent sandbox override")
    if override == "danger-full-access" and os.environ.get(
        "VIZIER_CARD_AGENT_UNSANDBOXED_ACK"
    ) != "1":
        raise ValueError("danger-full-access requires VIZIER_CARD_AGENT_UNSANDBOXED_ACK=1")
    return override


def link_snapshots(worktree: Path) -> None:
    materialize_snapshots(ROOT, worktree, "card worker")


def prepare_readonly_base(cache: Path, base: str) -> Path:
    directory = cache / base
    directory.mkdir(parents=True, exist_ok=True)
    worktree = directory / "worktree"
    with flock(directory / "prepare.lock"):
        if not worktree.exists():
            git(ROOT, *("worktree", "add", "--detach", str(worktree), base))
        if git(worktree, *("rev-parse", "HEAD")) != base:
            raise ValueError("shared investigation base is on the wrong commit")
        require_clean(worktree)
        link_snapshots(worktree)
    return worktree


def attempt_paths(state_root: Path, job_id: str) -> dict[str, Path]:
    directory = state_root / "jobs" / job_id
    runtime_key = hashlib.sha256(str(directory).encode()).hexdigest()[:20]
    return {
        "directory": directory,
        "worktree": directory / "worktree",
        "analysis": directory / "analysis",
        "dossier": directory / "dossier.txt",
        "job": directory / "job.json",
        "prompt": directory / "prompt.txt",
        "result": directory / "result.json",
        "draft": directory / "draft-job.json",
        "thread": directory / "thread.json",
        "goal": directory / "goal.json",
        "log": directory / "agent.log",
        "correction_prompt": directory / "result-correction.txt",
        "correction_log": directory / "result-correction.log",
        "state": directory / "state.json",
        "tool_state": directory / "tool-state.json",
        "checkpoint": directory / "draft-checkpoint.json",
        "continuation": directory / "draft-continuation.json",
        "continuation_notes": directory / "draft-notes.json",
        "runtime_tool_state": Path("/tmp") / f"vizier-card-agent-{runtime_key}.json",
        "candidate": directory / "candidate.json",
        "bundle": directory / "candidate.bundle",
    }


def show_attempt(job_id: str, state_root: Path, database: Path | None = None) -> None:
    if database is not None:
        print(store.pretty_json(store.attempt_state(database, job_id)), end="")
        return
    path = attempt_paths(state_root, job_id)["state"]
    if not path.is_file():
        raise ValueError(f"unknown attempt: {job_id}")
    print(path.read_text(encoding="utf-8"), end="")


def write_state(paths: dict[str, Path], stage: str, fields: dict | None = None) -> None:
    from card_agent_usage import collect
    previous = json.loads(paths["state"].read_text()) if paths["state"].exists() else {}
    job = json.loads(paths["job"].read_text()) if paths["job"].exists() else {}
    state = {**previous, "schema_version": 1, "stage": stage,
             **job.get("runtime", {}), **(fields or {})}
    usage = collect(paths["directory"])
    if usage:
        state["usage"] = usage
    database = os.environ.get("VIZIER_CARD_AGENT_DATABASE")
    attempt_id = os.environ.get("VIZIER_CARD_AGENT_ATTEMPT_ID")
    if (database is None) != (attempt_id is None):
        raise ValueError("attempt database and identifier must be supplied together")
    if database is not None and attempt_id is not None:
        store.update_attempt(Path(database), attempt_id, stage, state)
    paths["state"].write_text(store.pretty_json(state), encoding="utf-8")


def persist_tool_state(paths: dict[str, Path]) -> None:
    if paths["runtime_tool_state"].is_file():
        paths["tool_state"].write_text(
            paths["runtime_tool_state"].read_text(encoding="utf-8"), encoding="utf-8"
        )


def require_clean(worktree: Path) -> None:
    status = git(worktree, *("status", "--short"))
    if status:
        raise ValueError(f"terminal non-patch result left worktree changes: {status[:2000]}")


def normalize_terminal_index(worktree: Path, job: dict) -> None:
    # The sandbox helper restores file contents without writing the shared Git
    # index. A model checkpoint can leave staged edits with inverse worktree
    # changes. Only the trusted executor may discard that index-only residue.
    base = job["base_commit"]
    if git(worktree, *("rev-parse", "HEAD")) != base or changed_paths(worktree, base):
        require_clean(worktree)
        raise ValueError("terminal non-patch result changed its base")
    staged = git(worktree, *("diff", "--cached", "--name-only", base)).splitlines()
    if staged:
        if not all(contract.grant_allows({"exact": job["allowed_paths"], "roots": job.get("allowed_roots", [])}, path)
                   for path in staged):
            raise ValueError("terminal index residue exceeds the exact grant")
        git(worktree, *("restore", "--source", base, "--staged", "--", *staged))
    require_clean(worktree)


def remove_worktree(worktree: Path) -> None:
    if worktree.exists():
        git(ROOT, *("worktree", "remove", "--force", str(worktree)))


def changed_paths(worktree: Path, base: str) -> list[str]:
    """Every path the diff touches, a move's source as well as its destination.

    Rename detection names only a move's destination. The changeling foundation
    corpus-fnd-60c183c7 moved compiler_creature_subtypes.txt into vizier-content-magic,
    so the grant never saw the deleted source and the native review, which lists
    both, refused the receipt as misreporting its changed paths.
    """
    tracked = git(worktree, *("diff", "--no-renames", "--name-only", "--diff-filter=ACMD", base))
    untracked = git(worktree, *("ls-files", "--others", "--exclude-standard"))
    return sorted(set(filter(None, (*tracked.splitlines(), *untracked.splitlines()))))


def terminate_process_group(process: subprocess.Popen[str], timed_out: threading.Event) -> None:
    if process.poll() is None:
        timed_out.set()
        stop_group(process)


class Deadline:
    """The attempt ceiling, with one extension for the run that would end it.

    ice-cap-69d62d6d passed its check at 11:56:15 and was killed fifteen minutes
    into the gates run that certifies it, with two of sixteen gate runs still
    unspent: the ceiling threw away finished work the budget would have paid
    for. All three of its attempts died at exactly 7200s, and the third died
    inside that certifying run.

    The extension is granted at most once, and only while check has passed for
    the current tree and that gates run is already in flight, so the only thing
    it can buy is the run that ends the attempt. A stale check does not qualify,
    because `status` reports a pass as stale once anything is edited after it.
    After the extension the ceiling lands regardless.
    """

    def __init__(self, process, timed_out, seconds, paths, job, grace=None):
        self.process = process
        self.timed_out = timed_out
        self.seconds = seconds
        self.paths = paths
        self.job = job
        self.grace = CLOSING_GATES_GRACE if grace is None else grace
        self.extended = False
        self.timer = None

    def start(self):
        self._schedule(self.seconds)

    def cancel(self):
        if self.timer is not None:
            self.timer.cancel()

    def _schedule(self, delay):
        self.timer = threading.Timer(delay, self._fire)
        self.timer.daemon = True
        self.timer.start()

    def _fire(self):
        if self.process.poll() is not None:
            return
        if not self.extended and self.certifying_gates_run():
            self.extended = True
            print(f"agent ceiling reached while gates certifies a passed check; "
                  f"granting {int(self.grace) // 60} more minutes, once",
                  file=sys.stderr, flush=True)
            self._schedule(self.grace)
            return
        terminate_process_group(self.process, self.timed_out)

    def certifying_gates_run(self):
        try:
            path = self.paths["runtime_tool_state"]
            root = self.paths["worktree"]
            if check_status.status(root, self.job, "check", path=path)["status"] != "passed":
                return False
            return check_status.status(root, self.job, "gates", path=path)["status"] == "running"
        except (OSError, ValueError, KeyError):
            return False


if __name__ == "__main__":
    try:
        raise SystemExit(main())
    except OperationalFailure as error:
        print(f"card-agent runner paused: {error}", file=sys.stderr)
        raise SystemExit(OPERATIONAL_EXIT) from error
    except (
        OSError,
        ValueError,
        KeyError,
        json.JSONDecodeError,
        subprocess.CalledProcessError,
        subprocess.TimeoutExpired,
    ) as error:
        print(f"card-agent runner failed: {error}", file=sys.stderr)
        raise SystemExit(2) from error
