"""Stable lane contracts with deployment-selected model executors."""

from __future__ import annotations

from dataclasses import asdict, dataclass, replace
import json
import os
from pathlib import Path
import platform
import re


@dataclass(frozen=True)
class Profile:
    model: str
    reasoning_effort: str
    placement: str
    timeout_seconds: int
    prompt: str | None = None
    backend: str = "codex"


# These are deployment defaults, not receipt policy. Operators may replace the
# backend, model, effort and placement for any role with one external binding
# file. Prompts and timeouts remain part of the tested workflow.
PROFILES = {
    "luna-edit": Profile("gpt-6-luna", "max", "ralph", 3600),
    # Foundation and pioneer packets set the shared design later cards build on
    # (owner decision, 2026-09-22), so they get the stronger editor and skip the
    # model packet review: the integrator, on the same model, runs every gate.
    "sol-foundation-edit": Profile("gpt-6.1-sol", "high", "ralph", 3600),
    "opus-packet-review": Profile(
        "claude-opus-5-5",
        "high",
        "ralph",
        5400,
        "card-agent-opus-packet-review-prompt-v1.txt",
        "claude",
    ),
    "astra-review": Profile(
        "gpt-6-astra", "low", "local", 1200, "card-agent-astra-review-prompt-v1.txt"
    ),
    "astra-supervise": Profile(
        "gpt-6-astra", "low", "local", 900, "card-agent-astra-supervisor-prompt-v1.txt"
    ),
    "astra-implement": Profile(
        "gpt-6-astra",
        "low",
        "local",
        5400,
        "card-agent-astra-implement-prompt-v1.txt",
    ),
    "astra-optimize": Profile(
        "gpt-6-astra", "low", "local", 5400, "card-agent-astra-optimize-prompt-v1.txt"
    ),
}

EDITOR_PROMPTS = frozenset({
    "card-agent-investigation-prompt-v1.txt",
    "card-agent-consumer-prompt-v1.txt",
    "card-agent-compiler-prompt-v1.txt",
    "card-agent-foundation-prompt-v1.txt",
    "card-agent-open-prompt-v1.txt",
    "card-agent-discovery-repair-prompt-v1.txt",
    # Luna edits text-form migrations (design/migration-lane.md).
    "card-agent-migration-prompt-v1.txt",
})
# Foundation work reaches the editor as a typed-foundation job: a reviewed
# Route B/C contract, or the planner's family foundation, which builds and
# registers one shared rule (card_agent_foundation_family). Retained pioneer
# capability packets still run the open prompt; see `editor_role`.
FOUNDATION_PROMPTS = frozenset({
    "card-agent-foundation-prompt-v1.txt",
    "card-agent-open-prompt-v1.txt",
    "card-agent-family-foundation-prompt-v1.txt",
    # A template-unit migration sets a shared shape later conversions build on (design/migration-lane.md).
    "card-agent-migration-prompt-v1.txt",
})
SUPERVISOR_PROMPTS = frozenset({
    "card-agent-astra-supervisor-prompt-v1.txt",
    "card-agent-integration-maintenance-prompt-v2.txt",
    "card-agent-lane-retirement-prompt-v1.txt",
    "card-agent-reconciliation-patch-prompt-v1.txt",
    "card-agent-workset-batch-prompt-v1.txt",
    "card-agent-workset-prompt-v1.txt",
})
LANE_PROMPTS = {
    "luna-edit": EDITOR_PROMPTS | {None},
    "sol-foundation-edit": FOUNDATION_PROMPTS,
    "opus-packet-review": frozenset({"card-agent-opus-packet-review-prompt-v1.txt"}),
    "astra-review": frozenset({"card-agent-astra-review-prompt-v1.txt"}),
    "astra-supervise": SUPERVISOR_PROMPTS,
    "astra-implement": frozenset({"card-agent-consumer-prompt-v1.txt",
                                   "card-agent-astra-implement-prompt-v1.txt",
                                   "card-agent-open-prompt-v1.txt"}),
    "astra-optimize": frozenset({"card-agent-consumer-prompt-v1.txt",
                                  "card-agent-astra-optimize-prompt-v1.txt",
                                  "card-agent-open-prompt-v1.txt"}),
}


LUNA_EDIT = "luna-edit"
FOUNDATION_EDIT = "sol-foundation-edit"


def editor_role(job_kind: str, *, pioneer: bool = False) -> str:
    """The role that edits a new packet, recorded as its `execution_profile`.

    A typed-foundation job builds shared engine support, and a pioneer is the
    one packet at a time allowed to build a shared rule its review family may
    still lack (`card_agent_optimistic_capability.job_pioneers`). Hundreds of
    later cards build on what these settle, so the owner gave them the
    stronger editor on 2026-09-22. Everything else, mostly consumers of rules
    that already exist, stays on Luna.
    """
    return FOUNDATION_EDIT if job_kind == "typed-foundation" or pioneer else LUNA_EDIT


def large_model_editor(name: str) -> bool:
    """Whether an editing role holds a large-model slot, as a packet reviewer does."""
    return name == FOUNDATION_EDIT or name.startswith("astra-")


# The deployment binding selects an executor for each role. Timeouts and
# prompts belong to the semantic role and therefore remain checked in.
BINDINGS_ENV = "VIZIER_CARD_AGENT_BINDINGS"
# Roles a deployment binding file must name. Without an entry, a deployment
# that pins its executors would quietly run this role on the checked-in
# default instead of the model the operator chose, so it fails at launch.
BOUND_ROLES = frozenset({FOUNDATION_EDIT})
# Names the one role this process runs on its escalation binding. Only a trusted launcher sets it, for a packet
# its ordinary binding got stuck on; the role, prompt and receipt are unchanged, as for any binding change.
ESCALATED_ENV = "VIZIER_CARD_AGENT_ESCALATED"
HOST_ENV = "VIZIER_CARD_AGENT_HOST"
BACKENDS = ("codex", "claude", "openrouter", "claude-openrouter")
# Which agent harness shapes a launch. Codex CLI drives its native provider and
# an OpenAI-compatible gateway; Claude Code drives the subscription and the same
# gateway through its Anthropic-compatible endpoint.
CODEX_BACKENDS = frozenset({"codex", "openrouter"})
CLAUDE_BACKENDS = frozenset({"claude", "claude-openrouter"})
# The credential a backend spends. Capacity is recorded and read per channel,
# never per backend name: a gateway limit and a subscription limit are separate
# quotas, so keying on the name let one hold the other's work.
BACKEND_CHANNELS = {
    # The Codex login is a shared quota too: a weekly usage limit, and a model
    # that is "at capacity" for minutes at a time (2026-09-19, gpt-5.6-sol).
    "codex": "openai",
    "claude": "anthropic",
    "openrouter": "openrouter",
    "claude-openrouter": "openrouter",
}
CHANNELS = frozenset({"anthropic", "openai", "openrouter"})
# Logical executor hosts: the Mac (`local`), the staging host (`ralph`) and alpha, a worker host added on
# 2026-09-30 whose services claim over SSH like the Mac's and set VIZIER_CARD_AGENT_HOST=alpha.
PLACEMENTS = frozenset({"local", "ralph", "alpha"})
EFFORTS = frozenset({"low", "medium", "high", "xhigh", "max"})
# A leading ~ marks a gateway-listed model; it is legal only there.
MODEL = re.compile(r"~?[A-Za-z0-9][A-Za-z0-9._:/-]{0,127}")
HOST = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,127}")
BINDING_CONTRACT = "card-agent-execution-bindings-v1"
BINDING_BYTES = 64 * 1024


def valid_model(value: object) -> bool:
    return isinstance(value, str) and MODEL.fullmatch(value) is not None


def uses_codex_harness(backend: str) -> bool:
    """Codex CLI shapes the launch, sandbox, goal and thread for both values."""
    return backend in CODEX_BACKENDS


def uses_claude_harness(backend: str) -> bool:
    """Claude Code shapes the launch, sandbox, goal and thread for both values."""
    return backend in CLAUDE_BACKENDS


def credential_channel(backend: str) -> str | None:
    """The quota this backend spends, or None when it holds no shared one."""
    return BACKEND_CHANNELS.get(backend)


def shares_channel(first: str, second: str) -> bool:
    """Whether two backends spend the same credential, so one hold covers both."""
    channel = credential_channel(first)
    return channel is not None and channel == credential_channel(second)


def holds_capacity(backend: str) -> bool:
    """Whether a usage limit on this backend must hold the host's new work."""
    return credential_channel(backend) is not None


def logical_host(environ: dict[str, str] | None = None) -> str:
    environ = os.environ if environ is None else environ
    value = environ.get(HOST_ENV)
    if value is None:
        value = "local" if platform.system() == "Darwin" else "ralph"
    if value not in PLACEMENTS:
        raise ValueError(f"unknown card-agent host placement: {value}")
    return value


def _binding_file(environ: dict[str, str], section: str = "bindings") -> dict[str, dict[str, str]]:
    configured = environ.get(BINDINGS_ENV)
    if configured is None:
        return {}
    path = Path(configured)
    if not path.is_absolute() or not path.is_file() or path.is_symlink():
        raise ValueError(f"{BINDINGS_ENV} must name an absolute regular file")
    data = path.read_bytes()
    if len(data) > BINDING_BYTES:
        raise ValueError("card-agent execution binding file is too large")
    try:
        value = json.loads(data)
    except (UnicodeDecodeError, ValueError) as error:
        raise ValueError("card-agent execution binding file is not valid JSON") from error
    if (not isinstance(value, dict) or not {"contract", "bindings"} <= set(value) <= {"contract", "bindings", "escalations"}
            or value.get("contract") != BINDING_CONTRACT
            or any(not isinstance(value[key], dict) or not set(value[key]) <= set(PROFILES)
                   for key in set(value) - {"contract"})):
        raise ValueError("card-agent execution binding file has an invalid contract or role")
    for key in set(value) - {"contract"}:
        for name, binding in value[key].items():
            required = {"backend", "model", "reasoning_effort", "placement"}
            if (not isinstance(binding, dict) or set(binding) != required
                    or binding.get("backend") not in BACKENDS
                    or not valid_model(binding.get("model"))
                    or binding.get("reasoning_effort") not in EFFORTS
                    or binding.get("placement") not in PLACEMENTS):
                raise ValueError(f"invalid card-agent execution binding for {name}")
    return dict(value.get(section, {}))


def configured_binding(name: str, environ: dict[str, str] | None = None) -> dict[str, str] | None:
    environ = os.environ if environ is None else environ
    if environ.get(ESCALATED_ENV) == name:
        escalated = escalation_binding(name, environ)
        if escalated is not None:
            return escalated
    return _binding_file(environ).get(name)


def escalation_binding(name: str, environ: dict[str, str] | None = None) -> dict[str, str] | None:
    """Where a role restarts a packet its ordinary binding got stuck on, when the deployment names one."""
    environ = os.environ if environ is None else environ
    return _binding_file(environ, "escalations").get(name)


def resolve(name: str = "luna-edit", *, environ: dict[str, str] | None = None) -> Profile:
    if name not in PROFILES:
        raise ValueError(f"unknown execution profile: {name}")
    environ = os.environ if environ is None else environ
    profile = PROFILES[name]
    binding = configured_binding(name, environ)
    if binding is None and name in BOUND_ROLES and environ.get(BINDINGS_ENV) is not None:
        raise ValueError(f"card-agent execution binding file {environ[BINDINGS_ENV]} binds no executor for "
                         f"{name}; add a {name} entry to its bindings before launching this role")
    if binding is not None:
        return replace(profile, backend=binding["backend"], model=binding["model"],
                       reasoning_effort=binding["reasoning_effort"], placement=binding["placement"])
    return profile


def lane_receipt(name: str, *, prompt: str | None = None) -> dict:
    """Stable semantic role receipt; deployment bindings never enter it."""
    if name not in PROFILES:
        raise ValueError(f"unknown execution profile: {name}")
    profile = PROFILES[name]
    prompt = profile.prompt if prompt is None else prompt
    if prompt not in LANE_PROMPTS[name]:
        raise ValueError(f"prompt is not part of the {name} lane contract: {prompt}")
    return {"contract": "card-agent-lane-receipt-v1", "profile": name,
            "timeout_seconds": profile.timeout_seconds, "prompt": prompt}


def invocation(name: str, *, environ: dict[str, str] | None = None) -> dict:
    """Runtime telemetry. It is deliberately excluded from semantic receipts."""
    return {"profile": name, "host": platform.node(), **asdict(resolve(name, environ=environ))}


def execution_backend(execution: object) -> str | None:
    if not isinstance(execution, dict):
        return None
    backend = execution.get("backend")
    return backend if backend in BACKENDS else None


def trusted_runtime_execution(name: str, execution: object) -> bool:
    """Validate trusted-wrapper telemetry without making it receipt policy."""
    if not isinstance(execution, dict) or name not in PROFILES:
        return False
    if not {"profile", "host", "backend", "model", "reasoning_effort", "placement",
            "timeout_seconds", "prompt"} <= set(execution):
        return False
    backend = execution_backend(execution)
    profile = PROFILES[name]
    return (backend is not None and execution.get("profile") == name
            and isinstance(execution.get("host"), str)
            and HOST.fullmatch(execution["host"]) is not None
            and valid_model(execution.get("model"))
            and execution.get("reasoning_effort") in EFFORTS
            and execution.get("placement") in PLACEMENTS
            and execution.get("timeout_seconds") == profile.timeout_seconds
            and execution.get("prompt") in LANE_PROMPTS[name])


LEGACY_RECEIPT_FIELDS = frozenset({"backend", "host", "model", "placement", "profile", "prompt",
                                   "reasoning_effort", "timeout_seconds"})


def trusted_role_execution(name: str, execution: object) -> bool:
    """Validate role invariants without consulting the current deployment.

    This is what lets a receipt produced on either host, by either supported
    backend, survive a later quota-driven binding change. The trusted wrapper
    supplies these fields; the job cannot select them.
    """
    if not isinstance(execution, dict) or name not in PROFILES:
        return False
    profile = PROFILES[name]
    if set(execution) == LEGACY_RECEIPT_FIELDS:
        # Receipts retained from before lane receipts dropped runtime telemetry.
        # The role facts they carry are the same ones and are checked the same
        # way; the backend, model, effort, host and placement beside them were
        # never evidence and are ignored, as they are now simply absent.
        execution = {"contract": "card-agent-lane-receipt-v1",
                     **{key: execution[key] for key in ("profile", "timeout_seconds", "prompt")}}
    return (execution.get("contract") == "card-agent-lane-receipt-v1"
            and set(execution) == {"contract", "profile", "timeout_seconds", "prompt"}
            and execution.get("profile") == name
            and execution.get("timeout_seconds") == profile.timeout_seconds
            and execution.get("prompt") in LANE_PROMPTS[name])


def escalation(reason: str, *, informed_repairs: int, lineage_rounds: int) -> str:
    """Policy recommendation, not authority to mutate a job or retry it."""
    if lineage_rounds >= 2:
        return "owner-review"
    if reason in {
        "timeout",
        "outage",
        "toolchain",
        "disk",
        "zero-tests",
        "missing-snapshot",
    }:
        return "operations"
    if reason in {"persisted-contract", "public-protocol", "unreserved-tags"}:
        return "astra-review"
    if reason in {
        "lifetime",
        "ownership",
        "nested-runtime",
        "private-information",
        "duplicate-owner",
        "semantic-conflict",
    }:
        return "astra-review"
    if reason == "measured-regression":
        return "astra-optimize"
    if reason == "semantic-test-failure":
        return "astra-review" if informed_repairs >= 1 else "luna-repair"
    return "owner-review"
