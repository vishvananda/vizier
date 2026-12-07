"""One same-thread terminal correction within the original reviewer deadline."""

import json
from pathlib import Path
import shlex
import subprocess
import sys
import time

import card_agent_backend as backend
import card_agent_supervisor_contract as contract
from card_agent_process import bounded_run
from card_agent_sandbox import require_sandbox
from card_agent_usage import collect


CORRECTION_SECONDS = 180


def preflight_guidance(directory, worktree):
    command = [sys.executable, str(Path(__file__).with_name("card-agent-review.py").resolve()),
               "preflight", str((directory / "job.json").resolve()), "--repo", str(worktree.resolve())]
    return ("\nTRUSTED PROPOSAL PREFLIGHT\nBefore returning your draft, run " + shlex.join(command)
            + " with the complete draft JSON on stdin (a shell heredoc needs no file). This read-only helper "
            "assembles the proposed job, appends compatibility metadata and checks the exact accepted-base "
            "path policy. Use this executor helper, even if the source checkout has an older parser. "
            "A passing preflight grants no admission or verification credit.\n")


def _preserve_plan(original, corrected):
    """A format correction cannot turn a known repair into a softer decision."""
    if not isinstance(original, dict):
        return  # Broken JSON has no safely extractable semantic fields.
    if original.get("decision") in {"repair", "quarantine", "defer", "owner-review", "refused"}:
        if corrected["decision"] != original["decision"]:
            raise ValueError("supervisor format correction changed its decision")
    if original.get("compatibility") != corrected.get("compatibility"):
        raise ValueError("supervisor format correction changed its compatibility decision")
    old = original.get("replacements")
    if not isinstance(old, list) or any(not isinstance(item, dict) for item in old):
        return
    new = corrected["replacements"]
    if [item.get("candidate_id") for item in old] != [item["candidate_id"] for item in new]:
        raise ValueError("supervisor format correction changed candidate selection")
    for before, after in zip(old, new):
        assignment = before.get("assignment")
        if not isinstance(assignment, dict):
            continue
        # Examples are context, not evidence. Never repair their count by
        # weakening formal proof obligations, changing grants or replanning.
        for key in contract.ASSIGNMENT_FIELDS - {"examples"}:
            if key in assignment and assignment[key] != after["assignment"][key]:
                raise ValueError(f"supervisor format correction changed substantive assignment {key}")
    old_quarantines = original.get("quarantines", [])
    if isinstance(old_quarantines, list) and old_quarantines != corrected.get("quarantines", []):
        raise ValueError("supervisor format correction changed quarantine attribution")


def validate(job, directory, worktree, command, started, timeout_seconds, environment, *, result_contract=contract):
    """Parse first; intake also checks its exact checkout before delivery.

    The command comes from the existing review executor. Resume retains its
    exact model, effort, sandbox and other limits. The receipt still uses the
    existing cumulative same-thread usage collector, never summed attempts.
    """
    contract = result_contract
    contract.parse_job(job)
    preflight = getattr(contract, "preflight", None)
    parse = (lambda value: preflight(value, job, worktree)) if preflight else (
        lambda value: contract.parse_result(value, job))
    output = directory / "result.json"
    original = None
    try:
        original = json.loads(output.read_text())
        return parse(original)
    except (OSError, ValueError) as error:
        detail = str(error)
    marker = directory / "result-correction.json"
    if marker.exists():
        raise ValueError("supervisor format correction budget exhausted")
    usage = collect(directory)
    thread = usage.get("thread_id") if usage else None
    remaining = timeout_seconds - (time.monotonic() - started)
    seconds = min(CORRECTION_SECONDS, remaining)
    # Retain the exact rejected output and diagnosis even when no time remains.
    if output.is_file():
        with (directory / "result-invalid.json").open("xb") as invalid:
            invalid.write(output.read_bytes())
    with marker.open("x") as record:
        json.dump({"contract": "card-intake-plan-correction-v1" if preflight else "card-supervisor-format-correction-v1", "error": detail,
                   "thread_id": thread, "original_timeout_seconds": timeout_seconds,
                   "remaining_seconds": remaining, "correction_timeout_seconds": max(0, seconds),
                   "usage_before": usage}, record, sort_keys=True)
    def partial():
        finalize = getattr(contract, "finalize_preflight", None)
        if finalize is None:
            return None
        result = finalize(original, job, worktree)
        (directory / "result-partial.json").write_text(json.dumps(result, sort_keys=True))
        return result
    if seconds <= 0:
        retained = partial()
        if retained is not None:
            return retained
        raise ValueError(f"supervisor result invalid with no original deadline remaining: {detail}")
    corrected = directory / "result-corrected.json"
    # Match card-agent-runner.py's existing same-thread correction CLI shape.
    resume = backend.resume_command(command, thread, corrected) if thread else None
    if resume is None:
        retained = partial()
        if retained is not None:
            return retained
        raise ValueError(f"supervisor result invalid without its original resumable thread: {detail}")
    require_sandbox(worktree, "read-only", backend="codex" if resume[0] == "codex" else "claude")
    prompt = (
        "Your read-only supervisor analysis is complete, but deterministic validation rejected its terminal JSON:\n"
        + detail + "\nReturn the corrected full JSON object only. This is one format correction, not another plan. "
        "Do not call tools, edit files, repeat source analysis, soften repair-context findings, change a recognized "
        "decision or change selected candidate IDs. Preserve substantive assignments, contract_spec, grants, claims "
        "and all formal evidence. Each assignment.examples is at most 8 distinct repository-relative file paths; "
        "choose the most useful context paths without dropping any evidence requirement. Summary is at most 2000 "
        "characters; contract_spec at most 4000. Keep the supplied exact result shape and authority bounds."
    )
    if preflight:
        prompt = (
            "Deterministic checkout-aware intake validation rejected your proposed assignment:\n" + detail
            + "\nMake one bounded correction within this original read-only review. Return the full JSON only. "
            "You may correct job_kind, evidence, exact added test paths, risk assessment or choose park with a "
            "concrete diagnosis if the contract is not ready. Read existing owners only if needed; do not implement. "
            "Preserve source identity, base, original claims, original granted/required files, all original proof "
            "and supplied card assertions. Keep the recorded authority bounds and avoid shared proof files where "
            "public integration tests suffice. Runtime edits require typed-foundation, runtime tests and foundation "
            "cases; compiler edits need compiler and roundtrip evidence. A remaining invalid plan parks this item. "
            "Do not reverse a prior refusal, reset any attempts, weaken assertions or claim verification credit. "
            "This is your only correction; do not repeat a broad investigation."
        )
        prompt += preflight_guidance(directory, worktree)
    (directory / "result-correction.txt").write_text(prompt + "\n")
    seconds = min(seconds, timeout_seconds - (time.monotonic() - started))
    if seconds <= 0:
        raise ValueError("supervisor correction exhausted its original deadline before dispatch")
    with ((directory / "result-correction.log").open("w") as log,
          (directory / "result-correction.txt").open() as source):
        bounded_run(resume, cwd=worktree, env=environment, stdin=source, text=True,
                    stdout=log, stderr=subprocess.STDOUT, timeout=seconds, check=True)
    try:
        raw = json.loads(corrected.read_text())
        finalize = getattr(contract, "finalize_preflight", None)
        result = finalize(raw, job, worktree) if finalize else parse(raw)
        preserve = contract.preserve_preflight_result if preflight else getattr(contract, "preserve_result", _preserve_plan)
        if preflight:
            preserve(original, result, job, worktree)
        elif preserve_bound := getattr(contract, "preserve_result_for_job", None):
            preserve_bound(original, result, job)
        else:
            preserve(original, result)
    except (OSError, ValueError) as error:
        raise ValueError(f"supervisor format correction failed after {detail}: {error}") from error
    return result
