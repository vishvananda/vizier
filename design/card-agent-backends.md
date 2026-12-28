# Card agent model backends

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

Progress: deployment binding and receipt separation implemented; canary pending

Every card-agent role can use any supported backend and can be assigned to
any executor host. Codex and its OpenRouter variant share one harness. Backend, model, effort and placement are deployment
configuration. They are recorded as runtime telemetry, not semantic evidence.
These are lane roles rather than dedicated daemons: one generic executor may
claim every role assigned to its host.

## Selection and trust

`scripts/card_agent_profiles.py` keeps stable role contracts: role name,
prompt and timeout. A service sets `VIZIER_CARD_AGENT_BINDINGS` to an absolute
JSON file following
`scripts/card-agent-execution-bindings.example.json`. Each entry independently
selects `backend`, `model`, `reasoning_effort` and logical `placement`. The
executor sets `VIZIER_CARD_AGENT_HOST=local`, `ralph` or `alpha`; a worker claims only
roles assigned to that logical host. The default follows Darwin as `local` and
other systems as `ralph`.

The role binding file is the only packet-worker model selection path. It can
name a new model without a source edit. Changing that file or moving the service
changes no job, candidate, review, workflow receipt or evidence digest. Restart
the affected service at a packet or integration boundary.

One markdown fence around a terminal JSON result is unwrapped before the
deterministic parsers read it. Codex's last-message file never fenced, and a
fence otherwise spends the single bounded format correction on a parse error
that hides the real validation failure. Only a fence whose body is valid JSON is
unwrapped; every other final message is written through unchanged.

New semantic receipts use `card-agent-lane-receipt-v1`. They contain only the
role, prompt and timeout. Backend, model, effort, hostname and placement are
excluded. Attempt state separately records those runtime facts and usage for
the dashboard and cost accounting. Gates call `trusted_role_execution` and do
not consult the current deployment binding. The validator accepts only this
contract; the former model-bearing receipt and host-wide backend paths are
removed.

Prompt or timeout changes alter the lane contract and therefore require new
workflow evidence. Model, backend, effort and host changes do not. Both hosts
still run the same workflow commit because the trusted wrappers and parsers are
code, independent of which model a deployment selects.

The staging integrator has the same deployment freedom through its external
worker config. `backend`, `model`, `effort`, and local/SSH placement may change
at a batch-turn boundary without changing packet or workflow evidence.
A `trusted-integrator` worker has the same authority under either harness:
Codex launches it as `danger-full-access`, and the Claude wrapper's `trusted`
mode launches it without the Bash sandbox or `--restricted`, with bypassed
permissions, the editor tool list and the worker's bounded environment minus
billing keys. A sandboxed Claude integrator could not reach its coordinator,
preflight or shared git store, and its sandbox could not even start under the
batch's long `TMPDIR`, whose bridge socket paths exceed the Unix limit.

## Moving a lane

A lane moves between hosts or backends by configuration alone. Each host keeps
one binding file at a stable path outside every checkout
(`~/.vizier/card-agent-execution-bindings.json`), so a move does not depend on
the runtime commit, and both files carry the same content.

- Packet review: edit `opus-packet-review` in both files. With `placement:
  ralph` the staging driver launches reviewers itself; with `local` the Mac
  `packet-reviewer` services claim over SSH. Those services stay installed
  either way: one whose role is placed elsewhere still delivers a retained
  result but claims nothing new, so the two hosts never race for a candidate.
  Alpha (`placement: alpha`, 2026-09-30) runs the same `packet-reviewer`
  services with `VIZIER_CARD_AGENT_HOST=alpha`, claiming over SSH from ralph.
  The driver reads the binding at each launch; restart it only if its unit
  names a different file.
- Editors (`luna-edit`, `sol-foundation-edit`): edit the role in every host's
  file. The staging driver launches editors placed on ralph; a host an editor is
  placed on runs `editor-host` services (`card-agent-optimistic-editor-remote.py`,
  `card_agent_optimistic_remote_editor.py`), which prepare the editor on the
  staging host over SSH (the same fleet reservation and `editor-started` record
  the dispatcher writes, with `mode: remote`), run the same runner locally and
  copy the attempt back without its worktree and base cache. The staging host
  judges it with the dispatcher's own outcome handling and releases the fleet
  slot only on the remote host's census that every owned process group stopped;
  a slot left retained is released by a later census. The attempt is kept at
  `<state>/driver/workers/<token>/attempt` on the staging host and runs under
  the service's `--local-root` elsewhere; the two files that record its own
  path (the draft checkpoint in `state.json`, the bundle in `candidate.json`)
  are translated on the way back, so the Mac, ralph and alpha can all host
  editors. Foundations keep one bound (`FOUNDATION_SLOTS`) across every host.
- Worker hosts stay in step with the staging host (`card_agent_remote_host`):
  editor-host and packet-reviewer services sync every credential channel's
  capacity hold both ways at each cycle and before delivery (a hold is never
  shortened: `card_agent_backend.adopt_capacity_hold`), since the hosts share
  credentials; and while a job runs they mirror its `state.json` to the job's
  staging-host path, which is all the dashboard reads for its live stage,
  model and usage.
- No-model work runs on the staging host whatever its role's placement: a
  template packet's editor and a foundation packet's no-model review hold no
  credential, so the runner exempts them from the placement check.
- Integrator: one worker config per host (`ssh: local` on the staging host, an
  SSH name elsewhere). Stop the worker on one host and start it on the other at
  a turn boundary. A batch directory that holds another backend's session gets
  the `backend-change` handoff and continues on its existing worktree; to carry
  unsubmitted commits across hosts, fetch them into the new worker's `repo` and
  add the batch `worktree` at that commit before its first turn.
- A retained review draft resumes on either backend. The model session itself
  continues only under the same harness on the host that still holds it;
  otherwise the attempt starts a fresh session from the draft.

## Execution

`scripts/card-agent-claude.py` has the Codex wrapper's editor contract, an
`exec` mode for reviews and corrections, and `verify-sandbox`. Each call runs
`claude -p` with stream-json, `--restricted`, an explicit `--tools` list that
`--allowedTools` pre-approves (`-p` has no approval surface, and sandboxed Bash
is not auto-approved), `--permission-prompts none`, `--strict-mcp-config`,
generated `--settings`,
and `AGENTS.md` as appended system instructions. The environment disables
memory, CLAUDE.md discovery, skills, advisor calls, workflows, refusal
fallback, fast mode and background tasks. Claude authenticates from the
keychain and passes no token variables to Bash. Bash commands default to a
10-minute limit and may ask for 60, since Codex had no per-command limit. Its own subprocess scrub is
off because it forces the default permission mode, which denies tools in `-p`.

Before any model work, the `init` event must report the requested model and
permission mode, no tools beyond the request, and no MCP servers or plugins.
A mismatch stops the process with the operational exit code.

Editors send the job's goal file as `/goal <objective>` and append the
rendered prompt. A `completed` result requires a graded `goal_status` verdict
of met, read from the stream or else the session transcript. An active,
blocked or unverified goal fails that result, as an incomplete Codex goal
does; terminal refusals still return. The one format correction resumes the
same session, clears any goal first and grants no tools.

### Continuing a parent attempt's session

A draft continuation restores the parent attempt's files. It also forks the
parent's model session when this host still has it, so the new attempt keeps
the earlier reasoning instead of rediscovering it from notes. The runner
passes the parent attempt id as `VIZIER_CARD_AGENT_PARENT_ATTEMPT`.
`card_agent_session_fork.py` accepts only a session whose recorded working
directory was a `jobs/<job>/worktree` of the same job under the parent
attempt's directory. Staging names attempts after the packet, so there the
newest other session of that job is used.

- Claude copies the parent transcript to where `--resume` looks for this
  worktree and runs `--resume <parent> --fork-session --session-id <new>`.
  The new id goes in `thread.json` with `forked_from`, and the copy is removed
  afterwards.
- Codex forks the thread through the app server's `thread/fork`, with this
  worktree as `cwd` and the attempt's own settings, then sets the goal on the
  fork. `codex exec resume` then runs on the forked thread.

Both put a short note ahead of the instructions naming the old and new
worktrees and saying the current grant and guidance replace what the model
remembers. A fork never changes the parent's transcript or receipts. If no
session is found, or the fork fails, the attempt starts a fresh session as
before and logs `session-fork-unavailable`.

## Sandbox

One policy feeds Claude's Bash sandbox and the preflight. Workspace-write may
write the worktree, `/tmp` and `TMPDIR`, matching Codex. Read-only denies the
working tree, which Claude otherwise allows. Bash has no network
(`strictAllowlist`, no domains) and cannot read SSH, cloud, Codex or Claude
credentials, other sessions' transcripts, or the `~/.vizier` token files. The
settings set `failIfUnavailable` and disable the unsandboxed-command escape.
The sandbox covers Bash only: `--restricted` confines the file tools to the
working directories, and read-only roles receive no edit tools.

`claude -p` silently ignores settings that fail validation. A test pins the
generated keys to ones checked against the installed schema, and
`card-agent-claude.py verify-sandbox` proves both modes with two short Haiku
sessions; it passed with Claude Code 2.1.268 on 2026-09-10. Rerun it after each
Claude Code upgrade.

Each Claude run first runs the same probe through Anthropic's sandbox runtime
(`srt`), without a model. It checks denied writes, denied network, forbidden
environment and, for editors, the build target lock. A missing `srt` fails
closed.

The repair supervisor stays unsandboxed, like Codex `danger-full-access`: it
needs SSH, pushes and fleet commands. Each turn passes
`--dangerously-skip-permissions`, because Claude will not restore bypass mode
on resume without it. The supervisor denies Task, Agent, WebFetch and
WebSearch, and appends `AGENTS.md`. Its config takes `backend`, `model`,
`effort` and `claude` keys. A backend change starts a new thread at the next
turn.

## Billing

Every model call goes through Claude Code on the subscription login: `init`
must report no API key source, and the supervisor's environment drops
`ANTHROPIC_API_KEY` and `ANTHROPIC_AUTH_TOKEN`. Recorded costs are Claude
Code's API-equivalent estimates; actual use counts against the plan's
rate-limit windows.

## Usage and capacity

Every call appends to `claude-events.jsonl` beside `thread.json`. Each process
contributes its last result's per-model tokens and Claude Code's reported
cost. A running process is estimated from deduplicated request usage and
marked partial. Cached reads and cache writes are input subsets, as in Codex
receipts. Claude's own helper models are labelled `auxiliary`. Receipts use
source `claude-stream` with the Anthropic price basis.

Usage limits, throttling and 429/529 errors print `ERROR: Claude capacity:`
and write `claude-capacity.json` with any reset time. They are operational:
retain the draft and use the checked continuation after the reset.

A usage limit is shared by every run on the subscription, so it also writes
the host-wide hold `~/.vizier/claude-capacity-hold.json` (reset plus two
minutes, or 15 minutes without a reset time). Claude workers stop claiming
jobs until it expires. The supervisor starts no turn while it is active, and
a supervisor turn stopped by the limit returns its attempt and retries at
the reset. Throttling and overload do not hold the host.

The supervisor still runs only for incidents. An optional `objective` in the
repair config adds one: a stall. When the objective is incomplete, no other
incident is active, no hold applies, no job lease is live, no staging batch
is validating or reviewing, no editor dispatch is running and no lane,
staging or driver marker has moved for `idle_minutes` (default 45), the
dispatcher raises one `objective` incident for that stall. It is retried at
that interval under the normal attempt limit, and a stall that outlasts six
hours raises a fresh incident. The supervisor sets `complete` when the goal
is met.

Claude runs take the existing Astra slots and limits. Codex and Claude
workers running together share that pool even though their provider rate
limits are separate; split the pool before a sustained mixed run.


Status: active

Progress: both gateway backends implemented; real-model canary passed for the
Codex harness. Role assignment and rollout remain open.

A third card-agent backend runs Codex CLI against an OpenAI-compatible
gateway. The first binding is `~deepseek/deepseek-flash-latest` at `high`
through OpenRouter, using an operator-supplied `CODEX_HOME`. `high` matches
the effort the stock reviewer lane already runs; `max` costs more per turn
without changing what a review has to establish. This lets a role
run on a non-OpenAI provider without adding a second agent harness: the launch
shape, sandbox, goal file, thread and result contracts stay Codex's.

## OpenRouter Codex backend

Status: proposed

### Why the Codex harness is reused

The Claude backend exists because Claude Code supplies its own harness. A
gateway model already speaks the Responses API and Codex CLI already drives it,
so wrapping a second harness would duplicate the editor contract, the goal
grading, the sandbox preflight and the usage parser for no semantic gain.

### The `--ignore-user-config` constraint

Every Codex launch passes `--ignore-user-config` so a job cannot influence
model selection or tool policy through a checkout-local or home-local config
file. That flag also discards the `model_provider` that points Codex at
OpenRouter, so a plain `CODEX_HOME` binding silently falls back to
`api.openai.com` and fails with `401 Unauthorized` after five reconnect
attempts. This was reproduced directly:

```
codex exec --model ~deepseek/deepseek-flash-latest --ignore-user-config ...
ERROR: unexpected status 401 Unauthorized, url: https://api.openai.com/v1/responses
```

The provider must therefore be supplied by the trusted wrapper as explicit
`--config` arguments, exactly as `sandbox_workspace_write.network_access` and
`shell_environment_policy.inherit` already are. `--ignore-user-config` stays in
place.

### Model identifier

The gateway slug keeps its leading `~`:

| Value | Result |
|---|---|
| `~deepseek/deepseek-flash-latest` | resolves, runs |
| `deepseek/deepseek-flash-latest` | `400 not a valid model ID` |

`card_agent_profiles.MODEL` is `[A-Za-z0-9][A-Za-z0-9._:/-]{0,127}`, which
rejects a leading `~`. `valid_model` would reject the binding, and every
receipt path that validates a recorded model would reject the run. The
character class gains `~` only as an initial character, so a slug cannot embed
one.

### Authentication

Provider auth is a command, not an environment value, so the key never enters
the model's environment:

```toml
[model_providers.openrouter.auth]
command = "cat"
args = ["/path/to/openrouter-key"]
```

Verified: a `0600` key file read by `auth.command` works, and with no key the
failure is explicit (`provider auth command produced an empty token`). The key
file lives outside every editor grant, and `card_agent_sandbox` denies
`~/.vizier/*token*` to sandboxed tools. `launchctl getenv OPENROUTER_API_KEY`
is unset, so a service must name the file rather than inherit a variable.

### Placement and homes

A `CODEX_HOME` is deployment configuration and must be absolute, a real
directory, and not a symlink. Three properties were measured:

- Sessions are read from the home named by `CODEX_HOME`.
- An empty home plus explicit provider config runs; the home is not what
  authenticates.
- A thread can resume under a different home once its rollout file is present
  in that home's `sessions/` tree.

So the home is not interchangeable per attempt. The backend records the home it
used, and thread lookup reads the same home. A cross-model resume was verified:
a `gpt-5.6-sol` packet-review thread was resumed with
`~deepseek/deepseek-flash-latest` and answered from the earlier conversation.

### Capacity

`card_agent_optimistic_dispatch.py` gates review launches on
`review_profile.backend == 'claude'`. That predicate means "a subscription
whose usage limit is shared host-wide". A gateway lane has its own quota, and
if it is not modeled the scheduler keeps launching into a limit that is not
consulted, which is how the current packet backlog parked. Each capacity-aware
backend gets a named hold path and the predicate becomes explicit rather than a
literal comparison.

### Resuming a reviewer that died on a usage limit

A packet reviewer that dies on a shared usage limit retains an unverified
checkpoint, and an operator records a `packet-review` retry. The in-process
path already rebuilt that retry's continuation envelope; the cross-host
transport did not, so a retried remote reviewer restarted the review from
scratch while the retained record still said the earlier conversation was
available.

`prepare` now builds the same envelope from the same retained checkpoint and
binds it to the exact packet attempt, the local executor passes
`--resume-draft` and the operator's retry reason instead of the seed, and a
stale authorization is refused rather than honored. The session lookup also
had to learn the reviewer attempt-id shapes (`-opus-review-`,
`-packet-review-`), which are part of the attempt identity rather than the
attempt directory, so a resumed reviewer can find the rollout it is meant to
continue.

### Visibility

The staging dashboard reads the live staging database and each packet attempt's
`state.json`, and it renders the recorded model. Three dashboard readers
validated a model name against `[A-Za-z0-9._-]{1,80}`, which rejects a gateway
slug, so a binding the pipeline accepts would have been reported as
`not recorded`. Those readers now accept the same shape the binding validator
does. A narrower dashboard pattern than the binding validator is a visibility
defect, not a display preference: it hides work that is really running.

### Pricing

`card_agent_usage.RATES` is keyed by model and has no entry for this one, so a
recorded run reports `unpriced_requests` and no estimate. An entry with the
gateway's published per-million rates and a named basis keeps
`unpriced_requests` at zero and does not silently attribute OpenAI prices to a
non-OpenAI provider.

### The Claude-harness gateway backend

A second gateway backend runs Claude Code against the same OpenRouter
credential. Claude Code reaches an OpenAI-compatible gateway through its
Anthropic-compatible endpoint:

```text
ANTHROPIC_BASE_URL=https://openrouter.ai/api
ANTHROPIC_AUTH_TOKEN=$OPENROUTER_API_KEY
ANTHROPIC_API_KEY=
```

Verified end to end: `init` reports the gateway model with `apiKeySource:
none`, the run returns its terminal result, and the srt sandbox preflight
passes. `apiKeySource: none` is what keeps the existing isolation check
meaningful, and it is also the proof that the run did not fall back to the
subscription.

This matters because the Anthropic weekly limit can be exhausted while the
gateway is unaffected. A subscription run in that state fails with the usage
limit; the same CLI with these three variables set succeeds, because the
request never reaches Anthropic. The exhausted subscription is therefore not
a reason to hold a gateway lane.

### Capacity is per credential, not per backend

The host-wide hold was keyed by backend name, so any backend named `claude`
consulted the Anthropic hold. A Claude-harness gateway run spends OpenRouter
credit, not Anthropic quota, so that hold must not stop it — the same
name-versus-credential confusion that parked the packet backlog.

Each backend therefore declares the credential channel it spends, and a hold
is recorded and read per channel:

| Backend | Harness | Channel | Hold |
|---|---|---|---|
| `codex` | Codex | `openai` | none today |
| `claude` | Claude Code | `anthropic` | subscription limit |
| `openrouter` | Codex | `openrouter` | gateway limit |
| `claude-openrouter` | Claude Code | `openrouter` | gateway limit |

The two gateway backends share one channel, so a gateway limit observed by
either holds both, and neither is ever held by the Anthropic limit.

### Credentials reach the harness

`card-agent-claude.py` builds its child environment from an allowlist, which
dropped the three variables and made the CLI fall back to the subscription
with an unhelpful "model may not exist" error. The gateway channel adds them
for a gateway binding only.

This is a deliberate, recorded exception to the rule that pipeline models
never see an API key. `ANTHROPIC_AUTH_TOKEN` is a live credential readable
from sandboxed Bash, because Claude's sandbox does not scrub the child
environment the way Codex's `shell_environment_policy` does. The operator
accepted that exposure for this lane; it does not change the subscription
lane, whose key-stripping guard stays in place.

### Scope of change

- `card_agent_profiles`: third backend constant, leading-`~` model form, a
  capacity predicate, and a backend-aware home.
- `card_agent_backend`: provider and home in the Codex launch shapes, the
  correction shape, and the resume shape.
- `card_agent_sandbox`: accept the backend for the Codex preflight and pass the
  home where the probe needs it.
- `card_agent_usage`: a rate entry and basis for the model.
- The dispatch, execution and worker-capacity checks that compare against
  `'claude'` become predicate calls.
- Tests in `test_card_agent_backend.py` and `test_card_agent_profiles.py` pin
  the rejected plain-text model, the accepted `~` form, provider injection
  under `--ignore-user-config`, and no key in the model environment.

Not in scope: changing `--ignore-user-config`, adding a harness, or admitting
new packets. Receipts keep their shape; a run records the binding that ran.

### Verified behavior

The Claude-harness backend was driven end to end through the real wrapper: a
graded `/goal` verdict, a terminal `success` result, and `apiKeySource: none`
with the run billed to the gateway while the Anthropic weekly limit was
exhausted. The srt sandbox preflight passed for both modes. A gateway binding
and a subscription binding were compared directly: the gateway run receives the
three provider variables, the subscription run receives none of them.

### Open questions

- Which role this lane takes first, and what that implies for the tested
  workflow receipt.
- Which quota gates admission beyond the channel hold, and its reset semantics.
- Whether the workflow receipt must name the gateway before a Mac worker can
  produce a receipt a Ralph bridge will accept.
- Whether `--effort max` is actually honored by the gateway or merely accepted:
  the flags are acknowledged and the run succeeds, but the request's effort has
  not been confirmed on the wire.

### Recovering an exhausted stage budget

A stage retry budget is policy, not a verdict: an attempt that died on host
capacity says nothing about the work. The repair supervisor already grants its
own incidents an extra turned turn with a recorded reason; the staging stages
had no equivalent, so recovering an exhausted packet meant editing the staging
database by hand.

`grant-attempts KIND IDENTITY --limit N --reason TEXT` records one bounded,
retained exception and raises that stage's ceiling for that packet. It only
ever raises, never resets history, and the ordinary retry budget still applies
where no grant exists.

## Rollout

1. On the Mac, `npm install -g @anthropic-ai/sandbox-runtime` and confirm
   `claude` authenticates from a launchd agent (keychain).
2. Deploy one workflow commit to both executors with the drained upgrade.
3. Run `card-agent-claude.py verify-sandbox --state-dir ~/vizier-claude-verify`.
4. Copy the example binding outside the checkout, edit the desired role, and
   set `VIZIER_CARD_AGENT_BINDINGS` plus `VIZIER_CARD_AGENT_HOST` in the service.
5. Restart that service at a safe work boundary and compare its runtime state,
   dashboard costs and outcomes. Do not regenerate workflow or packet receipts.
6. The integrator and repair supervisor keep their own external worker configs;
   change `backend`, `model`, `effort` or SSH/local placement there and restart
   at a batch/turn boundary.

Open: role efforts need measurement, and the canary must confirm `/goal`
under `--restricted` before implementation jobs move.
