# Card workflow: consolidation, performance and model escalation

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

Reviewed: 2026-09-07. Local execution profiles, review receipts, SSH transport
and the read-only dashboard are implemented in a dedicated workflow branch.
See [operations and remaining launch checks](card-worker-operations.md).
The live Dark queue and backend deployment remain unchanged.

## Decision

Keep Luna/max for card consumers, compiler composition and bounded foundations.
Add Astra for difficult contract design and implementation, semantic
consolidation, and measured optimization. Use the existing SQLite coordinator,
isolated executor, immutable candidates and deterministic validators for both.
Do not introduce a second orchestrator or an agent hierarchy.

Review a shared foundation before dependent workers start. Review the combined
epoch before release preparation. Optimize demonstrated bottlenecks at those
boundaries, with a bounded repair budget. An agent's approval cannot replace a
test, waive a budget or authorize publication.

This extends the rolling-epoch design on `codex/global-card-queue-plan-dark`.
It preserves its intake cutoff, two-epoch horizon, selective refresh and
terminal-state reconciliation. It does not reopen the current backend release.

## Evidence reviewed

The comparison uses immutable snapshots, not the other worker's live edits:

| Lane | Revision | Scope |
|---|---|---|
| Shared starting point | `79aef71f6` | Main before the two latest backend lanes |
| Shahrazad and autotap | `ffb7ee6af` | Runtime isolation, normal admission, retained-host schema binding and follow-up mana ranking |
| Backend consolidation | `fc662c5bb` | 47 commits after the shared base, through scheduled step/player scope and the publication draft |
| Global workflow | `c7e6858f9` | Queue, runner, launch audit, retrospective contract and bounded epoch implementation |
| Retained Dark workflow | `a9c6dbc55` | Historical stable-base implementation |

Inspect a source absent from this checkout with, for example:

```sh
git show fc662c5bb:design/early-expansions/final-delivery-audit.md
git show c7e6858f9:design/global-card-queue.md
```

This review examines the commit inventory, architecture changes, scripts and
retained audit reports. It does not rerun their benchmarks or certify the
combined release. Tetravus's earlier foundation history comes from
`design/early-expansions/milestone-5-batch-b.md` at the reviewed backend
revision. The backend audit still records
open consolidation and reference-budget work at the inspected revision.

### The plan already asks for much of this

`design/luna-card-workers.md` calls for a semantic consolidation reviewer,
identity-independent foundations, complete Oracle rendering, Route D/E review
and deterministic post-agent validation. `design/global-card-queue.md` includes
an epoch consolidation step and an ARN/ATQ retrospective before epoch zero.
The [early-expansions plan](early-expansions.md)
requires an end-of-set consolidation and throughput audit.

The implementation does not yet provide that complete review loop:

- `card-agent-epoch-build.py::consolidation_command` invokes the architecture
  checker with deferred census refresh. It does not invoke a semantic reviewer
  or bind a reviewer decision to the combined tree.
- `card-agent-runner.py` fixes both the resolved job and executor environment
  to Luna/max. The shell wrapper accepts a model, but that is not a durable,
  per-attempt escalation policy.
- The job schema names investigation, consumer, compiler and foundation jobs.
  It requires cards even for work whose subject should be a subsystem. It has
  no explicit consolidation/optimization purpose or escalation record.
- Terminal `needs_review` and `needs_foundation` outcomes preserve evidence and
  claims. The coordinator lacks a bounded Astra path to resolve them.
- Foundation validation runs a fast gate and declared quick runtime workloads.
  That is useful coverage, but it does not by itself require separate latency,
  structural-counter and owned-heap evidence or prove workload reachability.
- The launch audit says the canary fills, drains and promotes in stages. It
  cannot yet re-investigate newly unlocked consumers within the same run.

### Findings that change worker assignments

| Change | Evidence and implication |
|---|---|
| Token-owned abilities for Tetravus | Face-only catalog ownership was insufficient. Shared token-body compilation, self-reference scope, nested rendering, creator LKI and runtime activation all needed attention. This is contract work before it is a card task. |
| Jihad and Ydwen consolidation | Entry-color/opponent/land-type siblings became one typed entry-value action. Attack/block constraints share captured-rule operands; combat changes share membership operations. A passing card case can still leave a narrow semantic owner. |
| Grouped continuous effects | `f28e94100` gives one requested effect one runtime identity, with bounded per-part captures from `881fb9a9f`. Compiler contribution count had hidden runtime allocation, identity and lifecycle differences. Review through committed events and retirement. |
| Scheduling and Oracle rendering | Earlier renderers inferred payloads from damage, pump or keyword patterns. Later changes decode primary, companion and trigger metadata. `82e2538be` also separates the next draw step from the controller's next draw step. Compiler/render round trips alone had not proved runtime timing. |
| Shahrazad isolation | Field-by-field reset and broad arena filtering gave way to game-owned runtimes and scoped queries. A test that repeats the reset field list can share the implementation's omission. Ownership and lifetime need review before patching individual symptoms. |
| Retained executable compatibility | The host had a schema-5 assumption alongside a schema-6 core. Bind codecs to the selected executable, including retained engines. Internal version edits must invalidate host/restore evidence when affected. |
| Autotap opportunity ranking | `a584aaea9` preserves later mana options through bounded shared search, manual-choice precedence and grouped/exhaustive agreement. Heuristic extensions need explicit search limits and a complete fallback, not a second planner. |
| Test and build changes | The backend removes uncompiled source copies, moves catalog compilation above runtime loading, batches printing scans, reuses test processes and trims repeated fixture work. Refresh grants, examples and commands from the compiled owners at the new base. |

A smaller enum is not enough: the audit still reports many single-consumer
effects/actions with zero runtime card-name debt. Some represent distinct rules.
Require a reason and a counterexample for retaining or merging a flagged pair;
do not ban a legitimate single-consumer rule or make every operation generic.

## Routing and escalation criteria

Use risk and missing contracts, not Oracle length, set rarity or file count.
Route labels still describe the implementation change; model choice is a
separate policy decision.

| Work or trigger | Assignment |
|---|---|
| Parsed card, complete existing semantics | Luna/max, usually 4–8 consumers |
| New wording composed from existing operands | Luna/max compiler cluster with renderer and rejection cases |
| New leaf with a reviewed contract, current examples and complete grants | Luna/max foundation; Astra review before dependent consumers |
| Existing primitive has the wrong owner, identity, lifetime or scope | Astra contract design first; implement the difficult core with Astra |
| Nested ownership, resumable cross-domain choices, hidden-information or player-departure semantics | Astra foundation, with explicit invariants and acceptance cases |
| A new card-engine persisted contract or unsupported subsystem assumption | Astra supervisor decides the exact foundation and compatibility strategy under the versioned delegation below; unrelated service/product changes stay outside its authority |
| Two candidates duplicate meaning or disagree on shared behavior | One Astra consolidation job for that semantic owner; hold its consumers |
| Same semantic failure after one informed Luna repair | Preserve the failed attempt; create one Astra triage/repair job |
| Work budget ends after useful but incomplete implementation | Astra triage decides smaller grants, foundation repair or implementation; do not rerun the same prompt |
| A confirmed performance regression or repeated build amplification | Astra optimization job with immutable baseline, workload and acceptance bound |
| Toolchain outage, missing snapshots, zero-test selection or malformed gate evidence | Operational/tooling repair first; do not charge a card's semantic retry budget |

Escalate on the first discovery of a false assumption or missing contract.
Do not require Luna to fail twice at Tetravus before assigning the foundation
to Astra. One repair is for a local, understood mistake inside a sound grant.
A failed final validator marks the attempt failed; any subsequent repair is a
new recorded attempt under the coordinator's policy, never an implicit success.

Suggested initial profiles are `luna-edit` = `gpt-5.6-luna/max` and
`astra-review`, `astra-implement`, `astra-optimize` = `gpt-6-astra/xhigh`.
These are proposed workflow profiles, not measured optimal settings. Official
documentation lists the selected reasoning levels for
[Luna](https://developers.openai.com/api/docs/models/gpt-5.6-luna) and
[Astra](https://developers.openai.com/api/docs/models/gpt-6-astra).
Preflight the exact pair through the installed executor before leasing
work; do not silently substitute a model or effort. Keep actual invocation and
usage in attempt provenance. The wrapper's current model override is not enough.

Run Astra on the local Mac initially; keep Luna and native validators on Ralph.
Ralph owns the only writable coordinator database. Local executors lease work
through SSH commands and return immutable results and candidate bundles; never
copy or network-mount a writable SQLite database. An offline Mac leaves Astra
work queued, without silently moving it to Ralph or changing its model.

Start with one Astra slot within the existing editor cap, retaining at most two
independent shared-owner edits and two fixed validators. Reuse the Astra slot
for reviews and repairs; do not reserve a permanently idle machine. Give
reviews blocking promotion priority over speculative investigation.
Each profile also needs an explicit wall-time, tool-call and model-usage ceiling
before launch. Record actual usage and stop at that ceiling; changing model or
splitting a job must not erase the accumulated repair cost. Calibrate those
ceilings in the bounded evaluation before enabling unattended Astra work.

### Tetravus as an acceptance example

At the old face-only base, assign Astra the ability-owner/token-body contract,
not a monolithic instruction to make Tetravus pass. Its evidence should include:

- a token body through the production compiler, artifact loader and renderer;
- activation after creator departure, copy and checkpoint/replay;
- literal token names versus creator and embedded self-references;
- recursive/failed compilation and bounded nested expansion;
- quantity choices at zero, one and many, both upkeep orders, and provenance
  that distinguishes a creator's retired incarnation from a returned card;
- legal attachment controls, the token restriction, and observable results.

Then assign Luna the canonical card cases and additional consumers against the
accepted contract. Retain one end-to-end card witness in the foundation work.
Do not force fake generic Oracle wording into a foundation case: use canonical
cards through production compilation, with identity-independent controls at
the layer that owns the rule. Do not add private extension facts merely to
inspect implementation bookkeeping.

We have not run a controlled Luna trial at that historical Tetravus base.
This routing decision follows the demonstrated architectural scope; it is not
a claim that Luna failed that experiment or cannot implement foundations.

## A bounded review and repair cycle

```text
investigate -> route and grant -> isolated implementation -> focused evidence
                                      |
                             foundation review, if needed
                                      |
frozen epoch -> combine -> semantic review -> selected repairs
                                      |
                      prepare once -> full gate + affected performance
                                      |
                            retained green delivery
```

1. **Before granting a foundation:** identify the owner, old/new consumers,
   compiler reachability, render/decode coverage, lifetime invariants and any
   compatibility reservation. Investigate without speculative code if one is
   unknown. Approve Route D/E contracts before implementation.
2. **At foundation completion:** run a fresh read-only Astra review of the
   diff and evidence before fan-out. Trace source, IR, runtime events, restore
   and rendered text. Request missing discriminating tests. A contract-changing
   repair produces a new capability revision before consumers are leased.
3. **At epoch intake:** retain the existing fixed base and cutoff. Reconstruct
   candidates and run their scoped checks. Perform one combined Astra review
   before publication and release-profile preparation. Card-only epochs get a
   smaller scope: canonical semantics, evidence, and undeclared capability edits.
4. **Repair selected findings:** semantic defects, duplicate owners, missing
   behavioral witnesses and enforced regressions block affected work. Put
   cosmetic ideas and unmeasured optimizations in the backlog. An Astra editor
   returns a bounded repair candidate; a fresh review validates the changed
   contract. Neither editor nor reviewer accepts its own policy exception.
5. **Freeze implementation:** generate aggregate artifacts and prepare the
   exact native, WASM and adapter profiles once for the final tree. Run the
   full gate and the union of affected performance families. Retain reports
   by digest outside reusable targets. New source edits invalidate affected
   preparation and evidence; a passing old tree is not a passing repair.
6. **After delivery:** record review findings, accepted/rejected optimizations,
   preparation cost, semantic failures and human time. Refresh capability
   examples and reopen dependent investigation at this defined boundary.

Standalone foundation review keeps its existing bounded retry policy. A frozen
epoch may receive at most six exact-tree semantic reviews, including its first
review. Each rejection gets one deduplicated supervisor plan and at most one
independently validated repair before the next review. One Astra triage may
split a failed job into reviewed successors; it must not reset its lineage's
automatic repair counters. After the limit, retain `needs_review` with evidence
for the operator and continue unrelated work.
Deduplicate escalation by semantic owner/revision and failure fingerprint so
ten blocked cards do not launch ten Astra implementations.

A reviewer must give code references, affected consumers and a counterexample
or failed invariant for a blocking finding. Unsupported style preferences do
not block. Record uncertain contract questions as requiring review, not proof
of a defect or permission to pass. Store the reviewed tree, candidate list,
evidence digests, policy version and findings. A missing, stale or invalid
review cannot authorize promotion. Tests still determine executable results.

### Rebase and ownership rules

For a repair confined to existing candidates, keep the original green base
and card intake. The canary queues an Astra/xhigh supervisor on the local Mac
after a rejected epoch review. The supervisor proposes exact replacement
assignments. The coordinator copies source cards, base, dependencies and job
identity from its retained records, then checks the proposal before admitting
it. An operator can still use `card-agent-epoch-repair.py admit` on a paused,
quiescent queue for an explicit grant outside automatic policy.

The existing local Astra/xhigh executor builds replacements in disposable
worktrees. The canary waits for them, runs independent validation on Ralph,
then replaces the selected candidates in one transaction. It repeats focused
checks, publication, the epoch review and the production gate. It retains the
epoch ID and six-review cap. Failed/refused repairs retain their evidence.
An admitted repair does not permit promotion of the original rejected tree.

### Supervisor authority

#### Delegated foundation decisions

On September 8 the user delegated card-engine foundation and compatibility
decisions to Astra/xhigh, including Thelon's durable ability-text repair.
Neither the user nor the root assistant needs to approve each such decision.

`card-foundation-authority-v1` permits exact Rust source/test grants in the
core, rules, content, compiler and MTG crates, the listed engine protobufs,
both compatibility ledgers and `design/card-foundations/` notes. Astra must
retain original card evidence and claims. The coordinator permits up to 48
added and 96 total paths; serialized jobs require Astra typed-foundation proof.
Workflow, auth, hosting, deployment, deletion, budgets and unrelated product
changes remain outside this delegation.

Astra records affected serialized boundaries, old-data behavior and one of
`unchanged`, `retain-pinned-engine` or `tested-upcaster`. It names exact hash,
checkpoint, replay and compatibility tests in the assignment evidence. A
versioned strategy must include both ledgers and the version-migration claim.
The coordinator appends the decision to the repair's `contract_spec` and binds
the approval to the immutable manifest, model receipt and failed source review.
Independent validation and a fresh exact-tree semantic review still follow.

Astra typed-foundation packets can name all nine existing delegated serialized
boundaries. Their claim-count bound derives from the same supported vocabulary
as the authority, so a typed-IR repair can retain its six owners and also claim
state, snapshot and event changes. Other packet limits remain unchanged. This
corrects packet representability, not authority: exact grants, retained evidence,
typed-IR owners and all four compatibility proof groups are still required.

Legacy receipts keep their authority. A legacy `owner-review` scope refusal
can receive one new policy-bound supervisor job; retries cannot recreate it.
The six-review cap, candidate history and existing execution limits remain.
Standalone parked intake items keep their existing state until an admitted
foundation successor covers them; this change does not restart failed editors.

The following sections describe the retained legacy policy and manual fallback.

`card_agent_supervisor_contract.py::AUTHORITY` defines the first automatic
grant policy. Its version and contents accompany the task and must still match
at admission. The supervisor uses a read-only task, a 900-second execution
limit and the existing single local Astra slot. It can return `repair`,
`defer`, `owner-review` or `refused`; it cannot approve an epoch. The coordinator
keeps one planner job per rejected review, including across restarts and policy
changes. The six-review epoch cap permits at most five repair/review transitions
after the initial review. Neither model can increase that budget.

The coordinator admits at most eight replacement packets, 48 exact paths in
total and twelve added paths. It permits existing game/compiler owners, their
test files, generic foundation cases and the assigned cards' existing
case/support/evidence paths. A blocking review may additionally route its exact
named owner in the non-serialized characteristics evaluator family; the same
path is unavailable when merely requested by the repair planner. Runtime
repairs require typed-foundation evidence; compiler repairs require compiler
and roundtrip evidence. The proposal must retain the original claims, required
paths and declared evidence. It cannot grant workflow scripts, policy files,
other cards, state models outside that evaluator family, wire schemas, codecs,
hashes, migrations or new serialized contracts. The independent reviewer must
also reject semantic contract changes inside an allowed file.

The coordinator binds admission to the failed build, selected commits, source
review, policy and artifact-backed supervisor receipt. It transfers ownership
in one transaction under the running canary's authority, with no live leases.
Only independent validation can replace the original candidates. The canary
then repeats the focused/publication checks, obtains a fresh semantic review
and runs the production gate. Each build keeps its own report and log.

Routine repair assignment no longer needs a human. Policy expansion and
product/public-contract decisions still do. A supervisor may quarantine
candidate-local work only when every blocking finding maps to its already
granted paths, the mapping is unique, no survivor depends on it, and at least
one unrelated selected candidate remains. The coordinator atomically changes
that candidate's epoch disposition and job/candidate status to `needs_review`,
records the exact build, review, supervisor receipt and finding digests in the
SQLite failure queue, and retains its claims and complete history. The reduced
cohort restarts focused checks and semantic review from a fresh boundary.

Quarantine is not success, deletion or a retry-budget reset. The dashboard
shows parked candidates separately; they stay ineligible for later epochs
until an explicit reviewed successor supersedes them. Shared or uncertain
attribution, an all-card failure, dependencies on the failed candidate,
overlapping assignments, authority expansion and public-contract decisions
still stop for owner review. Standalone foundation rejection and arbitrary
failed editors keep their existing disposition until that same attribution
contract is extended to them.

Planner attempts use the existing SQLite history and token accounting. The
dashboard splits planning cost among the selected candidate cards, without
counting the planner as another card implementation. No separate supervisor
database, writable agent API or approval model is required.

#### Owner-approved contract repair

For an `owner-review` result, the integration owner supplies one complete
replacement manifest through `card-agent-epoch-repair.py admit --owner-approval`.
The approval names its SHA-256, the retained supervisor, the serialized owners,
and the compatibility decision. Admission requires a paused queue without live
leases. It checks the exact failed review, selected candidates, green base,
original claims, required paths and evidence before transferring ownership.
The transaction records the approval and supervisor receipt with the manifest.
Changing the manifest requires a new decision. Approval does not reset the
planner, candidate lifetime or six-review cap.

Typed-IR Astra foundation packets may grant up to 96 exact paths to cover
constructors, hashes, codecs, rendering and tests in one repair. Other packets
retain 48; automatic supervisors retain their twelve-added/48-total limits.
The larger packet limit grants no authority by itself. The owner must approve
the exact serialized repair. Workers cannot create tag reservations or change
compatibility policy beyond that decision.

Use `card-agent-workflow-upgrade.py` for a stopped canary that already accepted
an epoch. It records an exact old/new executor pair and the previous config and
report digests. Only descendant changes under `scripts/` and `design/` qualify.
The command leaves source pins, accepted deliveries, frozen retrospective
versions and historical reports unchanged. The resumed canary records the new
executor SHA and still verifies the accepted prefix and all remaining gates.
Engine rebases require the separate source-integration review.

An owner may correct a blocked, candidate-free repair's file grant once with
`card-agent-epoch-repair.py amend`. The command requires the previous manifest
digest and a new exact approval. It preserves job IDs, card intake, claims,
version decisions, prior attempts and retry counters, while adding at most
twelve paths and retaining evidence. A second omission requires redesign of
the assignment; workers cannot cycle through fresh scope revisions. Artifact
version repairs must include the migration ledger in their initial grant.

Recheck affected descendants as a group after a repair. Unrelated candidates
retain their immutable evidence; they still run in the final combined gate.
Keep the two-epoch horizon and refresh-generation limits. A speculative
consumer must not keep rebasing on each Astra intermediate commit.

If shared-owner consolidation requires a broad redesign, close or defer that
foundation cohort. Build an independent subset from the retained green base,
with its own reviews and gate, instead of removing hunks from a partly repaired
epoch. A final integration rebase repeats affected review and validation; an
approval of the pre-rebase tree does not cover the new tree.

## Optimization criteria and validation cost

Measure runtime cost and development-loop cost separately. Historical audit
results support the following choices; they are not new benchmark runs:

| Observation | Workflow response |
|---|---|
| Tetravus release preparation took 119 s and 168 s; its shared foundation and systemic gates included much broader work than card cases | Charge foundation preparation once to its capability cohort. Keep card evidence separate. |
| A late scheduled-text correction invalidated a 373.69 s adapter build and a 119.35 s probe build | Finish contract/renderer review before release preparation. |
| Compiler edits rebuilt MTG/wire through the adapter's compiler feature | Adopt `c1044aef9`'s cold catalog boundary and check the actual normal adapter dependency graph. An all-feature build is not proof of isolation. |
| After that split, a compiler-only comment edit rebuilt three units in 81.98 s while runtime content/MTG/wire stayed fresh | Record Cargo freshness and profile keys; do not derive a speedup percentage from thermally different earlier builds. |
| Matched audit trials reduced printing selection from 11.09 s to 0.45 s and native test process time from 23.23 s to 18.99 s | Bring the existing cache and process-group fixes into the queue tools; do not implement competing optimizations. |
| Some reference groups still exceeded budgets despite correctness passes | Preserve separate correctness/performance status and their failing command result. No model may mark this fully green. |

For a new optimization job, require one of:

- an enforced workload failure reproduced with the recorded environment;
- a new unbounded scan, repeated semantic analysis, duplicate live owner or
  incorrect cache dependency, supported by a trace or code witness;
- a material matched regression: initial investigation threshold of ten
  percent in CPU/instructions/owned heap, with repeated samples and explanation;
- avoidable preparation or gate work occupying at least a quarter of two
  consecutive epoch critical paths, or publication throughput falling below
  editor throughput for two epochs.

These numerical thresholds open investigation; they neither waive existing
limits nor prove an optimization worthwhile. A hot-path or correctness defect
needs no minimum percentage. Historical records with unavailable timings must
remain unavailable, not zero. Profile the bottleneck before assigning a fix.

Use immutable before/after binaries, identical inputs and interleaved runs.
Record at least three pairs for a development-loop comparison, and use the
runtime harness's prescribed sample counts for latency. Capture wall and
user/system CPU with `time -lp` on macOS or `resource.getrusage`/`time -v` on
Linux; retain instructions when supported, cache state, worker count and
thermal/load data. Instrument the adapter child when measuring adapter work.
RSS is not match-owned heap. Never sum overlapping build durations as elapsed
time or count fail-fast cancellations as independent failing tests.

For affected runtime families, require separate uninstrumented timing,
structural counters and peak/retained/teardown heap evidence, plus checked
reference and replay comparisons. The workload must reach the changed code:
T500 alone did not prove token-owned activation or creator-LKI behavior. Add a
bounded semantic workload if none does. For test-runner optimizations compare
the exact test inventory, raw outputs, case results and end-of-stream checks.

Use the new backend's batch preflight, exact test inventory, shared test packs
and reduced phase-driving fixtures. A keyword must have an independent behavior
witness; merely observing its presence can miss a broken permission query.
Test negative cases at the intended rejection point with a legal control.
Keep public typed observations small and put exhaustive matrices in the
foundation owner, not in each card's set case.

## Coordinator and tool changes

Implement this as extensions to existing components on the workflow branch:

1. **Attempt profiles and purposes.** Add a coordinator-selected profile and
   purpose to versioned job/attempt records. Use existing jobs for design,
   implementation, consolidation review/repair and optimization; permit
   subsystem jobs without fictitious card identities. Update the job schema,
   contract validator, runner, provenance and executor environment together.
   User/model output cannot change its own profile, grants or retry allowance.
2. **Escalation transitions.** Record typed reason, predecessor attempt,
   failing report/fingerprint, capability revision and automatic budget.
   Reuse terminal supersession and claim transfer in one SQLite transaction.
   Preserve failed attempts. Separate operational retry from semantic repair.
3. **Review gate.** Extend epoch building to require a read-only review record
   and validated repair candidates before publication. Bind approvals to exact
   trees and evidence. Keep the existing static checker. Model review is an
   additional check with different coverage.
4. **Performance planning.** Derive required workload families from claimed
   owners; validate explicit exclusions. Extend `card-agent-verify.py` beyond
   its single quick timing invocation to required measurement modes. Separate
   preparation, execution, queue wait and gate failure in retained reports.
5. **Current context and bounded tools.** Rebuild dossiers from the integrated
   source owners and current test layout. Include token-owned ability examples,
   grouped captures, scoped game queries, scheduling step/scope and full
   source-blind rendering. Keep compiler reachability explicit. Allow bounded
   read/search on dependency owners; missing excerpts should request context
   expansion before consuming another candidate-check call.
6. **Semantic checkpoints.** After a foundation or repair reaches a green
   boundary, regenerate its dependent investigations/grants for the next
   intake. Automate this existing staged boundary before describing the canary
   as a continuously replenished queue.

Keep the role prompt under roughly 300 words. Put the exact assignment,
invariants, two ranked examples, evidence and granted paths in the task packet,
with bounded helpers for details. Do not append this design or the full audit
to Luna's prompt. Version the template, context builder, tool and profile
together. A concise common contract is:

```text
Implement the assigned contract using its current typed owner. Preserve old
consumers and remove replaced narrow paths. Prove compiler reachability,
source-blind rendering, behavioral evidence and declared lifecycle/performance
invariants. Use the granted paths and bounded tools. Stop if the contract is
false or incomplete; report the smallest failing witness and missing owner.
Do not change versions, observations, budgets or policy without a grant.
Return the structured result. Deterministic validation follows your result.
```

Astra design/review gets broader read scope and a short role-specific task,
not unrestricted write authority. Neither model receives deployment, queue
mutation or policy-baseline authority. In-scope compatibility decisions use
the delegated Astra supervisor above; new Route D/E product scope still needs
the integration owner's decision. The operator
handles unresolved rule policy, exhausted repair rounds and new authority;
routine repairs within approved contracts can proceed without babysitting.

## Implementation and evaluation order

1. Let the other worker finish the combined backend release. Keep the drained
   Dark queue unchanged. Review the exact released tuple and final audit,
   reconcile these findings, and rebase the workflow/integration branch once.
   Regenerate stale capability grants; do not revive old terminal jobs.
2. Add profiles, escalation records and tree-bound reviews first. Test model
   selection in both goal creation and execution, missing model access,
   duplicate escalations, claim transfer, crashes, budget exhaustion and
   independent progress. Do not run paid models in these deterministic tests.
3. Add review/repair and performance stages. Prove that missing/stale review,
   policy relaxation, a semantic disagreement, dropped evidence or failed
   deterministic validation blocks promotion. Test read-only reviewers and
   loss/recovery after an immutable repair bundle is saved.
4. Run a bounded replay evaluation using reviewed historical task packets:
   an easy consumer; a sound leaf foundation; pre-token-body Tetravus;
   Shahrazad lifetime design; grouped-effect identity; wrong scheduled player
   scope; and a compiler-to-runtime rebuild regression. Use held-out failure
   witnesses so copying the eventual patch is not the success criterion.
5. Run one live two-epoch canary with Luna and one Astra slot. Include a planned
   escalation, one consolidation repair and dependent consumers released at
   the next checkpoint. Retain prompt/result revisions and failed runs.

Measure first-pass card completion, escalation precision, missed structural
risks, review false positives, adopted owner count, verified fresh cards/hour,
manual intervention, refresh churn, build critical path and model usage/cost.
An escalated job is not a completed card; count its foundation once. A successful
Astra repair must improve the task packet or example for subsequent Luna work.

The existing retrospective schema requires measured queue-to-delivery duration
and manual-intervention time. The historical backend audit has unavailable and
mixed-scope entries. Ingest the supported findings with their real evidence;
extend the schema to distinguish unknown historical throughput if necessary.
Do not fabricate zero manual time or describe operator-driven set development
as the queue timing scope. Use a new instrumented canary for that baseline and
keep historical speed comparisons qualified.

Acceptance requires correct proactive routing of the structural examples,
deduplicated bounded escalation, no semantic/authority bypass, and a real
combined delivery with its required reviews and gates. Keep this design
separate from the current release; it is the next workflow increment.
