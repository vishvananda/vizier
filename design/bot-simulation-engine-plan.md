# Bot-owned simulation engine implementation plan

Status: active

See the [checkpoint handoff](bot-checkpoint.md) for current verification, known
failures and the ordered restart plan. The broader implementation remains unfinished.

Build a bot-owned instance of Vizier's production rules engine that can answer
questions and simulate actions using only the bot player's permitted information
and explicitly sampled hypotheses. The live engine continues to validate the
chosen action. It does not provide hypothetical blocking plans or tactical
answers to the bot.

This plan expands [the observation design](bot-public-state-analysis.md). It
covers the backend engine, portable boundary and browser integration. Learning
algorithms, model training and large tournaments belong in a separate `vizier-ai`
project; they are consumers of this interface, not prerequisites for it. The
existing self-play research is retained in the Adventure repository at
`design/research/self-play-ai.md`.

## Baseline and first useful result

The implementation branch is `codex/bot-public-analysis`, in the backend
worktree `../vizier-bot-public-analysis`. It began on backend main `87e2b9497`
with observation commit `e485353346c9d940d664c7a42a79a426c1d51998`. On
10 September 2026 it was rebased onto main `e016182ab`; the observation commit
is now `d8db684ba1d58b10ac7f7e1e31f5c47408c6eee6`, and the observation privacy
tests pass on the rebased tree. Rebase at integration checkpoints and rerun
those tests. The existing `~/vizier` checkout is another worker's branch and
should remain untouched by this workstream.

Already implemented:

- [`MagicEngine::observe_for_analysis`](../crates/vizier-magic/src/game/projection_analysis.rs)
  exports viewer-scoped facts through production visibility rules.
- [`AnalysisObservation`](../crates/vizier-magic/src/game/analysis_observation.rs)
  and a separate [Protobuf envelope](../proto/vizier/analysis/v1/observation.proto)
  represent visible facts and anonymous unknown slots. Six native and two wire
  privacy tests were recorded with the observation commit.
- The hosted service's `GameKernel` and `GameCoreHost` provide the portable
  production engine, including normal creation, dispatch and trusted restore.
- [Combat analysis V2](bot-analysis-v2.md) adds a restricted native importer,
  shared production pairwise blocking queries, bounded codecs, an independent
  analysis kernel and optional WASM transport. Its implementation record owns
  the exact supported profile and validation evidence.

V3 added bounded hypothesis construction, production stepping, minimax and
native/WASM parity for its initial profile. V4 adds recipient-owned pending
payments with production replay and explicit ABI/schema negotiation. V5 passed
native/WASM gates for explicit public inventories and turn/decision closure. V6
adds hypothetical player memory, bounded tactical completion and ordered mana
facts and passes native/WASM gates. V7 adds fixed tap-damage abilities and
departed source/target facts; native/WASM checks and a mixed-deck full duel pass.
V8 [targeted spells](bot-targeted-spells-profile.md) and
[search-performance work](bot-search-performance.md) are parked at the
[checkpoint](bot-checkpoint.md), where deadline reliability remains open. The
next coverage work follows the
[internal/recipient engine transition](recipient-engine-transition.md). It
builds on the [generic production-state](bot-generic-state.md) components,
reusing existing engine construction and transition owners instead of adding
card-specific simulation rules.
Tactical
quality, broader semantic import and live bot integration remain acceptance
gates. V1 admission always returns `PublicSemanticsIncomplete`. Its
handles last for one snapshot and its zones are unordered multisets. It cannot
be treated as a playable state, durable knowledge record or action-handle map.

The owner has now authorized completing the independent hidden-state engine
and prototyping efficient minimax with both decklists available as unordered
priors. The [minimax implementation record](bot-minimax.md) owns that work and
its deliberate determinized-search limitations, while preserving a future
learned MCTS consumer of the same rules interface.

The first useful result is a native, independently owned analysis instance that
answers an admitted combat question with production rules, or returns an
explicit indeterminate result. The first playable improvement then uses that
capability in a new optional bot version. Full Revised rollouts and learned
search follow their own gates; compiling all Revised cards does not establish
that the importer represents their state correctly.

## Architecture and trust boundary

```mermaid
flowchart LR
  G[Live production engine] -->|Viewer facts and permitted history| O[Observation exporter]
  O --> K[Bot knowledge and observation]
  K --> A[Independent analysis instance]
  B[Declared belief model and independent seed] -->|Hypotheses| A
  A -->|Queries and hypothetical observations| P[Bot policy]
  P -->|Ordinary player intention| G
```

The analysis instance runs the same pinned rule evaluator, characteristic and
combat queries, command validator, reducer and projection implementation. Its
state, RNG, journals, memory and lifetime are separate. Reuse immutable compiled
modules/cardpacks where the host supports that safely; never share mutable match
memory or transfer the live instance's `WebAssembly.Memory`.

A live checkpoint is private. Do not send it to the bot, clone it and scrub
fields, or restrict access to an otherwise omniscient copy. The observation is
an allowlist built by the visibility owner. Serialized continuations, hidden
choices, original card slots, private effects and last-known records can reveal
secrets even without card names.

The analysis output cannot be used as a match receipt, restore payload, campaign
reward or authoritative result. The analysis API exposes none of those
operations. Every actual intention still travels through the existing client
and authoritative validation path.

## 1. Extend the semantic observation

Keep V1's incomplete meaning and V2's restricted query-only meaning intact.
The following broader contract is a goal for a successor schema, not a claim
that current V2 carries these facts. Use a separately versioned semantic
contract and decoder for simulation; the concrete names below are proposals.
Record the complete engine/ruleset/cardpack/format/RNG-codec compatibility tuple,
viewer and public game/flow context. Do not reuse a private state hash as an
observation identity.

| Fact family | Required information and treatment |
|---|---|
| Players and timing | Life, permitted mana/payment facts, active/priority/decision player, turn/step, relevant public history and control-since facts |
| Objects | Viewer references, permitted definition/face/copy values, owner/controller, status, counters, damage and component relationships |
| Public semantics | Typed grants, restrictions, continuous effects, timestamps and dependencies, replacements/prevention, attachments, links and delayed triggers |
| Stack and choices | Ordered stack, public source/ability/targets/modes/X values, pending decision schema and sufficient permitted continuation context |
| Zones and knowledge | Public order where known; known identities, known positions and unknown counts as distinct facts; visibility scope and identity-loss events |
| Match context | Rules/format profile, player topology and public flow identity; unsupported subgames or control effects remain explicit exclusions initially |

Printed definitions and displayed effective P/T are different facts. Do not
apply effective P/T as a base value and then apply the same effects again. Do
not parse rendered rules text to recover semantics. Preserve typed provenance
needed by the existing evaluator and recompute derived values for validation.

Introduce viewer-scoped reference continuity through the production knowledge
owner. A tracked public object can retain a reference while it remains
trackable; a shuffle or hidden identity-loss event must invalidate the relevant
tracking. V1's sequential handles cannot be upgraded by matching card names or
sorted array positions. Known cards in a hand are not automatically known library
positions, and remembering a revealed identity does not preserve its physical
tracking after a shuffle.

Maintain two identifiers: a transport/request token for rejecting stale work,
and an information-state key for beliefs and search. The latter contains only
permitted observations/history and public configuration. Neither keys nor seeds
may include the actual deck order, private event sequence or live state hash.
Use an independent persisted bot-analysis seed. Audit all policy inputs,
including the existing host seed and action metadata, rather than relying only
on the new observation's privacy proof.

## 2. Make incomplete information explicit in engine queries

There are two different runtime types:

- `ObservedPosition`: validated permitted semantic facts with real unknowns.
  It supports only queries whose required inputs are available.
- `HypotheticalPosition`: a complete, explicitly assumed state constructed from
  an observation, its permitted history and a validated hypothesis. It can run
  ordinary production commands inside the analysis sandbox.

Unknown slots are not fake Islands, default creatures or a special card that
ordinary rules silently treat as having no abilities. Do not dispatch a normal
command into an incomplete `ObservedPosition`.

Today `RulesQuery` and `CharacteristicQuery` borrow concrete `MagicState`.
The first code spike must trace their dependencies for one combat query and
introduce a narrow typed fact-access seam where necessary. The same evaluator
uses a complete-state reader for production and a knowledge-aware reader for
analysis. Missing required input propagates as indeterminate. Do not copy the
combat rules into a second evaluator. Preserve the complete-state fast path and
measure its cost before broadening this refactor.

For completed hypotheses, build canonical state through an engine-owned,
validated semantic initializer and the existing state/reducer machinery. It
must establish indexes, effect order, ownership, flow and continuation
invariants. Do not write internal fields from JavaScript, patch checkpoint
bytes, fabricate a transcript, or use test-only setup as the production importer.

Each query returns one of:

- `Exact(value)`: all relevant inputs are known or independence from unknowns
  is established by the admitted rules profile.
- `Conditional(value, hypothesis_id)`: correct for the supplied hypothetical
  state, with no claim that this is the actual hidden state.
- `Indeterminate(reason)`: insufficient semantics, knowledge or work budget.

Agreement across several sampled worlds is an estimate, not a proof of
`Exact`. “Can block now” is a rules question; “will survive next turn” is a
strategy estimate with assumptions about future decisions and draws.

### Admission must itself preserve privacy

Admission is a function of the observation, public pinned rules profile and
query requirements. Never inspect private records to decide whether to expose
`UnsupportedHiddenTrigger` or claim that no hidden modifier exists. Hidden-state
twins must receive identical capabilities and rejection reasons.

The first native fixture domain should be a publicly declared restricted
rules/pool profile: ordinary creatures, basic lands, public counters and simple
two-player combat at a supported safe point. It may not admit an arbitrary
Revised game merely because the visible board looks simple. Extend to that
case only when public semantic completeness or query independence is proved.
Classify required semantics by typed mechanics, not card-name lists. A new card
using supported mechanics should not need special bot-engine code.

## 3. Import, query and action binding

Proposed lifecycle:

| Operation | Result and constraint |
|---|---|
| `open_analysis(pin, limits)` | Independent session with validated immutable artifacts |
| `load_observation(v2, knowledge)` | Validated observed root, local epoch and query capabilities; atomic replacement |
| `query(root, request)` | Bounded production query with exact/conditional/indeterminate status |
| `materialize(root, hypothesis)` | Validated complete hypothetical branch; public-root consistency check |
| `step(branch, action, budget)` | Production validation/reducer execution; next decision, terminal state or work continuation |
| `observe(branch, actor)` | Only that hypothetical actor's permitted information and action schema |
| `fork`, `release`, `close` | Bounded local ownership; stale handles cannot access reused branches |

These are analysis operations, not additions to the normal render model. Native
API tests come first; binary Protobuf/WASM adapters follow the proven contract.
Use generation-checked analysis handles. Every attempted replacement invalidates
the previous root, including an invalid load. Request tokens prevent accepting
results from earlier roots or worker jobs.

Analysis handles are distinct from live action/view handles. Establish a
viewer-visible bridge when issuing the observation and ordinary current legal
offers. It binds sources, ability identities and structured parameters for that
one decision epoch, without exposing authoritative object IDs. The bridge is
invalidated on a new decision, reload or undo. Never recover it by array index,
card name or matching two identical creatures.

Hypothetical future actions use only hypothetical handles. Only a root choice
can be translated back into an existing live intention. Stale/rejected
intentions cause re-observation; the bot cannot submit its hypothetical state
or legality findings to override the host.

## 4. Complete hidden information with declared hypotheses

The sampler belongs to bot strategy, not Magic rules. Its inputs are the bot's
own permitted cards, observed history, public card pool and declared deck prior.
For this prototype the owner explicitly permits both exact starting decklists
as caller-declared unordered priors. That permission does not include the
opponent's current hand or draw order. Outside this mode, an exact opponent deck
requires the match contract to permit it; installed recipe files or authoritative
scenario payloads must not silently become privileged inputs.

The engine validates hypotheses against counts, known identities/positions,
reveals, searches, shuffles, public creation/ownership changes and any supported
latent choices. Sample identities and order independently from the live RNG.
Do not assume a normal four-copy constructed limit in the open Adventure format.
Where a private continuation or history dependency cannot yet be represented,
reject that simulation domain rather than inventing missing facts.

For the first sampler, use a simple declared prior and sampling without
replacement from its remaining-card counts. A learned belief model can replace
it later. Root projection and known-history constraints must agree after
materialization. Projection equality is necessary, but does not by itself prove
that a sampled world is reachable; supported history obligations also need a
witness or validator. Freeze the root until the current decision ends; update
beliefs only from newly permitted evidence.

Run candidate actions over the same sample set and budget policy. Actual actor
policies, including future learned rollout policies, receive their own
observation and permitted memory. The explicitly requested
[determinized minimax prototype](bot-minimax.md#search-model-and-its-limits)
uses a perfect-information continuation assumption within each hypothetical
world; its scores are heuristic and subject to strategy fusion. Aggregate root
choices across hypotheses; do not pick the best action from each hidden world
as though the bot could distinguish them. There is no equilibrium guarantee.

Stop rollouts at defined decisions, terminal outcomes or a bounded horizon.
Keep `terminal`, `truncated`, `unsupported` and `fault` distinct. Exhausting work
is never an engine-declared draw. Do not silently drop difficult hypotheses and
report the remaining values as an unbiased estimate. If coverage is inadequate,
fall back for that decision and record why.

## 5. Browser ownership, persistence and compatibility

Browser ownership, persistence and compatibility of the bot's Game WASM instance
belong to the hosted service and moved with it.

## Milestones and merge gates

The initial [query dependency audit](bot-query-dependencies.md) records the
production blocking/query owners and the first regression obligations.
The [V2 implementation record](bot-analysis-v2.md) separates the delivered
query-only capability and portable boundary from the remaining simulation work.

| Milestone | Deliverable | Evidence required before the next slice |
|---|---|---|
| M0: contract and dependency spike | V2 schema proposal, public admission profile, one query's fact dependency map, complete-state reader seam | Hidden-twin contract fixtures; inventory of state/effect/history owners; production query baseline |
| M1: native observed queries | Validated restricted import and exact combat query through shared production evaluation | Query parity, unknown propagation, malformed import and ownership/isolation tests |
| M2: semantic coverage | Public effects, copies, attachments, replacements, stack, timing and knowledge lifetime, admitted incrementally | Mechanism-by-mechanism parity and privacy matrix; explicit exclusions remain visible |
| M3: hypothetical execution | Validated completion, fork/step/observe/release, independent RNG and resumable commands | Command/event parity, actor-view isolation, branch noninterference, budget/cancellation tests |
| M4: playable browser integration | Optional analysis ABI, bot-owned WASM lifetime, action bridge, durable knowledge and V4 fallback | Native/WASM parity; complete duels; reload/undo/stale-action and heap tests |
| M5: useful tactics and training seam | Bounded combat/activation search and a native observation/action adapter for external learners | Tactical wins without regressions; matched-budget tournament and throughput report |

M4 can first expose M1's admitted queries while M2/M3 continue. Full Revised
search must wait for its coverage gate. Self-play environment collection can
also start independently using ordinary production games and the verified
per-seat observation boundary; it does not need hypothetical import to exist.

The first implementation PR should contain the V2 contract, dependency spike
and hidden-twin fixtures, including one ordinary combat position and an
apparently similar position with an unrepresented modifier. Keep simulation
unavailable until those inputs can be represented and admitted safely. Review
the shared-query seam before widening it across the engine.

## Source ownership and test layout

Use these durable owners. The V2 implementation record identifies delivered
paths; hypothesis, search, worker and policy integration remain planned:

| Owner/path | Responsibility |
|---|---|
| `vizier-magic/src/game/analysis/` | Semantic observation, knowledge validation, admission, import, query adapter, hypotheses and branch lifecycle; split by those concepts |
| `vizier-magic/src/game/blocking_predicates.rs`, query context and characteristic owner | Shared production fact access and query evaluation; no duplicate combat implementation |
| `vizier-magic-wire/src/wire/analysis_*` | Bounded typed conversion for observation/requests/results |
| `proto/vizier/analysis/v2/` | Versioned binary boundary, distinct from trusted snapshots and render frames |
| Hosted service | Portable analysis kernel and WASM adapter, typed analysis host, worker scheduling, action bridge, memory persistence and initial policy integration |
| Future `vizier-ai` repository | Belief models, search policy, learning, checkpoint populations and tournaments |

Move the current observation modules only when the new ownership requires it;
retain the existing exported V1 API and remove old source copies. Keep compiled
content below the engine dependency boundary. Importers cannot depend on the
content compiler, Adventure's Vue app or private frontend source.

Follow [the existing code structure contract](code-structure.md): Rust files
have an 800-line target and 1,500-line hard maximum; functions 80/200 lines;
parameters 5/7. Tests have the same hard limits. Split by semantic owner before
hitting limits; do not raise them for the importer.

Keep native tests beside each owner in focused `*_tests.rs` modules. Separate
privacy, knowledge lifetime, admission/import, query parity, hypothesis/branch
and budget fixtures. Wire tests assert complete encoded envelopes. Game-core
integration tests compare native and WASM operations. Browser tests exercise
worker lifecycle and actual decisions, not a fake simulator. Large authored
fixtures live under the appropriate test-data owner and use compiled typed
content through existing fixture builders.

### Acceptance matrix

1. **Information privacy:** hidden identities/order, allocation order, private
   RNG/history and unknown provenance vary while permitted information stays
   fixed. Compare complete observations, reference maps, admission reasons,
   action features, deterministic analysis outputs and persisted policy state.
   Repeat through wire/WASM and reveal/shuffle/undo sequences. Measure exporter
   work for private-state-dependent side channels; fixed output alone is not a
   claim of constant-time execution.
2. **Rules fidelity:** ordinary combat, flying/reach/landwalk/protection,
   capacity/requirements, vigilance/first strike/trample, activations, prevention,
   temporary grants, copies, ownership/control and stack continuations. Each is
   supported with parity evidence or explicitly excluded; use production engine
   fixtures, with privileged truth available only to the test comparator.
3. **Hypothesis fidelity:** constructed test worlds replay the same commands and
   independent chance stream through the canonical reducer. Compare events,
   decisions, observations and normalized identity mappings. Arbitrary imported
   worlds need not equal the live private checkpoint hash. For a fixed
   hypothetical bootstrap, native/WASM forks must reproduce exact local hashes.
4. **Isolation and lifetime:** analyzing changes no live hash, journal or receipt;
   branches cannot mutate siblings; bad inputs are atomic; handles expire;
   cancellation, reload, undo and duplicate delivery preserve valid play.
5. **Tactical usefulness:** reproduce the Prodigal Sorcerer block-then-ping and
   lethal-defense failures, plus counterspell windows, mana/ability preservation,
   hidden combat tricks and a case where holding blockers unnecessarily loses.
6. **Performance and strength:** measure import, query, branch, transition and
   complete-decision costs at p50/p95/p99, with retained heap and fallback rate.
   Compare to V4 using paired seeds and seat swaps on held-out decks. Report
   per-matchup results and uncertainty, not just aggregate self-play win rate.

During edits use the owning crate/test filter, beginning with the retained
privacy gate:

```sh
CARGO_BUILD_JOBS=2 cargo test --locked -p vizier-magic -p vizier-magic-wire --lib analysis
CARGO_BUILD_JOBS=2 cargo clippy --workspace --all-targets -- -D warnings
```

Add focused game-core and actual-WASM/browser commands to the milestone's
validation record once those adapters exist. Follow current backend formatting,
artifact-manifest and release gates; this plan does not waive them or claim
that running the old eight privacy tests validates a new importer.

## Independent delivery and release

Keep this work in the dedicated backend worktree and small owner-focused PRs.
Merge reusable contracts separately from policy and training experiments. Each
engine/cardpack pin gets an analysis capability report; unsupported new
mechanics retain heuristic fallback instead of blocking normal card publication.
Card workers should not maintain parallel simulation definitions or run large
AI tournaments for every card change.

Native analysis, browser policy and trained model releases have separate gates.
A browser analysis release stages the pinned module and optional capability,
then introduces a new selectable bot identity after real Adventure duels pass.
Retain old artifacts and saved policy pins. Promote new encounters gradually;
rolling back means selecting the prior policy for new games while retaining
anything required to resume existing encounters.

The critical path is the semantic import and its privacy/coverage proof, not
merely loading a second WASM instance. Complete M0/M1 before assigning a broad
Revised delivery date. The decision gate is evidence that a narrow useful query
can share production rules without weakening those rules or revealing hidden
state. Once that is established, importer coverage, host integration and the
independent learner can proceed without making Vizier card work wait.
