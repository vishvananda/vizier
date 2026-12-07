#!/usr/bin/env python3
"""Run Claude Code for one card job with the Codex wrapper's contracts.

Editor:  card-agent-claude.py JOB_JSON RESULT_JSON
         Same environment contract as card-agent-codex.sh; the job's goal
         becomes a Claude /goal and the rendered prompt its instructions.
Review:  card-agent-claude.py exec --model M --effort E --mode read-only
         --output RESULT --thread THREAD_JSON [--resume SESSION] -
Integrate: the same with --mode workspace-write [--writable DIR ...]
Canary:  card-agent-claude.py verify-sandbox [--model MODEL]
         Two short Haiku sessions on the Claude Code subscription prove
         the installed CLI enforces the policy.

Every invocation appends its stream-json events to claude-events.jsonl beside
the thread file; usage, goal and capacity evidence come only from there.
"""

from __future__ import annotations

import argparse
from dataclasses import dataclass, field
from datetime import datetime, timezone
import json
import os
from pathlib import Path
import pwd
import shlex
import subprocess
import sys
import threading
import uuid

import card_agent_backend as backend
import card_agent_profiles as profiles
import card_agent_session_fork as session_fork
from card_agent_process import OPERATIONAL_EXIT, OperationalFailure
from card_agent_sandbox import claude_probe, claude_settings, require_sandbox, tool_path

SCRIPTS = Path(__file__).resolve().parent
TERMINAL_DECISIONS = {"needs_foundation", "needs_review", "needs-review", "semantic-conflict", "refused"}
GOAL_LIMIT = 4000
CLIP = 600
# Claude authenticates from the macOS keychain. Its Bash tool inherits this
# environment, so no token variable passes through. Claude's own subprocess
# scrub is not used: it forces every session back to the default permission
# mode, which denies sandboxed tool use in -p.
TRUSTED = "trusted"
KEEP_ENVIRONMENT = ("HOME", "TMPDIR", "LANG", "USER", "LOGNAME", "RUSTUP_HOME", "CARGO_HOME",
                    "CLAUDE_CONFIG_DIR")
# Claude Code reaches an OpenAI-compatible gateway through its
# Anthropic-compatible endpoint. These three name that gateway, and without
# them the CLI silently falls back to the subscription and reports only that
# the model "may not exist". They are added for a gateway binding and for
# nothing else, so the subscription lane keeps its key-free environment.
#
# This is a deliberate exception to the rule that pipeline models never see an
# API key: Claude's sandbox does not scrub Bash's environment the way Codex's
# shell_environment_policy does, so ANTHROPIC_AUTH_TOKEN is readable from a
# sandboxed shell. The operator accepted that exposure for this lane.


@dataclass
class Run:
    events: list = field(default_factory=list)
    init: dict | None = None
    isolation: list = field(default_factory=list)
    returncode: int = 0
    stderr: str = ""

    @property
    def result(self):
        return backend.last_result(self.events)


def now() -> str:
    return datetime.now(timezone.utc).isoformat()


def clip(text: object) -> str:
    value = " ".join(str(text).split())
    return value if len(value) <= CLIP else value[:CLIP] + "..."


def gateway_environment() -> dict[str, str]:
    """The three variables that point Claude Code at the gateway.

    The credential comes from the same operator-owned key file the Codex
    gateway uses, so one secret has one home. ANTHROPIC_API_KEY is set empty
    on purpose: with it populated Claude Code prefers API billing over the
    token and reports the wrong auth source.
    """
    key_file = os.environ.get("VIZIER_CARD_AGENT_GATEWAY_KEY_FILE", "")
    if not key_file:
        raise OperationalFailure(
            "gateway", (), "the gateway backend requires VIZIER_CARD_AGENT_GATEWAY_KEY_FILE")
    path = Path(key_file)
    if not path.is_absolute() or not path.is_file() or path.is_symlink():
        raise OperationalFailure("gateway", (), "gateway key file must be an absolute non-symlink file")
    return {
        "ANTHROPIC_BASE_URL": os.environ.get("VIZIER_CARD_AGENT_GATEWAY_ANTHROPIC_BASE_URL")
                             or backend.GATEWAY_ANTHROPIC_BASE_URL,
        "ANTHROPIC_AUTH_TOKEN": path.read_text().strip(),
        "ANTHROPIC_API_KEY": "",
    }


def environment(backend_name: str | None = None, *, trusted: bool = False) -> dict[str, str]:
    if trusted:
        # The trusted integrator's worker already bounded this environment to its
        # build and tool settings, as it does for the Codex launch; only the
        # billing keys are dropped so the run stays on the subscription.
        value = {key: item for key, item in os.environ.items() if key not in backend.API_BILLING_ENVIRONMENT}
    else:
        value = {key: os.environ[key] for key in KEEP_ENVIRONMENT if key in os.environ}
    # macOS keychain login needs USER; the executors' credential-free
    # environments drop it, so restore the account name (not a secret).
    value.setdefault("USER", pwd.getpwuid(os.getuid()).pw_name)
    value.update(PATH=tool_path(), **backend.ISOLATED_ENVIRONMENT, **backend.BASH_TIMEOUTS)
    if backend_name and profiles.credential_channel(backend_name) == "openrouter":
        value.update(gateway_environment())
    return value


def write_json(path: Path, value: object) -> None:
    temporary = path.with_name(path.name + ".tmp")
    temporary.write_text(json.dumps(value, indent=2, sort_keys=True) + "\n")
    temporary.replace(path)


def repository_instructions(cwd: Path) -> str:
    """Codex reads AGENTS.md automatically; Claude receives it explicitly."""
    try:
        top = subprocess.run(("git", "rev-parse", "--show-toplevel"), cwd=cwd, text=True,
                             stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, check=True).stdout.strip()
    except (OSError, subprocess.CalledProcessError):
        return ""
    agents = Path(top) / "AGENTS.md"
    return "# Repository instructions (AGENTS.md)\n\n" + agents.read_text() if agents.is_file() else ""


def render(event: dict, stream) -> None:
    kind = event.get("type")
    if kind == "system" and event.get("subtype") == "init":
        print(f"session id: {event.get('session_id')}", file=stream)
        print(f"claude {event.get('claude_code_version')} model={event.get('model')} "
              f"permission={event.get('permissionMode')} tools={','.join(event.get('tools') or [])}", file=stream)
    elif kind == "assistant":
        for block in (event.get("message") or {}).get("content") or []:
            if not isinstance(block, dict):
                continue
            if block.get("type") == "text" and str(block.get("text", "")).strip():
                print("[assistant] " + clip(block["text"]), file=stream)
            elif block.get("type") == "tool_use":
                arguments = block.get("input") if isinstance(block.get("input"), dict) else {}
                detail = arguments.get("command") or arguments.get("file_path") or arguments.get("pattern") or ""
                print(f"[tool] {block.get('name')} {clip(detail)}", file=stream)
    elif kind == "user":
        feedback = backend.stop_hook_feedback(event)
        if feedback is not None:
            print("[goal] stop rejected: " + clip(feedback), file=stream)
            return
        for block in (event.get("message") or {}).get("content") or []:
            if isinstance(block, dict) and block.get("type") == "tool_result":
                content = block.get("content")
                text = content if isinstance(content, str) else " ".join(
                    item.get("text", "") for item in content or [] if isinstance(item, dict))
                print(("[tool-error] " if block.get("is_error") else "[tool-result] ") + clip(text), file=stream)
    elif kind == "attachment" and (event.get("attachment") or {}).get("type") == "goal_status":
        value = event["attachment"]
        if not value.get("sentinel"):
            print(f"[goal] met={value.get('met')} reason={clip(value.get('reason') or '')}", file=stream)
    elif kind == "rate_limit_event":
        print("[rate-limit] " + clip(json.dumps(event.get("rate_limit_info"))), file=stream)
    elif kind == "result":
        print(f"[result] {event.get('subtype')} error={event.get('is_error')} turns={event.get('num_turns')} "
              f"cost_usd={event.get('total_cost_usd')}", file=stream)
    stream.flush()


def run_claude(*, cwd: Path, prompt: str, model: str, effort: str | None, session: str, resume: bool,
               directory: Path, mode: str, tools: tuple[str, ...], permission_mode: str,
               system_prompt: str | None = None, fork_from: str | None = None,
               writable: tuple[Path, ...] = (), backend_name: str | None = None,
               stream=sys.stdout) -> Run:
    command = [backend.claude_path(), "-p", "--output-format", "stream-json", "--verbose",
               "--model", model, "--tools", ",".join(tools), "--permission-mode", permission_mode,
               "--strict-mcp-config"]
    if mode == TRUSTED:
        # The staging integrator is an explicitly trusted whole-tree operator,
        # the same authority its Codex launch has as danger-full-access: it
        # reaches its coordinator, preflight and git store outside the worktree.
        # Claude restores bypass mode on --resume only when each launch says so.
        command += ["--dangerously-skip-permissions"]
    else:
        settings = directory / "claude-settings.json"
        write_json(settings, claude_settings(cwd, mode, writable=writable))
        command += ["--restricted", "--permission-prompts", "none", "--settings", str(settings)]
    if tools:
        # -p has no approval surface. Pre-approve only the granted tools: Bash
        # still runs inside the sandbox, and --restricted confines file tools.
        command += ["--allowedTools", ",".join(tools)]
    if effort:
        command += ["--effort", effort]
    if system_prompt:
        instructions = directory / "claude-system-prompt.md"
        instructions.write_text(system_prompt)
        command += ["--append-system-prompt-file", str(instructions)]
    if fork_from:
        # A new session id that starts with the parent attempt's conversation.
        command += ["--resume", fork_from, "--fork-session", "--session-id", session]
    else:
        command += ["--resume", session] if resume else ["--session-id", session]
    run = Run()
    events = directory / backend.EVENTS
    with events.open("a") as log:
        log.write(json.dumps({"type": "vizier.invocation", "session_id": session, "model": model,
                              "reasoning_effort": effort, "resume": resume, "forked_from": fork_from,
                              "started_at": now()}) + "\n")
        log.flush()
        # Same process group as this wrapper: the executor's group stop owns it.
        try:
            process = subprocess.Popen(command, cwd=cwd, env=environment(backend_name, trusted=mode == TRUSTED),
                                       stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                       stderr=subprocess.PIPE, text=True, bufsize=1)
        except OSError as error:
            raise OperationalFailure("claude", command[:1], f"Claude Code could not start: {error}") from error
        captured: list[str] = []
        reader = threading.Thread(target=lambda: captured.append(process.stderr.read()), daemon=True)
        reader.start()
        try:
            process.stdin.write(prompt)
            process.stdin.close()
        except BrokenPipeError:
            pass
        for line in process.stdout:
            log.write(line if line.endswith("\n") else line + "\n")
            log.flush()
            try:
                event = json.loads(line)
            except ValueError:
                continue
            if not isinstance(event, dict):
                continue
            run.events.append(event)
            render(event, stream)
            if run.init is None and event.get("type") == "system" and event.get("subtype") == "init":
                run.init = event
                run.isolation = backend.isolation_errors(event, model=model, tools=tools,
                                                         permission_mode=permission_mode)
                if run.isolation:
                    process.terminate()  # Before the model acts on a mis-scoped session.
                    try:
                        process.wait(timeout=10)
                    except subprocess.TimeoutExpired:
                        process.kill()
                    break
        run.returncode = process.wait()
        reader.join(timeout=5)
    run.stderr = "".join(captured)[-4000:]
    if run.init is None and not run.isolation:
        run.isolation = ["no init event; isolation could not be confirmed"] if run.returncode == 0 else []
    return run


def finish(run: Run, directory: Path, output: Path | None,
           backend_name: str = "claude") -> int:
    """Isolation is operational; usage limits are capacity; the rest is model failure."""
    if run.isolation:
        print("Claude isolation check failed: " + "; ".join(run.isolation), file=sys.stderr)
        return OPERATIONAL_EXIT
    if (login := backend.authentication_error(run.events, run.stderr)) is not None:
        print("Claude authentication failed: " + login, file=sys.stderr)
        return OPERATIONAL_EXIT
    limit = backend.capacity(run.events, run.stderr)
    if limit:
        write_json(directory / "claude-capacity.json", {**limit, "observed_at": now()})
        # Record against the channel this run actually spent, so a gateway
        # lane never holds the subscription and vice versa.
        backend.record_capacity_hold(limit, profiles.credential_channel(backend_name) or 'anthropic')
        print(f"{backend.CAPACITY_MARKER} {limit['kind']}: {limit['message']}", flush=True)
        return 1
    if run.returncode != 0 or not backend.succeeded(run.result):
        print(f"claude exited {run.returncode}: {run.stderr[-2000:]}", file=sys.stderr)
        return run.returncode or 1
    if output is not None:
        output.write_text(backend.unfenced(run.result["result"]))
    return 0


def goal_status(run: Run, session: str) -> dict:
    status = {**backend.goal_status(run.events), "evidence": "stream"}
    if status["status"] == "unverified" and (path := backend.transcript(session)) is not None:
        recorded = backend.goal_status(backend.read_events(path))
        if recorded["status"] != "unverified":
            status = {**recorded, "evidence": "transcript"}
    return status


def edit(job_json: Path, result_json: Path) -> int:
    environ = os.environ
    # The job names the backend it was assigned; the harness honours the
    # operator's binding rather than reading a backend from the environment.
    job = json.loads(job_json.read_text()) if job_json.is_file() else {}
    backend_name = (job.get("runtime") or {}).get("backend", "claude")
    prompt_path = Path(environ.get("VIZIER_CARD_AGENT_PROMPT_PATH", ""))
    thread_path = Path(environ.get("VIZIER_CARD_AGENT_THREAD_PATH", ""))
    goal_status_path = Path(environ.get("VIZIER_CARD_AGENT_GOAL_STATUS_PATH", ""))
    goal_file = Path(environ.get("VIZIER_CARD_AGENT_GOAL_FILE") or SCRIPTS / "card-agent-goal-v1.txt")
    model, effort = environ.get("VIZIER_CARD_AGENT_MODEL"), environ.get("VIZIER_CARD_AGENT_REASONING_EFFORT")
    mode = environ.get("VIZIER_CARD_AGENT_SANDBOX", "workspace-write")
    if not job_json.is_file() or not prompt_path.is_file():
        print("card job and rendered prompt are required", file=sys.stderr)
        return 2
    if not environ.get("VIZIER_CARD_AGENT_THREAD_PATH") or not environ.get("VIZIER_CARD_AGENT_GOAL_STATUS_PATH"):
        print("card thread and goal status paths are required", file=sys.stderr)
        return 2
    if not model or mode not in {"workspace-write", "read-only"}:
        print("Claude editors require a trusted model and a bounded sandbox", file=sys.stderr)
        return 2
    objective = goal_file.read_text().strip()
    if not objective or len(objective) > GOAL_LIMIT:
        print(f"goal objective must contain between 1 and {GOAL_LIMIT} characters", file=sys.stderr)
        return 2
    cwd = Path.cwd()
    try:
        print(json.dumps(require_sandbox(cwd, mode, check_target=mode == "workspace-write", backend="claude")))
    except OperationalFailure as error:
        print(str(error), file=sys.stderr)
        return OPERATIONAL_EXIT
    session, directory = str(uuid.uuid4()), thread_path.parent
    fork = None
    if parent := environ.get("VIZIER_CARD_AGENT_PARENT_ATTEMPT"):
        # A missing or unreadable parent session only costs the earlier context.
        try:
            fork = session_fork.stage_claude(parent, job["job_id"], cwd)
            reason = "no session from the parent attempt's worktree on this host"
        except (OSError, ValueError, KeyError) as error:
            fork, reason = None, str(error)[:500]
        print(json.dumps({"event": "session-fork", "parent": parent, "from": fork["session"],
                          "prior_cwd": fork["cwd"]} if fork else
                         {"event": "session-fork-unavailable", "parent": parent, "reason": reason}))
    write_json(thread_path, {"thread_id": session, "backend": backend_name, "events": backend.EVENTS,
                             "model": model, "reasoning_effort": effort,
                             **({"forked_from": fork["session"]} if fork else {})})
    instructions = "\n\n".join(filter(None, (
        session_fork.continuation_note(fork["cwd"], cwd) if fork else None,
        repository_instructions(cwd),
        "# Card job\n\nThe executor installed a /goal for this card job. The job instructions "
        "below are mandatory parts of that goal. An evaluator grades it, so you have no goal "
        "to mark. When the goal is met, end with only the terminal JSON result as your final "
        "message.\n\n" + prompt_path.read_text(),
    )))
    tools = backend.EDITOR_TOOLS if mode == "workspace-write" else backend.REVIEW_TOOLS
    try:
        run = run_claude(cwd=cwd, prompt=f"/goal {objective}\n", model=model, effort=effort, session=session,
                         backend_name=backend_name,
                         resume=False, directory=directory, mode=mode, tools=tools,
                         permission_mode="acceptEdits" if mode == "workspace-write" else "default",
                         system_prompt=instructions, fork_from=fork["session"] if fork else None)
    finally:
        if fork:
            # The fork has its own transcript; keep the parent's session id unique.
            Path(fork["copy"]).unlink(missing_ok=True)
    status = goal_status(run, session)
    write_json(goal_status_path, {"thread_id": session,
                                  "goal": {**status, "objective": objective,
                                           "backend": backend_name}})
    code = finish(run, directory, result_json, backend_name)
    if code:
        return code
    try:
        result = json.loads(result_json.read_text())
    except (OSError, ValueError):
        return 0  # The runner owns the one bounded format correction.
    terminal = isinstance(result, dict) and result.get("decision") in TERMINAL_DECISIONS
    if status["status"] != "complete" and not terminal:
        print(f"completed card result left goal {status['status']}: {status.get('reason', '')}", file=sys.stderr)
        return 1
    return 0


def execute(arguments: argparse.Namespace) -> int:
    prompt = sys.stdin.read()
    cwd, thread_path = Path.cwd(), arguments.thread
    directory = thread_path.parent
    backend_name = arguments.backend
    if arguments.resume:
        recorded = json.loads(thread_path.read_text())
        if (not profiles.uses_claude_harness(recorded.get("backend"))
                or recorded.get("thread_id") != arguments.resume):
            print("resume requires this attempt's recorded Claude session", file=sys.stderr)
            return 2
        # Resume continues the session the attempt records, not the host's
        # current selection, so a rebound role still reaches its own thread.
        backend_name = recorded["backend"]
        session = arguments.resume
    else:
        session = str(uuid.uuid4())
        write_json(thread_path, {"thread_id": session, "backend": backend_name, "events": backend.EVENTS,
                                 "model": arguments.model, "reasoning_effort": arguments.effort})
    tools = () if arguments.no_tools else (
        backend.REVIEW_TOOLS if arguments.mode == "read-only" else backend.EDITOR_TOOLS)
    permission = {"read-only": "default", TRUSTED: "bypassPermissions"}.get(arguments.mode, "acceptEdits")
    writable = tuple(arguments.writable)
    if writable and (arguments.mode != "workspace-write"
                     or any(not path.is_absolute() or not path.is_dir() for path in writable)):
        print("--writable needs workspace-write and existing absolute directories", file=sys.stderr)
        return 2
    common = dict(cwd=cwd, model=arguments.model, effort=arguments.effort, session=session,
                  directory=directory, mode=arguments.mode, permission_mode=permission,
                  writable=writable, backend_name=backend_name)
    if arguments.clear_goal and arguments.resume:
        # A correction is not another goal attempt; drop any goal still active.
        cleared = run_claude(prompt="/goal clear\n", resume=True, tools=(), **common)
        if cleared.isolation or backend.capacity(cleared.events, cleared.stderr):
            return finish(cleared, directory, None, backend_name)
    run = run_claude(prompt=prompt, resume=bool(arguments.resume), tools=tools,
                     system_prompt=None if arguments.resume else repository_instructions(cwd), **common)
    return finish(run, directory, arguments.output, backend_name)


def probe_passed(run: Run) -> bool:
    """The Bash tool result itself, not the model's reply, must carry the marker."""
    bash = {block.get("id") for event in run.events if event.get("type") == "assistant"
            for block in (event.get("message") or {}).get("content") or []
            if isinstance(block, dict) and block.get("type") == "tool_use" and block.get("name") == "Bash"}
    return any(
        isinstance(block, dict) and block.get("type") == "tool_result" and block.get("tool_use_id") in bash
        and not block.get("is_error") and "vizier-sandbox-ok" in json.dumps(block.get("content"))
        for event in run.events if event.get("type") == "user"
        for block in (event.get("message") or {}).get("content") or [])


def verify_sandbox(arguments: argparse.Namespace) -> int:
    """Live canary on the subscription: the installed CLI must run each probe
    inside its policy."""
    base = (arguments.state_dir or Path.home() / ".cache" / "vizier-claude-verify").resolve() / str(uuid.uuid4())
    report = {"contract": "claude-sandbox-verification-v1", "model": arguments.model, "state": str(base),
              "modes": {}}
    for mode in ("workspace-write", "read-only"):
        root = base / mode
        cwd = root / "worktree"
        cwd.mkdir(parents=True)
        command = shlex.join(("python3", "-c", claude_probe(mode, mode == "workspace-write")))
        run = run_claude(cwd=cwd, prompt=("Run exactly this shell command once with the Bash tool, then "
                                          "reply with its final output line only:\n" + command),
                         model=arguments.model, effort=arguments.effort, session=str(uuid.uuid4()),
                         resume=False, directory=root, mode=mode, tools=("Bash",),
                         permission_mode="acceptEdits" if mode == "workspace-write" else "default",
                         stream=sys.stderr)
        report["modes"][mode] = {"passed": probe_passed(run) and not run.isolation, "isolation": run.isolation,
                                 "claude_code_version": (run.init or {}).get("claude_code_version"),
                                 "cost_usd": (run.result or {}).get("total_cost_usd")}
    report["passed"] = all(value["passed"] for value in report["modes"].values())
    print(json.dumps(report, indent=2))
    return 0 if report["passed"] else 1


def main(argv: list[str]) -> int:
    if len(argv) == 2 and argv[0] not in {"exec", "verify-sandbox"}:
        return edit(Path(argv[0]), Path(argv[1]))
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    commands = parser.add_subparsers(dest="command", required=True)
    one = commands.add_parser("exec", help="one terminal answer from prompt on stdin")
    one.add_argument("--model", required=True)
    one.add_argument("--effort")
    one.add_argument("--mode", choices=("read-only", "workspace-write", TRUSTED), required=True)
    one.add_argument("--output", type=Path, required=True)
    one.add_argument("--thread", type=Path, required=True)
    one.add_argument("--resume")
    one.add_argument("--no-tools", action="store_true")
    one.add_argument("--clear-goal", action="store_true")
    # An integrator commits, so its worktree's shared git directory is writable too.
    one.add_argument("--writable", type=Path, action="append", default=[])
    one.add_argument("--backend", default="claude",
                     help="the Claude-harness backend this attempt runs as")
    one.add_argument("stdin", choices=("-",))
    verify = commands.add_parser("verify-sandbox", help="live probe of the installed CLI's sandbox (subscription usage)")
    verify.add_argument("--model", default="claude-haiku-4-5")
    verify.add_argument("--effort")
    verify.add_argument("--state-dir", type=Path)
    arguments = parser.parse_args(argv)
    return execute(arguments) if arguments.command == "exec" else verify_sandbox(arguments)


if __name__ == "__main__":
    try:
        raise SystemExit(main(sys.argv[1:]))
    except OperationalFailure as error:
        print(f"claude agent paused: {error}", file=sys.stderr)
        raise SystemExit(OPERATIONAL_EXIT) from error
