# Card pipeline mainline and integrator plan

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

Progress: implementation in progress; see the [implementation record](card-pipeline-mainline.md).

The governing throughput rule is to make every predictable rejection available
as a check the larger model can run and repair before ending its turn. Give it
the exact contract, diagnostics and tools that the external gate uses, along
with authority to fix the cause. A faster model behind the same inaccessible
gates would still churn. Luna editors can retain bounded attempts and hand off
harder repairs; integrators and other larger-model roles should complete those
repairs themselves.

## Mainline convergence

The live executor is `fcc38a2dd`, a descendant of `codex/integrate-first`
`0a63a79ad` and this work's original `codex/optimistic-card-integration`
`e1c1af5cf`. Main was `1c075be95` when assessed. Main has none of the
`card_agent_optimistic*` modules. A documentation/configuration-only patch
would leave the production implementation on a divergent branch.

The merge candidate starts from main and merges the deployed executor as its
second parent. This preserves historical commits named in jobs, proofs and
executor receipts. Do not squash or rebase that history. A merge preview
reported four rendering conflicts and `design/work.md`.

Main's `9ef7b7bce` already centralizes the signed-zero rendering fix in
`append_power_toughness_modifier`, including an additional captured-object-set
call site. Keep main's five rendering files, including `token.rs`, rather than
introducing the branch's second implementation. The resulting implementation
merge changes 528 scripts/test/UI files and 28 design files; it changes no Rust,
card fixtures, policy, protocol, lockfile or production web files. The work
index and this plan update the obsolete pre-cutover status.

Land the deployed implementation first, after the Python suite and relevant
dashboard checks pass and any integration failures are resolved. Independently
review the policy/validation changes among those scripts. Check main again
immediately before publication and preserve any intervening work. Do not combine
untested pending supervisor fixes or a new permission policy into this merge.

The initial candidate was not ready to land: its expanded Python suite exceeded
15 minutes on the Mac while `verify.py` granted only 180 seconds to all local
test execution. Integrate a required workflow-test lane before landing, as
described below. The lane is now implemented and passes on Ralph; landing and
deployment remain pending in the implementation record. A clean Git merge and unchanged Rust do not establish a passing
production gate.

After landing, pin deployed executors to a tested main commit through a drained
upgrade. Keep distinct runtime worktrees and immutable pins: common history does
not mean checking out a moving main under active workers. Update the driver,
repair supervisor, integrator and Mac reviewer pins/paths consistently. Retain
old checkouts while live attempts still use them. Future workflow repairs should
branch from main, pass their focused checks, land there, and deploy by exact SHA.

## Observed bottleneck

At approximately 16:09 UTC, the queue contained 15 candidate packets, four
consolidating, three running, five queued and five released. Two batches were
settled. The active successor `a6a4f93b` targets main `1c075be95`, retains 13
cards in four packets, and is in its first conflict-resolution round. Its
transcript continued growing during inspection.

History for predecessor `b7d30338` gives these request-to-submit durations:

| Round | Trigger | Minutes |
| --- | --- | ---: |
| 1 | Merge | 85.4 |
| 2 | Characterization failure | 21.5 |
| 3 | Semantic review findings | 76.1 |
| 4 | Production gate failure | 24.8 |

Its three validation runs consumed another 7.6, 16.7 and 8.3 minutes. The
review identified real rule/layering defects, so removing review would discard
useful protection. The high-value change is to remove avoidable repair cycles
and let the agent finish the full gate itself. Polling at 60/120 seconds is a
secondary cost. The 90-minute partial-batch wait is irrelevant while four
same-base candidates are already available.

Ordinary validation/review retries already resume the same model session within
a batch. They still repeat preparation, gate and review work; retargeting starts
a new batch directory and loses that session. Preserve this distinction when
measuring restart overhead.

Main's `verify-runner-self-test` discovers every Python test module. This merge
raises that count from 78 to 268 (plus two dashboard JavaScript modules). Its
first local run exceeded 15 minutes, and
the isolated integrator module passed 23 tests in 164.6 seconds. The entire
local gate then permitted 180 seconds of test execution, including native/browser
tests. This is a demonstrated local gate failure, not just a throughput risk.

### Keep workflow tests out of card integration

Workflow/controller tests belong in a separate lane that runs only when the
workflow changes. An ordinary card/engine batch must not run that lane, including
on validation retries or retargets. The current checkout has 242
`test_card_agent_*.py` modules among its 268 Python modules, plus dashboard
tests. Classify tests by what they validate and make the selection explicit;
the generic runner must no longer discover them as part of the engine gate.

| Change | Required execution |
| --- | --- |
| Cards, engine, fixtures or generated card artifacts | Complete card/engine gate; no workflow suite |
| Pipeline controller, worker, prompt, configuration, workflow test or its shared tooling | Separate workflow lane |
| Both workflow and engine inputs | Both lanes, with separate reports and budgets |
| Retarget onto already tested, unchanged workflow tooling | Card/engine gate against the new target; retain the workflow tooling receipt |

Keep verification-runner/policy self-tests that belong to the engine gate
explicitly selected; do not use those as an entry point to the controller
suite. Workflow selection depends on changes to workflow inputs, not every
engine path a synthetic workflow test happens to inspect. Inventory the shared
scripts, configuration, prompt and test inputs so a workflow change cannot
evade its lane through a narrow filename filter. A change to the lane selector
itself requires its contract tests and the workflow lane.

The workflow receipt must bind the tested tooling revision/input digest. An
engine batch consumes the deployed tooling's existing receipt rather than
retesting it. CI and executor deployment must require that receipt for changed
workflow tooling. An explicit manual workflow test run remains available for
diagnosis. Optimize its slow setup and repeated subprocess work separately,
using per-module timing, without putting it back on the engine batch path.
Preserve the complete game conformance gate. After initially increasing the
local aggregate allowance from 180 to 600 seconds on September 12, the owner
explicitly requested dramatically longer timeouts to unblock integration and
defer optimization. The local aggregate is now 3,600 seconds, primary Rust tests
allow 300 seconds, and web unit tests and hooks allow 60 seconds. Retain measured
timings and two-second optimization targets. The synthetic runner test uses a
five-second per-test deadline with two three-second sleeps, preserving its
check that deadlines reset at test boundaries. Warm, reference, adjacent
analysis and product-runtime budgets retain their existing contracts.
This follows the framework-test separation already
described in the
[test performance plan](test-performance/plan.md#phase-4-make-compliance-execution-persistent).
Before cutover, test both selection paths: an engine-only change must execute
zero workflow tests, and every declared workflow input must require its lane.
Run the complete workflow lane for this implementation merge and measure both
lanes on Ralph. Implement the separation in the runner/CI contract. The shared-host
aggregate allowance does not permit workflow tests in the engine gate or skipped checks.

### Make rejection checks available within the turn

The worker's `local_check()` runs only after the model exits. It checks report
shape, ancestry, a clean tree and the frozen obligations, but it omits checks
that `seal()` performs: non-empty resolution text, retained successor lineage
and additive scope obligations. More expensive normalization, characterization,
focused tests and the full gate run later in another worktree. The existing
prompt lists some commands, but they are not the complete executor contract.

| External rejection point | What the larger model needs during its turn |
| --- | --- |
| Host setup or permission refusal | Prepared inputs, the effective environment and permissions, and executable Chrome/Git/build checks |
| Submission shape, lineage or scope | The same report/manifest validator used by `submit()` and `seal()`, with field/path diagnostics and no submission side effects |
| Artifact normalization and retained evidence | The pinned executor's normalization and characterization tools, plus readable before/after evidence |
| Production-source fence | An explicit repair contract permitting engine/codec fixes, with protected proof instrumentation identified before editing |
| Focused tests, inventory, architecture, lint or production gate | Exact commands and budgets, full logs, failed test identities and a callable full batch check |
| Semantic review | The complete findings and the evidence the reviewer saw, returned to the retained integration context for repair |
| Main movement, capacity or transient service failure | A checked continuation/retarget or operational hold that retains work and does not spend an implementation retry |

Extract shared validation functions rather than maintaining a weaker worker
copy of the contract. Expose cheap report checks and a complete batch preflight
through the pinned executor. Bind both to the batch, target, manifest, tooling
revision and proposed tree; disclose those bindings in each result. All
normalization must be visible to the agent, and the final report must name the
resulting committed tree. Preflight must not seal, publish, mutate live batch
state or consume an integrator round.

Return structured diagnostics with the exact failing command/check, readable
logs, affected fields/files/tests, and the allowed repair operation. The model
must be able to inspect a complete report, fix the cause and rerun the check
without ending its turn. Put the callable commands and effective permission
contract in initial and resumed prompts. Tell larger models to keep repairing
ordinary code, fixture, registration, lint, artifact and report failures;
reserving another round is not their normal repair tool.

Independent semantic review, concurrent main movement and new infrastructure
failures cannot all be predicted before submission. Preserve their safeguards
and return actionable feedback with retained context. The final external gate
still attests to the exact tree; deterministic failures should normally have
been found by in-turn preflight. Initially accept a duplicate successful gate
run; only reuse receipts once their input binding and invalidation are proven.

For sequential local integration turns, retain disposable Cargo profiles by
handing them from a finished batch to the next batch before its model starts.
The worker lock and new integration lease must fence the handoff. Every donor
turn must have released ownership with stopped-process evidence; its latest
successful submission or retained checkpoint must still match a clean source
commit on this host. Move profiles by same-filesystem rename, preserving source,
reports, and verification evidence. Never overwrite a recipient's existing
profile, follow a symlink, or fall back to copying a large cache. A cache miss or
failed move must leave ordinary validation available in the same turn. Before
moving a profile, quarantine Cargo fingerprints for local packages named by
both source trees' tracked manifests. Recipient source timestamps can predate
the donor's build, so keeping those fingerprints can incorrectly reuse an old
executable. External dependency artifacts remain reusable; local packages
rebuild, and all required checks execute. This optimization provides no
validation credit. The existing disk policy remains in force.

Transport oversized consolidated review documents through the existing bounded,
compressed JSON attachment format. Preserve the complete document, its label,
content digest and exact target commit/tree binding. The reviewer must receive
the decoded file. Full in-turn preflight must also construct the downstream
review job, so an evidence transport refusal is visible before submission.
Construct and validate the job before reserving a reviewer; release an unused
reservation if the proposal changes before the review is recorded. A transport
repair on an awaiting-review batch must preserve its completed validation.

Acceptance requires a deliberately failing submission/normalization/test to be
diagnosed and repaired through the model's tools in one active turn, with no
rejected submission or new round. Also test an amended/retargeted batch, an
engine/codec repair and a genuinely unavailable service. Track how often a
deterministic failure is first discovered after the model exits, separately
from semantic review and target changes. That rate, together with settlement
time, is the main measure of this work.

### Execution permissions and preparation

The worker always requests `workspace-write`. The prompt grants all repository
files, but actual execution is narrower. Retained transcripts show:

- The active round could not edit its own clone's Git worktree metadata because
  Claude classified it as sensitive and requested an unavailable approval.
- Both inspected batches tried to restore research sources and hit denied
  network requests to Wizards/Scryfall.
- Two Chrome runs failed on profile writes and `socket()` inside the sandbox.
- The agent had to rediscover missing inputs and manually supply build/browser
  environment settings. The worker's environment allowlist drops
  `CARGO_BUILD_JOBS`, `CARGO_INCREMENTAL`, `VIZIER_RUST_TEST_JOBS` and `CHROME_BIN`
  configured on the service.

Add an explicit trusted-integrator execution mode. On the dedicated Mac
integration worker, permit normal host process/socket/network operations,
the batch worktree, its Git administration, build caches and browser profile.
An operator-style Codex invocation with `danger-full-access` and
`approval_policy="never"` is the simplest implementation, but the worker
currently hardcodes the sandbox mode and requires a code change. Keep this
mode restricted to the integration role; editor and reviewer defaults remain
separate. The deterministic wrapper retains publication, reservations and
receipt ownership. The agent receives authority to repair the batch, not to
push main directly or alter the live databases.

Prepare pinned research snapshots, dependencies, the browser executable/profile
and an explicit build environment before the model starts. Give every batch
its own writable browser profile. Retain a reproducible preparation record.
Avoid making the model troubleshoot host setup in each new worktree.

### Validation authority

OS permissions alone cannot remove the most consequential failure. The
characterization checker fences `vizier-magic/src/state`, core, wire/protocol
sources, Cargo manifests and existing cases together with the proof harness.
The integrator is told to repair all engine/codec files, yet those repairs can
fail the frozen proof-source check. Round 2 explicitly replaced a registered
ability-granting operation with a marker workaround to avoid the state fence;
the following review found architectural/semantic problems.

Separate trusted proof instrumentation and retained case assertions from the
production code they test. Allow reviewed engine, state, codec and version
registration repairs within the frozen batch. Run a pinned external verifier
against the resulting tree, preserve the old case identities/assertions and
command traces, retain before/after evidence, and check contiguous version
migrations. Changed proof instrumentation must remain a separate reviewed
workflow update. This replaces an overbroad path restriction with evidence;
it does not make arbitrary re-recording an approval.

An accepted target with a stale retained baseline needs a distinct checked
baseline-repair/retarget operation. The current checker reads the target's
immutable baseline blob, so a child commit cannot repair that anchor. Let the
integrator prepare the repair and its evidence, route it through independent
validation/review, and continue the retained work after the target advances.
Do not merely catch and ignore `accepted base does not reproduce retained
baseline`.

The in-turn preflight above must use the executor's pinned implementation. The
prompt currently calls the candidate tree's checker, which can be older than
the executor's checker; normalization and test-inventory behavior also differ.
Broader filesystem permissions do not fix this mismatch or grant authority to
change an immutable accepted target.

#### The integrator repairs tooling; the gate stays pinned (September 24)

Until 2026-09-24 the proof-source check protected all of `scripts/`, so
every integration block a tool or test caused waited one to three hours
for a supervisor repair, receipt and runtime switch: an increment-check
bug, frozen class-template hashes, and twice unit tests that pinned
registry state (batch 48f280fc stopped at 21:26 UTC when it registered
enters-gain-life). The owner decided the integrator fixes what it runs
into itself, with no separate reviewer.

`PROTECTED` in `card_agent_integrator_proof_sources` is now the explicit
list of files that judge a batch, with the reason for each. Two kinds:

- What the batch's own checkout executes. Validation runs `scripts/verify.sh`
  and the architecture check relative to the checkout, so the batch tree's
  `verify.py`, its imports, the Rust and Python runners and their lane and
  selection policy, and the conformance runner decide the gate's outcome.
  The card-integration lane is sound only because the runtime's
  `card_agent_validation_scope.require_report` recomputes the stages and
  requires every `TRUSTED_INPUTS` file to equal its own copy; a batch whose
  copy differs falls back to the full-repository route, judged by the tree's
  `verify.py`. These stay pinned to the target.
- What the pinned runtime executes: the integrator's step functions, seal
  and report contract, preflight, adoption, handoff, publication and the
  characterization tools. A batch's copy never judges that batch, but once
  published it is the next runtime's judge, so a change is a workflow
  repair.

`policy/required-tests.json` is pinned by its `schema_version`,
`canonical_stage` and `required` keys only, because a batch that adds a
Rust test must accept it into `selected_tests`. Everything else under
`scripts/` is the integrator's to repair in the batch
(`card_agent_integrator_authority`):

- a changed gate file is refused with the gate listed;
- a changed test file (Python, Node or Rust) keeps its test functions unless
  the whole file is deleted or the report names the removed tests with a
  reason;
- every file under `scripts/` the integrator changed beyond what a frozen
  candidate brought is listed in the report's `tooling_changes`, which the
  seal receipt and the `batch-settled` record carry for audit.

`--checks narrow` reports all three, given the request (the listing only with
`--report`), and runs the Python test modules the batch changed, whose script
it changed, or that read a policy file it changed, in both lanes; `--checks
full` checks the report before anything else and runs the workflow modules
again on the normalized tree, since the gate runs only the engine lane. The
report contract behind `--checks full`, `--checks final` and the seal refuses
the same findings. Tests state a family's proof in a fixture
registry (`scripts/tests/registry_fixture.py`), and a workflow-lane lint
refuses one that asserts a named family's proof against the live registry.

Some tooling the integrator meets runs from the runtime, not the tree: the
packet check's `check-card-increment.sh` is resolved beside the runtime's
`card_agent_tools.py`. A repair to it reaches main with the batch but takes
effect at the next runtime deploy, so that batch still reports blocked.

## Astra migration

The owner selected the Mac for Astra integration and repair builds on September
12: Astra runs here; Ralph runs only Opus and Luna. Keep the staging databases,
queue and publication coordinator on Ralph. The existing Mac reviewer and
repair supervisor keep their separately configured Opus backends.

A read-only, ephemeral local `codex exec --model gpt-6-astra` smoke call returned
`ASTRA_LOCAL_READY`. Local Rust 1.98, Node 26, wasm-bindgen and Chrome checks
pass, and pinned research snapshots are available locally. This proves access
and tool availability, not integration throughput or a passing production gate.
Use four local build/test jobs initially, matching the existing Mac worker
environment. Do not start additional Astra jobs or integration preflight builds
on Ralph.

The local worker obtains checked batch, round, target, manifest and lineage
authority over SSH. Both hosts must use matching tested workflow inputs.
Normalization and preflight commands execute locally; the remote authority
command performs no builds or submission. An outage returns a diagnostic while
retaining the work and round. Fleet reservations still belong to the shared
coordinator; moving the model does not create extra capacity.

The official [Astra migration guidance](https://developers.openai.com/api/docs/guides/latest-model?model=gpt-6-astra)
identifies `gpt-6-astra` and recommends preserving effective reasoning effort
for the initial migration. The worker already supports `backend="codex"`.
Start with the existing `xhigh` effort for a comparable run; then compare
`high`/`low` on retained representative integration work if model time remains
material. Existing legacy Astra profiles use `low`, but they are not a timing
measurement for this integrator.

The model-only configuration delta is:

```json
{
  "backend": "codex",
  "model": "gpt-6-astra",
  "effort": "xhigh",
  "roles": ["integrate"],
  "execution_mode": "trusted-integrator",
  "ssh": "ralph"
}
```

Run the worker service on the Mac with this external integrator configuration.
Stop the old Ralph integration worker with a retained handoff containing its
committed and working changes, transcript and request. Verify its process group
has stopped before the local worker claims the same request. Leave the separate
Mac reviewer on its own configured backend.

A direct config flip during the current batch is insufficient:

- `thread()` reads `thread_id` without checking its recorded backend. It would
  pass a Claude session ID to Codex. Store provider-specific session records,
  retain the old record, and give the first Astra turn the complete manifest
  plus an explicit handoff and existing worktree. Subsequent turns resume Astra.
- A retarget creates a new batch directory and currently loses the predecessor's
  session. Retarget within a backend should carry a checked continuation or
  handoff and preserve its accumulated diagnosis, without reusing stale target
  instructions.
- Use Codex JSONL `thread.started` and usage events rather than finding a
  session ID in the first 8 KiB of human-readable output. Record backend,
  model, effort and usage per attempt. The integrator model invocation currently
  has no explicit shared model/Astra reservation in its worker; add one with
  checked release before increasing concurrency.

Switch at a completed round boundary, or preserve a deliberate interrupted
handoff including working changes. Do not kill useful work merely to change
the model. Test initial execution, same-backend resume, backend change,
retarget, timeout, malformed report and interrupted submission.

## Order and acceptance

On September 12 the owner prioritized starting the backlog with the tested
integrator. The matching workflow receipt and checked handoff permit that
cutover while mainline verification continues. The full engine gate and
existing semantic review still protect publication. Finish auxiliary baseline
review automation after the worker starts. If optimization cannot make slow
engine tests reliable in the shared suite, place them in an adjacent required
lane with explicit coverage and its own report and budget.

1. Separate the workflow-test lane, require it for workflow changes, and land
   the reconciled deployed pipeline after it passes. Prove an engine-only
   batch runs no workflow tests. Use the approved 3,600-second local aggregate
   allowance; keep main's individual-test, warm, reference and runtime budgets.
2. Expose exact in-turn submission and batch checks, with complete diagnostics.
   Prepare the environment and trusted integration permissions those tools
   need. Test Chrome, Git and the full engine gate on the Mac. Replace the
   production-source fence with checked repair authority and a distinct
   baseline-repair route. Keep independent semantic review and publication.
3. Prove the larger-model repair loop can fix predictable gate failures before
   its turn ends. Keep Luna's bounded editor/handoff policy separate.
4. Add backend-aware continuation/accounting; switch the integrator to Astra
   at a retained boundary and observe one complete batch. Model migration
   supports the repair loop; it does not replace making the checks accessible.
5. Reserve capacity for review/integration and hold new editor dispatch when
   review is waiting. Keep the present three-editor limit until this works.
6. Measure comparable batches: time to first full pass, total model/tool time,
   validation attempts, review repairs, retargets and time to settlement. Do
   not equate faster model responses with higher card throughput.

The existing supervisor queue includes tested but undeployed fixes for capacity
backpressure, dispatch-recovery noise, formatting diagnostics and cache release.
Review their recorded tests and land each relevant repair on main. They should
not remain indefinitely on executor-only branches.

| Retained repair | Tip | Scope |
| --- | --- | --- |
| Dispatch recovery grace | `dd3249154` | Supervisor observation |
| Format refusal paths | `5d6bc5948` | Editor diagnostics |
| Finish the certifying gate | `b9ec77279` | Editor timeout handling |
| Release settled caches | `8f3f6c1af` | Integrator disk cleanup |
| Capacity is a normal hold | `f80cc24af` | Campaign intake |
| Preserve the closing gate allowance | `c0824bd0a` | Editor tools |
| Local per-test ceiling | `e80d55b64` | Gate timing policy |
| Crashed adapter stderr | `e687b1b06` | Compliance diagnostics |
| Public schema tree regression | `93bdf95cd` | Protocol tests |

None of these tips is an ancestor of the assessed main. The final three's
changed files still differ from main by their original patches. The merge
candidate contains the deployed executor baseline, not this queue.

## Validation record

The merge rehearsal resolves all five conflicts and keeps all production Rust
and card artifacts identical to `1c075be95`. All seven dashboard JavaScript
tests pass; the integrator/characterization modules compile and the diff has no
whitespace errors.
The first broad run finished with 148 modules passing and 120 failing. Of the
failures, 105 were module-import errors addressed by the shared runner fix.
Ten other modules tried to read newly merged tooling from the still-uncommitted
HEAD; that HEAD was main and did not yet contain the tooling. A committed-tree
retest passed 12 of the 15 non-import modules. The remaining three failures
were stale canary stage/count expectations, a historical-schema fixture that
recreated an already initialized table, and an Astra staging test expecting
the old fleet slot policy. Those fixtures now match the deployed contracts;
all five affected tests pass. No production admission or slot policy changed.
All 105 previously failing modules now pass isolated import checks, but their
complete test bodies have not all been rerun. The broad result is not a passing
merge receipt; a final complete workflow-lane run remains required.

The isolated integrator module passed all 23 tests through the corrected
repository runner in 164.6 seconds. The broad run already establishes the
local 180-second gate incompatibility; its functional results do not waive
that budget failure.

The two Astra profile tests reported as pre-existing failures were caused by
ambient executor configuration. They now use explicit external bindings. All
20 Astra tests and all 22 backend tests passed without a host-wide backend
override.

The first combined-suite run exposed another mainline mismatch: newer pipeline
test modules import sibling script modules directly, but the repository runner
only put the repository root on `PYTHONPATH`. The integrator tests failed to
import `card_agent_baseline`. The runner now includes `scripts/` while retaining
the root and inherited search path. A subprocess regression reproduced the
failure with an empty operator `PYTHONPATH` and passes after the fix; all three
runner tests pass.

No main push, live executor upgrade or model change has been performed by this
assessment.
