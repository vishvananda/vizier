#!/usr/bin/env python3
"""Run a fresh local Astra semantic review, or check an exact-tree receipt."""

from __future__ import annotations

import argparse
import json
import re
import os
from pathlib import Path
import subprocess
import sys
import time

import card_agent_backend as backend
from card_agent_process import bounded_run
from card_agent_profiles import invocation, lane_receipt, logical_host, resolve
from card_agent_review import digest, gate
from card_agent_usage import collect
from card_agent_sandbox import environment_config, require_sandbox
from card_agent_review_evidence import materialize
from card_agent_process import git
from card_agent_paths import ROOT

# The model process sees no coordinator authority; backend selectors and CLI
# locations are operator configuration, not credentials.
MODEL_ENVIRONMENT = {"PATH", "HOME", "TMPDIR", "LANG", *backend.PASSTHROUGH_ENVIRONMENT}


def review_object(text: str) -> object:
    """The reviewer's JSON object, even when a model wraps it in prose.

    A whole review is otherwise thrown away over a leading sentence or a code
    fence, and the executor reads that as the reviewer rejecting the work.

    Take the receipt, not a piece of it. Every finding inside the receipt is
    itself an object that decodes, so scanning to the end of the text returns
    the last finding and the caller rejects a complete review for holding the
    wrong keys. The receipt is the first object that decodes, since an outer
    object starts before the ones nested in it; prefer one carrying a decision
    so stray prose braces cannot win.
    """
    try:
        return json.loads(text)
    except ValueError:
        pass
    decoder = json.JSONDecoder()
    found = None
    for index, character in enumerate(text):
        if character != "{":
            continue
        try:
            value, _ = decoder.raw_decode(text[index:])
        except ValueError:
            continue
        if not isinstance(value, dict):
            continue
        if "decision" in value:
            return value
        if found is None:
            found = value
    if found is None:
        raise ValueError("review output holds no JSON object")
    return found


class ReviewOutputRejected(ValueError):
    """Terminal model-output failure, distinct from transport or sandbox failure."""


def contract_for(job):
    import card_agent_review
    import card_agent_supervisor_contract
    import card_agent_workset_contract
    import card_agent_workset_batch_contract
    import card_agent_foundation_intake_contract
    import card_agent_lane_retirement_contract
    import card_agent_reconciliation_patch
    import card_agent_integration_maintenance
    if job.get("contract") == card_agent_integration_maintenance.CONTRACT:
        return card_agent_integration_maintenance
    if job.get("contract") == card_agent_reconciliation_patch.CONTRACT:
        return card_agent_reconciliation_patch
    if job.get("contract") == card_agent_lane_retirement_contract.CONTRACT:
        return card_agent_lane_retirement_contract
    if job.get("contract") == card_agent_foundation_intake_contract.CONTRACT:
        return card_agent_foundation_intake_contract
    if job.get("contract") == card_agent_workset_batch_contract.CONTRACT:
        return card_agent_workset_batch_contract
    if job.get("contract") == card_agent_workset_contract.CONTRACT:
        return card_agent_workset_contract
    return card_agent_supervisor_contract if job.get("job_kind") == "supervisor" else card_agent_review


def run(job: dict, directory: Path, agent: Path | None = None) -> dict:
    contract = contract_for(job)
    contract.parse_job(job)
    profile_name = job["execution_profile"]
    profile = resolve(profile_name)
    if agent is None and profile.placement != logical_host():
        raise ValueError(
            f"{profile_name} is assigned to {profile.placement}, not this "
            f"{logical_host()} executor"
        )
    if agent is None:
        require_sandbox(ROOT, "read-only", backend=profile.backend)
    directory.mkdir(parents=True, exist_ok=False)
    worktree = directory / "source"
    commit = git(ROOT, "rev-parse", "--verify", job["base_ref"] + "^{commit}")
    tree = git(ROOT, "rev-parse", commit + "^{tree}")
    prompt_file = ROOT / "scripts" / getattr(contract, "PROMPT", profile.prompt)
    task = {
        **job,
        "evidence": materialize(job["evidence"], directory / "evidence", target_commit=commit, target_tree=tree),
    }
    if hasattr(contract, "materialize"):
        task["worksets"] = contract.materialize(job, directory / "worksets", target_commit=commit, target_tree=tree)
    instructions = prompt_file.read_text()
    local_evidence = os.environ.get("VIZIER_REVIEW_LOCAL_EVIDENCE")
    if local_evidence and Path(local_evidence).is_dir():
        # Paths inside the receipts belong to the executor host. Its transport
        # copied those files here, with index.json naming each one.
        instructions += (
            f"\n\nThe executor host's retained evidence was copied to {local_evidence}. "
            "Read those files, and index.json there, for the gate report, per-test logs and "
            "characterization artifacts. The paths inside TASK evidence are on that host and "
            "are not readable from here; the local copies are.\n"
        )
    if hasattr(contract, "preflight"):
        from card_agent_supervisor_output import preflight_guidance
        instructions += preflight_guidance(directory, worktree)
    prompt = instructions + "\nTASK\n" + json.dumps(task, indent=2)
    output = directory / "result.json"
    command = (
        [str(agent), str(directory / "job.json"), str(output)]
        if agent
        else backend.review_command(profile, output, directory / "thread.json", environment_config())
    )
    (directory / "job.json").write_text(json.dumps(job, indent=2))
    (directory / "prompt.txt").write_text(prompt)
    git(ROOT, "worktree", "add", "--detach", str(worktree), commit)
    started = time.monotonic()
    prompt_name = prompt_file.name
    try:
        with (
            (directory / "executor.log").open("w") as log,
            (directory / "prompt.txt").open() as source,
        ):
            bounded_run(
                command,
                cwd=worktree,
                stdin=source,
                text=True,
                timeout=profile.timeout_seconds,
                check=True,
                stdout=log,
                stderr=subprocess.STDOUT,
                env={
                    key: value
                    for key, value in os.environ.items()
                    if key in MODEL_ENVIRONMENT
                },
            )
        if (
            git(worktree, "status", "--porcelain")
            or git(worktree, "rev-parse", "HEAD") != commit
        ):
            raise ValueError("read-only reviewer changed the source tree")
        try:
            if job.get("job_kind") == "supervisor":
                from card_agent_supervisor_output import validate
                result = validate(job, directory, worktree, command, started, profile.timeout_seconds,
                                  {key: value for key, value in os.environ.items()
                                   if key in MODEL_ENVIRONMENT},
                                  result_contract=contract)
            else:
                value = review_object(output.read_text())
                result = contract.parse_result(
                    contract.clipped(value) if hasattr(contract, "clipped") else value, job)
        except ValueError as error:
            (directory / "failure.json").write_text(json.dumps({
                "contract": "card-review-failure-v1", "kind": "invalid-result",
                "job_digest": digest(job), "reason": str(error)[:4000]}))
            raise ReviewOutputRejected(str(error)) from error
        if job.get("job_kind") == "supervisor":
            if (git(worktree, "status", "--porcelain")
                    or git(worktree, "rev-parse", "HEAD") != commit):
                raise ValueError("read-only supervisor correction changed the source tree")
        receipt = {
            "policy": contract.POLICY,
            "job_digest": digest(job),
            "commit": commit,
            "tree": tree,
            "execution": lane_receipt(profile_name, prompt=prompt_name),
            "wall_seconds": time.monotonic() - started,
            "prompt_sha256": __import__("hashlib")
            .sha256(prompt_file.read_bytes())
            .hexdigest(),
            "workflow_commit": git(ROOT, "rev-parse", "HEAD"),
            "result": result,
        }
        (directory / "review.json").write_text(json.dumps(receipt, indent=2))
        return receipt
    finally:
        usage = collect(directory)
        state = {**invocation(profile_name), "prompt": prompt_name, "stage": "editing"}
        if usage:
            state["usage"] = usage
        (directory / "state.json").write_text(json.dumps(state))
        # Only this attempt's detached worktree is removed. Reports remain.
        git(ROOT, "worktree", "remove", "--force", str(worktree))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="command", required=True)
    launch = sub.add_parser("run")
    launch.add_argument("job", type=Path)
    launch.add_argument("--state-dir", type=Path, required=True)
    check = sub.add_parser("gate")
    check.add_argument("job", type=Path)
    check.add_argument("receipt", type=Path)
    check.add_argument("--target", required=True)
    preflight = sub.add_parser("preflight", help="Check a draft using the trusted assembled-proposal validator")
    preflight.add_argument("job", type=Path)
    preflight.add_argument("result", nargs="?", type=Path, help="Draft JSON file; omit to read stdin")
    preflight.add_argument("--repo", type=Path, required=True)
    args = parser.parse_args()
    job = json.loads(args.job.read_text())
    contract_for(job).parse_job(job)
    if args.command == "run":
        print(json.dumps(run(job, args.state_dir.resolve()), indent=2))
    elif args.command == "preflight":
        preflight = getattr(contract_for(job), "preflight", None)
        if preflight is None:
            raise ValueError("this review contract has no assembled-proposal preflight")
        value = json.loads(args.result.read_text()) if args.result else json.load(sys.stdin)
        result = preflight(value, job, args.repo.resolve())
        print(json.dumps({"status": "preflight-passed", "decision": result["decision"],
                          "implementation_authorized": False}))
    else:
        commit = git(ROOT, "rev-parse", "--verify", args.target + "^{commit}")
        gate(
            job,
            json.loads(args.receipt.read_text()),
            commit,
            git(ROOT, "rev-parse", commit + "^{tree}"),
        )
        print(
            "Semantic review passed for the exact tree and evidence; deterministic validation is still required."
        )


if __name__ == "__main__":
    try:
        main()
    except ReviewOutputRejected as error:
        print(f"card review rejected: {error}", file=sys.stderr)
        sys.exit(3)
    except (OSError, ValueError, subprocess.SubprocessError) as error:
        print(f"card review failed: {error}", file=sys.stderr)
        sys.exit(2)
