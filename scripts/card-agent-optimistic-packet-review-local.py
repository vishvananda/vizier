#!/usr/bin/env python3
"""Run one prepared packet reviewer locally and return its checked receipt over SSH."""

import argparse
import hashlib
import json
from pathlib import Path
import os
import platform
import re
import subprocess
import sys

import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_optimistic_remote_packet_review as remote
import card_agent_profiles as profiles
import card_agent_remote_host as remote_host
import card_agent_review as review
from card_agent_process import OperationalFailure, bounded_run, inspect_group, observe_groups
from card_agent_paths import ROOT


def ssh_command(host, argv, *, input=None, text=True, timeout=300, check=True):
    """Run `argv` on the staging host; a failure's error carries the remote stderr tail for the journal."""
    return remote_host.ssh(host, argv, input=input, text=text, timeout=timeout, check=check)


def fetch_bundle(host, source, destination):
    result = ssh_command(host, ["cat", source], text=False)
    destination.write_bytes(result.stdout)


def run_local(prepared, directory, *, host):
    directory = Path(directory).resolve()
    if directory.exists():
        if {path.name for path in directory.iterdir()} != {"prepared.json"}:
            raise ValueError("packet review needs a new or just-prepared directory")
    else:
        directory.mkdir(parents=True)
    implementation = dict(prepared["implementation"])
    bundle = directory / "implementation.bundle"
    fetch_bundle(host, implementation["bundle"], bundle)
    implementation["bundle"] = str(bundle)
    assignment = directory / "assignment.json"
    seed = directory / "implementation.json"
    assignment.write_text(json.dumps(prepared["job"]))
    seed.write_text(json.dumps(implementation))
    attempt = directory / "attempt"
    # A reviewer the operator authorized to continue resumes its retained draft
    # and its prior session instead of restarting the review from scratch. The
    # envelope is validated by the runner against this exact attempt, so a stale
    # or mismatched authorization fails closed rather than being honored.
    continuation = []
    envelope = prepared.get("continuation")
    if envelope:
        resume = directory / "resume-draft.json"
        resume.write_text(json.dumps(envelope))
        continuation = ["--resume-draft", str(resume)]
        # A staged seed would overwrite the restored draft. Resume wins.
        seed = None
    else:
        continuation = ["--seed-candidate", str(seed)]
    if prepared.get("guidance"):
        notes = directory / "retry-guidance.txt"
        notes.write_text(prepared["guidance"])
        continuation += ["--guidance-file", str(notes)]
    error = None
    job_state = f"jobs/{prepared['job_id']}/state.json"
    # The staging host's dashboard reads a running review's stage and usage from this file at its own path.
    mirror = remote_host.StateMirror(host, attempt / job_state, f"{prepared['attempt']}/{job_state}",
                                     translate=(str(attempt), prepared["attempt"]))
    with observe_groups() as observations, mirror:
        try:
            with (directory / "runner.log").open("w") as log:
                bounded_run([
                    sys.executable, str(ROOT / "scripts/card-agent-runner.py"),
                    "--state-dir", str(attempt), "run", str(assignment), "--quiet",
                    "--attempt-id", prepared["attempt_id"], *continuation,
                ], cwd=ROOT, stdout=log, stderr=subprocess.STDOUT, check=True,
                    # The local review's own bounds. A fixed three hours killed corpus-cap-8014a25a's reviews twice
                    # (2026-10-04 and 10-05) inside their final gates, after check had passed: the runner was still
                    # within its ceiling and the kill left no draft to continue.
                    timeout=execution.PACKET_REVIEW_WRAPPER_TIMEOUT_SECONDS,
                    stop_grace_seconds=execution.RUNNER_STOP_GRACE_SECONDS)
            output = attempt / "jobs" / prepared["job_id"]
            # A reviewer that returns needs_review or needs_foundation writes no candidate. Report its decision as
            # the local review does: on 2026-10-01 the alpha review of corpus-ev-8f12a9d0 returned needs_foundation
            # and the staging host recorded only a FileNotFoundError for candidate.json, which neither the driver's
            # draft continuation nor release-failed recognizes.
            outcome = execution.blocked_outcome(output)
            if outcome is not None:
                raise ValueError(f"packet review returned {outcome['decision']}: {outcome['reason']}")
            candidate = json.loads((output / "candidate.json").read_text())
            result = json.loads((output / "result.json").read_text())
            attestation = review.runner_attestation(output / "state.json")
        except BaseException as caught:
            candidate, result, attestation = None, None, {}
            error = execution.terminal_decision_detail(attempt / "jobs" / prepared["job_id"], caught)
    groups = [inspect_group(item["pgid"]) for item in observations]
    reservation = prepared["fleet_resource"]["reservation"]
    proof = {
        "contract": remote.STOP_CONTRACT,
        "job_digest": prepared["job_digest"],
        "token": reservation["token"],
        "owner": reservation["owner"],
        "host": platform.node(),
        "executor": staging.git(ROOT, "rev-parse", "HEAD"),
        # Quiescence and outcome are two different questions. `groups` is a
        # fresh census of the process groups this wrapper owned, so it answers
        # the first on its own: a capacity death proves the model stopped just
        # as well as a clean finish does. Folding the error class into this flag
        # meant every usage-limit death reported `stopped: false`, which
        # retained its fleet reservation, and no recovery could reclaim it
        # because the retained event this path depends on is only written when
        # the flag is true.
        "stopped": all(item["stopped"] for item in groups),
        "groups": groups,
        "no_child_started": not groups,
    }
    value = {
        "job_id": prepared["job_id"], "job_digest": prepared["job_digest"],
        "candidate": candidate, "result": result, **attestation,
        "error": str(error)[:1500] if error else None, "stopped_evidence": proof,
    }
    (directory / "transport.json").write_text(json.dumps(value, indent=2))
    return value


# The files whose values name the attempt's own directory: the staging host reads them back at its own path.
RECORDED_PATHS = ("state.json", "candidate.json")


def deliver_attempt(attempt, remote, *, host):
    """Copy a review that produced no candidate back to its staging-host path, its recorded paths translated.

    Its retained draft is what the driver's continuation and `retry packet-review --resume-draft` read there. On
    2026-10-01 the alpha review of corpus-ev-8f12a9d0 kept a 42-file draft that the staging host only knew by
    alpha's path, as the editor host's copy-back (card-agent-optimistic-editor-remote.py) already avoids.
    """
    attempt = Path(attempt)
    if not attempt.is_dir():
        return
    local = str(attempt)
    for path in sorted(attempt.glob("jobs/*/*.json")):
        if path.name in RECORDED_PATHS and local != remote:
            path.write_text(json.dumps(remote_host.translate(json.loads(path.read_text()), local, remote), indent=2))
    archive = subprocess.run(["tar", "-C", local, "-cf", "-", "--exclude=./base-cache",
                              "--exclude=./jobs/*/worktree", "--exclude=./reviewable-draft", "."],
                             check=True, capture_output=True, timeout=600).stdout
    ssh_command(host, ["sh", "-c", 'mkdir -p "$1" && tar -C "$1" -xf -', "packet-review", remote],
                input=archive, text=False, timeout=600)


def send(prepared, directory, *, host, executor, database):
    # Ralph, alpha and the Mac share credentials: a limit this review met holds the staging host's gate.
    remote_host.sync_capacity_holds(host, executor)
    value = json.loads((Path(directory) / "transport.json").read_text())
    if value["job_id"] != prepared["job_id"] or value["job_digest"] != prepared["job_digest"]:
        raise ValueError("packet review transport belongs to another prepared attempt")
    if value["candidate"] is None:
        deliver_attempt(Path(directory) / "attempt", prepared["attempt"], host=host)
    if value["candidate"] is not None:
        candidate = dict(value["candidate"])
        local_bundle = Path(candidate["bundle"])
        remote_bundle = str(Path(prepared["attempt"]) / "reviewed.bundle")
        ssh_command(host, ["sh", "-c", 'cat > "$1"', "packet-review", remote_bundle],
                    input=local_bundle.read_bytes(), text=False)
        local_state = (Path(directory) / "attempt" / "jobs" / prepared["job_id"] / "state.json")
        remote_job = Path(prepared["attempt"]) / "jobs" / prepared["job_id"]
        remote_state = remote_job / "state.json"
        ssh_command(host, ["sh", "-c", 'mkdir -p "$1" && cat > "$2"', "packet-review",
                           str(remote_job), str(remote_state)], input=local_state.read_bytes(), text=False)
        candidate["bundle"] = remote_bundle
        value["candidate"] = candidate
    program = (
        "import json,sys;sys.path.insert(0,sys.argv[1]);"
        "import card_agent_optimistic_remote_packet_review as r;v=json.load(sys.stdin);"
        "stop=v['stopped_evidence'] if v['stopped_evidence']['stopped'] else None;"
        "out=(r.accept(sys.argv[2],sys.argv[3],v['candidate'],v['result'],stopped_evidence=stop,"
        "boundary_check=v.get('boundary_check') is True) "
        "if v['candidate'] is not None else r.fail(sys.argv[2],sys.argv[3],v['error'],"
        "job_digest=v['job_digest'],stopped_evidence=stop));print(json.dumps(out))"
    )
    response = ssh_command(host, ["python3", "-c", program, str(Path(executor) / "scripts"),
                                  str(database), prepared["job_id"]],
                           input=json.dumps(value), timeout=300)
    delivered = json.loads(response.stdout)
    (Path(directory) / "delivered.json").write_text(json.dumps(delivered, indent=2))
    return delivered


def forward_binding(host):
    """Copy this service's role binding to the host that builds the reservation.

    The staging host creates the reviewer's fleet reservation, so its capacity
    gate has to know which quota that reviewer will spend. The binding lives
    with the reviewer service, and a staging host without it silently falls back
    to the built-in Claude default: it then gates a gateway reviewer on a hold
    that reviewer never spends, and the lane can never start. Forwarding the
    same file keeps one gate, on the host that owns the reservation, reading the
    binding the reviewer actually runs under.
    """
    configured = os.environ.get(profiles.BINDINGS_ENV)
    if configured is None:
        return None
    source = Path(configured)
    if not source.is_absolute() or not source.is_file() or source.is_symlink():
        raise ValueError("packet reviewer needs its role binding as an absolute regular file")
    digest = hashlib.sha256(source.read_bytes()).hexdigest()[:16]
    remote = f"/tmp/vizier-card-agent-bindings-{digest}.json"
    ssh_command(host, ["sh", "-c", 'cat > "$1"', "packet-review-bindings", remote],
                input=source.read_bytes(), text=False)
    return remote


def prepare_next(host, executor, database, remote_state, binding=None):
    program = (
        "import json,sys;sys.path.insert(0,sys.argv[1]);"
        "import card_agent_optimistic_remote_packet_review as r;"
        "print(json.dumps(r.prepare_next(*sys.argv[2:])))"
    )
    # The reviewer's logical host is recorded with its start, so the staging host's page names where it runs.
    argv = ["python3", "-c", program, str(Path(executor) / "scripts"),
            str(database), str(remote_state), profiles.logical_host()]
    if binding is not None:
        argv = ["env", f"{profiles.BINDINGS_ENV}={binding}", *argv]
    result = ssh_command(host, argv)
    return json.loads(result.stdout)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ssh", required=True)
    parser.add_argument("--executor", type=Path, required=True)
    parser.add_argument("--database", type=Path, required=True)
    parser.add_argument("--remote-state", type=Path, required=True)
    parser.add_argument("--state-dir", type=Path, required=True)
    args = parser.parse_args()
    if re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_.@-]{0,200}", args.ssh) is None:
        raise ValueError("packet reviewer needs a named SSH host")
    args.state_dir.mkdir(parents=True, exist_ok=True)
    pending = sorted(path for path in args.state_dir.iterdir()
                     if path.is_dir() and (path / "prepared.json").is_file()
                     and (path / "transport.json").is_file()
                     and not (path / "delivered.json").exists())
    if pending:
        directory = pending[0]
        prepared = json.loads((directory / "prepared.json").read_text())
        print(json.dumps(send(prepared, directory, host=args.ssh, executor=args.executor,
                              database=args.database), indent=2))
        return
    placed = profiles.resolve("opus-packet-review").placement
    if placed != profiles.logical_host():
        # The binding assigns this role to the other host, whose own dispatcher
        # starts it. Claiming here as well would race that dispatcher for the
        # same candidates, so moving the lane is one binding edit and this
        # service stays installed. A retained delivery above is still sent.
        print(json.dumps({"status": "idle", "reason": f"packet review is placed on {placed}"}))
        return
    remote_host.sync_capacity_holds(args.ssh, args.executor)
    prepared = prepare_next(args.ssh, args.executor, args.database, args.remote_state,
                            binding=forward_binding(args.ssh))
    if prepared.get("status") in {"idle", "held", "raced"}:
        print(json.dumps(prepared))
        return
    directory = args.state_dir.resolve() / (prepared["job_id"] + "-" + prepared["attempt_id"][-12:])
    directory.parent.mkdir(parents=True, exist_ok=True)
    directory.mkdir()
    (directory / "prepared.json").write_text(json.dumps(prepared, indent=2))
    run_local(prepared, directory, host=args.ssh)
    print(json.dumps(send(prepared, directory, host=args.ssh, executor=args.executor,
                          database=args.database), indent=2))


if __name__ == "__main__":
    main()
