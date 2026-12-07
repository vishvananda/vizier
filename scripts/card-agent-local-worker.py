#!/usr/bin/env python3
"""Run trusted decision roles on either host against a coordinator.

The SSH parent holds transport access. Codex or Claude children receive
neither the database nor an SSH command, and run with network disabled. The
external role binding selects each model and backend. No automatic model
fallback, retry, integration, or deployment. Use --preflight before --once.
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import subprocess
import sys
import time

import card_agent_backend as backend
from card_agent_process import flock, stop_group
import card_agent_profiles as profiles
from card_agent_profiles import invocation
from card_agent_resources import require_capacity
from card_agent_usage import collect
import card_agent_draft as draft
from card_agent_paths import ROOT

class RejectedReview(RuntimeError):
    """A terminal review result; continue only after the coordinator records it."""


def executor_failure(outputs, job, returncode):
    if returncode == 3 and job["job_kind"] in {"supervisor", "semantic-review"}:
        from card_agent_review import digest
        try:
            failure = json.loads((outputs / "failure.json").read_text())
            if (failure.get("contract") == "card-review-failure-v1"
                    and failure.get("kind") == "invalid-result"
                    and failure.get("job_digest") == digest(job)
                    and isinstance(failure.get("reason"), str) and failure["reason"]):
                return RejectedReview("review output rejected: " + failure["reason"][:4000])
        except (OSError, ValueError, AttributeError):
            pass
    return RuntimeError(f"executor exited {returncode}; retained {outputs.parent}")


def runnable_profiles(names, sleep=time.sleep, now=time.time) -> list[str]:
    """Do not lease work whose credential channel is spent; wake after its reset.

    Channels are independent, so a spent Anthropic subscription leaves a
    gateway lane runnable. Keying on the backend name instead would idle a lane
    that spends a quota nobody exhausted.
    """
    channels = {}
    for name in names:
        channel = profiles.credential_channel(profiles.resolve(name).backend)
        if channel:
            channels.setdefault(channel, []).append(name)
    if not channels:
        return names
    held = {channel: backend.capacity_hold(channel, now())
            for channel in channels if backend.capacity_hold(channel, now()) is not None}
    if not held:
        return names
    blocked = {name for channel in held for name in channels[channel]}
    available = [name for name in names if name not in blocked]
    if available:
        return available
    until = max(value["until"] for value in held.values())
    channel = sorted(held)[0]
    seconds = max(1, min(300, until - now()))
    print(json.dumps({"status": "waiting-for-capacity", "channel": channel,
                      "until": until, "reason": held[channel].get("message", "")[:200]}), flush=True)
    sleep(seconds)
    return []


def require_local_tools(profile_names=None):
    """Check the daemon's environment before it claims either reviews or edits."""
    required = ("cargo", "rustc", "node", "git", "rg", "python3")
    resolved = {tool: shutil.which(tool) for tool in required}
    profile_names = profile_names or ("astra-review",)
    backends = {profiles.resolve(name).backend for name in profile_names}
    if "claude" in backends:
        claude = backend.claude_path()
        resolved["claude"] = claude if shutil.which(claude) else None
        resolved["srt"] = os.environ.get("VIZIER_SRT_PATH") or shutil.which("srt")
    if "codex" in backends:
        resolved["codex"] = shutil.which("codex")
    missing = [tool for tool, path in resolved.items() if path is None]
    if missing:
        raise ValueError("local executor PATH is missing: " + ", ".join(missing)
                         + "; configure the launcher's PATH before leasing")
    return resolved


class Bridge:
    def __init__(self, ssh: str, checkout: Path, database: Path, artifacts: Path):
        self.ssh = ssh
        self.checkout = checkout
        command = ["python3", str(checkout / "scripts/card-agent-bridge.py"),
                   "--database", str(database), "--artifacts", str(artifacts)]
        self.command = command if ssh == "local" else [
            "ssh", "-o", "BatchMode=yes", "-o", "ConnectTimeout=8", ssh,
            shlex.join(command),
        ]

    @property
    def repository(self):
        return str(self.checkout) if self.ssh == "local" else f"{self.ssh}:{self.checkout}"

    def request(self, operation: str, **fields):
        process = subprocess.run(
            self.command,
            input=json.dumps({"operation": operation, **fields}),
            text=True,
            capture_output=True,
            timeout=60,
            check=True,
        )
        return json.loads(process.stdout)

    def upload(self, path: Path, **lease):
        data = path.read_bytes()
        if len(data) > 64 * 1024 * 1024:
            raise ValueError("artifact exceeds 64 MiB transfer limit")
        return self.request(
            "put",
            name=path.name,
            data=base64.b64encode(data).decode(),
            sha256=hashlib.sha256(data).hexdigest(),
            **lease,
        )


def execute(bridge: Bridge, envelope: dict, worker: str, state_root: Path):
    job = envelope["job"]
    lease = {
        "job_id": job["job_id"],
        "attempt_id": envelope["attempt_id"],
        "worker": worker,
        "authority": envelope.get("authority"),
    }
    directory = state_root / envelope["attempt_id"]
    directory.mkdir(parents=True, exist_ok=False)
    job_path = directory / "job.json"
    job_path.write_text(json.dumps(job, indent=2))
    # Fetch immutable objects only: never update the local branch or main.
    try:
        if envelope.get("draft_continuation") is not None:
            draft.validate_continuation(envelope["draft_continuation"], job, envelope["attempt_id"])
            draft.write_json(directory / "resume-draft.json", envelope["draft_continuation"], draft.MAX_ENVELOPE_BYTES)
        subprocess.run(
            [
                "git",
                "fetch",
                "--no-tags",
                "--no-write-fetch-head",
                getattr(bridge, "repository", f"{bridge.ssh}:{bridge.checkout}"),
                job["base_ref"],
            ],
            cwd=ROOT,
            check=True,
            timeout=120,
        )
    except (OSError, ValueError, subprocess.SubprocessError):
        bridge.request(
            "fail",
            **lease,
            reason="operational:prepare: immutable base or authorized draft could not be prepared",
        )
        raise
    review = job["job_kind"] in {"semantic-review", "supervisor"}
    command = (
        [
            sys.executable,
            str(ROOT / "scripts/card-agent-review.py"),
            "run",
            str(job_path),
            "--state-dir",
            str(directory / "review"),
        ]
        if review
        else [
            sys.executable,
            str(ROOT / "scripts/card-agent-runner.py"),
            "--state-dir",
            str(directory / "edit"),
            "run",
            str(job_path),
            "--quiet",
            "--attempt-id",
            envelope["attempt_id"],
        ]
    )
    if envelope.get("draft_continuation") is not None:
        if review:
            raise ValueError("read-only jobs cannot resume an edit draft")
        command.extend(("--resume-draft", str(directory / "resume-draft.json")))
    outputs = (
        directory / "review" if review else directory / "edit/jobs" / job["job_id"]
    )
    # Do not leak coordinator authority, database path or inherited SSH socket
    # into the editor process. Codex starts tool shells with inherit=none;
    # Claude scrubs credentials from its Bash tool.
    environment = {
        key: value
        for key, value in os.environ.items()
        if key in {"PATH", "HOME", "TMPDIR", "LANG", "RUSTUP_HOME", "CARGO_HOME",
                   *backend.PASSTHROUGH_ENVIRONMENT}
    }
    bridge.request(
        "heartbeat",
        **lease,
        state={"stage": "editing", **invocation(job["execution_profile"])},
    )
    process = None
    try:
        with (directory / "supervisor.log").open("w") as log:
            process = subprocess.Popen(
                command,
                cwd=ROOT,
                env=environment,
                stdout=log,
                stderr=subprocess.STDOUT,
                start_new_session=True,
            )
            deadline = time.monotonic() + 7200
            while process.poll() is None:
                try:
                    process.wait(timeout=20)
                except subprocess.TimeoutExpired:
                    if time.monotonic() > deadline:
                        raise TimeoutError("local execution deadline exceeded")
                    state_path = outputs / "state.json"
                    state = None
                    if state_path.exists():
                        try:
                            state = json.loads(state_path.read_text())
                        except json.JSONDecodeError:
                            pass  # writer may be replacing this small status file
                    usage = collect(outputs)
                    if usage:
                        state = {**invocation(job["execution_profile"]), **(state or {}),
                                 "stage": (state or {}).get("stage", "editing"), "usage": usage}
                    bridge.request(
                        "heartbeat", **lease, **({"state": state} if state else {})
                    )
            if process.returncode:
                raise executor_failure(outputs, job, process.returncode)
        for name in (
            "result.json",
            "candidate.json",
            "candidate.bundle",
            "review.json",
            "state.json",
            "executor.log",
            "agent.log",
            "draft-checkpoint.json",
        ):
            path = outputs / name
            if path.is_file():
                bridge.upload(path, **lease)
        return bridge.request("finish", **lease)
    except BaseException as error:
        if process is not None and process.poll() is None:
            stop_group(process)
        try:
            usage = collect(outputs)
            if usage:
                bridge.request("heartbeat", **lease, state={
                    **invocation(job["execution_profile"]), "stage": "editing", "usage": usage})
            for name in ("result.json", "state.json", "executor.log", "agent.log", "draft-checkpoint.json"):
                if (outputs / name).is_file():
                    bridge.upload(outputs / name, **lease)
            recorded = bridge.request("fail", **lease, reason=str(error))
            if isinstance(error, RejectedReview) and recorded == {"status": "failed"}:
                return {"status": "failed", "job_id": job["job_id"], "reason": str(error)}
        except (OSError, ValueError, subprocess.SubprocessError):
            pass  # Retain locally; expired/missing leases never accept late results.
        raise


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--ssh", default="ralph")
    parser.add_argument(
        "--checkout",
        type=Path,
        required=True,
        help="Dedicated reviewed coordinator checkout on Ralph",
    )
    parser.add_argument(
        "--database",
        type=Path,
        required=True,
        help="Authoritative SQLite path on Ralph",
    )
    parser.add_argument(
        "--artifacts",
        type=Path,
        required=True,
        help="Immutable result directory on Ralph",
    )
    parser.add_argument(
        "--state-dir",
        type=Path,
        required=True,
        help="Local retained attempts; not a copied queue",
    )
    parser.add_argument("--worker", default="astra-local-1")
    parser.add_argument(
        "--preflight",
        action="store_true",
        help="Check host, tools and exact workflow revision without leasing or invoking a model",
    )
    parser.add_argument("--once", action="store_true")
    parser.add_argument("--drain", action="store_true")
    parser.add_argument("--scope-proposal", help="Run only this retained scope-approval job while the queue stays paused")
    parser.add_argument(
        "--follow-canary",
        action="store_true",
        help="Join only the active canary's lease authority; no independent authority is acquired",
    )
    parser.add_argument(
        "--max-jobs",
        type=int,
        default=1,
        help="Bound a run; deliberately defaults to one for the initial canary",
    )
    args = parser.parse_args()
    if args.scope_proposal and (not args.once or args.follow_canary or args.drain or args.max_jobs != 1):
        parser.error("--scope-proposal requires --once, max-jobs 1, and no --follow-canary/--drain")
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9@._-]*", args.ssh) or not re.fullmatch(
        r"[A-Za-z0-9][A-Za-z0-9._-]{0,79}", args.worker
    ):
        parser.error("invalid SSH alias/worker name")
    if (
        any(
            not path.is_absolute()
            for path in (args.checkout, args.database, args.artifacts, args.state_dir)
        )
        or not 1 <= args.max_jobs <= 20
    ):
        parser.error("absolute paths and max-jobs 1–20 required")
    require_capacity(ROOT, args.state_dir)
    supported = ["astra-review", "astra-supervise", "astra-implement", "astra-optimize"]
    assigned = [name for name in supported
                if profiles.resolve(name).placement == profiles.logical_host()]
    if not assigned:
        parser.error(f"no decision roles are assigned to this {profiles.logical_host()} host")
    local_tools = require_local_tools(assigned)
    bridge = Bridge(args.ssh, args.checkout, args.database, args.artifacts)
    remote = bridge.request("preflight")
    local = subprocess.check_output(
        ["git", "rev-parse", "HEAD"], cwd=ROOT, text=True
    ).strip()
    if remote["workflow_commit"] != local:
        raise ValueError(
            "local and Ralph workflow revisions differ; deploy the reviewed tools before leasing"
        )
    if subprocess.check_output(
        ["git", "status", "--porcelain"], cwd=ROOT, text=True
    ).strip():
        raise ValueError("local executor checkout must be clean")
    cli = {name: backend.cli_version(name) for name in
           sorted({profiles.resolve(role).backend for role in assigned})}
    if args.preflight:
        print(
            json.dumps(
                {
                    **remote,
                    "execution": invocation("astra-review"),
                    "local_tools": local_tools,
                    "model_cli": cli,
                    "paid_model_probe": "not run",
                },
                indent=2,
            )
        )
        return
    args.state_dir.mkdir(parents=True, exist_ok=True)
    with flock(args.state_dir / "executor.lock", blocking=False):
        completed = 0
        while completed < args.max_jobs:
            eligible = runnable_profiles(assigned)
            if not eligible:
                continue
            envelope = bridge.request(
                "claim", worker=args.worker, follow_canary=args.follow_canary,
                profiles=eligible,
                **({"scope_proposal": args.scope_proposal} if args.scope_proposal else {}),
            )
            if envelope is None:
                if args.once or args.drain:
                    return
                time.sleep(15)
                continue
            print(
                json.dumps(execute(bridge, envelope, args.worker, args.state_dir)),
                flush=True,
            )
            completed += 1
            if args.once:
                return


if __name__ == "__main__":
    try:
        main()
    except (OSError, ValueError, RuntimeError, subprocess.SubprocessError) as error:
        print(f"local card worker stopped: {error}", file=sys.stderr)
        sys.exit(2)
