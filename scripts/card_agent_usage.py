"""Sanitized Codex or Claude usage receipts and versioned API-equivalent costs.

Read only the assigned thread's usage/context events. Never export prompts,
tool output, credentials, or the rollout path to the dashboard.
"""
from __future__ import annotations

from collections import Counter, defaultdict
import hashlib
import json
import math
import os
from pathlib import Path
import re

PRICE_VERSION = "openai-standard-2026-09-07"
PRICE_SOURCE = "https://developers.openai.com/api/docs/pricing"
CODEX_BASIS = "Standard API equivalent, not actual Codex subscription billing"
# USD per million: ordinary input, cache reads, cache writes, output.
# A model's row never changes once receipts price it: they carry PRICE_VERSION and `valid_source` requires an exact
# match, so a version bump would orphan every retained receipt. A new model gets a new row under the same version.
# GPT-6 Sol and Luna (2026-09-22) publish input and output only; their cache rows keep the 10% read and 1.25x write
# ratios every OpenAI row here has. GPT-6.1 Sol (2026-09-29, owner-supplied) publishes $2 input, $10 output and $0.10
# cache reads; its write keeps the 1.25x ratio.
RATES = {"gpt-5.6-luna": (.20, .02, .25, 1.20),
         "gpt-5.6-terra": (2, .20, 2.50, 12),
         "gpt-5.6-sol": (4, .40, 5, 20),
         "gpt-6-luna": (.10, .01, .125, .50),
         "gpt-6-sol": (2, .20, 2.50, 10),
         "gpt-6.1-sol": (2, .10, 2.50, 10),
         "gpt-6-astra": (10, 1, 12.50, 50)}
# Gateway models are priced by the gateway, not by OpenAI. The published rate
# for the current binding is $0.15 in / $0.60 out per million with $0.015 cache
# reads. No separate cache-write rate is published, so a write is charged as
# ordinary input rather than invented as a cheaper or dearer band.
GATEWAY_PRICE_VERSION = "openrouter-2026-09-16"
GATEWAY_PRICE_SOURCE = "https://openrouter.ai/api/v1/models"
GATEWAY_BASIS = "OpenRouter published per-token price, not subscription billing"
GATEWAY_RATES = {"~deepseek/deepseek-flash-latest": (.15, .015, .15, .60)}
RATES.update(GATEWAY_RATES)
GATEWAY_SOURCE = "openrouter-rollout"
CLAUDE_SOURCE = "claude-stream"
CLAUDE_PRICE_VERSION = "anthropic-standard-2026-09-10"
CLAUDE_PRICE_SOURCE = "https://platform.claude.com/docs/en/pricing"
CLAUDE_BASIS = "Claude Code reported API-equivalent cost, not subscription billing"
# USD per million: ordinary input, cache reads, 5-minute and 1-hour cache
# writes, output. Only a running invocation is estimated; a completed one uses
# the cost Claude Code reports.
# Claude Opus 5.5 publishes $4 in, $0.20 cache reads and $20 out; its cache writes use the standard 1.25x and 2x
# multipliers of input.
CLAUDE_RATES = {"claude-opus-5-5": (4, .20, 5, 8, 20),
                "claude-opus-5": (5, .50, 6.25, 10, 25),
                "claude-sonnet-5": (2, .20, 2.50, 4, 10),
                "claude-fable-5-1": (10, .25, 12.50, 20, 50),
                "claude-haiku-4-5": (1, .10, 1.25, 2, 5)}
# Claude Code's own helper calls (for example goal grading) are not the
# configured model and carry no reasoning effort of their own.
AUXILIARY = "auxiliary"
CLAUDE_AUXILIARY_PREFIX = "claude-haiku-"
SOURCES = {"codex-rollout": (PRICE_VERSION, PRICE_SOURCE, CODEX_BASIS),
           GATEWAY_SOURCE: (GATEWAY_PRICE_VERSION, GATEWAY_PRICE_SOURCE, GATEWAY_BASIS),
           CLAUDE_SOURCE: (CLAUDE_PRICE_VERSION, CLAUDE_PRICE_SOURCE, CLAUDE_BASIS)}
GATEWAY_SOURCE_BACKENDS = {GATEWAY_SOURCE: "openrouter"}
SOURCE_BACKENDS = {"codex-rollout": "codex", CLAUDE_SOURCE: "claude",
                   **GATEWAY_SOURCE_BACKENDS}
TOKENS = ("input_tokens", "cached_input_tokens", "cache_write_input_tokens",
          "output_tokens", "reasoning_output_tokens")
THREAD = re.compile(r"[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}")
EVENTS_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,99}\.jsonl")


def counts(value):
    if not isinstance(value, dict):
        return None
    result = {key: value.get(key, 0) for key in TOKENS}
    if any(type(v) is not int or v < 0 for v in result.values()):
        return None
    if "input_tokens" not in value or "output_tokens" not in value:
        return None
    if (result["cached_input_tokens"] + result["cache_write_input_tokens"] > result["input_tokens"]
            or result["reasoning_output_tokens"] > result["output_tokens"]):
        return None
    return result


def estimate(tokens, model, long_context=False):
    rates = RATES.get(model)
    if rates is None:
        return None
    ordinary = tokens["input_tokens"] - tokens["cached_input_tokens"] - tokens["cache_write_input_tokens"]
    input_cost = ordinary * rates[0] + tokens["cached_input_tokens"] * rates[1] + tokens["cache_write_input_tokens"] * rates[2]
    # Reasoning is a subset of output, not a second charge.
    return (input_cost * (2 if long_context else 1)
            + tokens["output_tokens"] * rates[3] * (1.5 if long_context else 1)) / 1_000_000


def parse_rollout(path: Path, expected_thread: str) -> dict:
    totals = dict.fromkeys(TOKENS, 0)
    previous = dict.fromkeys(TOKENS, 0)
    groups = defaultdict(lambda: {**dict.fromkeys(TOKENS, 0), "estimated_usd": 0.0, "requests": 0})
    base = dict.fromkeys(TOKENS, 0)  # a forked session's inherited total, which its parent already reported
    model = effort = None
    observed = matched = forked = seen = False
    unknown = 0   # requests with no rate for their model: no cost is added for them
    merged = 0    # notifications that covered several requests: their price is a band approximation
    pending = []  # usage recorded before the rollout said which model was running

    def charge(delta, last):
        """Add one notification's tokens and price to its model's group.

        A notification usually reports one request and `last_token_usage` equals the delta, which fixes the
        context band exactly. When a gap hides several requests it does not, and this used to add the tokens
        and no cost at all: on 2026-09-20/21 seven of 7982 requests were merged that way and they carried 274
        million input tokens, a fifth of the real spend, reported as zero. Pricing the delta at the band its
        last request used is approximate, and the receipt says so by reading `partial`; reporting nothing is
        not more truthful, only smaller.
        """
        nonlocal unknown, merged
        if last != delta:
            merged += 1
        cost = estimate(delta, model, bool(last) and last["input_tokens"] > 272_000)
        group = groups[(model, effort)]
        for key in TOKENS:
            group[key] += delta[key]
        group["requests"] += 1
        if cost is None:
            unknown += 1
        else:
            group["estimated_usd"] += cost
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for line in stream:
            digest.update(line)
            try:
                event = json.loads(line)
            except (ValueError, UnicodeDecodeError):
                continue  # A live writer may not have finished the last line.
            if not isinstance(event, dict):
                continue
            kind, payload = event.get("type"), event.get("payload", {})
            if not isinstance(payload, dict):
                continue
            if kind == "session_meta":
                if payload.get("id") != expected_thread:
                    raise ValueError("rollout belongs to another thread")
                matched = True
                forked = bool(payload.get("forked_from_id"))
            elif kind == "turn_context":
                model, effort = payload.get("model"), payload.get("effort")
                # A rollout can report usage before it names the model. Those tokens belong to the model it
                # goes on to name. (The two rollouts that left 80.7 million input tokens unattributed on
                # 2026-09-20/21 were forks reporting their parents' totals; see `forked` below.)
                for held, held_last in pending:
                    charge(held, held_last)
                pending = []
            elif kind == "event_msg" and payload.get("type") == "token_count":
                info = payload.get("info") or {}
                cumulative = counts(info.get("total_token_usage"))
                if cumulative is None or not matched:
                    continue
                last = counts(info.get("last_token_usage"))
                if forked and not seen:
                    # A forked session (a draft continuation) starts its counter at its parent's total, so its
                    # first notification reports everything the parent spent plus its own first request. The
                    # parent's receipt already counts that. Charging it again double-counted every
                    # continuation: 68.3 million input tokens of one Terra review reappeared under the Sol
                    # review that forked it on 2026-09-21. Only the notification's own last request is new.
                    own = last if last is not None and all(last[key] <= cumulative[key] for key in TOKENS) else None
                    inherited = counts({key: cumulative[key] - (own or {}).get(key, 0) for key in TOKENS})
                    base = previous = inherited or cumulative
                seen = True
                delta = {key: cumulative[key] - previous[key] for key in TOKENS}
                if any(v < 0 for v in delta.values()):
                    raise ValueError("usage counter regressed; require an explicit accounting boundary")
                if not any(delta.values()):
                    continue  # Repeated notifications contain the same cumulative total.
                if counts(delta) is None:
                    raise ValueError("inconsistent usage delta")
                previous, observed = cumulative, True
                totals = {key: cumulative[key] - base[key] for key in TOKENS}
                if model is None:
                    pending.append((delta, last))
                    continue
                charge(delta, last)
    for held, held_last in pending:   # a rollout that never named its model prices nothing, as before
        charge(held, held_last)
    if not matched:
        raise ValueError("assigned thread metadata missing")
    # A gateway run is still a Codex rollout, but its tokens are priced by the
    # gateway. Naming that source keeps an OpenAI price basis off a run that
    # OpenAI did not serve.
    gateway = any(model in GATEWAY_RATES for model, _ in groups)
    source = GATEWAY_SOURCE if gateway else "codex-rollout"
    version, price_source, basis = SOURCES[source]
    return {"contract": "card-agent-usage-v1", "thread_id": expected_thread,
            "source_sha256": digest.hexdigest(), "source": source,
            "price_version": version, "price_source": price_source,
            "basis": basis,
            "status": "partial" if unknown or merged else "recorded" if observed else "unavailable",
            **totals, "estimated_usd": sum(g["estimated_usd"] for g in groups.values()) if observed else None,
            "unpriced_requests": unknown,
            "models": [{"model": m, "reasoning_effort": e, **v} for (m, e), v in groups.items()]}


def claude_tokens(value, *, result=False):
    """Codex-shaped counters: cached reads and cache writes are input subsets."""
    if not isinstance(value, dict):
        return None
    if result:
        fresh, read, write = (value.get("inputTokens"), value.get("cacheReadInputTokens"),
                              value.get("cacheCreationInputTokens"))
        output, thinking = value.get("outputTokens"), value.get("thinkingTokens") or 0
    else:
        fresh, read, write = (value.get("input_tokens"), value.get("cache_read_input_tokens", 0),
                              value.get("cache_creation_input_tokens", 0))
        output = value.get("output_tokens")
        thinking = (value.get("output_tokens_details") or {}).get("thinking_tokens") or 0
    if any(type(v) is not int or v < 0 for v in (fresh, read, write, output, thinking)):
        return None
    return {"input_tokens": fresh + read + write, "cached_input_tokens": read,
            "cache_write_input_tokens": write, "output_tokens": output,
            # Thinking is already inside Claude's output count.
            "reasoning_output_tokens": min(thinking, output)}


def claude_rates(model):
    if not isinstance(model, str):
        return None
    return CLAUDE_RATES.get(model) or CLAUDE_RATES.get(re.sub(r"-\d{8}$", "", model))


def claude_estimate(tokens, usage, model):
    """Estimate one streamed request; an unknown cache-write split stays unpriced."""
    rates = claude_rates(model)
    creation = usage.get("cache_creation") if isinstance(usage, dict) else None
    if rates is None:
        return None
    if tokens["cache_write_input_tokens"] == 0:
        five, hour = 0, 0
    elif not isinstance(creation, dict):
        return None
    else:
        five, hour = creation.get("ephemeral_5m_input_tokens"), creation.get("ephemeral_1h_input_tokens")
        if type(five) is not int or type(hour) is not int or five + hour != tokens["cache_write_input_tokens"]:
            return None
    ordinary = tokens["input_tokens"] - tokens["cached_input_tokens"] - tokens["cache_write_input_tokens"]
    return (ordinary * rates[0] + tokens["cached_input_tokens"] * rates[1] + five * rates[2]
            + hour * rates[3] + tokens["output_tokens"] * rates[4]) / 1_000_000


def parse_claude_events(path: Path, expected_session: str, effort: str | None) -> dict:
    """Sum one Claude Code session across its separate `claude -p` processes.

    Each process's result carries that process's model totals and reported
    cost, cumulative within the process, so only its last result counts. A
    process with no result yet is estimated from deduplicated request usage.
    """
    invocations, current, matched = [], None, False
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for line in stream:
            digest.update(line)
            try:
                event = json.loads(line)
            except (ValueError, UnicodeDecodeError):
                continue  # A live writer may not have finished the last line.
            if not isinstance(event, dict):
                continue
            kind = event.get("type")
            if kind == "vizier.invocation" or current is None:
                current = {"messages": {}, "result": None, "model": None}
                invocations.append(current)
                if kind == "vizier.invocation":
                    continue
            session = event.get("session_id")
            if session is not None and session != expected_session:
                raise ValueError("stream belongs to another session")
            if kind == "system" and event.get("subtype") == "init":
                matched, current["model"] = True, event.get("model")
            elif kind == "assistant":
                message = event.get("message") if isinstance(event.get("message"), dict) else {}
                ident, value, model = message.get("id"), message.get("usage"), message.get("model")
                tokens = claude_tokens(value)
                if not isinstance(ident, str) or tokens is None or model == "<synthetic>":
                    continue
                previous = current["messages"].get(ident)
                # Streamed blocks repeat one request's usage; keep its largest snapshot.
                if previous is None or tokens["output_tokens"] >= previous[1]["output_tokens"]:
                    current["messages"][ident] = (model, tokens, value)
            elif kind == "result":
                current["result"] = event
    if not matched:
        raise ValueError("assigned session metadata missing")
    primary = {invocation["model"] for invocation in invocations if invocation["model"]}
    groups = defaultdict(lambda: {**dict.fromkeys(TOKENS, 0), "estimated_usd": 0.0, "requests": 0})
    unknown, observed, pending = 0, False, False

    def group_for(model):
        return groups[(model, effort if model in primary else AUXILIARY)]

    for invocation in invocations:
        result = invocation["result"]
        totals = result.get("modelUsage") if isinstance(result, dict) else None
        if isinstance(totals, dict) and totals:
            requests = Counter(model for model, _, _ in invocation["messages"].values())
            for model, value in totals.items():
                tokens = claude_tokens(value, result=True)
                if tokens is None:
                    unknown += 1
                    continue
                group, cost = group_for(model), value.get("costUSD")
                for key in TOKENS:
                    group[key] += tokens[key]
                group["requests"] += requests.get(model, 0)
                if (type(cost) in (int, float) and math.isfinite(cost) and cost >= 0
                        and not result.get("hasUnknownModelCost")):
                    group["estimated_usd"] += cost
                else:
                    unknown += 1
                observed = True
            continue
        pending = pending or bool(invocation["messages"])
        for model, tokens, value in invocation["messages"].values():
            group = group_for(model)
            for key in TOKENS:
                group[key] += tokens[key]
            group["requests"] += 1
            cost = claude_estimate(tokens, value, model)
            if cost is None:
                unknown += 1
            else:
                group["estimated_usd"] += cost
            observed = True
    totals = {key: sum(group[key] for group in groups.values()) for key in TOKENS}
    return {"contract": "card-agent-usage-v1", "thread_id": expected_session,
            "source_sha256": digest.hexdigest(), "source": CLAUDE_SOURCE,
            "price_version": CLAUDE_PRICE_VERSION, "price_source": CLAUDE_PRICE_SOURCE,
            "basis": CLAUDE_BASIS,
            "status": "partial" if unknown or pending else "recorded" if observed else "unavailable",
            **totals, "estimated_usd": sum(g["estimated_usd"] for g in groups.values()) if observed else None,
            "unpriced_requests": unknown,
            "models": [{"model": m, "reasoning_effort": e, **v} for (m, e), v in groups.items()]}


def valid_source(value) -> bool:
    """A receipt names one known collector with that collector's price basis."""
    if not isinstance(value, dict):
        return False
    expected = SOURCES.get(value.get("source"))
    return expected is not None and (
        value.get("price_version"), value.get("price_source"), value.get("basis")) == expected


def trusted_models(value) -> bool:
    """Validate runtime cost telemetry independently of a lane receipt."""
    import card_agent_profiles as profiles
    backend = SOURCE_BACKENDS.get(value.get("source")) if isinstance(value, dict) else None
    entries = value.get("models") if backend else None
    if not isinstance(entries, list) or not entries:
        return False
    primary = False
    for item in entries:
        if not isinstance(item, dict):
            return False
        if backend == "claude" and item.get("reasoning_effort") == AUXILIARY:
            if not str(item.get("model", "")).startswith(CLAUDE_AUXILIARY_PREFIX):
                return False
            continue
        if (not profiles.valid_model(item.get("model"))
                or item.get("reasoning_effort") not in profiles.EFFORTS):
            return False
        primary = True
    return primary


def collect_claude(directory: Path, value: dict) -> dict | None:
    thread, events = value.get("thread_id"), value.get("events")
    if (not isinstance(thread, str) or THREAD.fullmatch(thread) is None
            or not isinstance(events, str) or EVENTS_NAME.fullmatch(events) is None):
        return None
    try:
        return parse_claude_events(directory / events, thread, value.get("reasoning_effort"))
    except (OSError, ValueError):
        return None  # Telemetry loss never turns a failed card into a success.


def collect(directory: Path, sessions: Path | None = None) -> dict | None:
    thread = None
    thread_file = directory / "thread.json"
    if thread_file.is_file():
        try:
            value = json.loads(thread_file.read_text())
        except (OSError, ValueError):
            value = None
        if isinstance(value, dict):
            if value.get("backend") == "claude":
                return collect_claude(directory, value)
            thread = value.get("thread_id")
    if not thread:
        for name in ("executor.log", "agent.log"):
            path = directory / name
            if path.is_file():
                with path.open(errors="replace") as stream:
                    prefix = stream.read(4096)
                match = re.search(r"^session id: (\S+)", prefix, re.MULTILINE)
                if match:
                    thread = match[1]
                    break
    if not isinstance(thread, str) or THREAD.fullmatch(thread) is None:
        return None
    sessions = sessions or Path(os.environ.get("CODEX_HOME", str(Path.home() / ".codex"))) / "sessions"
    matches = list(sessions.glob(f"*/*/*/*-{thread}.jsonl"))
    if len(matches) != 1:
        return None
    try:
        return parse_rollout(matches[0], thread)
    except (OSError, ValueError):
        return None  # Telemetry loss never turns a failed card into a success.


def totals(receipts: list[dict]) -> dict:
    valid = [r for r in receipts if r and r.get("estimated_usd") is not None]
    return {"estimated_usd": sum(r["estimated_usd"] for r in valid) if valid else None,
            "recorded_attempts": len(valid), "unknown_attempts": len(receipts) - len(valid),
            "partial_attempts": sum(r.get("status") != "recorded" for r in valid),
            **{key: sum(r.get(key, 0) for r in valid) for key in TOKENS}}
