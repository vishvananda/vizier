# Hidden-state simulation and minimax prototype

Status: active

See the [checkpoint handoff](bot-checkpoint.md) for current verification, known
failures and the ordered restart plan. The broader implementation remains unfinished.

This implementation extends the [bot simulation plan](bot-simulation-engine-plan.md)
from independent rules queries to production-engine execution and bounded search.
The owner has authorized the bot to know both starting decklists. A decklist is
an unordered inventory of definitions and quantities; it does not disclose the
opponent's current hand, library order, random seed or private choices.

## Current implementation boundary

Source work is in `codex/bot-public-analysis` in
`../vizier-bot-public-analysis`. The committed V2 query capability remains
separate. V3 established independent simulation and native/WASM search. The
V4 extension adds pending own-payment reconstruction; its validation is recorded
separately below. V5 passes native/WASM gates for ordinary timing/cleanup roots
and a self-contained declared-inventory profile. V6 passed native/WASM gates for
sampled player memory, ordered mana and reversible payment planning. The active
V7 [fixed tap-damage extension](bot-fixed-damage-profile.md) adds ability targets,
departed sources/targets and persistent blocked status. Its native/WASM gates
and first mixed-deck full duel pass. V8 [targeted spells](bot-targeted-spells-profile.md)
and [search-performance work](bot-search-performance.md) are being implemented.
Its corrected policies v5/v6 pass all 24 portable cases. Shared reversible
planning now passes the real payment regression, 46 generic search tests and
1,138 native library tests. The corrected shuffled duel passes the earlier
cast/pay/cancel loop, then stops at decision 428 without a scored candidate
under its fixed budgets. The checkpoint records this failure and the exact
candidate's portable results. Broader card coverage, usable browser latency,
tactical quality and an Adventure browser policy remain unfinished.
The next coverage direction is a [generic production-state boundary](bot-generic-state.md).
Reuse the existing engine for transitions and choices; retain the historical
[effect design](bot-active-effects-profile.md) as semantic regression requirements.

The initial native execution importer admits a deliberately restricted public
profile. It is a stepping stone, not completion of the hidden-state engine.
Broader timing, stack, effect, knowledge and action coverage still need explicit
parity evidence before the bot can use them in ordinary Revised encounters.

## Data flow

```mermaid
flowchart LR
  O[Permitted observation] --> V[Validated observed position]
  D[Declared unordered decklists] --> S[Bot-owned sampler]
  O --> S
  S --> H[Explicit hypothetical worlds]
  V --> P[Independent production engine]
  H --> P
  P --> Q[Bounded minimax]
  Q --> A[One root action across all worlds]
  A --> L[Live command validation]
```

The sampler removes known cards from the declared inventory before drawing
unknown slots without replacement. Known identity and known position are
different constraints. Unknown cards have only permitted ownership domains,
not owner or provenance information read from the actual hidden card. Public
battlefield and ante cards also consume their declared copies.

Decklist and observation envelope order cannot become a draw order. The sampler
canonicalizes those inputs, uses an independent bot-owned RNG domain, and gives
each hypothesis its own explicit identity and engine seed. Missing copies,
over-specified knowledge and impossible ownership or positions are errors;
there is no invented-card padding or silent rejection of inconvenient samples.

Materialization creates a fresh rules instance using engine-owned setup and the
canonical reducer. It receives no authoritative checkpoint. Import validates
all represented knowledge and the reconstructed root projection. Projection
equality is necessary but not sufficient: each admitted mechanic must also have
the state/history information needed to continue its production rules correctly.

## Search model and its limits

`SearchPosition` owns production execution, legal action generation, actor
observations, terminal results and hypothesis-local state keys. `SearchEvaluator`
receives an observation and a fixed player perspective. The simple material
evaluator values life, hand count, board material and early mana development.
Damage merely marked on a surviving creature has no direct material reward.
The V5 draft evaluator gives a small preference to untapped mana sources and
keeps value for paid spells while they wait on the stack. Its pending creature
value is a discounted deployment estimate, not a prediction that it resolves.

The prototype uses iterative-deepening alpha-beta minimax. Max/min follows the
actual acting player, since Magic can give one player several consecutive
decisions. The native adapter follows complete singleton action sequences under
the same transition budget, so empty priority passes do not consume the entire
decision horizon. It never infers a forced move from a truncated action list.
A bounded transposition table uses a complete hypothetical-state key.
Value reuse requires the same horizon; entries from other horizons provide only
move ordering. Full keys are compared, so a table collision can evict work but
cannot substitute another state's answer.

The shuffled V8 duel exposed a gap in ensemble planning: comparing only the
first protocol action allowed subsequent reversible target/payment/cancel
choices to vary by hypothetical hidden world. The implementation
couples those zero-horizon steps using one common actor, permitted information
state and ordered action mapping. It chooses a common continuation by aggregate
value and returns to ordinary per-world minimax after committed progress.
Mixed zero/committed boundaries and divergent actor/information/action mappings
are explicit contract errors. Coupled frontiers do not use individual-world TT
values; per-world node/work/path/cycle accounting and scored-subset rules remain
in force. Direct single-world minimax retains its existing path. The
[performance record](bot-search-performance.md) owns the failing real-game
regression and subsequent acceptance evidence. This corrects current-transaction
strategy fusion without claiming to solve all later hidden-information choices.

`belief_minimax` evaluates every candidate root action in every sampled world
and chooses the largest sum of scores, with equal sample weights. All worlds
must agree on the root information key and semantic action identities/order.
Every reported candidate completes the same horizon in every sample. An
interrupted first horizon can report a completed candidate subset, explicitly
marked truncated. On that first horizon each root receives an equal share of
the remaining per-world node/work budget, reserving work for unvisited roots.
Unused work flows to subsequent roots. An interrupted candidate contributes no
score, but does not stop the initial sweep. Deeper horizons retain the previous
full-comparison behavior. This bounds starvation by expensive early planning;
it does not guarantee that every root, or even any root, can finish.
Interruption may mean exhaustion of a reservation rather than the global
budget. Later unused work does not retry skipped candidates. If deeper work runs out, the preceding comparison remains
the result.
It never averages the independently best action from each world.

This is **determinized minimax**, a heuristic with a perfect-information
continuation assumption inside each sampled world. Although the evaluator sees
only its observation, branching and downstream outcomes can make continuation
choices depend on that world's hidden completion. Root aggregation does not
remove strategy fusion or nonlocality, and the returned score is not a GTO value
or a solved imperfect-information policy. It must not be presented as such.

This prototype deliberately relaxes the original rollout-policy requirement for
the minimax continuation model. An actual deployed or learned actor still receives
only its own permitted observation and memory. Future information-set search
must group indistinguishable actor histories and sample consistently within
those groups, rather than treating a complete world's best moves as a policy.

## Budgets and interruption

Native search bounds depth, visited nodes, generated actions, transposition
entries, aggregate rules work and work per transition. A rules transaction that
has yielded is not a completed successor and is never passed to the evaluator.
Unsupported generation, malformed action bounds and rules faults remain errors.
Truncated action sets and interrupted search are separate report fields.

Action adapters distinguish `complete` (all legal choices) from
`enumeration_complete` (all choices in the selected API/policy domain were
enumerated before bounds). Full coverage requires exhausted enumeration.
Intentional policy omissions retain their report flag even when the selected
domain is exhausted. An all-cycle exhausted domain can be excluded as a policy
dead end; an unknown bounded prefix still interrupts search. Forced native
continuations continue to require a full legal singleton. This correction passes
the 24-fixture native/WASM matrix recorded in the
[performance record](bot-search-performance.md).
The existing report wire already permits policy no-progress together with
action omissions; it carries no game score or dispatchable action in that case.

Prototype policy v6 also carries a search-path cancellation flag after its own
certified reversible basic-mana selection. Fresh roots and new announcements
retain cancellation; the flag changes only descendant policy choices. Both its
transposition and planning-cycle keys include this context, while the native
state, ordered payment and viewer information keys remain intact. The reduced
payment and context regressions pass, as do the combined native library gate
and fixture matrix. Full-duel setup and portable measurements for this policy
revision are tracked in the same performance record.

Default single-world experimental limits are depth 6, 5,000 visited nodes,
100,000 rules work units, 1,000 units per transition, 64 actions per node and
4,096 table slots. The ensemble accepts at most 32 worlds and currently takes
an explicit **per-world** budget; callers must divide an overall decision budget
before calling it. These are native experiment defaults, not a browser latency
or memory promise. Benchmarking must determine the shipping host limits.

If no root candidate finishes a horizon across every sampled world, the result
contains the first legal action and no score for diagnostics. The trusted V8
dispatch helper and full-duel harness reject that unscored fallback. When the
first horizon finishes only a subset of candidates,
the ensemble may compare that subset: each returned candidate still completes
the same depth in every world, and both interruption and truncation are reported.
A partly evaluated candidate contributes no score. If a previous full root
comparison exists, interrupted deeper work preserves it.
The portable boundary below adds root epochs, stale-result rejection and branch
release. Browser consumers must run it in a cancellable dedicated worker.

## Portable search and live host boundary

The hosted service's `SimulationKernel` compiles this search to a portable WASM
context with its own ABI, status codes, artifact and TypeScript hosts; that
contract moved with it. The V8 `SearchRequest` and `SearchResponse` messages,
their ceilings and the native search stay here.

On the trusted side, `MagicEngine::simulation_root` retains private bindings and
match/revision/decision/state fences. Only its observation crosses to a bot.
`SimulationRoot::command` validates the current root, acting player and offered
action before using the production command translator. `prepare_dispatch`
preserves the host-authenticated actor, while resuming a suspended transaction
with its original command ID and base revision. An ordinary new command uses the
host-supplied command identity and current revision. The hosted service's
`GameKernel` prepares a resolved dispatch through that helper; normal host
authentication, journaling and submission still apply. Translation alone does
not change the live state.

## Future learned MCTS consumer

The rules adapter is independent of alpha-beta. A later MCTS implementation can
reuse `legal_actions`, `fork_after`, terminal values and actor observations.
`information_key(viewer)` is separate from the complete hypothetical state key;
it must be derived only from permitted observations and memory. Learners must
not receive the transposition key as a feature.

A future policy/value network can replace the evaluator and provide priors over
the same structured actions. Belief updates, re-determinization, information-set
node ownership and chance-node averaging belong to that search consumer. The
prototype does not freeze a network architecture or introduce alternate card
rules to make learning easier.

## Source and validation ownership

| Path | Responsibility |
|---|---|
| `vizier-magic/src/game/analysis/` | Semantic observation, admission, hypothesis validation, materialization and production execution |
| `vizier-magic/src/game/projection_simulation.rs` | Visibility-owned V8 export; no tactical answers |
| `vizier-magic/src/bot_search/belief.rs` | Sampling without replacement from the declared prior |
| `vizier-search/src/minimax.rs`, `table.rs` | Bounded alpha-beta and transposition storage, reexported by Magic |
| `vizier-search/src/ensemble.rs` | Fair root action comparison across hypotheses |
| `vizier-magic/src/bot_search/evaluation.rs` | Replaceable observation-only material baseline |
| `vizier-magic-wire/src/wire/analysis_{simulation,hypothesis,action,search,decks,abilities}.rs` | Bounded V8 semantic codecs; historical V3–V7 protobuf remains frozen |
| Hosted service | Portable simulation context and its WASM artifact, root-result translation, TypeScript hosts, search wire and bot session |

Tests sit beside those owners. Algorithm tests compare against exhaustive DAG
enumeration with repeated actors, transpositions, collisions and interrupted
horizons. Sampler tests cover conservation, known positions, owner constraints,
input-order independence and native hypothesis validation. These are necessary
but do not replace real production-engine tactical, privacy and performance
tests. The existing [code structure limits](code-structure.md) apply unchanged.

Completion still requires the broader importer/action coverage, native and WASM
parity, live root action translation, measured tactical usefulness and bounded
runtime behavior described in the parent plan. Record concrete commands and
results here as those gates pass.

The native wrapper currently charges small eight-unit production slices
conservatively and resumes yielded work while the transition budget permits.
Its complete-state key retains canonical revision/history metadata. That is safe
for cache reuse but can miss equivalent states reached through different command
orders; native transposition efficiency still needs measurement. The standalone
`vizier-magic` example `bot_search` measures one parsed immutable pack, sampling and
materialization, search latency, charged work, interruptions and cache hits on
the admitted fixture pool. It is not a Revised tournament or browser benchmark.

The first release-build baseline on the development machine used 25 independent
40-card worlds at depth three. Sampling/materialization p50 was 0.614 ms; search
p50 was 118.730 ms and p95 124.205 ms, with 51 visited nodes and 48 compressed
transitions per search. No searches interrupted or truncated, and there were no
transposition hits. Probes measured approximately 120 microseconds for a repeated
full-state hash and 292 microseconds for one production transition. This baseline
motivated reuse of production-owned committed hashes and removal of redundant
projection/export work; it is not evidence that the initial search was efficient.

After those changes, the same release experiment measured search p50 82.486 ms
and p95 86.312 ms (about 30% lower), 614 nodes/second and 578 compressed
transitions/second. All 25 searches still completed depth three without
interruption/truncation. Typed transposition-key lookup took 0.904 microseconds,
actor lookup 0.008, legal action generation 8.080, and one production transition
256.928. The remaining cost is primarily production execution; transposition
hits were still zero. Full-state equivalence normalization is not yet claimed.

Native/WASM parity is exercised by `examples/simulation_fixture.rs` and
`scripts/check-simulation-wasm.mjs`: identical action/value/statistic bytes across
two isolated instances, stale roots, checkpoint rejection, host action binding,
and rejection after the live command commits. That gate passed with approximately
110 ms for its two-world, depth-two search. The existing V2 analysis and Game ABI
WASM checks also passed against the same binary (10,698,943 bytes raw;
2,651,865 bytes gzip).

The milestone passed 960 native library tests: 702 in `vizier-magic`, 229 in
`vizier-magic-wire` and 29 in `vizier-game-core`. Required workspace Clippy,
formatting, architecture, dependency policy and the unchanged client WASM source
manifest checks passed. Commands used:

```sh
CARGO_BUILD_JOBS=2 cargo test --locked -p vizier-magic -p vizier-magic-wire -p vizier-game-core --lib --quiet
CARGO_BUILD_JOBS=2 cargo clippy --workspace --all-targets -- -D warnings
python3 scripts/check-rust-format.py --jobs 2
python3 scripts/check-card-scale-architecture.py check
python3 scripts/check-dependencies.py
python3 scripts/check-wasm-package.py --sources web/pkg
CARGO_BUILD_JOBS=2 cargo build --locked -p vizier-game-core --release --target wasm32-unknown-unknown
CARGO_BUILD_JOBS=2 cargo run --locked -p vizier-game-core --example simulation_fixture -- /tmp/vizier-simulation-fixture
node scripts/check-simulation-wasm.mjs target/wasm32-unknown-unknown/release/vizier_game_core.wasm /tmp/vizier-simulation-fixture
node scripts/check-analysis-wasm.mjs target/wasm32-unknown-unknown/release/vizier_game_core.wasm /tmp/vizier-analysis-fixture
node scripts/check-game-core-wasm.mjs target/wasm32-unknown-unknown/release/vizier_game_core.wasm
```

The next native slice admits one public creature spell on the stack in a main
phase. It reconstructs an independent pre-cast state, uses production payment
search restricted to observed tapped basic lands, and replays the real cast and
payment. Unrelated prior taps and still-untapped lands remain as observed. Spell
programs and payment records come from production commands. Both-view observation
equality, subsequent resolution parity, hidden twins and invalid payment/caster
constraints are tested.

The expanded native suite passed 965 tests (707 engine, 229 wire, 29 portable),
plus workspace Clippy and formatting. Two additional real-engine search tests
verify blocking lethal damage through a creature trade and declining an attack
that would lose a 2/2 into a 3/5 blocker.

## V4 pending-payment extension

Schema 4 adds the acting viewer's pending cast, identified by a visible card
handle, plus selected basic mana activations. The production visibility owner
checks that the viewer can see this decision before reading its own transaction
facts. Opponent private cursors do not affect their observation's admission.
Basic source selections are canonicalized; equivalent click orders do not leak
through the observation or its typed information key.

The importer untaps only those staged sources in a fresh setup, replays Cast
and each selected source through production commands, and compares the complete
observation. Its independently created pending command record must survive
import so Commit, Cancel and AutoPay can resume it. Nothing is restored from the
live transaction. Already committed floating mana, special mana, noncreature
casts and unsupported choices remain outside this slice.

V3's protobuf was retained unchanged. V4 observations, hypotheses,
search requests and responses require schema 4. Even an empty selection changes
the available decisions, so a V3 reader cannot safely ignore the new field.
The V4 simulation WASM ABI is 2 and exposes
`vizier_simulation_schema_version`; its TypeScript hosts require ABI 2/schema 4.
The normal Game ABI and V2 analysis contract remain independently versioned.

Native verification passed 973 library tests: 711 engine, 232 wire and 30
portable. New tests cover fresh imports before each manually selected source,
Commit/Cancel/AutoPay, hidden twins, equivalent source order, forged sources and
mana, explicit V3 rejection, and searched actions resuming a real host cast with
the original transaction metadata. Workspace Clippy, formatting, architecture,
dependency policy and client-package source checks also pass. Tests with retained
V3 binaries confirm that ABI 2/schema 4 hosts reject the old simulation capability
while the old normal Game ABI still initializes.

`SimulationWorkerClient` and `installSimulationWorker` provide a separate worker
consumer. A worker accepts the pinned public pack, permitted observation and
search bytes. Completed jobs reuse the pack; replacing a running job, cancellation,
failure or a deadline terminates the worker, including synchronous WASM work.
A replacement starts from a new instance and current facts. Transport job IDs
and native root epochs are distinct; the trusted caller retains its live root
ticket. This adapter does not select an Adventure policy or pass private dispatch
bytes into the worker. Its default total job deadline is 1.5 seconds; callers may
request up to 10 seconds for local experiments. These are termination bounds,
not measured browser latency promises.

The real-worker gate passes for the ordinary opening position and partially
selected payment, including exact native action/value/statistic bytes, retained
pack reuse, replacement, cancellation, deadline termination, failed-import
recovery and copied input/output lifetime. The dedicated V4 artifact measures
6,172,339 bytes raw and 1,780,629 bytes gzip with the same 128 MiB maximum. Compile
the host adapters with the repository's TypeScript compiler before running the
worker gate (this also checks their strict types):

```sh
web/node_modules/.bin/tsc --target ES2022 --module NodeNext --moduleResolution NodeNext --strict --skipLibCheck --outDir /tmp/vizier-simulation-host workers/shared/simulation-worker-client.ts workers/shared/simulation-worker-runtime.ts workers/shared/game-core-host.ts
node scripts/check-simulation-worker.mjs /tmp/vizier-simulation-host target/simulation-wasm/vizier_simulation_core.wasm /tmp/vizier-simulation-fixture
```

`simulation_fixture OUTPUT_DIRECTORY payment` and `selected-payment` produce
real pending-cast fixtures through ordinary production play. The same native/WASM
and host scripts accept those directories.

The next engine work is the remaining ordinary turn/decision timings. Existing
full-game tests continue one already-imported hypothetical engine; they do not
prove fresh import at every live decision. Temporary host AutoPay or a silent
heuristic fallback does not close that gap.

## V5 draft: turn closure and explicit public inventories

V5 has its own `SimulationProfileId`, including `DeclaredPrintedCombatV1`.
That profile carries both canonical starting inventories in the observation;
the importer can validate the complete reachable definition set before sampling.
Its typed prior commitment includes the pack pin, owner and definition
multiplicities. Every hypothesis must match that prior, and descendants retain
it. The older whole-pack simulation profile and V2 query contract remain
separate. A full catalog containing other mechanics does not make those cards
reachable from an admitted basic-land/ordinary-creature inventory.

The trusted `simulation_root_with_decks` entrypoint accepts explicit authorized
decklists. It does not inspect actual hidden cards to determine coverage.
GameCore accepts a bounded `DeclaredDecks` envelope and exposes the optional
`vizier_game_observe_for_simulation_with_decks` export. Simulation ABI 3/schema 5
negotiation is required. The dedicated worker still receives only the permitted
observation, public pack and its search request.

Cleanup discard is represented by its recipient, cardinality and canonical own
hand candidates. It carries no live decision or command ID. Replaying the actual
last end-step pass creates an independent cleanup cursor; the trusted dispatch
helper resumes the original live transaction even when the other player opened
it. Ordinary phase setup also preserves already-observed draw, postcombat and
end-step state, including surviving marked damage. It does not repeat a draw or
apply combat damage a second time.

The draft also carries public opening-round status/counts and the recipient's
ordered bottom-card choice. Keep and Mulligan remain ordinary production
actions. An imported bottom cursor is created by the production setup owner and
resolved by a shared validator/executor; it does not fabricate a historical Keep
command or durable idempotency record. A one-shot capability belongs to the
hypothetical position, participates in its private transposition identity, and
survives rejected or work-limited attempts on independent branches. Live host
submission retains the original transaction's normal journal checks.

This milestone does not yet model every opponent's private historical memory.
Reproducing an acting viewer's own granted card/position knowledge does not prove
that a sampled opponent's observation contains all cards that opponent previously
remembered. A later memory contract must retain public lifecycle constraints and
include explicit hypothesis-owned per-actor knowledge and lifetimes. It must not
inspect actual opponent grants to choose admission or sample definitions. The
current determinized material baseline is not evidence of full actor-observation
parity or readiness for a learned information-set policy. The
[next memory design](bot-simulation-memory.md) specifies persistent public
opening facts, hypothesis-owned remembered bottom cards, and the later move to
general knowledge lifecycle evidence.

Native focused tests cover draw/end continuation parity, damaged-survivor
cleanup, recipient-owned discard, and declared simple decks in the existing full
supported card catalog. Floating-mana tests cover committed pools, staged choices,
commit/cancel, spell payment with residual mana, step expiry, hidden-state twins
and impossible source witnesses. The simulation profile requires exact one-unit
basic-mana IR operands; the older V2 and ante contracts retain their own checks.
Recipient-known payment membership distinguishes otherwise identical sources in
canonical handle assignment without exposing opponent cursor state.

The native simulation gate passes 65 tests, including repeated mulligans,
ordered bottom choices, knowledge lifetime/invalidation, staged payments,
completed and partial combat damage, and fresh creature readiness. All thirteen
wire simulation tests and all 33 GameCore library tests pass. The seven
real-engine search tests include casting through opposing mana availability and
keeping untapped sources when only passing is useful. The portable opening test
searches and dispatches Keep and bottom choices and verifies the chooser's
position knowledge. The complete MTG, wire and GameCore library gate passes
1,008 tests (739 + 236 + 33). Workspace Clippy, Rust formatting, architecture,
dependency policy, client package source checks and strict adapter TypeScript
checking pass.

The broader native gate caught a live mulligan regression: rejected resumes
were changing the durable command journal. The shared executor now preserves
the original no-mutation rejection behavior and journals accepted execution as
before. All fourteen mulligan tests pass, including serialization stability for
rejected metadata, stale decisions and invalid selections.

`simulation-search-wire.ts` reuses the service deck input identity and encodes
only the authorized inventory, independent seed and bounded search settings.
Generated fixture sidecars contain those public numeric inputs.
`check-simulation-search-wire.mjs` passes exact Rust byte parity for both the
declared and cleanup fixtures, including aggregate limits and copied inputs.
`SimulationBotSession` freezes this public configuration, keeps the live root
ticket at the trusted host, searches through `SimulationWorkerClient`, and
prepares an ordinary dispatch only after native stale-root validation. It does
not submit or substitute a fallback policy. Its real-worker integration test
passes against the rebuilt V5 artifacts, including copied configuration,
intervening live changes, cancellation after a failed new root and recovery.

Both dedicated and full-host WASM pass exact native observation, search result
and dispatch parity for seven fixtures: ordinary priority, payment, selected
payment, declared inventory, cleanup, opening choice and mulligan bottom. Every
fixture completes depth two across two sampled worlds. The request encoder
matches Rust bytes for all seven. Real worker tests pass reuse, replacement,
cancellation, deadline termination and failed-import recovery. Retained V3 and
V4 simulation artifacts are rejected by current schema negotiation; their Game
ABI 10 hosts still initialize with the optional simulation capability disabled.
The retained V2 query fixture and normal Game ABI checks also pass.

The V5 dedicated module measures 6,330,849 bytes raw and 1,818,852 bytes gzip,
with the verified 128 MiB memory ceiling. The full host measures 10,935,982 bytes
raw and 2,704,072 bytes gzip. The fixture run measured approximately 44–127 ms
per two-world search outside cleanup and 855 ms for the larger cleanup action
set. These are local Node/WASM measurements under concurrent build load, not
browser or device latency guarantees.

`vizier-magic/examples/bot_match.rs` runs a closed-loop minimax experiment that
exports, samples and materializes afresh at every actual decision. It reports
coverage failures and decision-budget exhaustion explicitly; it does not
substitute a host-chosen move. The first run completed eleven real decisions at
depth two/sample one, then identified an unsupported fresh CombatDamage root
even with no attackers. That explicit failure is an importer regression target,
not a complete-game result. After adding completed/partial damage and public
priority-window reconstruction, the unchanged baseline completed 300 decisions
through turn twelve without an import/dispatch error or an unscored horizon.
It dealt no damage: a separate 100-decision diagnostic showed zero casts, seven
mana activations, and only lands on the battlefield. This is coverage evidence,
not a successful bot-quality result. Adjusting the evaluator led to a first cast
and exposed a second canonical-identity ambiguity among identical hand cards at
a pending payment root. Recipient-known pending-cast membership now resolves it.
The next fresh-root run exposed inconsistent creature readiness at the exact
turn-start boundary. Export now uses the production readiness query; setup
represents a newly controlled creature strictly after that boundary. The
cast/resolve/pass/attack regression checks live translation for every generated
attack action.

An updated depth-three/two-world run reached 250 decisions but stayed on turn
seven after casting two creatures. That diagnostic was stopped for a guarded
rerun. A depth-two/one-world rerun advances beyond turn twenty and exercises
creature deaths, but is not yet a terminal result. The harness now records
truncated action sets and fails explicitly after five visits to the same
permitted root, so a deterministic policy loop cannot count as successful play.
This diagnostic observation key is not a rules-state equivalence used by search.
The optimized guarded depth-three/two-world run confirms the problem at decision
197 on turn seven: the recent sequence repeats Cast, PaySource, PaySource,
CancelPayment. It has no unscored horizons, but six interrupted searches and ten
truncated action sets. Native import p50/p95 was 3.6/6.9 ms; search p50/p95/max
was 64.6/476.7/1,043.3 ms under concurrent diagnostic load. This is a failed
closed-loop quality gate, not a completed duel. The next search increment must
exclude certified reversible planning cycles and finish bounded payment planning
before evaluating a horizon leaf. Legal root cancellation must remain available.

Terminal completion and performance of that loop are still acceptance gates.
Opponent historical memory and broader Revised mechanics remain on the closure
list.

## V6 draft: player memory and reversible planning

The implementation follows [the memory design](bot-simulation-memory.md).
Each player now retains the canonical production opening-hand state, even after
Keep. The observation carries a recipient-owned pending bottom choice and the
validated StandardMulliganOnly memory basis. The independent engine derives each
actor's remembered bottom cards from that world's assumed library and the public
opening counts. Unexplained recipient grants are rejected by this stronger
profile. The bot never consults actual opponent grants to choose a hypothesis or
admission result.

The new search contract distinguishes committed decisions from reversible
planning. Opening a cast, staging sources and cancelling an unchanged payment
consume nodes and rules work but zero semantic depth. A committed payment,
mana activation or zero-cost spell consumes one depth unit. Forced singleton
continuations retain the same macro decision convention: any committed step
in that sequence makes its horizon cost one. An unfinished reversible payment
cannot be evaluated as a horizon leaf; bounded planning continues until it
commits or reaches a certified cancellation boundary.

The production hypothesis adapter supplies an optional planning-cycle key only
at certified settled positions. It includes full private rules state, sampled
world identity, pack/prior and object bindings. It omits only protocol request
nonces and cleared journals whose values cannot affect rules in this admitted
profile. Public observation equality never certifies such a cycle. The stricter
transposition key remains unchanged in purpose.

Within one path, a repeated certified position excludes that planning
continuation from the experimental bot policy. Search distinguishes a completed
value, no progress through the available continuations, and interrupted work.
It does not assign a draw or fabricated losing score to cancellation. A freshly
imported payment root can still cancel: its pre-transaction settled ancestor
has not been visited on that path. Cached scores include a commitment to the
certified ancestor set because the excluded continuations depend on that set.
Generic game adapters opt out of this policy by default.

Zero-depth planning has an additional hard bound of **128 search frames**,
including the seeded ensemble root. Reaching it interrupts the current horizon.
This protects native/WASM stack space even for a zero-work, zero-depth adapter
that never supplies a cycle key. Existing node, work, action and table limits
still apply. The path-bound test uses an unfinished 140-step planning chain and
requires interruption without scoring that transaction.

V6 results carry planning-step and cycle-exclusion counts, an explicit
no-progress flag, and excluded root actions. If any sampled world has no
noncyclic continuation for an action, that action has no aggregate score and
appears in the excluded list. Scored actions still compare every sample at the
same completed horizon. A wholly excluded root returns no action or score.
A truncated cyclic prefix cannot claim that all legal actions fail to progress.
Interrupted deeper work preserves the last complete comparison as before.

Simulation ABI 4/schema 6 negotiates these incompatible facts, budgets and
result semantics. V5 remains frozen. Game ABI 10 and V2 query interfaces are
unchanged. The combined library gate passes 1,030 tests (759 MTG, 238 wire and
33 GameCore), including real mulligan knowledge lifetime, private-state twins,
legitimate root cancellation, hidden-state-separated cycle keys, path-sensitive
cache values and the original exhaustive DAG comparisons. Serialized opponent
memory twins produce identical complete envelopes for the other player.
Architecture, dependency, formatting, client source manifest and strict
TypeScript checks and workspace Clippy passed before the subsequent horizon
changes below. Rebuilt WASM and full-duel quality remain pending.


### Full-duel horizon failures and follow-up

The first optimized V6 duel still failed after 260 decisions on turn nine.
The permitted root repeated five times, with cast, three staged sources, and
cancel. There were 12,779 planning steps, 6,080 cycle exclusions, 40 interrupted
searches and four unscored fallbacks. The repeated payment decisions themselves
had scored horizons: this was not solely an unscored-fallback loop.

A diagnostic rerun reproduced identical structural counts and scores. The
settled cast completed depth two. Intermediate payment roots completed only
depth one and preferred tapping a third land to paying with two. With every
source staged, depth two became affordable again and cancellation scored two
heuristic points better than committing. A creature on the stack received a
discounted value; optional mana actions prevented forced priority advancement,
so some paths reached a resolved creature while others stopped on the stack.
Fresh decisions then repeated these incompatible shallow preferences.

The native adapter now supplies a typed horizon-completion hint for a pending
payment, nonempty stack, or declared combat before damage and state-based
actions finish. The generic search extends those leaves under the same node,
work and 128-frame limits. Committed mana, priority, blocking and partial damage
assignments still cost one semantic depth unit. All legal choices remain
available; this does not treat an optional mana activation as a forced pass.
Exhausting a completion budget interrupts the horizon instead of evaluating an
unresolved tactical exchange.

Two production regressions failed before this change: an unblocked lethal
attack with untapped lands on both sides was valued at 466 instead of a win,
and a defender chose no blocks against lethal damage. Both now pass, together
with tests for multi-source damage assignment and the exact completion boundary.
The full-duel rerun is still required; these reduced tests do not establish that
all repeated-decision or search-budget problems are resolved.


### Prototype action policy and opening evaluation

`DeferredManaPosition` is an explicit bot-search wrapper. It removes standalone
`ActivateMana` candidates when other generated actions remain; cast/payment
source selection, overpayment and cancellation remain available. Any removal
sets `complete=false`, which propagates to `truncated_actions` in the report.
The wrapper never uses its filtered singleton as proof of a forced continuation;
that check remains on the full production action set. If an entire bounded
prefix would be removed, the wrapper retains that prefix.

This policy limits the number of optional mana activation permutations explored
through stack resolution and combat. It is not a claim of strategic dominance
or complete minimax over all legal moves. The unwrapped production position
continues to expose every generated legal choice for unrestricted search and
future learned MCTS. The V6 portable prototype and full-duel harness use the
wrapper; their cache keys include its policy identity. No rule command or
authoritative legal-action interface changes.

A typed evaluation observation now pairs the ordinary viewer projection with
public opening-hand counts and statuses, using the same projection owner as the
V6 observation export. It contains no opponent hand or remembered bottom-card
identities. The material evaluator discounts cards awaiting mandatory bottoming
and a declared redraw's eventual hand-size cost. Otherwise a temporary redraw
looks like seven retained cards and makes repeated mulligans artificially
attractive. Existing MagicView-only evaluator consumers remain supported.

## Deferred: exact value reuse for commuting mana choices

The current private transposition key deliberately retains the complete state
hash and protocol identities. Equivalent payment paths can therefore miss cache
hits. A future optimization may add an opt-in **private value-equivalence key**;
it must not replace the authoritative hash, observation key, strict action
identity or planning-cycle certificate. No such normalized key is implemented.

Start with staged payment paths sharing the same complete committed hypothesis
state. Retain the pack, declared-prior commitment, hypothesis identity, exact
root/action bindings, subject object, player/authority, typed `StackChoices`,
private RNG checkpoint and continuation kind. Only ordinary admitted creature
payment with no evaluation cursor, special mana, object/discard/replacement
selections or semantic setup capability qualifies. Command nonces and redundant
transaction/decision bookkeeping may be omitted when the same committed base
and production continuation establish their irrelevance to future rules.

Do **not** sort all selected mana sources indiscriminately. Production
`mana::spend_mana` consumes equal-ranked units in pool order. Different-color
activation orders can leave different colored residual mana after generic
payment. A first certificate must preserve the sequence of distinguishable
mana spend properties, including kind, snow status, expiry, restrictions and
riders. Only permutations of units identical in those properties can qualify,
and only when the pinned reachable profile has no source/payment-provenance
consumer. Three ordinary Forests are a candidate; a Forest and Plains are not
interchangeable merely because both produce one mana. Existing observation
normalization must preserve any order affecting production residuals before a
cache optimization can rely on it.

For committed standalone activations, prefer an incremental certificate over
normalizing arbitrary state timelines. Remember the exact private base key at
the start of consecutive same-player unit-basic mana activations, plus their
typed activation sequence and stable action bindings. Canonicalize only proven
indistinguishable-unit permutations. Clear the certificate on every other
transition, phase change, stack/choice continuation or unsupported outcome.
This can merge different activation orders from the **same** private base while
retaining all hidden cards, knowledge, RNG and historical dependencies in that
base. It does not establish equivalence between unrelated roots.

A general normalized-state key is a larger, separate proof obligation. Event
chain hashes, revisions and allocator/provenance timestamps occur throughout
state, mana, priority, costs, knowledge and continuations. They cannot simply be
zeroed in a cloned state. Any typed normalization must retain all current cards
and hidden zone order, ownership, private knowledge and RNG, resource spend
semantics, timing/priority/combat, opening and turn-use facts, source readiness,
stack/choice state, content identity and the action namespace. Exact production
rule equivalence is insufficient if cached actions refer to different handles.
Use value-only entries or separately validate identical action bindings and
ordered candidate domains before reusing an action or a truncated-search value.
Path-dependent cycle exclusions still require the ancestor-set commitment in
cache keys. This optimization must not equate states from public observations.

Required evidence before enabling any certificate:

- Every permutation of two, three and four identical basic sources shares its
  certified key; its full private committed-state hash remains independently
  available. Distinguishable colored or snow/restricted units retain order.
- Production Commit, AutoPay, Cancel and remaining-source continuations agree
  on results, residual resource properties and future legal actions across
  certified twins. Include partial generic payment and mixed colors as negative
  cases, and both empty and pre-existing floating pools.
- Complete recipient observations, hidden card order, hypothetical RNG and
  per-actor memory remain equal after representative draw, cast, combat and
  step-expiry continuations. Source/event bookkeeping may differ only where
  the certified profile proves it cannot influence rules or evaluator input.
- Equal public information with different hidden hands, library order, private
  RNG, remembered cards, content, prior or action bindings never merges.
- Cached and uncached searches return the same completed-horizon values and
  valid root actions across all fixture permutations. Test ancestor-dependent
  cycle exclusions, action truncation, cancellation and low work/node limits.
- Measure cache hits, key construction cost and total rules work on the failing
  three-source payment fixture and full fresh-root duels. A key that costs more
  than the avoided production work should remain disabled.

The narrower staged certificate needs a small typed traversal and sorting only
within verified indistinguishable groups. The committed-sequence certificate
adds bounded per-hypothesis metadata. General timeline normalization requires a
broader semantic owner audit and is intentionally deferred. An explicit bot
policy that omits actions must continue reporting an incomplete action set; it
is a separate strategy choice, not proof that omitted actions are equivalent or
that the remaining action is forced by the rules.


### Ordered mana correctness follow-up

The mixed-color audit found a current-profile import error. Production preserves
staged source order, and generic payment consumes equal-ranked pool units in
that order. Sorting a Grizzly Bears payment's Forest/Island/Plains sources
changed the residual color from white in the live fixture to blue in its
imported world. The fix preserves selected-source sequence. Public color counts
alone also cannot reconstruct a committed pool's order.

V6 adds `SimulationPlayer.known_mana_order`: the recipient receives an ordered
list of kinds, including an explicitly empty list; the opponent's field is
absent. No source or event IDs are transferred. Every `SimulationHypothesis`
supplies both players' ordered pools. The recipient's order must match known
facts, while the opponent's order is independently sampled under the public
color counts. Per-pool and aggregate lists are bounded to 256 units, matching
the admitted permanent bound. Production reconstruction must preserve the
chosen witness order, and tests must compare residual colors after actual
Commit/AutoPay and cancellation. Native and dedicated-WASM payment-order parity now pass for this contract.


### First-horizon interruption

The deferred-mana full duel progressed beyond 1,300 decisions without the prior
payment loop, but large boards repeatedly exhausted the 512-node sample budget
before comparing every attack candidate. The old ensemble discarded even
candidates that had finished in every sample and returned its unscored first
action. The next revision retains that fully sampled prefix when no earlier
root comparison exists, sets interruption and truncation, and selects only among
those candidates. It does not average an action evaluated in only some worlds
or mix candidate depths. Deeper partial work still cannot replace the previous
completed root comparison. This makes partial work useful; it does not establish
that an unexplored candidate is worse, and it retains producer-order bias.

New generic regressions cover a high-valued candidate completed in one world
but interrupted in another, and an interrupted deeper horizon whose tempting
prefix must not replace the previous complete comparison. These changes pass the combined library gate; the next full-duel test remains
pending.


The first deferred-mana optimized run subsequently completed 1,668 decisions
with an ordinary EmptyLibrary result (player one wins). It used fresh permitted
roots, depth three and two samples at every decision. No cast/payment/cancel
loop recurred and both players kept seven cards, but life totals stayed 20/20;
there was only one attack. This proves a complete duel in the closed profile,
not acceptable tactical play. It predates the first-horizon prefix improvement
and ordered-mana fixes.

That run reported 261,593 nodes, 2,770,744 rules-work units, 47,285 planning steps,
22,026 cycle exclusions, 395 interrupted searches and 145 unscored fallbacks.
All but one decision reported truncated choices, including the explicit action
policy. Local import p50/p95 were 9.315/28.505 ms; search p50/p95/max were
37.379/2,398.389/4,350.310 ms. Other compilation was running on the same machine,
so these timings are diagnostic and are not reference-machine performance claims.
Large-board search efficiency and stronger play remain open.


The combined post-fix library gate passes 1,048 tests: 775 MTG, 240 wire and
33 GameCore. This includes the ordered-pool contract and first-horizon prefix
comparison. Architecture, dependency, Rust formatting and client source-manifest
checks pass. Final workspace Clippy also passes after minor fixture/test lint
fixes. All nine native fixture modes and their TypeScript request encoders pass.
The separate mixed-mana artifact supplies two payment-order modes; each also
records an explicit commit result. WASM tests now compare the entire
post-dispatch state, including residual color, against those native receipts.
All nine rebuilt dedicated-WASM and TypeScript host parity fixtures pass,
including exact native/WASM search reports and complete post-dispatch state.
The real isolated worker passes reuse, replacement, cancellation, deadline and
recovery checks; the live session passes immutable-prior, intervening-change and
recovery checks. Retained V3/V4/V5 modules reject the V6 observation contract
while their Game ABI 10 hosts still initialize normally. Retained V2 analysis
and the ordinary Game ABI tests also pass.

The dedicated V6 artifact is 6,338,568 bytes raw and 1,824,745 bytes gzip, with
its tested 128-MiB memory ceiling and no authoritative exports. The full host is
10,914,691 bytes raw and 2,709,460 bytes gzip. Native/WASM timing measurements
were collected while other compilation and the full-duel experiment were
running; they are diagnostic only. The latest optimized full duel completed
1,668 fresh decisions with the same EmptyLibrary result, 20/20 life and one
attack. It retained 28 unscored fallbacks instead of 145, but made the same
moves and used the same 261,593 nodes and 2,770,744 rules-work units. Its
interruption/truncation counts remain 395/1,667. Import p50/p95/max were
10.719/29.918/47.296 ms and search p50/p95/max were
44.535/2,926.927/4,218.993 ms under concurrent compilation. Completed-prefix
retention improved report usefulness, not tactical behavior in this duel.
This is a validated observation/search milestone, not completion of the
broader engine and bot objective.

### Canonical damage-source policy follow-up

The next policy revision, `PrototypePolicyPosition`, retains all generated
damage distributions for the first remaining source while deferring other
source choices until that assignment commits. The complete native action
interface remains unchanged. The wrapper marks any omitted choices incomplete,
keeps committed horizon costs and combat completion, and uses a new policy
transposition-key domain. A filtered singleton still cannot establish a forced
rules continuation. The current no-banding/no-trample profile has one authority
for ambiguous allocations, so this avoids exploring source-order permutations.
The [next ability profile](bot-fixed-damage-profile.md) records the authority
review and must preserve this boundary as coverage grows.

The focused regression compares all retained distributions and trusted live
bindings, checks the remaining source and unchanged authority after a partial
commit, and compares full versus ordered search values and work. It passes, together
with all 89 native simulation tests. New-profile integration and the next
portable gate remain active.
