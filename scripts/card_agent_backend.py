"""Launch shapes and stream readers for the trusted model backends.

Profiles decide which backend a role uses; this module only turns that
decision into a command and reads what the backend reported. Codex shapes are
unchanged. Claude runs through card-agent-claude.py, which records the
stream-json events that usage, goal and capacity evidence come from.
"""

from __future__ import annotations

import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import time

import card_agent_profiles as profiles

SCRIPTS = Path(__file__).resolve().parent
CODEX_AGENT = SCRIPTS / "card-agent-codex.sh"
# Codex hands a running command back to the model after 30 seconds and the model
# polls it, and every poll is a model call that re-reads the whole context. Of
# 519M Sol input tokens measured on 2026-09-19, 178M were polls: 208 calls on
# `gates` in one review, 259 in one integration. A script may run longer only
# when this limit is raised, and the model asks for a long wait only when told
# to: with both, a 100 second command costs three calls instead of five, and a
# ten minute gate still costs three.
CODEX_WAIT_CONFIG = "features.code_mode.default_exec_yield_time_ms=1800000"
CODEX_WAIT_GUIDANCE = (
    "Waiting is not free: each call you make while a command runs re-reads your whole context. When "
    "exec_command returns and the command is still running, wait for it with one write_stdin call with empty "
    "chars and yield_time_ms: 1800000. It returns with the output when the command exits, or after about five "
    "minutes if it is still running: the harness caps the wait there whatever you ask for. A gate run needs "
    "several such waits and that is expected. Do not poll on a 30 second yield and never start a second copy "
    "of a running command.\n")
CLAUDE_AGENT = SCRIPTS / "card-agent-claude.py"
# An OpenAI-compatible gateway needs its provider named explicitly. Every Codex
# launch passes --ignore-user-config, so a config.toml that would otherwise
# point at the gateway is discarded and the run falls back to api.openai.com.
GATEWAY_ENVIRONMENT = (
    "VIZIER_CARD_AGENT_GATEWAY_HOME", "VIZIER_CARD_AGENT_GATEWAY_KEY_FILE",
    "VIZIER_CARD_AGENT_GATEWAY_PROVIDER", "VIZIER_CARD_AGENT_GATEWAY_BASE_URL",
    "VIZIER_CARD_AGENT_GATEWAY_ANTHROPIC_BASE_URL",
)
GATEWAY_PROVIDER = "openrouter"
# Codex posts to the OpenAI-shaped path; Claude Code appends /v1/messages to
# its Anthropic-shaped base, so the two harnesses name the gateway differently.
GATEWAY_BASE_URL = "https://openrouter.ai/api/v1"
GATEWAY_ANTHROPIC_BASE_URL = "https://openrouter.ai/api"
GATEWAY_DISPLAY_NAME = "OpenRouter"
# The gateway model slug keeps its leading ~. Codex only accepts that spelling;
# the bare slug is rejected by the provider as an invalid model ID.
GATEWAY_MODEL_PREFIX = "~"
EVENTS = "claude-events.jsonl"
# Tools a sandboxed Claude editor or reviewer may use. Task/Agent would start
# unmetered models; WebFetch and WebSearch bypass the Bash network sandbox.
EDITOR_TOOLS = ("Bash", "Read", "Edit", "Write", "Glob", "Grep")
REVIEW_TOOLS = ("Bash", "Read", "Glob", "Grep")
SUPERVISOR_DENIED_TOOLS = ("Task", "Agent", "WebFetch", "WebSearch")
# Claude Code memory, CLAUDE.md discovery and skills must not leak into
# pipeline models. Advisor calls, workflows and refusal fallback would run a
# model the receipt does not name; background tasks would outlive the turn.
ISOLATED_ENVIRONMENT = {
    "CLAUDE_CODE_DISABLE_AUTO_MEMORY": "1",
    "CLAUDE_CODE_DISABLE_CLAUDE_MDS": "1",
    "CLAUDE_CODE_DISABLE_BUNDLED_SKILLS": "1",
    "CLAUDE_CODE_DISABLE_ADVISOR_TOOL": "1",
    "CLAUDE_CODE_DISABLE_WORKFLOWS": "1",
    "CLAUDE_CODE_DISABLE_REFUSAL_FALLBACK": "1",
    "CLAUDE_CODE_DISABLE_FAST_MODE": "1",
    "CLAUDE_CODE_DISABLE_BACKGROUND_TASKS": "1",
    "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1",
    "DISABLE_AUTOUPDATER": "1",
}
# Claude's Bash tool stops a command after 2 minutes unless the model asks
# for more, and never allows more than 10. Codex had no per-command limit,
# and a cold Cargo check can take longer. Job and turn deadlines still bound
# every run.
BASH_TIMEOUTS = {"BASH_DEFAULT_TIMEOUT_MS": "600000", "BASH_MAX_TIMEOUT_MS": "3600000"}
# Present, these would move Claude Code off the subscription onto API billing.
API_BILLING_ENVIRONMENT = ("ANTHROPIC_API_KEY", "ANTHROPIC_AUTH_TOKEN")
PASSTHROUGH_ENVIRONMENT = (
    "VIZIER_CARD_AGENT_BINDINGS", "VIZIER_CARD_AGENT_HOST",
    "VIZIER_CLAUDE_PATH", "VIZIER_SRT_PATH", "VIZIER_CLAUDE_CAPACITY_HOLD",
    # The gateway's home, provider and credential file are operator
    # configuration, like the Claude path and capacity override above. The key
    # itself is never passed: only the file the auth command reads.
    *GATEWAY_ENVIRONMENT,
)
# One Claude subscription serves every local worker and the supervisor, so a
# usage limit seen by any of them holds new Claude work on this host until reset.
CAPACITY_FALLBACK_SECONDS = 900
CAPACITY_BUFFER_SECONDS = 120
USAGE_LIMIT = re.compile(r"\bhit your\b.*\blimit\b", re.IGNORECASE)
TRANSIENT_LIMIT = re.compile(
    r"temporarily limiting requests|rate.?limit(ed)?\b.*not your usage limit|overloaded", re.IGNORECASE)
CAPACITY_MARKER = "ERROR: Claude capacity:"
# Claude sometimes wraps its terminal JSON in one markdown fence. Codex's
# last-message file never did, and the deterministic parsers cannot read it.
TERMINAL_FENCE = re.compile(r"\A\s*```[A-Za-z0-9_+-]*[ \t]*\r?\n(?P<body>.*?)\r?\n?```\s*\Z", re.DOTALL)
AUTHENTICATION = re.compile(r"Not logged in|Please run /login|invalid_api_key|could not resolve authentication",
                            re.IGNORECASE)


def backend_of(job_or_execution: dict) -> str:
    execution = job_or_execution.get("runtime", job_or_execution)
    value = execution.get("backend") if isinstance(execution, dict) else None
    if value not in profiles.BACKENDS:
        raise ValueError("resolved execution requires an explicit backend")
    return value


def gateway_configuration(environ: dict[str, str] | None = None) -> dict[str, str]:
    """The operator's gateway provider, home and credential file.

    Read from the trusted wrapper's environment, never from a job: a job must
    not be able to choose the provider, the base URL or the credential a run
    authenticates with.
    """
    environ = os.environ if environ is None else environ
    home = environ.get("VIZIER_CARD_AGENT_GATEWAY_HOME", "")
    key_file = environ.get("VIZIER_CARD_AGENT_GATEWAY_KEY_FILE", "")
    provider = environ.get("VIZIER_CARD_AGENT_GATEWAY_PROVIDER") or GATEWAY_PROVIDER
    base_url = environ.get("VIZIER_CARD_AGENT_GATEWAY_BASE_URL") or GATEWAY_BASE_URL
    if not home or not key_file:
        raise ValueError(
            "the gateway backend requires VIZIER_CARD_AGENT_GATEWAY_HOME and "
            "VIZIER_CARD_AGENT_GATEWAY_KEY_FILE"
        )
    for name, value in (("home", home), ("key file", key_file)):
        path = Path(value)
        if not path.is_absolute() or not path.exists() or path.is_symlink():
            raise ValueError(f"gateway {name} must be an absolute non-symlink path")
    if not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9._-]{0,63}", provider):
        raise ValueError("gateway provider name is not a valid config key")
    if not base_url.startswith("https://"):
        raise ValueError("gateway base URL must use https")
    return {"home": home, "key_file": key_file, "provider": provider, "base_url": base_url}


def gateway_arguments(environ: dict[str, str] | None = None) -> list[str]:
    """Config arguments that name the gateway provider to a Codex launch."""
    configuration = gateway_configuration(environ)
    provider = configuration["provider"]
    # The auth command is a fixed argv that reads the key file; the key itself
    # never enters the model's environment or the job.
    table = (
        'model_providers.%s={name="%s",base_url="%s",wire_api="responses",'
        'auth={command="cat",args=["%s"]}}'
    ) % (provider, GATEWAY_DISPLAY_NAME, configuration["base_url"], configuration["key_file"])
    return [
        "--config", f"model_provider={json.dumps(provider)}",
        "--config", table,
    ]


def claude_path() -> str:
    # launchd PATHs usually omit the native installer's ~/.local/bin.
    installed = Path.home() / ".local/bin/claude"
    return (os.environ.get("VIZIER_CLAUDE_PATH") or shutil.which("claude")
            or (str(installed) if installed.exists() else "claude"))


def cli_version(backend: str) -> str:
    executable = claude_path() if profiles.uses_claude_harness(backend) else "codex"
    if shutil.which(executable) is None:
        raise ValueError(f"{backend} CLI is not on PATH")
    result = subprocess.run((executable, "--version"), check=True, text=True,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, timeout=30)
    return result.stdout.strip()


def editor_agent(job: dict) -> Path:
    return CLAUDE_AGENT if profiles.uses_claude_harness(backend_of(job)) else CODEX_AGENT


def review_command(profile, output: Path, thread: Path, environment_config: str) -> list[str]:
    """One read-only terminal answer; Codex keeps its exact historical argv."""
    if profiles.uses_claude_harness(profile.backend):
        return [sys.executable, str(CLAUDE_AGENT), "exec", "--model", profile.model,
                "--effort", profile.reasoning_effort, "--mode", "read-only",
                "--backend", profile.backend,
                "--output", str(output), "--thread", str(thread), "-"]
    return [
        "codex", "exec", "--model", profile.model,
        "--config", f"model_reasoning_effort={profile.reasoning_effort}",
        "--sandbox", "read-only", "--ignore-user-config", "--skip-git-repo-check",
        "--config", "shell_environment_policy.inherit=none",
        "--config", environment_config,
        *gateway_arguments_for(profile.backend),
        "--output-last-message", str(output), "--color", "never", "-",
    ]


def gateway_arguments_for(backend: str) -> list[str]:
    """Gateway config for a Codex-harness backend, and nothing for plain Codex."""
    return gateway_arguments() if backend == "openrouter" else []


def resume_command(command: list[str], thread: str, output: Path) -> list[str] | None:
    """Continue the original read-only review thread with its exact limits."""
    command = list(command)
    if command[:2] == ["codex", "exec"] and command[-1] == "-" and "--output-last-message" in command:
        resume = command[:-1]
        resume[resume.index("--output-last-message") + 1] = str(output)
        return resume + ["resume", thread, "-"]
    if (len(command) > 3 and Path(command[1]).name == CLAUDE_AGENT.name and command[2] == "exec"
            and command[-1] == "-" and "--output" in command and "--resume" not in command):
        resume = command[:-1]
        resume[resume.index("--output") + 1] = str(output)
        return resume + ["--resume", thread, "-"]
    return None


def correction_command(job: dict, paths: dict[str, Path], thread: str, environment_config: str) -> tuple:
    """One same-thread terminal JSON correction with no further tool use."""
    if profiles.uses_claude_harness(backend_of(job)):
        return (sys.executable, str(CLAUDE_AGENT), "exec", "--model", job["model"],
                "--effort", job["reasoning_effort"], "--mode", "read-only", "--no-tools",
                "--clear-goal", "--backend", backend_of(job),
                "--output", str(paths["result"]), "--thread", str(paths["thread"]),
                "--resume", thread, "-")
    return (
        "codex", "exec", "--model", job["model"], "--sandbox", "read-only",
        "--skip-git-repo-check", "--ignore-user-config",
        "--config", "features.goals=true",
        "--config", f"model_reasoning_effort={job['reasoning_effort']}",
        "--config", "sandbox_workspace_write.network_access=false",
        "--config", "shell_environment_policy.inherit=none",
        "--config", environment_config,
        *gateway_arguments_for(backend_of(job)),
        "--output-last-message", str(paths["result"]), "--color", "never",
        "resume", thread, "-",
    )


def read_events(path: Path) -> list[dict]:
    events = []
    if not path.is_file():
        return events
    with path.open("rb") as stream:
        for line in stream:
            try:
                event = json.loads(line)
            except (ValueError, UnicodeDecodeError):
                continue
            if isinstance(event, dict):
                events.append(event)
    return events


def stop_hook_feedback(event: dict) -> str | None:
    """Claude streams a rejected /goal stop as an injected user message."""
    if event.get("type") != "user":
        return None
    content = (event.get("message") or {}).get("content")
    texts = [content] if isinstance(content, str) else [
        block.get("text") for block in content or [] if isinstance(block, dict) and block.get("type") == "text"]
    for text in texts:
        if isinstance(text, str) and text.lstrip().startswith("Stop hook feedback:"):
            return text.rsplit("]: ", 1)[-1].strip() if "]: " in text else text.strip()
    return None


def goal_verdict(event: dict) -> dict | None:
    """A graded /goal outcome. Install and clear sentinels are not verdicts."""
    attachment = event.get("attachment") if event.get("type") == "attachment" else None
    if isinstance(attachment, dict) and attachment.get("type") == "goal_status":
        if attachment.get("sentinel") or type(attachment.get("met")) is not bool:
            return None
        status = "complete" if attachment["met"] else "blocked" if attachment.get("failed") else "active"
        return {"status": status, "reason": str(attachment.get("reason") or "")[:2000]}
    feedback = stop_hook_feedback(event)
    if feedback is not None:
        return {"status": "active", "reason": feedback[:2000]}
    return None


def goal_status(events: list[dict]) -> dict:
    verdicts = [verdict for event in events if (verdict := goal_verdict(event))]
    if not verdicts:
        return {"status": "unverified", "reason": "no graded /goal verdict was observed"}
    return verdicts[-1]


def transcript(session: str) -> Path | None:
    """Claude may record the authoritative goal_status only in its transcript."""
    root = Path(os.environ.get("CLAUDE_CONFIG_DIR") or Path.home() / ".claude") / "projects"
    matches = list(root.glob(f"*/{session}.jsonl")) if re.fullmatch(r"[0-9a-f-]{36}", session) else []
    return matches[0] if len(matches) == 1 else None


def last_result(events: list[dict]) -> dict | None:
    results = [event for event in events if event.get("type") == "result"]
    return results[-1] if results else None


def succeeded(result: dict | None) -> bool:
    return bool(result) and result.get("subtype") == "success" and not result.get("is_error") and isinstance(
        result.get("result"), str)


def unfenced(text: str) -> str:
    """Unwrap one markdown fence around terminal JSON, changing nothing else.

    A fenced terminal result costs the single bounded format correction on a
    mechanical problem and hides the real validation error behind a parse
    failure. Only a fence whose body is valid JSON is unwrapped.
    """
    match = TERMINAL_FENCE.match(text)
    if match is None:
        return text
    body = match.group("body")
    try:
        json.loads(body)
    except ValueError:
        return text
    return body


def capacity(events: list[dict], stderr: str = "") -> dict | None:
    """Usage limits and throttling are operational, never model failures."""
    reset = None
    texts = [stderr]
    for event in events:
        if event.get("type") == "rate_limit_event" and isinstance(event.get("rate_limit_info"), dict):
            reset = event["rate_limit_info"].get("resetsAt", reset)
        if event.get("type") == "error" and isinstance(event.get("message"), str):
            texts.append(event["message"])
        if event.get("type") == "result" and (event.get("is_error") or event.get("subtype") != "success"):
            texts.append(event.get("result") if isinstance(event.get("result"), str) else "")
            texts.extend(item for item in event.get("errors") or [] if isinstance(item, str))
            if event.get("api_error_status") in (429, 529):
                texts.append(f"api error status {event['api_error_status']}")
    for text in texts:
        if not text:
            continue
        if USAGE_LIMIT.search(text):
            return {"kind": "usage-limit", "message": text.strip()[:2000], "resets_at": reset}
        if TRANSIENT_LIMIT.search(text) or re.search(r"api error status (429|529)", text):
            return {"kind": "throttled", "message": text.strip()[:2000], "resets_at": reset}
    return None


CODEX_AT_CAPACITY = re.compile(r"Selected model is at capacity", re.IGNORECASE)
CODEX_AT_CAPACITY_SECONDS = 600
# A Codex login the provider stopped accepting ends every new session in seconds. A running session whose
# account was switched under it reports the refused token refresh and its websocket's 401 instead.
CODEX_UNAUTHORIZED = re.compile(r"unexpected status 401 Unauthorized|websocket: HTTP error: 401 Unauthorized"
                                r"|access token could not be refreshed", re.IGNORECASE)
# "... or try again at Sep 26th, 2026 6:27 PM." The CLI renders the reset in the host's local time.
CODEX_RESET_AT = re.compile(r"try again at (?P<month>[A-Z][a-z]{2})[a-z]* (?P<day>\d{1,2})(?:st|nd|rd|th)?, "
                            r"(?P<year>\d{4}) (?P<hour>\d{1,2}):(?P<minute>\d{2}) ?(?P<half>[AP]M)", re.IGNORECASE)
CODEX_RESET_CLOCK = re.compile(r"try again at (?P<hour>\d{1,2}):(?P<minute>\d{2}) ?(?P<half>[AP]M)", re.IGNORECASE)
CODEX_RESET_IN = re.compile(r"try again in (?P<count>\d+) ?(?P<unit>second|minute|hour|day)s?", re.IGNORECASE)


def codex_reset(text: str, now: float) -> float | None:
    """When a Codex usage limit resets, read from its message; None when it names no time."""
    found = CODEX_RESET_AT.search(text)
    if found:
        hour = int(found["hour"]) % 12 + (12 if found["half"].upper() == "PM" else 0)
        try:
            stamp = time.strptime(f"{found['year']} {found['month'][:3].title()} {found['day']} {hour}:{found['minute']}",
                                  "%Y %b %d %H:%M")
        except ValueError:
            return None
        return time.mktime(stamp)
    found = CODEX_RESET_CLOCK.search(text)
    if found:
        # A time without a date is its next occurrence.
        hour = int(found["hour"]) % 12 + (12 if found["half"].upper() == "PM" else 0)
        local = time.localtime(now)
        stamp = time.mktime((local.tm_year, local.tm_mon, local.tm_mday, hour, int(found["minute"]), 0, 0, 0, -1))
        return stamp if stamp > now else time.mktime(
            (local.tm_year, local.tm_mon, local.tm_mday + 1, hour, int(found["minute"]), 0, 0, 0, -1))
    found = CODEX_RESET_IN.search(text)
    if found:
        return now + int(found["count"]) * {"second": 1, "minute": 60, "hour": 3600, "day": 86400}[
            found["unit"].lower()]
    return None


def codex_capacity(text: str, now: float | None = None) -> dict | None:
    """A Codex turn that ended on the provider's capacity, read from the end of its log.

    "Selected model is at capacity" lasts minutes and "You've hit your usage
    limit" until a reset. Neither says anything about the work. On 2026-09-19
    an integration's first attempt died on the former after 67 minutes and the
    next two died on it within the same minute, three of six attempts gone.
    """
    now = time.time() if now is None else now
    found = CODEX_AT_CAPACITY.search(text)
    if found:
        return {"kind": "usage-limit", "message": found.group(0), "resets_at": now + CODEX_AT_CAPACITY_SECONDS}
    usage = USAGE_LIMIT.search(text)
    reset = codex_reset(text[usage.start():], now) if usage else None
    if reset is not None:
        # A stated reset outlasts a refused login in the same log. On 2026-09-29 at 21:37 an exhausted account
        # also revoked its token: read as a 401 first, the four-day limit became a 15-minute hold.
        return {"kind": "usage-limit", "message": text[max(0, usage.start() - 20):usage.end() + 160].strip(),
                "resets_at": reset}
    found = CODEX_UNAUTHORIZED.search(text)
    if found:
        # On 2026-09-25 from 22:38 every new Codex session got 401: a 23-minute review, an 845k-token editor
        # and six integrator attempts ended in five minutes while the driver kept launching into it. The
        # message names no reset, so the hold re-probes the login after the fallback.
        # Only the status: the provider's text goes on to quote the refused key.
        return {"kind": "authentication", "message": "Codex login refused: " + found.group(0), "resets_at": None}
    found = USAGE_LIMIT.search(text)
    if found:
        # Without the stated reset the hold fell back to 15 minutes: on 2026-09-25 a limit that reset 33 hours
        # later would have let every Codex launch fail and park its packet in the meantime.
        return {"kind": "usage-limit", "message": text[max(0, found.start() - 20):found.end() + 160].strip(),
                "resets_at": codex_reset(text[found.start():], now)}
    return None


def codex_auth_path(environ=None) -> Path:
    """The shared Codex login every session on this host loads at start."""
    environ = os.environ if environ is None else environ
    return Path(environ.get("CODEX_HOME") or Path.home() / ".codex") / "auth.json"


def codex_login_replaced(limit: dict | None, started_at: float, environ=None) -> bool:
    """Whether a refused login names only a session's own stale credential: the shared login was rewritten
    after the session loaded it.

    A `codex login` invalidates the OAuth token of every session started before it; each dies with a 401 on
    its next refresh or reconnect, while sessions started after it authenticate. After the 21:36 login on
    staging those deaths came one by one, and each re-armed the channel's hold, so no Codex work started
    although the login was good. Such a refusal says nothing about a new session. If the new login is itself
    bad, the next session, started after the rewrite, still holds."""
    if not limit or limit.get("kind") != "authentication":
        return False
    try:
        return codex_auth_path(environ).stat().st_mtime > started_at
    except OSError:
        return False


def capacity_hold_path(channel: str = "anthropic") -> Path:
    """Where one credential channel's hold lives.

    The Anthropic path keeps its historical name and its override variable so
    existing deployments and operators keep working unchanged; other channels
    get their own file beside it.
    """
    if channel == "anthropic":
        return Path(os.environ.get("VIZIER_CLAUDE_CAPACITY_HOLD")
                    or Path.home() / ".vizier" / "claude-capacity-hold.json")
    override = os.environ.get(f"VIZIER_{channel.upper()}_CAPACITY_HOLD")
    return Path(override) if override else Path.home() / ".vizier" / f"{channel}-capacity-hold.json"


def capacity_hold(channel: str | None = "anthropic", now: float | None = None) -> dict | None:
    """The active host-wide hold for one credential channel, if any."""
    if channel is None:
        # A backend that spends no shared credential is never held.
        return None
    try:
        value = json.loads(capacity_hold_path(channel).read_text())
    except (OSError, ValueError):
        return None
    until = value.get("until") if isinstance(value, dict) else None
    now = time.time() if now is None else now
    return value if type(until) in (int, float) and until > now else None


def record_capacity_hold(limit: dict | None, channel: str = "anthropic",
                         now: float | None = None) -> dict | None:
    """Hold new work on one channel until a usage limit resets.

    Throttling is not held: only a real usage limit, or a login the provider
    refuses, means the credential cannot serve new work. The channel is recorded so a reader can tell which quota it names.
    """
    if not limit or limit.get("kind") not in {"usage-limit", "authentication"}:
        return None
    now = time.time() if now is None else now
    reset = limit.get("resets_at")
    until = (reset + CAPACITY_BUFFER_SECONDS if type(reset) in (int, float) and reset > now
             else now + CAPACITY_FALLBACK_SECONDS)
    # A hold is never shortened. On 2026-09-29 a review recorded the openai limit's four-day reset and seven
    # seconds later an editor's refused login replaced it with a 15-minute fallback, after which the driver
    # would have launched every Codex packet into the exhausted account again.
    active = capacity_hold(channel, now)
    if active is not None and active["until"] >= until:
        return active
    value = {"until": until, "kind": limit["kind"], "channel": channel,
             "message": str(limit.get("message", ""))[:500], "observed_at": now}
    path = capacity_hold_path(channel)
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(path.name + f".{os.getpid()}.tmp")
    temporary.write_text(json.dumps(value, indent=2) + "\n")
    temporary.replace(path)
    return value


def adopt_capacity_hold(value: dict | None, channel: str, now: float | None = None) -> dict | None:
    """Keep another host's active hold on a credential this host shares; never shorten one held here.

    Ralph, alpha and the Mac run workers on one Codex account (2026-09-30), and each host keeps its own hold
    file, so a limit an alpha editor met would otherwise leave ralph launching into the exhausted account.
    Returns the hold now in force here, or None.
    """
    now = time.time() if now is None else now
    if (not isinstance(value, dict) or value.get("channel") != channel
            or type(value.get("until")) not in (int, float) or value["until"] <= now
            or value.get("kind") not in {"usage-limit", "authentication"}):
        return capacity_hold(channel, now)
    active = capacity_hold(channel, now)
    if active is not None and active["until"] >= value["until"]:
        return active
    adopted = {key: value[key] for key in ("until", "kind", "channel", "message", "observed_at") if key in value}
    path = capacity_hold_path(channel)
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary = path.with_name(path.name + f".{os.getpid()}.tmp")
    temporary.write_text(json.dumps(adopted, indent=2) + "\n")
    temporary.replace(path)
    return adopted


def authentication_error(events: list[dict], stderr: str = "") -> str | None:
    """A missing login is host configuration, never a model or card failure."""
    texts = [stderr] + [event.get("result") for event in events
                        if event.get("type") == "result" and event.get("is_error")]
    for text in texts:
        if isinstance(text, str) and AUTHENTICATION.search(text):
            return text.strip()[:2000]
    return None


def turn_usage(result: dict) -> dict | None:
    """Codex-shaped supervisor turn counters plus Claude's reported cost."""
    from card_agent_usage import claude_tokens, TOKENS
    totals = dict.fromkeys(TOKENS, 0)
    observed = False
    for value in (result.get("modelUsage") or {}).values():
        tokens = claude_tokens(value, result=True)
        if tokens is None:
            continue
        observed = True
        for key in TOKENS:
            totals[key] += tokens[key]
    if not observed:
        return None
    cost = result.get("total_cost_usd")
    return {**totals, "total_cost_usd": cost if type(cost) in (int, float) else None}


def isolation_errors(init: dict, *, model: str, tools: tuple[str, ...], permission_mode: str) -> list[str]:
    """The init event proves the isolating flags took effect before any work."""
    errors = []
    reported = init.get("model")
    if not isinstance(reported, str) or not re.fullmatch(re.escape(model) + r"(-\d{8})?", reported):
        errors.append(f"model {reported!r} is not {model!r}")
    if init.get("permissionMode") != permission_mode:
        errors.append(f"permission mode {init.get('permissionMode')!r} is not {permission_mode!r}")
    extra = sorted(set(init.get("tools") or []) - set(tools))
    if extra:
        errors.append("unexpected tools: " + ", ".join(extra))
    if init.get("apiKeySource") not in (None, "none"):
        # Pipeline models run on the Claude Code subscription, never API billing.
        errors.append(f"authenticated with an API key ({init.get('apiKeySource')}), not the subscription")
    if init.get("mcp_servers"):
        errors.append("MCP servers are loaded")
    if init.get("plugins"):
        errors.append("plugins are loaded")
    return errors

def main(argv: list[str] | None = None) -> int:
    """The one command the shell wrapper needs: this run's gateway arguments.

    Printed one argument per line so the caller reads them without shell word
    splitting, which would otherwise break the embedded TOML table.
    """
    argv = sys.argv[1:] if argv is None else argv
    if argv != ["gateway-arguments"]:
        print("usage: card_agent_backend.py gateway-arguments", file=sys.stderr)
        return 2
    for argument in gateway_arguments():
        print(argument)
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
