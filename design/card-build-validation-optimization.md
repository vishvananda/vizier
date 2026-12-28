# Card build and validation optimization

Status: historical

The card scheduling and publication workflow described here has retired.
See [current work](work.md) for lowering and verification.

See the [implementation progress and evidence](card-build-validation-progress.md).

When the hosted service split from vizier, the web, browser, puzzle WASM and
service stages, product validation and product publication left this repository.
The card pipeline now ends at vizier main; the hosted service validates and
publishes its products after it takes a new main. The product and consumer
release items below are the hosted service's, and the records of them are
history.

Date: 2026-09-13. Planning base: `9734a90ca` on main. Worktree:
`vizier-card-build-optimization-20260913`; branch:
`codex/card-build-optimization-20260913`.

## Objective and scope

Make an ordinary card addition or focused engine repair take about **two minutes
to build and test**. Make the complete validation-to-merge-and-push path take
**five minutes normally and less than ten minutes at p95**. These are targets
to demonstrate, not new watchdogs that discard otherwise correct work.

The work includes changing test ownership, removing duplicate validation,
improving compilation and artifact reuse, reducing test setup costs, and
optimizing measured engine hot paths. A card addition must not require a full
frontend product build merely because the repository contains that product.
Required engine semantics, replay, hidden-information boundaries, serialization,
and affected consumer contracts still need explicit coverage.

Implement in this isolated branch while preserving the running pipeline; deploy
at the next safe batch boundary, preserving any active checkpoint. Use
`gpt-5.6-sol` for local integration; Ralph runs Luna and Opus model work.
Final workflow and product acceptance use bounded isolated verification slots.
Operational headroom remains in force.

The current [verification lanes](test-lanes.md),
[rules development process](rules-development-process.md), and
[required analysis lane](required-analysis-test-lane.md) remain authoritative
until their replacements are implemented and verified. This proposal deliberately
changes their requirement to run the complete repository suite at every card
batch boundary; it does not describe permission to skip today's checks.

## PlayerView consolidation deliverable

The September 29 card-lane handoff includes removing repeated build and
validation work. Implement this with the existing planner and receipt owners;
the [handoff plan](player-view-card-lane-handoff.md) owns its delivery boundary.
It does not change the already-running frozen cutover gate.

The current cutover attempt `b50709c6deab4fb69504d9743db3fecf` at `b7ed25c47a`
spent 634.86 seconds building native tests, 559.06 seconds executing the primary
suite, and 693.77 seconds building the optimized conformance adapter. Both
game and frontend release entrypoints separately request the full repository
and service suites. These are one run's observed stage costs, not a measured
speedup or a claim that the entire gate has passed.

- Use one dependency graph for card integration and product publication.
  Share preparation, generated catalogs/packs and engine validation when their
  declared inputs match. Game and frontend publication consume those results
  and retain their own package, ABI, compatibility and deployed-game checks.
- Consolidate native test and conformance compilation where target, features
  and profile can match. Account for debug assertions, overflow behavior and
  feature coverage before choosing the common profile. Each separately built
  configuration needs a distinct coverage reason. Production WASM retains
  its target-specific build and tests.
- Bind reusable results to actual source/dependency/toolchain inputs,
  profile/features/target, generated artifacts and executable hashes, the
  required test inventory, commands and behavior-affecting environment/policy.
  Missing, changed, incomplete or corrupt evidence requires execution. A
  receipt from card-only validation cannot certify untested product checks.
- Keep stable caches and serialized ownership of a shared Cargo target.
  Deployment credentials and routing must not invalidate native builds when
  excluded from their actual execution environment. A changed input reruns
  its affected checks; unknown ownership expands validation.
- Accept the workflow change only with an invariant/coverage comparison,
  invalidation and corrupt-receipt tests, and measured before/after runs for a
  changed card, a changed engine feature and a combined game/frontend release.
  Report actual compiled units, repeated test executions and wall time,
  including failures and cold versus warm preparation. Matching shared nodes
  execute once per candidate; every distinct required check remains covered.

### Current implementation — 2 October

`9601463b41` adds opt-in `scripts/verify.sh --products combined --cohort e2`
validation and `card_agent_reports.gate_command(..., products="combined")`.
The existing planner describes the complete repository node and both products'
checks. One owned invocation runs the full repository gate and service lane
once, preserves separate runtime/bundle/live obligations, and attaches the
complete product recipe to the canonical card report. Missing, duplicate,
reordered or narrowed nodes fail; a preparation or later product failure cannot
leave a successful card report. Stored receipts cannot skip any node.

`b698257811` wires a coordinator's frozen `validation_products` policy through
model and cases-only preflight, reservations, final attestations and signed
adoption. Product requests retain all packet obligations and select the full
production gate. The executor computes the product plan before the model and
exposes its failures in TASK; the same direct preflight tool refreshes or runs
it. Signed adoption verifies the complete recipe against that frozen policy
without repeating normalization or validation. This adds no daemon or polling
dependency, and ordinary card requests keep their current selection.

`0094c950e9` retains complete prepared products, logs and execution spans in the
existing signed preflight transport. Publication intent is frozen alongside
the product policy. The normal coordinator verifies adoption, tested workflow
inputs and completed main delivery, then restores those exact outputs and uses
the release owner without repeating repository or service validation. Fresh
live compatibility and source/artifact guards remain required. An operation
journal preserves ambiguous remote outcomes; settlement requires completed
product delivery. Validation-only and ordinary card requests remain supported.

Alpha passes 89 initial workflow checks and four report-path checks, then 101
affected checks and 22 final transport/planner checks. The artifact/publication
screens retain their two initial fixture failures and one diagnostic-message
failure, each closed with focused checks. No configuration is activated in the
live card pipeline. Shared native configuration work, cold/warm changed-card
and changed-engine measurements and combined-publication measurements remain
due. Final workflow screen 217 passes all 361 modules after the canonical
inventory metadata and bytecode fixture repairs. See the
[runtime audit](test-performance/plan.md).

## Measure the complete cost

Record three clocks, all with compilation, process startup and waiting visible:

| Clock | Start and finish | Target |
| --- | --- | --- |
| Edit feedback | Source edit submitted for checking to actionable focused result | p95 at most 120 seconds on a provisioned host |
| Merge validation | First full-validation request for a prepared proposal to successful main push and settlement | Median at most 300 seconds; p95 below 600 seconds |
| Batch delivery | Cohort frozen to integrated cards on main | Report all implementation, review repair, queue, retry and validation time |

Do not reset the merge-validation clock after a failed check, a review finding,
or a changed target. Report time spent repairing separately within that clock.
Substantial mechanic implementation may make batch delivery much longer than
ten minutes; that must remain visible rather than being relabeled preparation.
Include any review still required after the full-validation request. Review done
earlier is recorded against batch delivery and model cost, not hidden.

Use both the actual local four-build/two-test-job configuration under normal
concurrent work and a declared reference configuration. Report cold dependency
provisioning separately, but include ordinary source invalidation, cache misses,
retargets and warm-worker preparation in the operational measurements. A no-op
warm run is a separate sample, not evidence that a changed card meets the target.

## Evidence and current critical path

The portable [measurement record](card-build-validation-measurements.json)
contains stage timings and raw-report digests. Retained reports live under the
operator's `.vizier/card-pipeline-mainline-evaluation-20260912` and
`.vizier/staging-integrator-astra/batches` directories.

| Observation | Measured cost | Consequence |
| --- | ---: | --- |
| Earlier successful Ralph production gates | 9.53–9.68 minutes | A sub-ten-minute gate has existed; those samples exclude the rest of integration |
| Local batch `165a` production gate | 51.83 minutes | About 70% was compilation; commands passed but three timing ceilings failed |
| Local batch `970d`, final successful production gate | 16.48 minutes, 2,563 selected Rust tests | Better reuse helps, but the gate alone still exceeds the merge target |
| `970d` primary test build / execution | 183.42 / 308.50 seconds | The native topology and test work remain primary targets |
| `970d` required analysis / release adapter build | 115.15 / 96.37 seconds | Separate ownership, reuse and profiling are necessary |
| `970d` card-set checks / Clippy | 83.20 / 68.90 seconds | Repeated corpus preparation is material even with a populated cache |
| `970d` coordinator validation after passing local preflight | 21 minutes 22 seconds | The same boundary is validated a second time |
| `970d` integration request to submission | 4 hours 6 minutes | Merge repairs and repeated preparation dominate delivery time |
| `712d` initial semantic review | About 14 minutes | Serial review alone exceeds the desired end-to-end budget |
| `712d` evidence-size failure before review | About 29 minutes including repair and verification | Hidden late gates create delays unrelated to card correctness |

The hosts, job limits, source trees and inventories differ. These observations
are not a controlled estimate of the cache change's speedup. The later run's
puzzle WASM build was warm at 0.52 seconds; an earlier invalidated build took
600.41 seconds. Measure both cases when deciding which work to move.

The current execution path is:

```text
merge/repair -> normalize artifacts -> compile base and source probes
  -> run each packet's overlapping checks -> complete repository gate
  -> submit -> normalize and validate again on Ralph
  -> semantic review -> publish and settle
                    \-> repair -> repeat the expensive path
```

Recent failures included serialization-tag collisions, omitted migration records,
stale analysis cardpacks, stale characterization input, late Clippy failures,
and puzzle fixtures storing numeric card IDs from an older cardpack. Astra fixed
them in its retained turn, but often paid for the entire prefix again. A faster
runner that repeats the same prefix will not meet the target.

### Already implemented; do not rebuild these features

- Workflow tests are excluded from routine card/engine validation.
- Rust tests already share a compile manifest and use bounded batches; compliance
  already has persistent workers. Do not add another runner to obtain those benefits.
- Required analysis tests already have a separate receipt and budget, although
  the full gate still runs them every time.
- The compiler/runtime content split and a public full-game test-topology pilot
  already exist; inspect their present dependency graph before proposing another split.
- Runtime `0a57b95af` adds sequential Cargo-profile handoff, complete compressed
  review evidence, and pre-reservation review-job validation. That tested runtime
  is deployed but its commits were not on the planning base. Preserve and land
  the pending change through the normal settlement boundary before building on it.
- Same-batch model context survives ordinary repairs. Remaining repetition is
  mostly computation and gate ordering, not loss of the model conversation.

## Proposed validation lanes

Use one checked-in lane manifest and one planner shared by model tools, CI and
the publisher. Every test and stage has an owner, declared inputs, outputs,
trigger rules, and a reason. The planner computes the dependency closure; a
model-supplied label such as “card-only” is not selection authority.

The initial isolated [execution and publication selection](card-build-validation-optimization.md#conditional-validation-selection)
now implements native content/compiler/runtime groups and affected Meta catalog
checks, with full fallback for foundation, host/wire, platform and unknown inputs.
It preserves the entire native and analysis inventory; finer dependency closures,
computation reuse, complete product exercise and production rollout remain.

| Lane | Owns | When required |
| --- | --- | --- |
| Engine | Compiler, typed content/IR, rules, card behavior, state transitions, engine serialization, replay and visibility regressions | Every card addition; selection expands for changed shared mechanics |
| Engine analysis | Reconstruction, recipient graphs, search decisions, extended interaction and invariance checks | Changes to their executable/fixture dependency closure; reuse a complete matching receipt otherwise |
| Consumer integration | Browser/game host, client/server protocol, puzzle products, web rendering, collection and service boundaries | Changes to that consumer, its consumed interface or content-binding contract |
| Workflow | Controller, scheduler, evidence transport, selection, receipt verification, resource cleanup and publication | Changes to workflow inputs; retain the existing tested-runtime receipt model |
| Product release | Optimized native and WASM artifacts, packaging, full browser journeys and deployment compatibility | Before advancing the corresponding deployed artifact tuple |
| Extended audit | Larger random-game sweeps, long searches, stress and performance distributions | Scheduled and on relevant high-risk changes; never the sole owner of a required invariant |

“Separate” is not synonymous with optional. A triggered required analysis or
consumer lane contributes its result to the merge decision and should run in
parallel using the same compiled artifacts where valid. Moving an unoptimized
two-minute suite to a different name cannot count as a speedup.

Before separating release from engine merge, audit the push workflows and the
publication scripts. A main push must not automatically deploy an unvalidated
engine/cardpack/frontend combination. Keep the previous validated product tuple
live until its release lane passes. Record engine integration and product release
as distinct states. If an existing release path cannot enforce this, its affected
checks remain required before merge until that dependency is removed.

### Disposition of every current full-gate stage

This is the initial migration inventory, not a list of checks to silently omit.

| Current stage | Proposed ownership and action |
| --- | --- |
| `toolchain`, `build-cache` | Cheap engine precheck; reuse installed tools and reclaim only unowned cache generations |
| `verify-runner-self-test` | Run verifier/controller self-tests for tooling changes; split the current Python engine list by actual owners, including art/deck/packaging tests |
| `dependency-policy` | Check changed manifests/locks and engine dependency closure; reuse the unchanged policy result |
| `service-boundaries` | Consumer lane for frontend/Meta/service import changes |
| `card-scale-architecture` | Required engine invariant; run once against the final generated census, compare with accepted base |
| `research-provenance` | Verify pinned input identity cheaply; reprocess provenance only when its inputs change |
| `unlimited-tracker`, `card-sets` | One batch content preparation graph; validate affected sets and shared outputs once, retaining per-card attribution |
| `cardpack`, `unlimited-playtest-cardpack`, `supported-playtest-cardpack` | One artifact verification owner; each distinct required pack is still checked, identical invocations are reused |
| `format`, `structure` | Cheap precheck before compilation; retain global size/link rules and scoped changed-file formatting |
| `clippy-all-features` | Engine packages with their required feature/target matrix; affected consumer packages in their lane; whole-workspace lint remains a consistency sweep |
| `web-dependencies`, `web-build` | Consumer/release lane; remove Rust engine tests' dependency on a full Vite build by giving gateway tests an explicit fixture bundle |
| `workspace-test-build` | Compile named engine and triggered consumer test targets once; keep an exact immutable binary manifest |
| `workspace-tests` | Partition by owned invariants, including slow analysis tests still present in the primary list; run the required engine selection once |
| `required-analysis-tests` | Conditional required analysis, with complete dependency binding and bounded invariant replacements before any sweep becomes scheduled |
| `browser-adapter` | Consumer boundary lane; native projection and protocol invariants retain engine/native tests |
| `compliance-release-adapter` | Move optimized production artifact certification to release; engine conformance uses the measured fast native adapter. Do not claim a changed engine was tested by an old release binary |
| `protocol-minimal-check` | Trigger on protocol/features/build graph changes; require the applicable minimal feature contract |
| `client-transcript-build`, `client-transcript` | Native client/projection boundary lane; retain required coverage when those interfaces or shared semantics change |
| `conformance` | Required engine corpus through one prepared adapter; separate corpus correctness from certification of each deployment target |
| `wasm-release-artifact`, `wasm-abi` | ABI/packaging and product release lanes; run when source, schema, feature, toolchain or consumed artifact inputs invalidate them |
| `web-typecheck`, `web-unit-tests` | Consumer lane; schema/mirror changes trigger it, ordinary unrelated engine changes do not |
| `puzzle-runtime-wasm` | Product release/puzzle consumer build; retain a cheap engine-side content-binding check on every relevant cardpack change |
| `browser-tests` | Consumer/release lane for full UI journeys; preserve a native required boundary test for each engine invariant previously owned only here |

Changing the Clippy or release-adapter requirement requires updating
`design/code-structure.md`, `design/test-lanes.md` and the publication proof
contract in the implementation that changes execution. Do not weaken any Rust
file/function hard limit or substitute `--fast` under the current gate policy.

### Change classification and conservative fallback

| Change | Required expansion |
| --- | --- |
| Card fixture/data using existing operations | New-card positive/negative cases, compiler/Oracle/artifact checks, affected content bindings and the core interaction baseline |
| Oracle parser or lowering | Compiler suite, paired text variations, content/IR round trips, affected card corpus and any changed compiled-consumer inputs |
| Shared rule/evaluator/trigger/payment/layer code | All affected engine domains plus cross-domain interaction cases; conservative analysis and consumer closure until finer ownership is proven |
| Content, IR, state, event or wire schema | Tags, migrations, restore/replay, generated fixtures, all affected readers and writers, applicable minimal features and ABI checks |
| Hashing, hidden information, reference identity or reconstruction | Required differential, noninterference and root-admission checks plus relevant extended audits |
| Cargo/toolchain/build flags/features or selection policy | Rebuild affected binaries; run the changed tooling's workflow tests and broad compatibility matrix |
| Documentation with no executable/policy input | Documentation checks and new publication binding; no engine compilation or characterization rerun |
| Unknown path, undeclared build-script input or ambiguous dependency | Explicit broader selection with a diagnostic; do not treat unknown as irrelevant |

Start with conservative crate/fixture closures. A directory-name filter alone
cannot prove that a common content or rules change leaves analysis unaffected.
Tests reading the full supported pool depend on that pool; a new card invalidates
their receipt. Tests reading a separately pinned fixture need its complete
semantic digest. No test is skipped merely because its own source file is unchanged.

## One validation graph, one publication decision

```mermaid
flowchart LR
    P[Explain plan and cheap prechecks] --> N[Normalize affected artifacts once]
    N --> F[Freeze exact source and inputs]
    F --> E[Engine build and tests]
    F --> C[Triggered analysis and consumers]
    F --> R[Review unresolved semantic changes]
    E --> A[Compose complete trusted receipts]
    C --> A
    R --> A
    A --> H[Check current main and publish]
    H --> S[Settle and wake next workers]
```

The integrator calls this graph during its retained turn. The coordinator verifies
and adopts its successful result instead of calling normalization and the complete
gate again. A missing, invalidated or failed node reruns; a passing independent
node survives a repair to unrelated inputs. Normalization must reach a stable
result before final receipts are attached to the proposal.

### Receipt and cache contracts

Keep publication identity separate from reusable computation identity:

1. The final envelope binds the exact proposal commit/tree, current target,
   manifest and every candidate obligation, normalized output digests, selected
   lanes/tests, tool policy, semantic-review scope, and all dependency receipts.
2. A stage key includes every result-affecting input: source dependency content,
   fixtures and generated inputs, build scripts, locks, features, profile, target,
   compiler/tool versions, relevant environment, stage implementation and selection.
   Record absent files and symlinks where they affect behavior.
3. A test result additionally binds the immutable executable digest and exact
   test identifiers, arguments, seed/sample configuration and external resources.
   A stale binary manifest is not a cache hit.
4. Trusted executor provenance and completed-process evidence are mandatory.
   A model-authored JSON assertion cannot grant validation credit. Store receipts
   through the existing owned executor path and verify them independently on adoption.
5. Only a complete successful stage is reusable. Failed, interrupted, canceled,
   ignored or incomplete execution cannot supply missing test coverage. Preserve
   partial logs for diagnosis without promoting them to a passing receipt.
6. Unrelated main movement produces a new final envelope after recomputing
   dependencies. Any affected dependency reruns. The final push still checks
   the exact expected remote head; never force-push over concurrent work.

Do not shorten the existing whole-tree proof key and assume that is sufficient.
Introduce the dependency contract first, with corruption and invalidation tests.
Cross-host reuse is valid only for the contract actually tested: a Mac binary is
not a Linux binary, and a native result cannot certify a WASM artifact.

### Model-visible failure prevention

Extend the preflight tool's `--checks plan` mode to include available receipts,
permissions and all repair commands alongside stages, dependencies, expected cost
and operational budgets. The initial graph is implemented in this branch; input
closure and reusable-node selection remain conservative. The same planner and
validators must serve execution and publication.

Run formatting, lint preparation, schema/tag/migration checks, fixture identity,
test registration, report shape, evidence transport and architecture prerequisites
before expensive builds. Where architecture needs regenerated metadata, create
that metadata once, then check it before continuing to the expensive graph.

Return structured diagnostics naming the failed node, actual and allowed values,
input files, full retained logs, invalidated descendants and the allowed repair.
Expose a command to rerun that node and its descendants in the same turn. New
regressions must be inventoried before compilation; report unexecuted analysis
as unexecuted, not as removed tests after an earlier stage fails.

Large evidence belongs in digest-checked files with bounded streaming access.
Do not replace the old 32,000-character limit with another invisible document
ceiling. Any necessary decoder/resource limit must be advertised and checked
before reserving a model, with an automatic transport fallback or actionable
in-turn recovery. Keep sufficient operational timeouts; an SLO miss is telemetry,
not an instruction to restart an otherwise healthy model.

## Compilation and artifact work

### Stable caches and fewer build graphs

- Keep the deployed sequential handoff as an interim improvement. It preserves
  third-party artifacts but invalidates local fingerprints for correctness; it
  is not the final solution for reusing unchanged workspace packages.
- Use a bounded pool of stable-path build slots, with one writer per slot and
  explicit leases. Retain ordinary test, lint, minimal-feature, optimized native,
  WASM and instrumented characterization artifacts separately where Cargo would
  otherwise invalidate one graph with another.
- Give immutable base characterization its own input-keyed cache. Building the
  accepted target must not evict the candidate's ordinary test artifacts. Reuse
  an unchanged target probe across retries and batches.
- Capture Cargo timings and fingerprint explanations for actual rebuilds. Test
  old-mtime/new-content relocation explicitly: an earlier experiment reused an
  obsolete executable after a cache move. Passing dependency hashes alone must
  not allow stale workspace objects.
- Align package, feature and profile combinations across commands. The existing
  client transcript alignment is precedent. Avoid rebuilding the same engine
  through normalization, four packet checks, Clippy, tests and adapter commands.
- Measure all cache profiles, including release and WASM, plus temporary probe
  directories. Evict only unleased generations; retain receipts outside caches.
  Use an explicit host quota and preserve free-space headroom. A cache miss falls
  back to a normal build; cleanup must not erase another live worker's artifacts.

### Separate binaries from content

Build the native compliance executable once and pass cardpacks/cases as data.
Audit `include_bytes!`, generated Rust tables, build scripts and test fixtures
that make a card-only change recompile unrelated consumers. Replace avoidable
build-time data dependencies with explicit versioned runtime inputs in test tools;
do not duplicate production compilation or change shipping semantics for convenience.

The existing compiler/runtime package split is valuable, but all-feature test
graphs can reunify dependencies. Measure the actual graph for each lane. Isolate
large analysis and product test harnesses so an engine-only selection does not
still compile all excluded tests inside one `#[cfg(test)]` library. Pilot a
public-behavior domain first; do not expose private engine fields or mechanically
move thousands of tests into another monolithic harness.

The [native profile study](card-native-test-profiles.md) evaluated the fast
adapter's optimization-level-1 profile for engine tests. Its much longer engine
test build outweighed the execution saving in the measured package run. Optimize
the small hashing packages first and retain the existing fast compliance profile.
The [previous build work](build-time-optimization.md) measured that adapter's
corpus advantage and rejected an ineffective `sccache` trial, extra compiler
threads and speculative linker changes. Incremental compilation previously grew
to 34 GiB. Revisit those experiments only with new measurements and a bounded
cache policy; adding a cache wrapper is not itself an optimization result.

### Normalize and verify content once

Build a dependency graph from canonical sources to compiled catalogs, set packs,
coverage/evidence, deck catalogs, protocol fixtures, analysis packs and puzzle
bindings. Cache complete pure results and assemble each required output once.
When compiler semantics change, conservatively rebuild all outputs whose producer
digest changes; when a single card changes, avoid reprocessing unrelated sets.

Aggregate all packet obligations into one union run. Reuse shared imports,
catalog parsing, Oracle comparisons and artifact checks while retaining results
for every original card and case. Do not deduplicate different semantic fixtures
just because their displayed names match.

Store authored puzzle references by stable Oracle identity and derive numeric
IDs for the chosen pack. Every relevant content change gets a cheap check of all
references, pack identity and preserved setup before expensive tests. Analysis
and checkpoint fixtures likewise declare their version/pack dependencies and
regenerate through the appropriate authority. Never fix stale hashes by deleting
the assertion or accepting an unknown schema.

Characterization should retain the accepted base independently from a prior
attempt's generated hashes. Re-record only the versioned changes the existing
authority permits; preserve command, event, state and visibility comparisons as
required by that contract. A schema change may alter permitted hashes, but it
must not make arbitrary behavior drift look like normalization.

## Test and engine optimization

### Remove repetition with an invariant ledger

Inventory each expensive test and repeated stage against the invariant it owns,
layer exercised, fixtures, production implementation, negative cases, and known
defects detected. Classify each proposed removal as one of:

- Identical work on identical inputs: replace repeated execution with one receipt.
- Same invariant at a different boundary: keep a small boundary assertion, reuse
  common setup and avoid replaying the full scenario at every layer.
- Large sample sweep: retain a bounded required case for each invariant, then
  run larger seeds or longer games in the extended lane.
- Unique invariant: retain required coverage and optimize its implementation or
  fixture. Slow execution alone is not grounds for removal.

Do not treat compiler round-trip, runtime outcome, replay, and private-information
tests as duplicates merely because they mention the same card. For example,
Winter's Chill's missing compiled cap passed normal card tests: the necessary
paired variation removes the clause and proves that both semantics and rendering
change. Keep this and the unconditional/conditional grant counterexample as
required regressions when redesigning the suite.

For each scheduled move or deletion, link the required replacement and show it
detects the historical or deliberately introduced defect. Update the canonical
inventory with a rename/removal explanation. Prove every test belongs to exactly
one lane and every required invariant has a triggered owner. Test count alone
does not establish equivalent coverage.

### Concrete profiling targets

| Target | Investigation | Required protection |
| --- | --- | --- |
| Repeated fixture/catalog construction | Time parse, compile, pack load, clone and setup separately; share immutable fixtures by complete content identity | Separate mutable game state and RNG for every test |
| Primary native tests, 308.50 seconds in `970d` | Rank CPU and setup cost, identify analysis work still in primary, measure per-binary/harness overhead | Preserve exact required results and cancellation accounting |
| Targeted-payment search, 70.74 seconds in the sample | Profile query enumeration, repeated reconstruction, hashing and cycle handling; use structural counters | Do not lower the node budget while still claiming completed depth/coverage |
| Departed-reference/private-history comparison, 12.43 seconds | Profile shared setup and repeated permitted-view reconstruction | Retain paired private histories and noninterference assertions |
| `random_games_rebuild_every_accepted_root_exactly` and its current split cases | Profile each accepted-root reconstruction, fixture reuse and repeated prefix work | Every accepted root still rebuilds exactly; larger game/seed sweeps need a bounded required counterpart |
| Checkpoint duration and tapped-interval tests | Profile command pipeline, snapshot validation, hashing and replay separately | Preserve intermediate duration boundaries and exact restore/replay behavior |
| Card-set validation, 83.20 seconds | Reuse parsed/compiled catalogs and deduplicate shared artifact/Oracle work | Every affected card's original obligations remain attributable |

For engine changes, use existing production/checked/profiling modes. Compare
immutable binaries with identical inputs and interleaved runs; record allocations,
visited objects, generated actions, hashes, event count and peak memory along
with wall time. Optimize shared semantic operations, not named benchmark cards.
Any faster cache must have complete invalidation and differential verification.

Keep the existing batched native runner and persistent compliance workers.
Measure duration-aware scheduling with one host-level CPU/memory budget across
primary and analysis jobs, rather than two independently oversubscribed pools.
Start long cases early, preserve deterministic seeds and isolated mutable state,
and test two/four-job local configurations under realistic concurrent work.
Raise concurrency only when throughput improves without memory or tail-latency
regressions. Do not move all builds to Ralph by default.

## Review and publication latency

Start semantic review once the semantic diff is stable, while deterministic
validation runs. A pending validation result is labeled pending; review does not
invent a passing test result. Publish only when the required results join on the
same exact source and obligations. Return blocking findings to the active integrator
turn immediately, with the affected dependency nodes, rather than after it exits.

Review candidate behavior while candidates wait when useful, then focus merged
review on changed shared owners, actual conflict resolutions and interactions.
Do not repeatedly inspect hundreds of unrelated ancestor commits because a
candidate's original base is old. Reuse review evidence only when its covered
semantic inputs and interactions remain valid; schema and shared-engine changes
require renewed examination.

For routine card data or fixture changes using already reviewed operations,
target no serial post-validation review. For shared mechanics, target the final
unresolved review within the parallel validation window. This requires a checked
review-scope contract and a measured policy change, not removing the current
review row from the database. A review that exceeds the target or finds a real
defect remains blocking and counts against the latency measurement; never turn
a model deadline into automatic approval.

Publication should verify the receipt graph and current remote head, push once,
settle once, and wake waiting workers promptly. The observed push/settlement
work is already seconds. Replace avoidable 60-second polling gaps with a wakeup
or bounded short poll at completed stage boundaries; do this after removing
minute-scale repetition, not as the principal optimization.

## Latency allocation

These are engineering budgets for provisioned, source-edited operation. They
are not permission to stop a correct run when a budget is exceeded.

| Engine feedback component | Target |
| --- | ---: |
| Plan, authority and cheap rejection checks | 8 s |
| Affected content preparation and metadata | 20 s |
| Changed engine/test compilation | 45 s |
| Required focused and core behavior tests | 40 s |
| Receipt and diagnostic completion | 7 s |
| Total | 120 s |

For complete merge validation, budget 30 seconds for normalization/planning,
up to 180 seconds for the longest parallel branch of engine, triggered consumer
and unresolved review work, and 20 seconds for receipt adoption, push and
settlement. This gives a 230-second critical-path target with 70 seconds of
reserve under five minutes. Broader schema changes must still aim below ten
minutes; mark misses honestly rather than excluding them from the results.

The present test compile and execution measurements exceed these allocations.
Lane separation alone is insufficient: test topology, engine/test setup,
artifact reuse and elimination of duplicate validation are required deliverables.

## Implementation sequence and acceptance

| Phase | Deliverables and code owners | Exit evidence |
| --- | --- | --- |
| 0. Reconcile baseline and instrument | Land retained runtime fixes at a safe boundary; timing spans in `card_agent_integrator_preflight.py`, `card_agent_optimistic_execution.py`, `verify.py`, and the test runner | One complete timeline including failed attempts, queue/review, cache misses and publication; no live backlog disruption |
| 1. Expose the graph and reject cheaply | Shared planner, stage/fixture dependency manifest, `--checks plan`, structured failures; early lint/migration/fixture/inventory/transport checks | Historical late failures are detected before the expensive prefix; a model can repair and rerun the affected nodes in turn |
| 2. Adopt one authoritative validation | Extend `card_agent_integrator_attestation.py`, coordinator `step_validate`, handoff proof and publication to consume trusted completed receipts | A real batch executes one successful gate; coordinator adoption performs no compilation, normalization or test execution; tamper/staleness cases reject |
| 3. Split engine and consumer ownership | Stage/test manifest, `verify.py`, Python/Rust lane selectors, Cargo test targets, affected CI workflows and normative lane docs | Every existing stage/test is accounted for; routine engine changes launch zero untriggered web/puzzle/release/workflow work; affected consumers still block |
| 4. Reuse builds, artifacts and characterization | Stable leased build slots, compatible feature graphs, base-probe cache, batch content union, canonical fixture binding | No repeated target probe for unchanged inputs; four packets prepare shared catalogs once; stale-binary and old-mtime regressions reject |
| 5. Optimize measured tests and engine paths | Fixture setup, harness topology, duration-aware scheduling, targeted engine hot paths, invariant/replacement ledger | Required engine feedback meets 120-second target; every removed sweep has a proved required replacement; memory/cache footprint is bounded |
| 6. Overlap review and shorten settlement | Review/validation join, early finding delivery, precise merged diff, stage wakeups | Required review is included in the measured clock; a blocking finding repairs in turn and reruns only invalidated nodes |
| 7. Demonstrate and roll out | Paired measurements, lane-selection shadow comparison, controlled real batches, versioned deployment and rollback | Median validation-to-push at most 300 seconds, p95 below 600; no unexplained coverage or compatibility loss |

Phase 2 is the largest immediate reduction and can precede the larger lane
migration. Phase 3's production-release separation must wait for the deployment
tuple safeguard. Phase 4's dependency cache must not be enabled before its keys
and invalidation tests exist. Begin Phase 5 profiling in parallel with design
work when host capacity permits; do not benchmark over a live integration build.

Each implementation commit runs its relevant focused checks. Changes to the
controller, verifier, selection or publication contract run the complete separate
workflow lane once on the final tooling inputs; unchanged tooling reuses that
receipt. Engine optimizations run their actual engine and affected-boundary
checks. Do not add an independent review or a full repository run after every
small implementation commit merely because this is a performance project.

### Required adversarial and recovery checks

- An unrelated documentation change or retarget reuses engine computation while
  receiving a newly bound publication envelope.
- Changes to code, fixtures, generated artifacts, locks, build scripts, compiler,
  flags, features, schemas or selected tests invalidate every affected receipt.
- An old binary with a new source tree, a symlink substitution, forged evidence,
  incomplete analysis output or a canceled process cannot satisfy publication.
- A new card that shifts numeric IDs is rejected by the cheap content-binding
  check before a browser or optimized WASM build starts.
- A known engine defect affecting another card triggers the interaction coverage
  even when only one packet was edited. Unknown ownership expands selection.
- A failing analysis or consumer lane cannot disappear from the result because
  primary execution failed first; results distinguish unexecuted from removed.
- Reviewer rejection preserves the session, source, valid independent receipts
  and logs; unchanged full builds do not run again after a narrative-only repair.
- Concurrent main movement or a killed worker retains work and ownership evidence;
  neither stale publication nor leaked reservations are accepted.

Use small fixtures for these workflow checks. Their purpose is to falsify the
new contract, not to launch multiple full engine builds inside workflow tests.

### Benchmark and rollout matrix

Measure a card-data addition, compiler-only change, shared mechanic repair,
schema/codec change, fixture-only repair, documentation retarget, affected
consumer change, and a genuinely cold build. For each provisioned edit class,
capture at least three matched baseline/proposed runs with per-stage CPU, wall,
peak memory, cache reuse and invalidation reasons. Include the current local
job limits and normal concurrent workload; sample Ralph separately.

Use at least twenty consecutive real validation attempts across representative
card batches for an initial empirical p95, publishing the raw samples and maximum.
Do not call three warm repetitions a tail-latency result. Keep rejected attempts
and repair time in the ledger. Continue monitoring after cutover; a few batches
cannot establish every mechanic's coverage or long-term p95.

During development, run old and new selections against the same frozen source
and compare owned invariants and outcomes. Use a bounded shadow period, not
permanent double validation. Roll out to one real batch, then several batches,
then normal operation. Pin tested runtime commits at quiescent boundaries.
Rollback changes the planner/runtime for the next safe attempt and retains all
source and evidence; it does not kill a healthy build or erase completed work.

## Completion criteria

- The owner can see a two-minute changed-engine check and a five-minute typical,
  sub-ten-minute p95 validation-to-push path, with the full clocks recorded.
- A routine card batch does not execute unrelated workflow, full web product,
  puzzle WASM or deployment checks. Triggered boundary checks remain explicit.
- One successful deterministic validation is adopted across the model/coordinator
  boundary; unchanged computation survives ordinary repairs and retargets.
- Content generation and all packet obligations are verified without repeated
  parsing, compilation or whole-catalog work on identical inputs.
- Engine correctness, optimized product certification and extended sampling have
  clear owners. No unique invariant is silently moved out of required coverage.
- Cache and process ownership remain bounded and observable; operational limits
  no longer surprise the model after it has returned its result.
- The new policy is documented, measured and deployed from main. Until these
  results exist, report progress as work in progress rather than claiming the
performance targets are achieved.

## Completed validation work

The sections below are the canonical summary of the completed supporting
designs. Their original documents remain available for implementation history.

### Stable build slots

Validation uses stable per-stage target directories with ownership locks and
bounded cleanup, so concurrent card batches reuse artifacts without sharing a
live writer. [Historical design](card-build-validation-optimization.md#stable-build-slots).

### Preflight adoption

A completed deterministic preflight can be adopted only when its exact commit,
tree, command, environment, toolchain, and artifact inventory still match.
[Historical design](card-build-validation-optimization.md#preflight-adoption).

### Conditional validation selection

Engine batches select card-focused build and test stages from changed paths;
workflow tests run only for workflow changes. Merge and push retain the full
required production validation boundary. [Historical design](card-build-validation-optimization.md#conditional-validation-selection).

### Batched Oracle preparation

Oracle extraction and generated evidence are prepared once for the packet
union rather than once per card. [Historical design](card-build-validation-optimization.md#batched-oracle-preparation).

### Packet union validation

Focused selectors are deduplicated across a batch while preserving every
packet obligation and exact test identity. [Historical design](card-build-validation-optimization.md#packet-union-validation).

### Corpus-scale generation reuse

On September 23 the corpus had grown from 7 imported sets to 210, and the
integrator's full preflight took 2.7 times as long (1,007 s to 2,688 s).
Every run regenerated all 210 sets and the derived compliance corpus, even
when nothing feeding them had changed, and a turn runs the preflight several
times.

`card_generation_cache.py` now stores each deterministic output under a key
naming all of its inputs. The same bytes come back on a hit, so every
comparison, promotion and publication check still runs on them:

| Output | Key | Producer |
| --- | --- | --- |
| A set's candidates and audit | compiler, Oracle snapshot bytes, set inventory bytes | `card_set_refresh.py` |
| A set's playtest evidence, pack and manifest | pack tools, playtest source bytes | `card_set_playtest.py` |
| The derived compliance corpus | generator code, corpus, support, candidates, audits, rules snapshot, pending cases | `prepare-compliance-corpus.py` |
| The accepted base's characterization probe | base tree, baseline, probe tools | `card_agent_integrator_characterization.py` |

A compiler is identified by the workspace files that Cargo's dep-info says
the binary compiled, together with manifests, `Cargo.lock`, Cargo
configuration, `rustc -vV` and the build variables. It is not identified by
the binary's hash, so batch worktrees and validation slots that build the
same sources at different paths share entries. A binary with a build script
in its closure is never cached. The cache sits beside the repository's
shared Git directory and is bounded at 2 GiB; blobs are content addressed
and checked on every read. The characterization base probe uses the
integrator proof cache instead. `VIZIER_GENERATION_CACHE=verify`
regenerates everything and fails on any difference, and `=off` disables the
cache. Changing the compiler still regenerates every set once, and reruns
in the same turn then hit the cache.

The packet union runs formatting, the corpus check and the architecture
check once for each distinct set of pending cases, instead of once per
group, and spreads a group's cases over four adapter workers. Corpus loads,
the verification index, the membership cache and verify-oracle no longer do
work that grows with the square of the set count.

Measured on Ralph in a disposable worktree with a warm target, while the
live pipeline was running (wall seconds; the sample CPU figures are user
plus system time):

| Step | Before | After, empty cache | After, rerun |
| --- | ---: | ---: | ---: |
| `update-publication-artifacts.sh` (normalization-0) | 340 (363 CPU) | 346 | 125 (126 CPU) |
| `check-card-sets.sh` (gate `card-sets`) | 245 (272 CPU) | | 70 (69 CPU) |
| `update-unlimited-increment.sh --check` (gate `unlimited-tracker`) | 117 | | 31 |
| Packet union of the seven-packet batch `0c3ab9e7` (validation-0) | 913 | 518 | 323 |

The measured batch's characterization probed an identical base in 65 s and
178 s on its two full runs. Reruns now reuse that probe, and a first run
probes the base and candidate concurrently.

Validation stays serial. The packet union temporarily rewrites the checked
catalog and promotes support shards in the validation slot, and the gate
requires an unchanged tree, so the two cannot share a slot. In `verify.py`
the `unlimited-tracker` and `card-sets` stages prepare the same derived
corpus root. Running validation stages concurrently would need a second
leased slot or per-stage corpus roots, and verify's per-stage CPU accounting
reads `RUSAGE_CHILDREN`, which cannot separate concurrent children.

### Concurrent packet union groups

On September 25 a cases-only batch of 16 class packets (`b364d5c5`) spent
1,761 s in validation-0, its packet union, at about 14% of Ralph's CPU.
Class packets now come from many sets, and a parsed group is one set, so the
union ran 15 increment gates one after another. A traced replay of one group
on the batch's tree (BBD, two packets, 23 cases, warm target; seconds):

| Step | Seconds | Same for every group |
| --- | ---: | --- |
| Scope classification, both calls | 1.4 | yes |
| Corpus preparation | 7.0 | per pending list |
| `cargo fmt --check` | 12.1 | yes |
| Corpus check | 11.4 | per pending list |
| Architecture check | 6.6 | yes |
| Case selection (loads the corpus) | 11.2 | no |
| Case run, one adapter | 32.6 | no |
| Promotion and assigned-card cardpack check | 9.7 | no |
| Vertical slice, whitespace, build-cache, adapter build | 0.9 | |
| The same cardpack check again, after the gate | 9.8 | repeated |
| Source binding after the group | 12.5 | once suffices |

About 61 of the group's 116 s repeated work whose inputs no group changes.
The union now does that work once. It asks each gate run for the pending
cases it will declare (`--print-pending`), then classifies the clean source,
checks formatting and the architecture, and prepares and checks one corpus
view per distinct pending list. Each gate run gets its view and the digest
of the pending list it was checked for (`--derived-root`,
`--source-checks-passed`) and refuses if its own list hashes differently. A
source that classifies as systemic keeps the old per-group gate. The
cardpack check a gate has just run is not run again, and the source binding
is checked once after the groups.

The parsed groups then run on a thread pool, `VIZIER_PACKET_UNION_WORKERS`
threads, by default a quarter of the host's cores and at most 8. Each gate
run executes one single-threaded adapter or Python check at a time; Cargo
builds share the slot's target lock, so the pool adds no compile beside the
reservation's one. Nothing else is shared that a group writes: a group
writes only its sets' support records and aggregate evidence, and two
groups whose sets meet never run at once. Each group's output is held and
printed in group order. After a failure no later group starts, earlier ones
finish, and the earliest failure is raised, which is the one a serial run
stops at. An implementation group refreshes its sets' canonical catalogs and
then promotes and packs them on the same pool; the cases still run once.

Replayed on Ralph against a copy of `b364d5c5`'s merged tree, with the live
pipeline running (wall seconds, then user plus system):

| Union | Wall | CPU |
| --- | ---: | ---: |
| Live run, runtime `4221ee612` | 1,761 | |
| Replay, previous code | 1,713 | 1,740 |
| Shared source checks, one worker | 915 | 924 |
| Shared source checks, eight workers | 231 | 969 |

All three replays wrote a report byte-identical to the live one.

A model batch's single implementation group gains less, because its cases
already ran on four adapters. Batch `6d18f47f` (8 packets, 31 sets, 99
cases) took 598 s live. Two interleaved warm replays of the previous code
took 587 and 527 s (651 and 595 CPU seconds), and eight workers 320 and 310 s
(1,024 and 1,151 CPU seconds), again with identical reports. Refreshing 16
of those sets' catalogs alone took 74 s serially and 11 to 17 s on eight
threads, for 73 and 79 to 125 CPU seconds. Concurrent checks on the shared,
loaded host cost more CPU for the same work, from 5% in the parsed replay to
nearly double here; wall time, which is what holds a batch, still fell by
40 to 87%.

### Case liveness timeout in the editor check, 17 October

Three conversion packets' native reviews failed on 17 October with "batch
worker failure: adapter timed out during batch execution" while alpha ran at
load 90 to 120 from unrelated builds; each failure spent one of the packet's
three attempts and parked it (incident `4f1bfbe6`, the Honor Guard conversion
`57e9dffe4eb7`). The runner's per-case timeout is its `--timeout`, 30 s by
default, and the increment path never set it, so the one-shot rerun on a
fresh adapter (`a022f03817`) only bought a second 30 s on the same host. The
timeout is a liveness guard, not a performance budget: a case is measured
against the runner's own CPU budget (`CASE_TARGET_SECONDS`, two seconds of
adapter CPU, failing at three times that) and normally finishes well under
it.

`card-agent-tools.py check` and `case-run` and `check-card-increment.sh` now
pass `--timeout` from `VIZIER_CARD_CASE_TIMEOUT_SECONDS`, 180 s by default and
bounded to 1 through 7200, read before any build so a bad value fails before
work starts. The packet union inherits it through the same function and
script. The runner's own default and `verify.sh`'s conformance and card-set
stages are unchanged, and a case that times out still reruns once before it
fails.

### One target per round, and retained normalization

Batch `04cb4ce2`'s round 1 on September 26 spent most of three hours in
gate stages. Its retained timelines show three Cargo targets in one round:
narrow built the tests and clippy in the candidate checkout's `target/`
(nine crates, 113 s), normalization built there too (67 dependency crates in
the first attempt), and the full gate then leased validation slot 01, whose
target had last built another batch: the packet union compiled 32 crates
(47 s) and `verify.sh` rebuilt the tests (`workspace-test-build` 278 s) and
clippy (148 s, in `target/verify-checks`).

The in-turn preflight now validates in the candidate checkout itself
(`check_normalized(..., build_slot=False)`), so the packet union and the gate
compile incrementally on narrow's and normalization's builds, and narrow's
clippy runs in `target/verify-checks`, where the gate's clippy runs. Each
round has its own checkout, which is the isolation the slots gave concurrent
rounds; the slot still serves a vocabulary diagnostic checkout, which has no
target, and independent validation. `build-slot.json` records
`status: candidate`. Expected from the timelines: the gate's test build and
clippy fall from 278 s and 148 s to the cost of the crates that embed the
regenerated fixtures, and the union's 47 s dependency compile disappears,
about five minutes per full attempt.

Each full attempt also re-ran normalization: 9.5 and 3 minutes, then 4 and
3, though the second attempt's tree differed by one engine file rename.
`card_agent_normalization_reuse` retains each completed stage in the round's
`preflight/normalization-reuse.json` under a digest of its inputs: the
committed tree without the paths the stage wrote, the executor commit and
tooling digest, and the command with its attempt directory abstracted. A
later attempt adopts a stage when the digest matches and its committed tree
is exactly the tree the stage produced, which is the only case whose result
is known without running: normalization is idempotent, and the gate's check
stages verify that. The adopted step keeps the retained log descriptor,
names the attempt it came from (`reused.from`), and takes this attempt's
HEAD as its commit; the evidence the stage left beside its log, and only
that, is copied beside this attempt's logs. A rename in the engine changes
the inputs, so the observed round would have run again; a rerun after a
failure outside the tree, such as a held resource, a changed authority or a
transport refusal, saves the 7 to 12 minutes. The executor keeps every
attempt's owned process groups so an adopted stage's command still has its
process evidence in the bundle, and that census is also what adoption
requires: a stage is adopted only when its retained command is one the
executor observed stop in an earlier attempt of the same round. Batch
8037cbf1's round 1 showed why. The model had run the normalization by hand
through the same module, the record retained its stages, the gate adopted
one, and the export refused `preflight commands lack executor-owned process
evidence`; the retry adopted the publication stage, whose copy of the
earlier attempt's `characterization/` made the fresh characterization stage
fail on `mkdir`. A record that cannot be read, a stage whose retained
evidence is gone, or a copy that would land on an existing path degrades to
running the stage.

### Handoff slow tests and independent bot execution, 30 September

The owner requested optimizing every test above a few seconds and separating
bot workloads from normal backend rollout. The
[runtime audit](test-performance/plan.md) screens at
three seconds without changing acceptance budgets. Immutable fixture reuse
retains complete scenarios and cold-path comparisons. The fresh 393-test
diagnostic identified 123 remaining candidates; those are still optimization
work, including slow workflow fixture construction.

The [independent bot lane](bot-test-lane.md) owns 191 exact canonical tests;
normal backend execution owns 3548. All-target lint and native compilation
remain shared. Backend publication requires its primary and engine-analysis
subset and does not wait for bot search experiments. Compiled preflight still
checks all partitions against the full 3739-test inventory, and card packets
cannot reassign lane ownership. No test budgets or workloads were reduced.

### Build cache cleanup

Cleanup is tied to recorded ownership and quiescence and does not delete an
active compiler cache. [Historical design](card-build-validation-optimization.md#build-cache-cleanup).

### Capacity proof

Resource limits cover model, validator, integration, disk, and build-slot
occupancy in the same transactional decisions that start work.
[Historical design](card-build-validation-optimization.md#capacity-proof).

### Source catalog publication

Set inventory and canonical source catalogs are published and accepted before
fresh packet intake, allowing engine validation to consume immutable pins.
[Historical design](card-build-validation-optimization.md#source-catalog-publication).
