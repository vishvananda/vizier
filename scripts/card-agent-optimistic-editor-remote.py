#!/usr/bin/env python3
"""Run one packet editor placed on this host against the staging host's queue, over SSH.

The staging host's dispatcher starts only editors placed on it; this service claims the ones placed here
(`VIZIER_CARD_AGENT_HOST`, design/card-agent-backends.md "Moving a lane"). One invocation delivers any attempt
an earlier run left undelivered, or prepares, runs and delivers one editor, then exits; the service manager
restarts it. The attempt runs under --local-root here and is copied back to its staging-host path; the two
files that record the attempt's own path (`state.json`'s draft checkpoint, `candidate.json`'s bundle) are
translated on the way (`translate`), so the staging host judges it as if it had run there.
"""

import argparse
import hashlib
import base64
import json
import os
from pathlib import Path
import platform
import re
import subprocess
import sys

import card_agent_model_group_proof as model_group_proof
import card_agent_optimistic as staging
import card_agent_optimistic_execution as execution
import card_agent_optimistic_remote_editor as remote
import card_agent_profiles as profiles
import card_agent_remote_host as remote_host
from card_agent_paths import ROOT
from card_agent_process import bounded_run, flock, inspect_group, journal_groups, observe_groups


def ssh_command(host, argv, *, input=None, text=True, timeout=300, check=True):
    """Run `argv` on the staging host; a failure's error carries the remote stderr tail for the journal."""
    return remote_host.ssh(host, argv, input=input, text=text, timeout=timeout, check=check)


def remote_program(host, executor, call, *arguments, input=None, binding=None, timeout=300):
    """Call `card_agent_optimistic_remote_editor.<call>` on the staging host from its pinned executor."""
    program = ("import json,sys;sys.path.insert(0,sys.argv[1]);import card_agent_optimistic_remote_editor as r;"
               f"a=sys.argv[2:];v=json.load(sys.stdin) if {input is not None!r} else None;"
               f"print(json.dumps(r.{call}(*a,*([v] if v is not None else []))))")
    argv = ["python3", "-c", program, str(Path(executor) / "scripts"), *map(str, arguments)]
    if binding is not None:
        argv = ["env", f"{profiles.BINDINGS_ENV}={binding}", *argv]
    result = ssh_command(host, argv, input=json.dumps(input) if input is not None else None, timeout=timeout)
    return json.loads(result.stdout)


def forward_binding(host):
    """Copy this service's role binding to the staging host, whose reservation gate must read the same one."""
    configured = os.environ.get(profiles.BINDINGS_ENV)
    if configured is None:
        return None
    source = Path(configured)
    if not source.is_absolute() or not source.is_file() or source.is_symlink():
        raise ValueError("editor host needs its role binding as an absolute regular file")
    digest = hashlib.sha256(source.read_bytes()).hexdigest()[:16]
    target = f"/tmp/vizier-card-agent-bindings-{digest}.json"
    ssh_command(host, ["sh", "-c", 'cat > "$1"', "editor-bindings", target], input=source.read_bytes(), text=False)
    return target


def ensure_base(host, repository, commit):
    """Make the packet's base commit available to this executor's runner (its worktrees come from ROOT)."""
    def present():
        return subprocess.run(["git", "-C", str(ROOT), "cat-file", "-e", f"{commit}^{{commit}}"],
                              capture_output=True).returncode == 0
    if present():
        return
    # The staging repository keeps every published base under its integration refs and every runtime under its
    # receipts, and this host reaches it with its own key; origin may need credentials a service does not hold.
    subprocess.run(["git", "-C", str(ROOT), "fetch", "--quiet", f"ssh://{host}{repository}",
                    "+refs/vizier/integration/*:refs/remotes/staging-host/integration/*",
                    "+refs/receipts/*:refs/remotes/staging-host/receipts/*"], capture_output=True, timeout=900)
    if not present():
        subprocess.run(["git", "-C", str(ROOT), "fetch", "--quiet", "origin"], capture_output=True, timeout=600)
    if not present():
        raise ValueError(f"base commit {commit} is not reachable from origin or the staging repository")


def census(*journals):
    """Stopped evidence for every process group these journals recorded as started: the runner's own
    (`journal_groups`) and the model invocations it metered (`card_agent_model_group_proof`)."""
    groups = []
    for journal in journals:
        if not journal.is_file():
            continue
        for line in journal.read_text().splitlines():
            try:
                entry = json.loads(line)
            except ValueError:
                continue
            if entry.get("kind") == "started" and type(entry.get("pgid")) is int and entry["pgid"] > 0:
                if all(group["pgid"] != entry["pgid"] for group in groups):
                    groups.append(inspect_group(entry["pgid"]))
    return groups


def stop_proof(prepared, groups):
    reservation = (prepared.get("fleet_resource") or {}).get("reservation") or {}
    return {"contract": remote.STOP_CONTRACT, "token": reservation.get("token"), "owner": reservation.get("owner"),
            "host": platform.node(), "executor": staging.git(ROOT, "rev-parse", "HEAD"),
            "stopped": all(group["stopped"] for group in groups), "groups": groups[:64],
            "no_child_started": not groups}


# The files whose values name the attempt's own directory: the staging host reads them back at its own path.
RECORDED_PATHS = ("state.json", "candidate.json")


translate = remote_host.translate


def translate_attempt(directory, remote):
    """Point the attempt's recorded paths at its staging-host location before it is copied there."""
    local = str(directory)
    if local == remote:
        return
    for path in sorted(Path(directory).glob("jobs/*/*.json")):
        if path.name in RECORDED_PATHS:
            path.write_text(json.dumps(translate(json.loads(path.read_text()), local, remote), indent=2))


def local_attempt(prepared, local_root):
    return Path(local_root) / prepared["token"] / "attempt"


def run_local(prepared, marker, *, host, local_root):
    """Run the prepared editor under this host's local root; the transport that delivers it."""
    directory = local_attempt(prepared, local_root)
    directory.mkdir(parents=True, exist_ok=False)
    journal = marker / "process-groups.jsonl"
    error = None

    def record(value):
        with journal.open("a") as stream:
            stream.write(json.dumps(value, sort_keys=True) + "\n")
            stream.flush()
            os.fsync(stream.fileno())
    try:
        ensure_base(host, prepared["repository"], prepared["base_commit"])
        seed_patch = base64.b64decode(prepared["seed_patch"]) if prepared.get("seed_patch") else None
        arguments = execution.editor_inputs(directory, prepared["job"], prepared["guidance"], prepared["envelope"],
                                            seed_patch=seed_patch)
        source_job = json.loads(prepared["job"])
        environment = None
        if prepared.get("fleet_resource"):
            proof_path = directory / "model-groups.jsonl"
            model_group_proof.initialize(proof_path, source_job, prepared["attempt_id"])
            environment = {**os.environ, model_group_proof.ENV: str(proof_path)}
        job_state = f"jobs/{prepared['job_id']}/state.json"
        mirror = remote_host.StateMirror(host, directory / job_state, f"{prepared['attempt']}/{job_state}",
                                         translate=(str(directory), prepared["attempt"]))
        with journal_groups(record), observe_groups(), mirror, (directory / "runner.log").open("w") as log:
            bounded_run(execution.runner_command(directory, prepared["attempt_id"], directory / "assignment.json",
                                                 arguments),
                        cwd=ROOT, stdout=log, stderr=subprocess.STDOUT, check=True,
                        timeout=execution.EDITOR_WRAPPER_TIMEOUT_SECONDS,
                        stop_grace_seconds=execution.RUNNER_STOP_GRACE_SECONDS,
                        **({"env": environment} if environment else {}))
    except BaseException as caught:
        error = caught
    transport = {"job_id": prepared["job_id"], "token": prepared["token"],
                 "error": f"{type(error).__name__}: {error}"[:1500] if error else None,
                 "stopped_evidence": stop_proof(prepared, census(journal, directory / "model-groups.jsonl"))}
    (marker / "transport.json").write_text(json.dumps(transport, indent=2))
    return transport


def send(prepared, marker, *, host, executor, database, local_root):
    """Copy the attempt back to its staging-host path, without its worktrees, then deliver it."""
    # A usage limit the run met holds the staging host's start gate before the next editor is prepared there.
    remote_host.sync_capacity_holds(host, executor)
    directory = local_attempt(prepared, local_root)
    transport = json.loads((marker / "transport.json").read_text())
    if directory.is_dir():
        translate_attempt(directory, prepared["attempt"])
        archive = subprocess.run(["tar", "-C", str(directory), "-cf", "-", "--exclude=./base-cache",
                                  "--exclude=./jobs/*/worktree", "--exclude=./reviewable-draft", "."],
                                 check=True, capture_output=True, timeout=600).stdout
        ssh_command(host, ["tar", "-C", prepared["attempt"], "-xf", "-"], input=archive, text=False, timeout=600)
    delivered = remote_program(host, executor, "deliver", database, prepared["job_id"], prepared["token"],
                               input=transport, timeout=900)
    (marker / "delivered.json").write_text(json.dumps(delivered, indent=2))
    return delivered


def undelivered(local_root):
    """Attempts prepared here and not yet delivered whose worker no longer holds them."""
    for marker in sorted(Path(local_root).glob("*/prepared.json")):
        marker = marker.parent
        if (marker / "delivered.json").exists():
            continue
        yield marker


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ssh", required=True, help="the staging host")
    parser.add_argument("--executor", type=Path, required=True, help="pinned checkout on the staging host")
    parser.add_argument("--database", type=Path, required=True, help="staging database on the staging host")
    parser.add_argument("--state-root", type=Path, required=True,
                        help="the staging host's dispatcher workers directory, where each attempt is kept")
    parser.add_argument("--local-root", type=Path, required=True, help="where attempts run on this host")
    args = parser.parse_args()
    if re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_.@-]{0,200}", args.ssh) is None:
        raise ValueError("editor host needs a named SSH host")
    if not args.state_root.is_absolute() or not args.local_root.is_absolute():
        raise ValueError("editor host roots must be absolute")
    args.local_root.mkdir(parents=True, exist_ok=True)
    host = profiles.logical_host()
    # A slot retained because a group still ran at delivery is released once a later census sees it stopped.
    for marker in sorted(path.parent for path in args.local_root.glob("*/delivered.json")):
        delivered = json.loads((marker / "delivered.json").read_text())
        if delivered.get("resource") != "retained" or (marker / "released.json").exists():
            continue
        prepared = json.loads((marker / "prepared.json").read_text())
        proof = stop_proof(prepared, census(marker / "process-groups.jsonl",
                                            local_attempt(prepared, args.local_root) / "model-groups.jsonl"))
        if proof["stopped"]:
            released = remote_program(args.ssh, args.executor, "complete_resource", args.database,
                                      prepared["job_id"], prepared["token"], input=proof)
            (marker / "released.json").write_text(json.dumps(released, indent=2))
    for marker in undelivered(args.local_root):
        try:
            with flock(marker / "worker.lock", blocking=False):
                prepared = json.loads((marker / "prepared.json").read_text())
                if not (marker / "transport.json").exists():
                    # This host's service stopped before its runner finished: the census says what still runs.
                    transport = {"job_id": prepared["job_id"], "token": prepared["token"],
                                 "error": "the remote editor service stopped before its runner finished",
                                 "stopped_evidence": stop_proof(prepared, census(
                                     marker / "process-groups.jsonl",
                                     local_attempt(prepared, args.local_root) / "model-groups.jsonl"))}
                    (marker / "transport.json").write_text(json.dumps(transport, indent=2))
                print(json.dumps(send(prepared, marker, host=args.ssh, executor=args.executor,
                                      database=args.database, local_root=args.local_root), indent=2))
                return
        except OSError:
            continue   # another instance holds it
    placed = [name for name in remote.EDITOR_ROLES if profiles.resolve(name).placement == host]
    if not placed:
        print(json.dumps({"status": "idle", "reason": f"no editor role is placed on {host}"}))
        return
    remote_host.sync_capacity_holds(args.ssh, args.executor)
    prepared = remote_program(args.ssh, args.executor, "prepare_next", args.database, args.state_root, host,
                              binding=forward_binding(args.ssh))
    if prepared.get("status") != "prepared":
        print(json.dumps(prepared))
        return
    marker = args.local_root / prepared["token"]
    marker.mkdir(parents=True, exist_ok=True)
    with flock(marker / "worker.lock", blocking=False):
        (marker / "prepared.json").write_text(json.dumps(prepared, indent=2))
        run_local(prepared, marker, host=args.ssh, local_root=args.local_root)
        print(json.dumps(send(prepared, marker, host=args.ssh, executor=args.executor,
                              database=args.database, local_root=args.local_root), indent=2))


if __name__ == "__main__":
    try:
        main()
    except (ValueError, OSError, subprocess.SubprocessError) as error:
        print(f"remote editor: {type(error).__name__}: {error}", file=sys.stderr)
        sys.exit(2)
