# Subgame implementation lane

Status: active

Shared base: `79aef71f6` on `codex/shahrazad-subgames`.
Worktree: `/Users/vishvananda/vizier-shahrazad`.
Parent: [M5-B](../early-expansions.md).
Current integration: [shared main baseline](subgame-main-integration.md).

## Next: integrate the backend batch, then ship

Rollout is paused at the owner's request on 2026-09-07. Do not push or deploy
this checkpoint before integrating the backend worker's remaining commits.
The owner will publish the Vue frontend separately. The eventual core rollout
still needs matching Game, Meta and browser-host/client-WASM artifacts; preserve
the selected Vue release and retained executable registry.

`b39fbedae` commits runtime isolation, normal Shahrazad admission, publication
artifacts and the schema-bound Worker codec. `a584aaea9` integrates autotap from
`codex/autotap-remaining-options` (`2e0933477`), adapting its test fixtures to the
game-owned object store. The inventory now selects 1,633 Rust tests.

Focused combined checks pass: 11 autotap tests, 118 payment/subgame tests,
the island-dependent compiler regression, browser-host type checking and four
browser-local runtime tests. The payment/subgame group includes normal source
and artifact admission; it took 80.60 seconds of test execution on this host.
Schema-5/6 codec and executable-detection probes pass too.
Affected-package Clippy (all targets and features, warnings denied), workspace
formatting and whitespace checks pass. The Clippy run took 21.82 seconds wall
time, 19.87 seconds user CPU and 1.67 seconds system CPU.

The earlier full gate stopped at an outdated assertion that expected a direct
zone move instead of the shared controlled-source sacrifice action. That
assertion is fixed and passes. Remaining tests were canceled after that failure;
this is not a complete release-gate pass. The run also exceeded several local
two-second test budgets while release builds ran concurrently. Recheck these
without competing builds; do not waive the budgets based on this measurement.
The Worker run reached native/Wasmtime parity before cancellation for integration.
Full Worker, performance, corpus and production smoke checks remain owed after
the backend batch lands. No production deployment has occurred from this lane.

## Admission decision

The owner approved admission of the tested two-player card, with remaining
multiplayer work in the [follow-up plan](multiplayer-continuations.md).
Remove staging, publish support and run the full release checks now. Preserve
the existing frontend release and coordinate its host/WASM with the new engine.
Do not claim the remaining choice, team or scoped-access audit is complete.
This supersedes the broader pre-admission requirements in the progress notes
below; those notes retain the implementation evidence and known limitations.

## Acceptance coverage and isolation progress

Admission registers `EffectSpec::PlaySubgame` in the single-consumer census.
Shahrazad is its first published card, but the stage describes library-sourced
subgames and typed result selection; the aftermath is ordinary IR. Compiler
tests rename the card and vary result players, fractions and rounding, then
render without Oracle source. The runtime has no card-name dispatch. This is
the reviewed shared lifecycle primitive, not a card-specific action handler.

Implement the [game-instance isolation revision](game-instance-isolation.md)
before extending the remaining Shahrazad paths. Give each game a disposable
runtime, restrict gameplay to a game/flow context and retain a typed history
summary on retirement. Keep rule-required transfers in the existing reducer.
This supersedes global-store filtering and manual field reset as the final
isolation design. The progress entries below record the earlier implementation;
they do not establish completion of this revision.

Ownership work now separates live runtimes from typed retired history. Each
runtime owns objects, relations, effects, records and derived indexes; retirement
drops those live payloads without a field-reset list. Event invalidation and undo
preserve unrelated runtimes. The evaluator, trigger conditions, effect planners,
prevention/regeneration resolution and scheduled observation use the opaque
game-scoped query adapter. Ordinary trigger observers and tap, hand/discard,
knowledge, ownership, life and mana planners use that adapter too. Stack parameters
and sacrifice/discard choices use scoped reads, as do staged spell and resource
payments. Library search, top-card ordering, ordered zone returns and controlled
hand/authority queries now use the restricted view. Their decision coordinators
check the active flow address. Projection reads use scoped objects, history,
knowledge and attachment queries; the coordinator retains viewer handles and
checkpoint decisions.

Fourteen portable foundation cases and the canonical ARN case now exercise child
setup, short-library outcomes, mulligans, child play, nesting, exile/phased-out
return, changed ownership, deferred parent triggers and removal of the suspended
parent spell. Child setup inherits ante and other enabled shared zones; it skips
an impossible ante from an empty library and records the failed opening draw.
Run these cases through normal admission as described in
[the acceptance README](../../compliance/cases/foundation/subgames/README.md).
Remaining departure, setup/return and command-access work moves to the follow-up.
The departure path keeps surviving mana and life payments open after the
ability controller concedes, using scoped last-known information. It recomputes
counter-payment ranges after source departure. Power Leak's compiler definition
includes its unpaid damage branch. See the
[resource-payment continuation evidence](#life-and-counter-payments-across-departure)
and preceding retired-resolution entry for coverage and remaining work.
The [admission and number-choice checks](#concession-admission-and-scoped-number-choices)
cover busy-request retries and the existing host revision fence.
Surviving non-payment number choices now remain open across departure; see
[number-choice continuation](#non-payment-number-choices-across-departure).
Departed stored-number choosers now have an explicit replacement procedure; see
[replacement-choice evidence](#replace-a-departed-number-chooser).
Admission now removes staging and refreshes aggregate publication before the
full workspace gate.

## Ownership and delivery

This lane owns Shahrazad (`fc04f621-338b-4d4c-bf57-5e5a00d990f0`) and the
subgame foundation. This base includes the backend lane's eight M5-B card
implementations and shared permanent-set conditions. Six cards pass admission;
Jihad and Ydwen Efreet remain partial for architecture consolidation. That lane
continues the performance audit. Do not edit its worktree or copy its
uncommitted work.
Keep this branch separate from the Dark/card-queue branch.

The complete change is Route E, systemic/publication. M5 integration retains
ownership of shared version allocations and generated publication artifacts.
The initial read-access slice added no persistent fields or tags. Coordinate
the runtime-ownership migration's event, state/hash, continuation and wire
contract at the shared baseline. Check the other lane's allocations before
changing the existing unpublished version reservations.

Rebase at a completed foundation boundary. Keep the public integration hooks
small and domain-named. New modules, tests, and this tracker can advance while
the other lane edits token compilation. Shared query, reducer, compiler, and
codec registration changes need review at integration; a separate worktree
does not eliminate semantic overlap.

### Validation cadence

Complete the remaining Shahrazad work before the next full workspace gate.
For intermediate changes, reproduce the defect and run affected engine,
compiler, codec or compliance tests plus their semantic neighbors. Build the
affected packages; avoid rebuilding and rerunning the whole workspace for
each foundation increment. Record coverage and known gate failures in this
tracker. Keep the final acceptance matrix and production/reference checks
required before admission. The project owner requested this batching after
the absent-player increment because repeated full gates dominated cycle time.

## Rules contract

Use pinned CR 729.1–729.6 and 103, effective 2026-08-07. Wizards' current
[rules download](https://media.wizards.com/2026/downloads/MagicCompRules%2020260819.txt)
names the same effective date. Keep the repository's pinned source unchanged.

- Suspend the creating game's resolution, create fresh child zones, transfer
  its libraries, shuffle, choose a starting player through recorded RNG, and
  run ordinary setup/mulligans. A short library loses through normal first-
  upkeep state-based actions, not an invented setup result.
- Isolate player state, counters, effects, knowledge, decisions, and terminal
  results by game instance. Keep physical components and ownership match-owned.
  A child concession must not end the enclosing match.
- Treat parent objects as outside the child game. Ring of Ma'ruf must use a
  scoped outside-game candidate source. Parent departure triggers wait until
  the parent resumes; they do not disappear.
- Return eligible traditional cards from child zones, including exile and
  phased-out permanents, to their current owners' parent libraries and shuffle.
  Format policy handles command-zone and supplementary-deck exceptions.
- Resume the creating spell's continuation even if its physical card has left
  the stack. Apply nonwinner life loss, including a drawn subgame, before
  stacking deferred parent triggers. Support nesting through the same path.

No card-name runtime branch, second engine, serialized blob of a parent
engine, rewritten root identity, or automatic fallback to root queries.

## Integration seams

The current implementation has the following migration seams and open work:

- `game/query_state_access.rs` and `game/query.rs` now use explicit selected
  game/flow access for turn, combat, resolution, and projection. Keep immutable
  root identity separate from the execution context when integrating new code.
- `MagicEngine` and `MagicEngineRecord` each hold a single `in_flight` action
  and `boundary_work`. Suspended parent programs belong to runtime execution
  state. The active decision and speculative boundary frame now carry validated
  game/flow addresses in their checkpoints. Keep command identity, the shared
  speculative transaction and publication at match scope. Finish the interruption
  and handoff acceptance checks without adding a second transaction executor.
- `game/state_based.rs` completes the selected child instance for terminal
  results and reserves `MatchStatus` for the root. The return producer resumes
  the parent after that child-local boundary. `Concede` now uses this path at
  ready command boundaries and interrupts choices when the departure ends the
  selected game. Nonterminal departure now removes owned objects, ends control
  effects, exiles remaining controlled objects and passes priority through the
  shared event boundary. A departed active player's turn now continues through
  survivor priority, phase boundaries and cleanup. Future departed turns do
  not begin; their next-turn/next-step durations expire at the would-begin
  position. Absent active-player operands now skip dependent instructions.
  Opening-hand departure now advances rounds and rebuilds bottom-card choices.
  A departing caster can abandon an uncommitted cast or activation. Trigger
  ordering and initial target selection rebuild after nonterminal departure;
  preserve earlier committed orders and remove triggers with no legal targets.
  A departing payer can conclude a surviving ability's open mana, amount or
  life-payment choice, preserving any committed preparation effects.
  Other pending-choice reassignment and interruption of running work still
  need completion before publication.
- `game/outside_game_replacement.rs` uses the selected game's outside pools
  and owned physical cards in enclosing games. `outside_game_entry.rs` uses
  ordinary departure/movement events for live cards and creates objects for
  unbound pool cards. Complete the component, entry-characteristic and phasing
  audits before admitting the subgame capability.
- Runtime-owned effect payloads and indexes now use scoped queries and affected-
  game invalidation/rollback. Effect planners and paid-effect lookups use the
  restricted adapter. Finish the remaining engine-based resolution/observation
  audit. Retain candidate-isolation regressions for parent life-loss restrictions
  and combat predicates.

## Slices and acceptance

Follow the [revised implementation sequence](game-instance-isolation.md#implementation-sequence):

1. Own live game runtimes and retired history; integrate setup, storage,
   allocation, reducer rollback, hashes and codecs.
2. Restrict gameplay access to one game/flow, including effect indexes, live
   extension records and game-dependent caches.
3. Replace manual retirement with runtime disposal through the typed lifecycle
   coordinator. Preserve ordinary zone transfers and the parent continuation.
4. Finish setup/return policies, interruption and the Shahrazad consumer. Keep
   the typed subgame syntax, capability checks and Oracle roundtrip. Complete
   `compliance/cases/foundation/subgames/` and the canonical ARN case, reconcile
   shared hooks/versions, then regenerate aggregates and run the full delivery
   gates once. Keep the support shard pending until the complete behavior passes.

The foundation matrix must include both players' wins, a draw, nested games,
short libraries, parent spell removal, Ring of Ma'ruf transfers, ownership
changes, exile/phased-out return, parent counters/effects restored, child
counters/effects discarded, stale answers, and hidden-information isolation.
Checkpoint during child setup, child priority/choice, and parent resumption.
Compare event replay and command replay with uninterrupted execution.

Measure O2/C4 replay, affected query/effect isolation, allocation/retained state,
and R10K-S/L hit/miss/restore boundaries. Use typed work limits that suspend
excessive work rather than inventing a subgame result. Record build time and
test execution separately; do not infer throughput from a small unit fixture.

### Starting-player policy

CR 103.1 chooses the player who decides who takes the first turn. CR 729.2
instead chooses the subgame's first player through randomness, then applies
the other setup rules. Do not insert a play/draw decision into Shahrazad's
subgame. Record the selected player through engine RNG and preserve it through
restore. Keep player/account identity independent of turn order.

The meta challenge service now owns root-game flip and play/draw selection.
Move that flow to shared engine setup with a typed starting-player policy in
a follow-on; Shahrazad does not require the lobby migration. Root games may
accept an authenticated, preselected starting player during that transition.

### Observable compliance evidence

Keep `.check` expectations to simple observable facts. Do not add Shahrazad-
specific result fields or expose parent continuation, retirement, allocation,
or scheduler internals in the portable observation grammar. Prefer existing
life, turn, zone, ownership, stack and action-result facts. Add a shared fact
only if it describes a general player-visible concept that the case needs.
Do not add a parent/child snapshot tree to make this card easier to test.

Use separate cases that end at meaningful points: child opening, first upkeep,
ordinary child play, and resumed parent play. Drive production commands and
choices. A setup helper may arrange starting state; it must not select a child
winner or resume the parent in place of game actions. Keep the canonical ARN
case focused on the compiled card and its aftermath. Foundation cases own
mulligans, both winners, a draw, nesting, source departure and zone return.

Make ordering affect the outcome when possible. For deferred triggers, start
at 21 parent life, lose the subgame, then resolve a parent departure trigger
that gains 2 life. The expected final total is 12; resolving the trigger before
the half-life loss would produce 11. A case ending during child play can prove
that parent effects do not apply through legal actions and their results.
Use library membership and counts unless the case tests random ordering.

Keep hidden-information projection checks, internal resource retirement,
rollback and exhaustive codec validation in engine tests. Suite policy owns
final checkpoint/replay. Foundation persistence cases own restores inside a
mulligan choice, child action and nested suspension, with distinct persistence
tags. Retain the full matrix above across these layers without duplicating it
in the canonical card case.

## Progress

### Combat foundation integration

Rebased this lane onto `1ccedefff`. Kept the upstream combat and rule-query
helpers, with selected-game and selected-flow access in their effect producers.
The child-game Ydwen regression checks removal from combat, the remaining
blocking restriction, restore, event replay, and an unchanged parent instance.
Its focused run passes.

Moved the existing subgame hash arms into `hash_program_special.rs` to keep the
combined compiler under the 1,500-line limit. Regenerated five cardpacks and the
445-card support catalog. The frozen command traces match the base in 24 cases;
23 event chains match. Dragon Whelp retains the documented kept-hand change.
State hashes include this lane's typed setup fields. The inventory retains the
earlier RNG test rename and the two combat-checkpoint tests in their extracted
module. The combined validation results follow with the concession slice.

- Representation review complete. `FlowAddress`, `SuspendedParent`, and
  `FlowStatus::SuspendedBySubgame` exist. Region/flow IDs are instance-local;
  `query_state_access.rs` still reads root state and chooses its first flow.
- Slice 1 implemented: `MagicState::flow_context` borrows an explicit game and
  flow; current root region readers use that implementation. Six structural
  tests cover local IDs, suspended/waiting flows, missing/stale handles, region
  membership, and cross-instance object rejection. No card promotion or
  serialization change.
- Before rebase: 328 MTG library tests passed (3.49 s test execution; first
  cold package build 2m43s with two Cargo jobs). Package all-feature Clippy and
  structure checks passed. The accepted canonical inventory adds six tests,
  removes none, and totals 1,272. Cold workspace inventory preparation took
  10m54s; this is compilation, not test execution.
- The first fast-gate attempt stopped on the base's 19 unpublished M5 set
  cases. The exact pending-case retry passed tracker/artifact checks and was
  interrupted during workspace Clippy to move validation to the newly pushed
  token foundation. Neither attempt is a passing full gate.
- Rebased onto `58585bdeb`. The code applied cleanly; only the generated test
  count/hash conflicted. Regeneration preserved both lanes' test names and
  accepted 1,283 tests. On the rebased head, all 351 all-feature MTG library
  tests passed in 2.63 s (57.49 s package preparation), and package all-feature
  Clippy passed. Full integration validation is still pending. No main or
  upstream backend branch was changed.
- Slice 2: gameplay reads/writes now use the selected game and flow. The
  scheduler stores that address through checkpoint/replay, including while a
  command waits for a choice. Root identity remains unchanged. State codec 42,
  event codec 32, and state hash 30 reserve this unpublished boundary; viewer
  protocol 37 remains unchanged. The ledger requires retained older engines or
  a reviewed migration for prior snapshots.
- Instance isolation covers ordinary commands, targets, static contributions,
  basic-land counts, effect scans, replacement interception, state-based scans,
  projections, and scenario/portable observation readers. Four runtime tests
  exercise child land/mana commands, parent-card rejection, hidden-handle
  rotation, parent bonuses and replacement isolation, and checkpoint/resume
  during a child's target choice. These fixtures create structural child
  contexts; they do not prove the subgame lifecycle.
- Validation after the migration: 357 MTG and 105 MTG-wire library tests pass
  with all package features (1.85 s and 0.77 s execution; 46.98 s compilation).
  The two wire scheduler tests also pass on their own. Package all-target,
  all-feature lint checks and the structure check pass. Workspace inventory
  preparation took 8m00s in a cold isolated target and accepted 1,291 tests:
  eight new tests plus the hash-profile known-answer rename, with no behavior
  tests removed. Full integration and reference gates remain pending.
- Next: persist the parent resolution independently of the active command,
  then add child creation/setup and return through committed events. Child
  outcomes still need their own completion path instead of ending the match.
  Parent departures during a child's outside-game access require an explicit
  parent trigger context and deferred placement. Rebase at that completed
  foundation boundary, not after each independent upstream card commit.

### Lifecycle event and continuation foundation

Rebased onto the completed resolution-number foundation `fa697cdc6`. Only the
generated inventories conflicted. The merged inventory contains 1,297 tests
before lifecycle additions. New numeric-choice tests needed the selected-flow
accessor, and source-counter evaluation now rejects another game's source.

The pre-rebase workspace run stopped at the frozen state-hash baseline. All 24
regenerated command traces and event chains matched; only profile 30 state
hashes changed. After rebase, the combined-tree regeneration also preserved all
24 command traces and event chains and updated only their state hashes.

`ExecutionState::SuspendedBySubgame` records the parent continuation independently
of the active command and its revision. Creation and completion have committed
events with rollback, hash invalidation, and private codecs. The parent source
and captured object references become last-known references if their physical
cards leave during the child. Completed child state still needs return/retirement;
these types alone do not start or finish a subgame from a spell command.

Next implement the typed subgame IR consumer, normal child setup and mulligans,
and the game-local terminal/return boundary. Keep deferred parent triggers and
source-independent resumption in that path. Then add the foundation and canonical
card cases above and run the publication gates.

Validation: 364 MTG library tests passed. The wire suite found that snapshot
admission still treated a suspended parent as an unfinished command; the decoder
now admits this committed suspension and validates its links. The final canonical
workspace run passed 1,299 tests, ignored five, and failed none (58.41 s wall,
83.47 s user CPU, 17.38 s system CPU, two jobs). Preparation took 4m57s. The
inventory adds seven tests and removes none, for 1,304 selections. Package
all-feature/all-target lint checks and the repository structure check passed.
The first workspace attempt lacked `web/dist/index.html`; building the local
host bundle supplied that gateway-test prerequisite without frontend edits.

The source-transfer test moves a parent library card into the child's hand and
checks last-known rebinding. The terminal-boundary slice below also covers a
physical spell's stack bookmark. Ring of Ma'ruf selection and the lifecycle
producer remain due. Child setup, return and retirement, Oracle/IR/rendering,
foundation compliance, and publication/reference validation remain incomplete.

### Terminal boundary and setup findings

Child state-based results now emit `GameInstanceStatusChanged` and leave the
parent and match running. The boundary closes child priority even for a plain
pass command, and skips child trigger placement after completion. The event
builder assigns the completion sequence after staging preceding mutations.
Parent spell departures clear `stack.resolving` while retaining the program,
continuation, and last-known source.

The new tests cover life loss, empty-library loss, simultaneous losses, and a
committed conceded-participation event. Another test casts a spell through the
normal command path, seeds its subgame suspension, then transfers the physical
spell through the zone reducer and checks replay. This does not yet prove
Shahrazad or Ring of Ma'ruf end to end.

Inspection of `setup.rs`, `turn.rs`, and the command enum found no mulligan
command or shared mulligan procedure. `KeepOpeningHand` alone cannot satisfy
CR 103.5 and 729.3. Add a common setup procedure for root and child games:
collect declarations in turn order, perform the declared mulligans together,
offer private ordered bottom-card choices, and repeat for players who have not
kept. Preserve the initial short-library loss through mulligans and check it
at first upkeep. Include checkpoint/replay within a mulligan round, and account
for the new public action in wire and client compatibility at integration.

The first-upkeep regression exposed an earlier check: `commit` ran state-based
actions after the first player kept. A shared opening-hand guard now defers
state-based actions and trigger placement until setup finishes. The paired
fixture verifies that a running child gets its upkeep trigger, while a child
that loses at first upkeep does not. Mulligans and concession during setup
still need their own command and continuation paths.

Validation: all four new regressions pass. The canonical workspace run passed
1,303 tests, ignored five, and failed none with two jobs (78.79 s wall, 105.36 s
user CPU, 19.79 s system CPU). Compilation took 4m16s. The accepted inventory
adds four tests and removes none, for 1,308 selections. Package all-feature,
all-target lint checks pass. The frozen command, event-chain, and state-hash
characterizations pass without regeneration. No support shard or published
cardpack changed.

### Next resolution contract

Use an ability-owned `resolution_subgame` declaration, alongside the existing
resolution-stage declarations. It specifies the child deck source and which
result players receive the follow-up. The ability's resolution program contains
the follow-up in ordinary IR; the subgame lifecycle must not implement half-life
arithmetic in Rust.

Suspend before that program executes. Store its ID plus source, controller, and
choices in the existing parent continuation. On return, select the nonwinning
players from typed child outcomes and pass that set into the program. A draw
selects both players. Compute the life losses from restored parent life totals
and commit their proposals together before deferred parent triggers. The first
consumer needs state queries, checked arithmetic and life-change proposals;
reject unsupported combinations with other resolution stages at compilation.
Do not serialize an interpreter frame or player set that can be derived from
the completed child's typed results.

### Typed subgame declaration and aftermath

The compiler now produces an ability-owned deck-source/result-player declaration
and a resolution program with one `PlayerSet` parameter. The program queries
those players' life totals, clamps negative totals to zero, divides with explicit
rounding, negates the loss, and proposes life changes. Personal Incarnation uses
the same arithmetic builder without changing its operation sequence.

The compiler and renderer share subgame phrases. Rendering consumes the complete
fraction dataflow, including the queried player, clamp, divisor and sign. The
owner-half-life renderer now checks those links too. Neither path looks up the
card's name or imported Oracle text.

Reserve capability tag 21 for the declaration in the unpublished M5-B ruleset
boundary. The catalog stores its optional operands after the number-choice
declaration. Catalog hashes therefore change even for abilities without a
subgame. Regenerate earlier draft artifacts at this checkpoint and again after
integration; keep catalog 187, manifest 161, and ruleset 150 coordinated with M5.
Source-effect tags 190 and 191 cover the suspension and fraction respectively.

Default compilation and runtime admission still reject subgame packs. Remove
those temporary guards only with the executable lifecycle; the compiler fixture
does not promote Shahrazad. Child setup/mulligans, return, deferred triggers,
outside-game access and the full compliance matrix remain due.

Six focused tests pass: staged artifact round-trip and identity independence,
changed result/fraction/rounding, incomplete or mixed-stage rejection, shared
owner-life arithmetic, runtime admission, and selected-instance evaluation. The
last test covers empty and multiple-player sets, odd/even/zero/negative life,
both i64 extremes, and independent parent/child totals.

The canonical Rust run passes 1,309 tests, ignores five, and fails none. Test
execution took 33.85 s wall, 49.54 s user CPU and 10.21 s system CPU with two
jobs; final preparation took 2m07s. The inventory adds six tests and removes
none. Earlier attempts stopped on embedded stale artifacts and then the frozen
state-hash baseline. Regeneration changes only the 24 state hashes; command
traces and event chains match. The five draft cardpacks and browser support hash
now agree, with the same 445 supported identities.

The parser uses the existing clause cursor. Architecture checks pass with zero
debt growth after refreshing the census fingerprint. Package all-feature,
all-target lint and formatting checks pass. Full production/reference
and publication validation remain due with integration. Final logs use
`target/verify/subgame-compiler-ready.log`; the focused and characterization logs
use that directory's `subgame-compiler-` prefix.

### Resource-payment and creator-selection integration

Rebased the seven subgame commits onto `e183a4a78`, including the shared counter
payment foundation `b3c151c44`. Retired the old life-payment helper in favor of
the upstream resource-payment module, and kept both lanes' compiler and renderer
registrations. Regenerated the five draft cardpacks from the merged source;
the browser support list still contains 445 identities.

The imported life-payment event named the root game. It now names the selected
game, and resource-payment queries reject parent stack objects and counters.
Creator-provenance queries also reject parent live and last-known references.
Two regressions cover those reference boundaries and a child life payment with
different parent life totals, checkpoint restoration, and event replay.

All 378 MTG library tests pass. Characterization regeneration preserves the 24
command traces and event chains and changes only state hashes. The regenerated
inventory contains 1,328 tests, adding the two regressions without removing any
merged test names. Architecture checks pass with zero debt growth.

The final canonical workspace run passes 1,323 tests, ignores five, and fails
none (113.30 s wall, 163.84 s user CPU, 31.43 s system CPU, two jobs). Package
all-feature/all-target lint checks also pass. The checks ran concurrently, so
these timings are not an idle-machine performance comparison. Canonical
inventory preparation took 3m27s; the final binary-manifest refresh took 1.48 s.
Formatting passes. Logs use `target/verify/subgame-rebase-`.

Next implement shared opening-hand setup and mulligans, then connect child
creation and return to the typed resolution declaration. Keep runtime admission
closed until that lifecycle works. The full compliance matrix, deferred parent
triggers, outside-game access, and production/reference publication gates above
remain required.

### Child creation and shared opening hands

Root shuffled setup and child creation now share a reducer-backed event planner.
The planner advances the event cursor between shuffles, ante, and the opening
deal. This fixes setup LKI observations and successor provenance that named an
earlier shuffle event. The existing 24 command/event/state characterizations
still pass without regeneration; a new shuffled-setup regression covers the
changed provenance contract.

Spell resolution now dispatches the typed subgame declaration to child creation.
The producer records a random starting player, suspends the parent program,
creates fresh child state, transfers libraries through zone events, and deals
the available cards. Tests cover two-, three-, and four-player free-for-all
setup, parent resources and hidden hands, checkpoint/replay, rejected sources,
and a nested start. These tests call the stage producer after an ordinary spell
cast. Runtime cardpack admission remains closed, so they do not yet demonstrate
a complete Shahrazad command sequence.

The suspended execution retains the typed result-player selector alongside the
program and source. Checkpoint field 6 requires nonwinners/winners/participants;
unknown or missing selectors fail closed. The state hash includes that choice.
The RNG outcome reducer now accepts a nonempty domain, allowing multiplayer
starting-player selection; coin-flip producers still request domain two.
Record both changes within the unpublished 42/32/30 boundary at M5 integration.

Next add the shared mulligan state and command/choice path. Keep one typed owner
for opening-hand status, counts and declarations; replace the current kept-hand
designation instead of adding unrelated numeric designation slots. Collect
declarations in starting-player order, redraw declared mulligans together, then
collect private bottom-card orders before the next round. Preserve failed
initial draws until first upkeep. The starting-resource policy must also cover
team and variant games; the current child producer rejects teams.

Parent-trigger deferral remains required. `complete_boundary_transaction` skips
trigger materialization during opening setup and discards its observed-trigger
tail. Parent departures need a game-scoped durable queue before admission can
open. Inspect M5's pending transaction-query/trigger-planning work at the next
completed rebase boundary and reuse its query helper. Child return/retirement,
concession, Ring of Ma'ruf access, compliance, and the performance/publication
matrix above remain due.

Validation: the canonical workspace run passed 1,330 tests, ignored five, and
failed none with two jobs (46.57 s wall, 68.45 s user CPU, 12.48 s system CPU).
The inventory adds seven regressions and renames the binary-RNG rejection test,
for 1,335 selections. Canonical compilation took 1m57s. Package all-feature,
all-target lint checks and the structure check pass; formatting also passes.
The tests and lint checks ran concurrently, so these timings are not an
idle-host comparison. Logs use `target/verify/subgame-start-`.

### Shared mulligan declarations and private bottoming

Root and child games now store opening-hand size, free mulligans, mulligans
taken and setup status on the player. `OpeningHandChanged` replaces the kept-
hand designation. Its reducer checks permitted transitions and immutable setup
parameters; replay hashes and private checkpoints include those facts.

Players declare in starting-player order. The controller waits for the round's
declarations before returning the selected hands together, shuffling, and
dealing new hands together. Players then choose their private bottom-card
orders through the existing object-group decision path. Kept players sit out
later rounds. Multiplayer players receive a free first mulligan. Short child
draws retain their loss condition through a mulligan until first upkeep.

The reconnect tests exposed a retry lookup that assumed a choice began at its
original command's revision. Post-boundary choices begin at a later committed
revision. Retry lookup now accepts a recorded answer at a committed revision
of that same command, including after the choice passes to another player.

The other lane committed object-cost payment in `a7b07613c` during this slice.
Rebase onto that completed foundation before the next lifecycle slice. Preserve
its object-group tag 4 and use tag 5 for opening-hand bottoming. Merge the two
schema 38 migration entries; do not allocate competing version increments.
This lane adds public command tag 12, action tag 13, private command tag 27,
in-flight subject tag 40, and event tag 42. State/hash versions remain the
unpublished 42/30 boundary. Review the typed player-hash changes when refreshing
the frozen characterizations.

Remaining setup work includes shared-team declaration order and a starting-
resource policy for variant hand sizes, Brawl's free mulligan and child starting
life. The typed per-player fields provide storage, but constructors do not yet
accept the full variant policy. Add the portable setup input and foundation
compliance cases along with that policy. Concession, child return/retirement,
deferred parent triggers, Ring of Ma'ruf access and the full lifecycle evidence
above remain required before admitting Shahrazad.

At rebase, reuse `transaction_query.rs` for post-payment production queries.
Audit the new `triggers_plan.rs` root-flow reads and migrate gameplay reads to
the selected flow; moving code into that new file can bypass the earlier
selected-instance edits. Its observed-trigger planning still needs the durable,
game-scoped parent queue described above.

Validation: the canonical workspace run passed 1,340 tests, ignored five and
failed none with two jobs (84.95 s wall, 110.75 s user CPU, 17.96 s system CPU).
Compilation took 1m57s; the inventory adds ten tests and removes none, for 1,345
selections. Workspace all-target/all-feature Clippy, the structure check and
the architecture check pass with zero debt growth. These runs shared the host
with other builds; use their CPU timings rather than an idle-host comparison.
Logs use `target/verify/mulligan-`.

The 24 frozen command traces remain unchanged. All state hashes change with the
new opening-hand fields. Dragon Whelp's event chain also changes: activation
tracking copies the player's designation list into before/after events, and
that list no longer contains the kept-hand marker. The other 23 event chains
remain unchanged. The client transcript generator changes only its two schema
37 snapshot tags to 38. No cardpack or supported-card list changed in this slice.

### Object-cost and trigger-identity integration

Rebased onto `38c94281d`, including object-cost choices, the focused compliance
corpus loader, and the match-owned trigger identity cursor. Kept the other
worker's uncommitted query-context and controller-trigger work out of this
checkpoint. Both lanes still share catalog 187, manifest 161, IR 89, ruleset
150, state/event/hash 42/32/30 and public schema 38. Merged the duplicate public
migration entries and retained object-cost tag 4 beside opening-hand tag 5.

The new `triggers_plan.rs` needed active-game reads for payment previews, turn
planning and turn events. Object-cost queries also needed to reject a stack
ability outside the selected game. The child-payment regression covers that
query boundary, payment and reward, unchanged parent state, checkpoint restore,
duplicate answers, and committed-event replay. It passes. Moved the two combat
command codec tests into a dedicated module after the merged checkpoint test
file exceeded the file-size limit; their bodies are unchanged.

The first combined MTG run passed 399 tests and failed its old frozen hash
vector. The merged profile 30 includes both opening-hand fields and the trigger
cursor; refreshed its expected vector. The final canonical workspace run passes
1,360 tests, ignores five and fails none with two jobs (33.09 s wall, 49.04 s user
CPU, 8.96 s system CPU). Canonical preparation took 1m47s, followed by a 13.18 s
refresh for the test-module move. The 1,365 selections preserve both lanes'
tests and add the child-payment regression. Workspace all-target/all-feature
Clippy, structure, formatting and architecture checks pass with zero debt growth.
These timings include shared-host load. Logs use `target/verify/rebase-`.

Against `38c94281d`, the frozen characterizations retain all 24 command traces
and 23 event chains. Dragon Whelp's activation-tracking event excludes the
retired kept-hand designation, as in the mulligan slice. All 24 state hashes
include the combined fields. The supported-card artifact check passes without
regeneration; the supported set remains at 445 identities. No main branch,
other worktree, browser or deployment changed.

Next finish the child return and parent resumption path. Preserve the suspended
program while returning physical cards through zone events, derive its player
set from child outcomes, and discard child resources after the return. Keep
deferred parent triggers queued until the aftermath completes. The shared-team
and variant setup policy, public concession, outside-game access, foundation
compliance and publication/performance checks above remain required. Review the
other lane's query-context work at its next completed boundary; do not make a
second staged-state evaluator or rebase on its unfinished files.

### Child retirement and parent return

Integrated the completed trigger-program persistence boundary `dc03e8a805`
without copying the other lane's unfinished trigger-placement changes. The
shared unpublished state/event/hash boundary remains 42/32/30. Retirement
adds game-status tag 3 and clears child resources while retaining topology
needed to validate historical last-known information. Reducer rollback restores
the whole retired instance; ordinary completion still journals only its status.

The return producer moves physical cards through ordinary zone events to their
current owners' parent libraries, retires nonphysical objects and child effects,
shuffles, and evaluates the parent's verified aftermath program. It works when
the creating spell remains on the stack or survives only as a last-known
reference. Nested returns use an iterative command continuation. A yielded
return retains the original command identity across its committed boundaries;
restore and retry do not repeat life loss.

Eight new tests cover both short-library losses, a draw, ordinary spell-damage
defeat, nesting, physical source departure, current ownership, exile/graveyard/
phased-out returns, child counter disposal, parent counter retention, yielded
return, reducer rollback and retirement wire validation. Existing lifecycle wire
tests also cover retirement. No portable expectation fields were added; the
observable-compliance policy above is the constraint for the remaining cases.

The canonical workspace run passes 1,372 tests, ignores five and fails none
(35.66 s wall, 52.46 s user CPU, 9.53 s system CPU; two jobs). Its final compile
refresh took 13.97 s wall after the earlier full preparation. All 24 command
characterizations remain unchanged. Against `dc03e8a805`, 23 event chains remain
unchanged; Dragon Whelp still reflects removal of the old kept-hand designation.
All 24 state hashes include the combined opening-hand fields. Supported-card
artifacts remain unchanged. Workspace all-target/all-feature Clippy, structure,
formatting and the architecture check pass with zero debt growth. Logs use
`target/verify/subgame-return-`.

**Admission remains closed.** Tests use a crate-local fixture that retains
production compilation, verification and rendering but bypasses only the
unpublished lifecycle's admission guard. Remove that fixture policy when the
complete runtime contract is ready.

The host-journal audit found a remaining persistence gap: one command can now
commit child completion and parent return as separate batches, but
`game-core/protocol.rs` exports only the terminal `MagicOutcome::Committed`
batch. Tail replay expects that batch to start at the command's original
revision. Full engine checkpoint/event replay passes; this does **not** prove
host-tail or timeline replay. The hosted recovery path retains a checkpoint
when compaction fails, but timeline reconstruction still needs the full batch
sequence. Resolve this as a general command-result contract before admission;
do not hide it with card-specific history or expectation fields.

Deferred parent triggers, Ring of Ma'ruf live-parent access, shared-team and
variant setup, public concession, command-zone/supplementary return policy,
resource/work bounds, portable compliance and the performance/publication
gates remain required. This checkpoint does not publish Shahrazad.

### Atomic return boundary

Replaced the multi-batch return above with one resumable rules transaction.
Child completion now checkpoints `BoundaryStage::SubgameReturn` before commit.
The next slice stages return events and the parent aftermath onto that same
event chain, then runs state-based actions. A nested return repeats this work
stage. The engine publishes one revision and one committed batch after the
whole command finishes; during yields, it retains the preceding committed
state and batches. The host can keep its existing journal envelope.

Boundary-stage tag 5 joins the shared unpublished state/event/hash boundary
42/32/30. Work slices may finish before exhausting their budget at a return;
checkpoint validation bounds cumulative iterations by budget times slices.
The host response now uses the checkpoint codec's stage encoder. The Worker
decoder accepts tag 5, with a regression in `check-game-service-wire.mjs` wired
into the game-worker gate. It rejects unknown stages and malformed work fences
and emits no viewer deliveries or committed batch for unfinished work.

The atomicity regression varies work budgets 1, 2 and 1,000 in checked and
production modes. It restores each yield, compares events and results with
uninterrupted execution, and replays the single returned batch from the
pre-command state. The low-budget parent-loss case also asserts unchanged
published state throughout child completion and parent resumption. Existing
nested, ownership and source-departure cases pass with this boundary.

This closes the engine's omitted-prefix defect without adding a multi-batch
host protocol. Actual Shahrazad host-tail, timeline and browser tests remain
part of admission, after the remaining lifecycle work enables the cardpack.
Do not count the synthetic host decoder fixture as end-to-end card evidence.

The final canonical workspace run passes 1,374 tests, ignores five and fails
none: 35.58 s wall, 52.76 s user CPU and 9.56 s system CPU with two jobs.
Preparation compiled 35 binaries in 220.91 s wall (290.13 s user, 25.66 s
system), followed by a 2.02 s final manifest refresh. The accepted inventory
adds two tests and removes none. Workspace all-target/all-feature Clippy,
structure, architecture, supported-card artifacts, Worker import boundaries
and the host decoder regression pass. Frozen card characterizations need no
changes. Logs use `target/verify/subgame-atomic-`.

The other lane has committed controller-trigger ordering in `b9298b1b7`.
Integrate that completed boundary after this checkpoint and reuse its durable
queue and placement machinery for deferred parent triggers. Keep its worktree
and uncommitted files untouched.

### Trigger-order and frontend projection integration

Rebased the isolated lane onto `12479969e`, which includes Tetravus's ordering
evidence and `b9298b1b7`. Integrated `b36c14630` from the stack-ability worktree.
Kept the main worker's uncommitted combat changes outside this branch.

The shared trigger queue, APNAP placement pass and ordering decisions now use
the selected game and flow. Child completion and opening-hand setup retain
their priority restrictions. Opening-hand retries use the shared per-answer
metadata records. Restored the combined migration notes for trigger placement,
subgame return and mulligans without allocating another version boundary.

Stack abilities expose optional kind, visible source handle and source card
definition through host API 1.6. Public last-known sources retain their identity;
private and face-down sources keep their existing visibility restrictions.
Trigger-order prompts and stack faces share the characteristic text renderer.
The new integration test plays Tetravus in a child context, answers its ordering
choice after restoration, retries the answer, checks both ability projections
and replays the committed events. It also checks that the parent stays unchanged.
This context fixture does not replace Shahrazad's admission cases.

The final canonical run passes 1,391 tests, ignores five and fails none:
47.77 s wall, 71.55 s user CPU and 11.82 s system CPU with two jobs on the shared
host. The inventory retains the previous lane's tests and adds 17 across the
two integrations and their regression. Workspace all-target/all-feature Clippy,
structure, architecture and supported-card artifact checks pass. The 24 frozen
command traces and 23 event chains match the new base. Dragon Whelp retains the
documented kept-hand designation change; all state hashes include the typed
opening-hand fields.

Rebuilt the client WASM for the combined source and checked its provenance and
ABI. All 358 web tests, typechecking and the production build pass. An isolated
Chrome harness passes 23 interaction checks and completes a two-player game;
it closes its browser and temporary contexts afterward. The Worker import and
work-stage codec checks also pass. Logs use `target/verify/subgame-ability-`.

No deployment, main-branch update or frontend activation occurred. The Worker
schema reconciliation in the stack presentation rollout note remains required.
Next implement parent trigger observation and deferral using this shared queue,
then continue the lifecycle and admission work listed above. Keep portable
expectations limited to the observable compliance policy; no new fact form was
needed for this integration.

### Parent trigger observation and deferral

Trigger observations carry their originating game and flow through the command
boundary and private checkpoint. Queue insertion groups them by that address
and allocates match-wide identities without collisions. Child setup may queue
parent triggers, but only the active game's priority boundary places them on
the stack. Return work preserves parent observations through child retirement.

Zone observation interprets each endpoint in its own game. An object entering
a child graveyard has left the parent game, not entered the parent's graveyard.
The collector visits the active game and affected ancestors; it does not scan
unrelated instances. Conditions read the observer's life, battlefield, combat
and ordered zones. Parent resumption ignores child turn events when collecting
step triggers.

Private `BoundaryObservedTrigger.address` uses field 7 within unpublished state
codec 42. Regenerate earlier draft checkpoints; do not infer a missing address.
This adds no public protocol field or portable compliance fact.

The regression fixtures exercise a parent Onulet departure during child setup,
the distinction between parent and child graveyards, and restoration before
aftermath. Parent life reaches 10 after losing the child, then 12 after Onulet's
trigger resolves. Additional checks cover observation retention across yielded
return work in checked and production modes. Both parent players control
Tetravus in the upkeep-isolation case, so either random child starting player
would expose an unscoped step observer.

The final canonical run passes 1,394 tests, ignores five and fails none:
49.80 s wall, 76.44 s user CPU and 11.36 s system CPU with two jobs.
Final preparation takes 40.69 s wall; workspace all-target/all-feature Clippy
passes in 20.26 s. The inventory adds three tests and removes none. Architecture
growth remains zero, including compliance assertion forms; frozen behavior
baselines remain unchanged. Logs use `target/verify/subgame-trigger-final-*`.

These canonical departure fixtures do not replace the required Ring of Ma'ruf
selection and transfer tests or the portable compliance cases.
Continue that consumer with cross-game entry-characteristic filters and parent
phasing consequences in its observation audit. Rebase the isolated lane onto
the completed combat-history foundation `d364cd83f` first; leave the other tree
untouched. This slice does not rebuild WASM or publish an engine. The remaining
admission and rollout gates above still apply.

### Ring of Ma'ruf cross-game entry

I rebased this lane onto `d364cd83f` and reconciled its combat-history readers,
trigger observation address and migration notes. The ability-projection
integration remains present. I did not change the other worktree.

Ring's component choice now includes the active game's outside pool, enclosing
outside pools and physical cards the player owns in enclosing games. The query
follows ancestry and current component ownership; it excludes the active game's
live cards and unrelated instances. The entry producer moves a live card through
`ZoneChanged`, preserving its physical identity and parent departure observation.
For an unbound card, `ObjectCreated` consumes its actual enclosing pool entry.
The shared creation journal now restores pool membership and component links on
rollback. Incremental hashing invalidates the component section for these events.

Three engine regressions pass. They activate Ring, replace a draw and select a
card through production commands. One retrieves Animate Dead from the parent,
restores and retries the pending choice, then loses the child through an ordinary
empty-library draw. Parent life falls from 21 to 10 before the deferred sacrifice
of Onulet and its life gain bring it to 12. Another retrieves a parent sideboard
card and checks its return to the parent library. Both compare committed-event
replay. The third checks rollback and incremental/full hash parity for creation
from the enclosing pool. The setup fixture arranges child permanents; the commands
perform the selection, transfer, child loss and aftermath.

The canonical inventory retains both lanes' tests and adds three: 1,402 pass,
five are ignored and none fail. Execution takes 80.98 s wall, 118.06 s user CPU
and 19.62 s system CPU with two jobs on the shared host. Workspace all-target,
all-feature Clippy passes in 128.72 s wall. The last explicit preparation takes
48.91 s; accepting the final test inventory recompiles the test edit in 58.06 s,
including a Cargo lock wait. Architecture checks pass with no added compliance
fact forms. The regenerated 24 command traces and 23 event chains match the new
base; Dragon Whelp retains the documented opening-hand event change. Logs use
`target/verify/subgame-outside-*`.

Remaining entry work: cross-game entry-characteristic filters, parent phasing
consequences, nested ancestry/ownership and binary-checkpoint cases. The entry
producer rejects a selected component of a multi-component object until its
component movement semantics are implemented; it must not move extra cards or
omit legal candidates. Keep admission closed through that audit and the full
foundation, format, resource and publication gates above. This change adds no
schema tags, rebuilds no WASM and deploys no engine.

### Cross-game characteristics and phasing

Zone-trigger collectors now use parent last-known characteristics for departures
and derive destination characteristics for entries. This preserves a departing
copy's types and colors without carrying its parent effects into the child.
Collectors ignore phased-out parent objects as zone observations and ability
sources. Source-departure phasing markers and tap observers use the event's game
and flow, even while the scheduler selects a child.

The Ring regression retrieves a parent Oubliette through its component choice,
restores that choice, and checks that the parent creature phases in tapped.
The characteristic regression checks four combinations of parent phasing and
child Living Lands, distinguishing a red parent copy from the entering Forest.
An expanded tap test checks the parent address and controller during child play.
These tests use existing state and event fields; no portable fact was added.

The canonical run passes 1,404 tests, ignores five and fails none. Execution
takes 39.34 s wall, 58.50 s user CPU and 10.42 s system CPU with two jobs.
The final test-edit compilation takes 28.75 s wall; the inventory adds two tests
and removes none. Workspace all-target/all-feature Clippy passes in 27.91 s
wall. Architecture checks pass with zero debt growth, and the frozen behavior
baselines pass without regeneration. Logs use `target/verify/subgame-observation-`.

Nested ancestry, current ownership, binary-checkpoint entry, default-face and
multi-component movement audits remain due. Keep admission closed through those
checks and the remaining lifecycle, compliance and publication requirements.

### Nested outside-card checkpoints and default faces

The binary-checkpoint regression arranges three game levels, then activates Ring
and a draw ability through production commands. It retrieves a card from the
immediate parent, a card from the root, and an unbound root outside-pool card in
separate runs. The choices use current ownership: a former opponent's card is
available, while a card the player no longer owns is absent. The opponent cannot
see the pending choice. Restore before and after the answer preserves the engine
record, retry does not repeat entry, and committed-event replay matches.
This structural topology fixture covers the codec and outside-card consumer;
the full Shahrazad lifecycle still needs binary host evidence after admission.

The face audit found that shared zone movement cleared face-down status but
retained transformed/flipped faces in hands and libraries. Zone-card entry now
uses the definition's default face and normal orientation. The regression uses
two faces with different power and checks hand, library, graveyard and exile
destinations. Departure LKI retains the old face. This follows CR 400.7 and
710.2/710.4; keep the event change within the unpublished codec 32 boundary.

Final validation passes 1,406 Rust tests, ignores five and fails none. The
inventory adds two tests and removes none. Execution takes 60.12 s wall,
90.24 s user CPU and 14.68 s system CPU with two jobs on the shared host.
Final compilation takes 71.28 s wall, and workspace all-target/all-feature
Clippy takes 41.31 s. Architecture checks pass with zero debt growth; frozen
behavior baselines need no regeneration. Logs use `target/verify/subgame-ancestry-`.

Next rebase onto the completed combat-effects foundation `1ccedefff`, then add
the public concession path and finish the shared setup/format contract. Keep
multi-component movement and command-zone/supplementary policies in the remaining
audit, along with the portable foundation matrix and publication gates. Neither
this checkpoint nor the structural codec fixture admits or publishes Shahrazad.

### Game-local concession command

Added public `Concede` command tag 13 and private stored-command tag 29 within
the unpublished M5-B versions. The command records conceded participation in
the selected game without requiring priority. The host checks the player's
bound account, so a controller cannot concede for another player. The controlled
player retains permission to concede their own game.

Terminal evaluation now distinguishes the setup window from outstanding hand
decisions. A player can keep a short opening hand and win when the opponent
concedes before first upkeep; the failed opening draw does not turn that win into
a draw. Concession leaves the normal life and draw-loss checks for first upkeep.
The terminal-rule unit fixtures now state that setup has ended.

The Shahrazad regression uses ordinary cast, pass, keep and concede commands,
with each player conceding before either hand is kept, after one keep, and at
child priority. It compares restored execution, idempotent retries, parent life
totals and library return, then replays committed events. Binary root-game tests
cover public decoding, checkpoints before and after concession, and retries.
The host regression rejects the controlling account and accepts the bound one.

Final native validation passes 1,418 tests, ignores five and fails none, from
1,423 selections. The inventory adds six concession selections and retains the
combat integration's 1,417. On the shared host, final compilation takes 102.27 s
wall; test execution takes 111.26 s wall, 146.78 s user CPU and 22.20 s system CPU
with two jobs. Workspace all-target/all-feature Clippy takes 78.89 s. The
architecture and supported-card artifact checks pass. Logs use
`target/verify/subgame-concession-setup-`. The earlier stale-baseline and setup-
fixture failures remain in separate logs; they are not passing runs.

At this checkpoint, concession still rejected pending choices and work. The
next slice below handles ended-game choices. Nonterminal player departure,
team behavior, portable input and compliance cases remain required before the
capability or a normal frontend offer ships. The format/resource,
component-return and publication checks above still apply.

### Terminal concession during a choice

Concession now uses the shared terminal evaluator before state-based losses.
The last surviving side wins even if its life or failed-draw state would cause
a loss at the next state-based check (CR 104.2a and 104.3a). A concession that
ends the selected game interrupts its open choice. The command journal retains
acknowledgments for committed actions, including a mulligan, and records
Cancelled for an interrupted uncommitted spell. Obsolete answers cannot reopen
the child or affect the resumed parent. Ended games open no post-boundary choices.

The return checkpoint test exposed a valid zero-iteration boundary: concession
events can complete a child before the first state-based mutation. Updated the
engine, Rust service decoder, local Wasmtime host and Worker decoder to accept
zero iterations at SubgameReturn only, with a positive slice count. The local
host also accepts the existing stage-5 return tag. Other stage, count and
idempotency-key validation remains strict; the unpublished codec 42 ledger
records the contract.

Actual Shahrazad tests cover either player conceding during child mulligan and
spell-target choices. They compare restored execution, retries, parent outcomes
and event replay. The bounded-work test restores after each yield in checked
and production modes and compares the atomic result with uninterrupted return.
Binary root checkpoints cover interruption of a mulligan and command replay.

Native validation passes 1,425 tests, ignores five and fails none from 1,430
selections. The inventory adds seven tests and removes none. On the shared host,
the implementation build takes 74.40 s wall; the final test-module relocation
build takes 2.48 s. Tests take 38.95 s wall, 59.13 s user CPU and 9.70 s system
CPU with two jobs. Workspace all-target/all-feature Clippy takes 28.39 s.
Architecture, supported-card artifacts and the bundled Worker codec check pass.
Logs use `target/verify/subgame-interruption-`. Earlier failed runs remain
separate from the final `verified` and `final` logs.

Concession during an already pending work slice still rejects. If a departure
leaves a multiplayer game running, implement CR 800.4 cleanup and continuation
revalidation before accepting it during a choice. Team setup/results and the
remaining admission matrix remain open. No WASM rebuild, main update or
deployment accompanies this checkpoint.

### Portable game-control actions

Added operand-free `A mulligan;` and `A concede;` commands to compliance source
v3, using private interchange action tags 22 and 23. Existing input meanings,
default profiles and observation facts stay unchanged. The parser rejects extra
operands. The adapter submits production commands and retains the next opening-
hand choice after a mulligan or bottom-card answer. A successful concession
clears obsolete cached choices while preserving fixture and command identities;
a rejected command retains the choice.

The new target-choice case exposed an adapter gap: primitive `begin_cast`
treated suspension as an omitted answer. Primitive commands now retain typed
pending choices for later actions. High-level action completion still rejects
omitted answers. Added a grammar vector, parser/interchange checks and adapter
tests for mulligan choices across checkpoint restoration, keeps, concession and
command identity. Portable cases prove concession without priority, concession
during target selection, and rejection of a mulligan after setup. Their checks
use existing result, participation, life and zone facts.

The full foundation run also found two cases that assumed an implicit order for
simultaneous triggers: repeated threshold sacrifice and two optional-draw
observers. Added explicit controller-order answers without changing their
expected outcomes.

Validation passes all 636 foundation cases through the production adapter with
final checkpoint/replay policy, in 34.01 s wall and 62.16 s user CPU with two
jobs. All 1,429 native tests pass; five are ignored from 1,434 selections. The
final test build takes 14.41 s wall, and test execution takes 41.41 s wall,
63.18 s user CPU and 10.06 s system CPU. Workspace all-target/all-feature Clippy,
architecture, supported-card artifacts, corpus and generated-index checks pass.
The framework's 67 tests and both seven-case independent portability runs pass.
Logs use `target/verify/subgame-control-`; the passing native log is `reviewed`
and the passing foundation log is `foundation-final`.

This base has 25 unindexed ARN/ATQ cases from the other integration lane. The
corpus and framework runs name those cases through `--pending-set-case`; the
generated rule index keeps them pending. This change does not promote those
cards. The coarse architecture census adds a prose-matched operation name and
the first use of a participation predicate; no operation or fact registry grows.

Normal cardpack admission remains closed. The portable actions prepare the
subgame matrix; the positive mulligan adapter test starts with production
opening setup rather than extending the fixture's stable-priority defaults.
Complete multiplayer departure/choice interruption and the shared setup/format
contract next, then the component-return audit and admitted Shahrazad matrix.
Rebase at the other lane's next completed boundary: its committed head has
advanced to `1a95cae8c`, with Jihad implementation still uncommitted at this
check. Do not copy that work. No main update, frontend activation or deployment
accompanies this slice.

## Phasing rebase and ability projection verification

Rebased onto `1a95cae8c`, including the committed phasing-information and combat
membership changes. Left the other lane's uncommitted Jihad work untouched.
Retained event tag 43 for `ObjectInformationCaptured` beside subgame tags 40–42,
and combined the state 42, event 32 and hash 30 migration notes without another
version allocation.

Updated the new combat tests to use the selected flow. The child-return fixture
now calls the production phasing helper, captures last-known information, and
checks checkpoint restoration before returning the phased card. Grouped object
counter and designation encoding with the existing object-mutation encoder to
keep the combined dispatcher within the function-size limit.

The requested stack-ability commit `b36c14630` remains included as `5c68af325`.
Host API 1.6 exposes the ability kind, visible source handle, source definition
and selected rules-text blocks. The native run covers source sacrifice,
hidden-source protection, historical omissions, wire roundtrips and frontend
model rendering.

Validation: 1,435 native tests passed, 5 ignored, no failures; 1,440 selected.
The run took 76.05 seconds wall, 112.01 user and 18.11 system with two jobs.
Clippy, architecture, supported-artifact checks and the Worker wire check passed.
Logs: `target/verify/subgame-phasing-merge-*`. This check does not claim a new
WASM/browser build or a full compliance run. No main update or deployment.

Continue multiplayer departure and choice interruption, then the shared
setup/format contract and full admission checklist. Shahrazad remains closed
to normal cardpack admission. Reconcile Worker service schema 5/6 before the
coordinated host rollout described in the ability-presentation plan.

## Removed-card membership prerequisite

The CR 800.4 departure review exposed a physical-card gap: retirement cleared
`current_object` without adding the component to an outside-game pool. A card
removed from a child then survived in the component table but Ring of Ma'ruf
could not retrieve it, either in the child or after return.

The zone-change reducer now places retired physical components in their current
owner's outside-game pool. Player-owned cards use the root pool, which survives
child retirement. Explicit ownership bindings retain their binding game's pool;
the supplementary-deck and bound-resource return audit remains open. Tokens and
virtual objects add no physical cards. The existing journal restores the pools
on rollback, and `ObjectCreated` consumes their membership on entry. Append uses
the live-component invariant rather than rescanning the pool for each removed
card. This adds no event tag, snapshot field or compliance fact. The unpublished
event 32 and hash 30 migration notes record the changed retirement semantics.

The regressions check changed ownership and a failing later mutation in both
checked and production transactions. The Ring fixture removes a card from an
actual child, restores checkpoints, retries the outside-card answer, and checks
event replay. It retrieves the card before return and checks its parent-library
entry, or leaves it outside through return and retrieves it into the parent hand.

Validation: 1,437 native tests passed, 5 ignored, no failures (1,442 selected);
636 foundation cases passed with no failures, unsupported cases or engine
faults. Native tests took 50.39 seconds wall, 76.36 user and 12.37 system;
foundation took 40.81 wall, 74.16 user and 1.61 system, both with two jobs.
Clippy, architecture and supported-artifact checks passed. Logs use
`target/verify/subgame-retirement-`. The corpus run keeps the 25 existing
unindexed ARN/ATQ cases pending. No new public card capability or WASM build.

Continuing multiplayer concession remains incomplete. In particular,
`turn::prospective_turn` uses `active_player` as its normal-turn cursor and
several phase transitions require that value to be present. CR 800.4j requires
the departing player's turn to continue without an active player. Preserve the
turn-order position independently; do not advance the turn early or retain the
departed player as the active player. Complete this alongside immediate owned-
object removal, control-effect termination, surviving-controller cleanup and
pending-choice/work interruption. Keep these rules in the shared departure
path so state-based losses use them too.

The other lane committed ordered entry choices in `68f97757c` during this work.
Rebase onto that boundary before changing choice continuation or allocating
more shared state fields. Keep Shahrazad admission and the full delivery gates
open; this prerequisite does not authorize a rollout.

## Ordered-entry rebase and frontend ability artifacts

Rebased onto `68f97757c` and kept the other worktree untouched. The combined
permanent-entry path uses ordered entry values and the selected game; concession
retains its command dispatch outside entry-value answers. Combined the draft
state 42 and public schema 38 notes without allocating another version.

The requested `b36c14630` stack-ability change remains included as `9cca40699`.
Rebuilt `web/pkg` from the combined source after resolving the binary rebase
conflict. Frontends on host API 1.6 receive the ability kind, visible live source
handle, source definition, and selected ability's rendered rules text. Public
last-known sources retain their definition after leaving play; private and
face-down sources keep their visibility restrictions. Historical omission tests
still pass. This adds no compliance fact form.

Regenerated the five checked cardpacks, support catalog and architecture census.
The support catalog still contains 445 entries. All 24 characterization command
traces and event chains match the pre-rebase lane; state hashes change with the
new base's ruleset header. The test inventory retains the lane's 1,442 tests and
adds the upstream 11 ordered-entry tests.

The WASM provenance and ABI checks pass, along with 359 web tests, typechecking,
the production web build, architecture and supported-artifact checks, and the
Worker work-stage wire check. The combined native run passes 1,448 tests,
ignores five and fails none. With two test jobs alongside Clippy, it took
88.68 seconds wall, 109.07 user CPU and 17.34 system CPU. Workspace all-target,
all-feature Clippy passes. Logs use `target/verify/ability-projection-rebase-`.
This integration check does not claim a new browser or full compliance run.

No main update, deployment or frontend activation accompanies this integration.
Keep the Worker schema 5/6 rollout reconciliation and Shahrazad admission gates
open. Next add a child-game ordered-entry interruption/restore regression, then
continue multiplayer departure and the shared setup/format contract.

## Ordered child choices and normal turn order

The child-entry regressions now answer color/opponent/color declarations after
restoring each prefix. They compare checked and production results, retry the
answer, replay the events and check that the parent remains unchanged. Either
player can concede at each prefix: the interrupted command returns Cancelled,
obsolete answers fail, and the unentered physical card returns to its owner's
parent library without child entry designations.

The departure audit found a separate turn bug. After B took an extra turn during
A's turn, the scheduler used B as the normal-turn cursor and gave the next normal
turn to A. Store `normal_turn_player` in the shared turn state. Extra turns keep
that position; taking or skipping a normal turn advances it. The Time Vault
regression restores the extra turn and proves that B then takes B's normal turn.
The portable `foundation.turn.extra_turn_preserves_normal_order` case checks
turn 4, active player B and upkeep after a checkpoint, using existing facts.

Private TurnMachineState field 12 stores the required cursor. Validation rejects
missing or foreign players; canonical turn hashing and TurnChanged include it.
The unpublished state 42, event 32 and hash 30 notes require regeneration of
earlier drafts. Refreshed the profile-30 known answer and characterization
baselines: all 24 command traces remain unchanged, seven event chains change
where TurnChanged occurs, and all state hashes include the cursor. No new public
schema, card capability or compliance assertion form accompanies this change.

The four focused native additions pass. All 637 foundation cases pass with no
failures, unsupported cases or faults: 29.65 seconds wall, 54.65 user CPU and
0.89 system CPU with two jobs. The final native run passes 1,452 tests, ignores
five and fails none: 60.55 seconds wall, 90.97 user CPU and 14.96 system CPU,
with two jobs alongside Clippy. Clippy, architecture, supported-artifact,
compliance-index and client WASM provenance checks pass. No new browser run or
WASM build accompanies this private turn-state change.
Logs use `target/verify/subgame-turn-order-` and
`target/verify/subgame-entry-choice-regression.log`.

Continue CR 800.4 departure handling before admission. A normal-turn cursor does
not identify whose extra turn is ending: retain that current-turn identity when
clearing the active player, and use it for priority/APNAP fallback. Complete
no-active-player phase progression, skipped departed turns and duration expiry,
owned-object removal/control cleanup, and pending-choice interruption through
the shared loss/departure path. Do not substitute the normal cursor for the
departed extra-turn player's position. Keep the full setup, return, resource and
delivery gates above open. The other lane advanced to `9e944c13e`; reconcile its
committed earlier-layer facts at the next integration boundary without touching
its worktree. No main update or deployment accompanies this work.

## Nonterminal multiplayer departure

Rebased onto `9e944c13e` and retained host API 1.6 ability projection. The shared
event boundary now handles CR 800.4a cleanup after a nonterminal participation
change, whether caused by concession or a state-based loss. It retires owned
objects except ante, ends effects giving the departed player control, removes
their remaining noncard stack objects, and exiles objects they still control.
Each stage uses the preceding stage's reduced state. Resolved effects created
by a departing player persist unless their own rule or duration ends them.

Control-layer evaluation ignores departed recipients. This prevents a foreign-
owned control aura from taking its enchanted creature into exile with it.
Stack abilities use their own owner, not the source card's owner. Pending and
newly observed triggers belonging to a departed controller cannot enter the
stack. Priority moves to a survivor even if the action that caused a loss had
requested priority for the player who lost.

Native regressions cover current physical ownership, ante, borrowed control,
control auras, ability/source ownership, and a three-player child concession
followed by parent return. They compare checked and production execution,
restore, retry and event replay. Cards removed by an earlier nonterminal child
departure remain outside the game; they do not return to the parent library.
Their root outside-game pool entries track match-owned physical components.
The other parent resources remain suspended and unchanged.

The portable adapter accepts additional free-for-all players with the existing
`player C { ... }` syntax. Three- and four-player checks cover ring order without
depending on the first actor. The new foundation case uses existing zone,
ownership, participation and priority facts, with a binary checkpoint before
departure and suite-owned final restore/replay. Observation omits retired
objects and reports the actual priority start and pass history. Two-player
completion and the assertion grammar keep their existing contracts.

This does not complete multiplayer departure or admit Shahrazad. Next, retain
the current turn's identity when its active player leaves, handle priority and
APNAP without an active player, and expire effects when skipped departed turns
would begin. Pending decisions/running work, later loss of a surviving control
effect (CR 800.4c), creation/entry restrictions, canonical player-control
authority, shared-team setup/results and the remaining delivery gates stay open.
The event changes reuse the unpublished event-32/ruleset-150 allocation and
existing reducers; no new extension observation fact accompanies them.

Validation: 1,460 native tests passed, five ignored, zero failures, from 1,465
selected tests. All 638 foundation cases passed with zero unsupported cases or
engine faults. The 67 framework tests, all-target/all-feature Clippy,
architecture check, generated compliance indexes and client-WASM provenance
check passed. The 24 characterized behavior rows required no baseline changes.
Logs and the immutable binary manifest use `target/verify/player-departure-`.
With native tests and foundation running together at two jobs each, native
execution took 68.05 wall / 103.08 user / 15.96 system seconds; foundation took
55.47 / 97.43 / 2.82. The final native compile took 83.77 / 159.65 / 13.88.
These are validation costs on this host, not replay-throughput measurements.
No main update, browser validation or deployment accompanies this commit.

## Retained turn identity after active-player departure

The turn machine now stores `TurnPlayer::Active(id)` or `Departed(id)`. A
departure changes that identity without advancing the turn, phase or step.
Keep its position separate from `normal_turn_player`: an extra turn can belong
to B while the normal-turn cursor remains A. Priority, APNAP trigger placement
and replacement-choice ordering use the current turn's retained position.
Public projections continue to expose `active_player: None` after departure.

Private turn records require either active-player field 3 or departed-player
field 13, plus normal-turn cursor field 12. Decoders reject conflicting or
missing identities and a departed identity whose player is still playing.
Active-turn hashes retain their previous bytes; departed turns add an explicit
tag and player ID. The draft state-42/event-32/hash-30 migration notes record
this contract without allocating competing versions.

Phase advancement does not draw or request attacks for an absent player.
Survivors still receive priority during the remaining steps. Departure before
attack declaration leaves no combat declaration, so the blockers and combat
damage steps do not occur. Attacks already declared retain their combat
state. Cleanup does not request a discard from the departed player. Spell and
ability resolution share the survivor-priority lookup; generic end-step
triggers retain their controller and APNAP order without an active player.

Native regressions restore and replay departures from upkeep, draw, both
combat entry boundaries, combat damage, main and end step. They also cover an
extra-turn departure followed by a survivor's activated ability, end-step
trigger stacking/resolution, and an actual child concession followed by turn
completion and parent return. The parent remains suspended throughout child
play. The portable cases checkpoint a continuing turn with no active player
and finish it through ordinary priority passes.

No compliance fact key accompanies this change. `turn.active_player` is absent
when no player is active. `.check` exposes the runner's existing absent-value
predicate as `FACT = absent;`, with round-trip and present-versus-absent tests.
This applies to registered observable facts, including priority holders; it
does not expose private turn cursors or subgame continuations.

Keep the full departure and Shahrazad admission audits open. Next handle
departed extra-turn grants and CR 800.4m expiration when a departed player's
turn would begin. Audit player-dependent operands such as
`QueryKind::ActivePlayer`: they still require a scalar player and must not
invent an active player or fault when an instruction has no recipient.
Pending-choice/running-work interruption, including a starting player's
departure before opening completes, remains required. Also finish later
control-effect expiration, creation/entry restrictions and shared-team
setup/results.

Validation: 1,465 native tests passed, five ignored, zero failures, from 1,470
selected tests. The 640 foundation cases and 68 framework tests passed with
zero unsupported cases or engine faults. The 11 focused departure tests,
all-target/all-feature Clippy, architecture, generated indexes and client-WASM
provenance checks passed. The 24 characterization rows and frozen hash answer
required no updates. After removing an overbroad rule-coverage claim from a
fixture header, the refreshed portable-adapter regression passed again.

The full native run took 67.24 wall / 107.09 user / 13.81 system seconds;
foundation took 44.30 / 81.39 / 1.68, with two jobs each. Final native compilation
took 75.18 / 80.38 / 7.35 before the metadata-only refresh. Logs and the immutable
binary manifest use `target/verify/active-departure-`. Keep these costs separate
from replay throughput. No main update, browser use or deployment accompanies
this work; the other lane remains at `9e944c13e` while it runs its own audit.

## Departed turns and duration deadlines

Turn planning now walks the retained player ring and extra-turn queue without
starting a departed player's turn. It consumes departed extra-turn grants,
preserves the normal-turn cursor and advances the turn number once for the
next turn that begins. It retains skipped positions for CR 800.4m expiration.
Both `UntilNextTurn` and `UntilNextStep` end at the departed player's first
would-begin position, scoped to the selected game and flow. An earlier live
extra turn leaves those effects intact.

Keep the sequence after cleanup explicit: expire durations at a skipped
departed turn, apply any selected replacement for the following live turn,
then continue toward the turn that begins. A replacement that untaps its
source must follow an earlier departed-turn expiration. This also determines
which player receives a control-dependent replacement choice.

`turn_preparation.rs` stages cleanup and these between-turn mutations through
the command reducer. `turn_queries.rs` owns borrowed queries for restrictions,
permanent types and untap selection. Choice construction, restore validation
and commit use the same query path. This prevents expired restrictions and
control effects, or damage cleared during cleanup, from supplying stale facts
to the untap events. Ordinary empty cleanup borrows live state; changed cleanup
and skipped-turn facts require transient staged state. No engine/history clone
or persistent query snapshot accompanies the change. Scheduled-boundary event
offsets use the staged event count, including cleanup movement side effects.

The native cases cover normal and granted departed turns, a live extra turn
before the expiration point, and next-turn/untap/upkeep/end-step deadlines.
They restore and replay each turn advance, check surviving control and untap
behavior, and resume both answers to a replacement choice after restore.
Portable cases use an ordinary animated artifact to distinguish an effect
that persists after concession from one that expires at the skipped turn.
They also check consumed extra-turn grants through existing turn facts. No
compliance extension fact or new wire field accompanies these cases.

Keep Shahrazad admission closed. Complete absent-player operands and
pending-choice/running-work departure, including opening setup; then finish
the remaining control, team/format and component audits. The broader turn
boundary audit must still cover cleanup-trigger priority and effects expiring
at a live player's actual turn/step before untap selection. The continuation
fix below retains turn replacements through later untap decisions; the earlier
replacement regression ended without a second choice. Complete the full
subgame foundation matrix, resource measurements and publication gates above.
The other lane has reached `0aa68f260`; rebase after this verified boundary and
review its card admissions and audit results without changing its worktree.

Validation: 1,468 native tests passed, five ignored, zero failures, from 1,473
selected tests. All 643 foundation cases and 68 framework tests passed. The
three new portable cases also passed a focused adapter run. All-target,
all-feature Clippy, architecture, generated-index and client-WASM provenance
checks passed. The 24 characterization rows and frozen hash answer required
no changes.

The final native run took 59.91 wall / 97.24 user / 10.66 system seconds with
two jobs. Foundation took 62.51 / 83.08 / 1.72 while compilation ran alongside
it; final native compilation took 135.29 / 215.30 / 18.46. These loaded-host
validation timings do not establish replay throughput. Logs and immutable
binary manifests use `target/verify/departed-turn-`. Main and production remain
untouched.

## Retain turn choices through untapping

Store completed rule-replacement selections on `InFlightAction`, alongside
the existing group and discard selections. Reconstruct the proposed turns
from that prefix before offering or restoring constrained and optional untap
choices. Accept a decline only at the end of a valid replacement prefix;
reject unanswered, reordered or mismatched proposals.

Continue optional untapping from the same cursor, update its decision-kind
tag, and retain it after an object-choice answer. Validate the decision player
against the prepared next turn, including control changes that occur during
cleanup or skipped departed turns. The optional-untap subject validator now
accepts its tap-state stage.

Private action field 44 owns the prefix; reserve former replacement-stage
field 3. Keep this in the shared unpublished state-codec 42 boundary. Regenerate
draft checkpoints with nonempty history at the old location. Preserve prior
replacement-stage hashes and empty-history hashes; hash a retained nonempty
prefix in a later stage under an explicit domain. Public choices and portable
observation facts require no new fields.

The compliance adapter now retains transitions from replacement to object
selection or optional untapping, and from object selection to optional
untapping. Reuse its typed outcome handler in `execute_outcome.rs`. The two
foundation persistence cases checkpoint each stage and use the existing
choice grammar and tapped/turn facts.

Validation: 1,479 native tests pass, five are ignored and none fail, from 1,484
selected tests. The six added tests cover root and child-game continuations,
both replacement answers, constrained and optional untapping, restore between
choices, original command identity, repeated answers and invalid prefixes.
Binary checkpoint tests compare uninterrupted and restored commands. The two
portable persistence cases pass with all 1,085 comprehensive cases, including
suite-owned final checkpoint and replay checks. The 68 framework tests and
21 Python policy modules pass. All-target/all-feature Clippy, structure,
architecture and nine generated-index checks pass. The 24 characterized
baselines and frozen hash answer need no updates.

Two parallel native runs exceeded the 30-second limit in
`departed_extra_turns_are_consumed_without_starting_or_expiring_later_positions_early`.
That test passed alone in 22.30 wall / 21.32 user / 0.35 system seconds. It took
14.53 seconds in the final serial suite, which finished in 152.89 / 120.97 /
15.30. Keep the timeout unchanged and retain the failed-run logs. The full
compliance run took 142.96 / 228.54 / 4.57 while other validation ran on this
host. These timings do not establish a performance comparison.

Use `target/verify/turn-continuation-verified-binaries.json`,
`turn-continuation-native-serial.log`, `turn-continuation-conformance-final.log`
and `turn-continuation-clippy-verified.log` for the final evidence. Earlier logs
retain the failing regressions and adapter gap. Keep the wider departure,
setup, return, resource and admission requirements open. This increment does
not deploy an engine or change public protocol fields.

## Resolve effects without an active player

The reduced regression casts Siren's Call during A's turn in a three-player
game, then has A concede before resolution. The prior evaluator faults on
the final priority pass because `ActivePlayer` requires a scalar value. The
same scenario must resolve during a child game without borrowing its parent's
active player.

Use the existing invalid-register dependency path for an absent `ActivePlayer`
result, as for `CurrentObject` without a surviving object. Propagate absence
through queries, arithmetic, conditions, target conversion, region selection
and captures. Selection must invalidate its output when an input is absent;
finite iteration must skip an absent collection. Keep instructions before and
after those dependent operations. For Siren's Call, the invalid player capture
suppresses the attack requirement and linked destruction program; the spell
still goes to its controller's graveyard.

Keep query tag 27, its scalar signature and compiled card bytes unchanged. The
shared unpublished IR 89/ruleset 150 migration entries record the changed
absence behavior. Retained matches require their pinned engine; this change
does not claim an old-engine replay upcaster or introduce a nullable wire
value.

The engine regressions cover root and child resolution, checkpoint restore,
event replay, surviving creatures through the departed turn's end, and a
frozen parent during child resolution. Direct IR tests check independent life
changes around absent-player instructions and propagation through selection
and iteration. The portable case uses existing participation, active-player,
zone, stack and priority facts, with a checkpoint before resolution.

Keep the broader player-operand audit open. Captured players retain their
identity after departure and require CR 800.4i last-known information;
`resolution_staged_spell::spell_player` and trigger payment/choice callers
also need their departure behavior checked alongside CR 800.4f–h. Those
contracts must not substitute a survivor for the missing live active player.
Pending-work interruption, setup, return and admission remain required.

Validation: seven focused tests pass on the final native binary, including the
four new regressions. All 1,086 comprehensive cases pass with final checkpoint
and replay checks; the run took 115.55 wall / 179.47 user / 4.23 system seconds.
All-target/all-feature Clippy, 68 framework tests, 21 Python policy modules,
architecture and nine generated-index checks pass. The census refresh changes
only its input fingerprint, and the Rust inventory adds four tests with none
removed, for 1,488 selected tests. Compiling the final 35 binaries took 4m 58s
on the loaded host.

The serial native run passed 1,016 tests and ignored one before the existing
departed-extra-turn duration test exceeded 30 seconds; the runner cancelled
470 remaining tests. The same binary passes that test alone in 19.57 wall /
18.72 user / 0.30 system seconds. All twelve production characterization
shards passed before the timeout, with their 24 hash baselines unchanged.
Do not report this as a passing full native gate. Per the requested validation
cadence, defer the next full run until the remaining Shahrazad work is ready.

Evidence: `target/verify/absent-player-final-binaries.json`,
`absent-player-final-regressions.log`, `absent-player-conformance.log`,
`absent-player-native.log`, `absent-player-duration-isolated.log` and
`absent-player-clippy-final.log`. Earlier logs retain the original fault and
the test-authoring failures. This increment makes no deployment or public
protocol changes.

## Finish opening rounds after departure

Keep declaration, departure cleanup and round completion in one command
transaction. Run the shared opening-round producer after the initial events
reach the reducer: a departure can retire objects and change generations
before the remaining players return and redraw their hands. Do not prepare
those zone changes against the pre-departure state.

Wait for surviving deciding or bottoming players. Once they finish, redraw
the declared hands together or begin the first upkeep if they have all kept.
A starting player who leaves during setup never takes the first turn. Select
the next participating seat and retain turn ordinal one. First-turn drawing
uses the game's original player ring, so a multiplayer game still draws after
a departure leaves only two players.

Discard an obsolete opening-hand cursor after a concession and let the shared
post-boundary path issue the next surviving bottom-card choice. Preserve the
committed mulligan acknowledgment and reject stale answers. The binary
checkpoint validator must accept a committed concession as the command that
created this post-boundary choice. No new persistent fields, public messages
or card-specific facts accompany this change.

Focused evidence covers last-decider redraw, departure of the last unkept or
bottoming player, skipped starting seats, unchanged kept hands, free multiplayer
mulligans, refreshed choice fences, and original-command retries. Root and child
fixtures restore and replay; the child fixtures preserve the suspended parent.
The adapter regression checkpoints before and after concession, then answers
the surviving player's bottom-card choice through the ordinary input grammar.

Continue with non-opening decisions and running-work interruption before the
full workspace gate. The typed record restores passed before the binary
adapter test exposed the missing command association; retain both layers in
the final acceptance matrix. Shahrazad admission and deployment remain open.

Validation for this working batch: 12 mulligan tests, 32 subgame tests, 18
departure tests and six adapter game-control tests pass. The groups overlap;
these are focused runs, not a full native gate. The departure group took
35.07 wall / 33.77 user / 0.47 system seconds while Clippy ran. The two child
setup regressions took 0.66 / 0.80 / 0.02. Affected-package all-target/all-feature
Clippy and the architecture ratchet pass. The initial regressions reproduced
four setup failures; the adapter then reproduced the binary checkpoint gap.
Review the nine added test identities with the canonical inventory at the
combined integration build. Do not regenerate publication artifacts or rerun
the full workspace suite between the remaining implementation batches.

## Finish departure during announcement and placement

Allow nonterminal concession during the departing player's uncommitted cast,
activation or special-action choice. Cancel its original suspended command,
retain committed acknowledgments, and reject obsolete answers after cleanup.
Root and child tests exercise targets and payment for casts and activations.

Rebuild committed trigger-order and initial trigger-target choices after
departure. Keep surviving triggers and orders that earlier players completed.
Retire a triggered ability under CR 603.3d if its controller has no legal target
combination after cleanup. The target-choice tests cast Oubliette through the
production path and cover departure of the chooser, departure of the only
target's owner, and selection of a surviving target.

These regressions exposed two shared defects. Controller derivation attempted
to read card characteristics from surviving stack abilities; use the role's
controller for nonpermanents, as the gameplay query already does. Checkpoint
validation confused the player whose pass opened a target choice with the
trigger's controller. Validate that choice against the ability controller and
accept a committed concession as its new boundary command. Both typed-record
and binary checkpoint tests now cover this association.

For CR 800.4f, decline a resolution cost before opening payment or amount input
if its captured payer has left. Root and child tests advance into upkeep, then
concede with Paralyze or Power Leak's trigger on the stack. Preserve the payer's
identity for rules information; do not ask a survivor to pay instead.

The focused cast, trigger-order, target and departed-payer regressions pass.
Seven trigger-order tests, 32 subgame tests and eight adapter game-control tests
also pass; these groups overlap. The trigger-order run took 2.98 wall / 4.47
user / 0.05 system seconds, and the subgame run took 1.46 / 2.74 / 0.04. The
departed-payer tests took 8.76 seconds after a 29.14-second affected-crate build.
The 26-test departure group passed in 21.88 wall / 39.91 user / 0.34 system
seconds while the affected-package checks ran. Twelve mulligan tests and five
live attached-controller payment tests also pass. Affected-package
all-target/all-feature Clippy and the architecture ratchet pass. Test-local
name-only lint fixes followed the native run; Clippy checked the final source.
Review 19 added test identities from this and the opening-hand batch during
the combined inventory build.

Keep interrupted resolution choices and running work open. In particular,
finish payment preparation continuations without discarding their preceding
effects; handle departures during existing choices and nonpayment choice
reassignment under CR 800.4g/h. Do not reopen priority in the middle of
resolution, or replace the original command identity to bypass checkpoint
validation. The full admission matrix above still applies. Continue these
implementation batches before the next full workspace gate.

## Conclude an open payment after departure

Separate boundary preparation from commit. Ordinary commands still query the
same reveal, life, discard and draw replacements in their existing order;
the result now carries a prepared plan or a typed pending choice. Keep the
existing final plan allocation. The triggered-payment path shares its
paid/unpaid context and stack-effect planner with the interruption path.

For a concession during a mana-payment or amount choice, mark the surviving
ability as resolving and stage departure cleanup through the reducer. Query
its unpaid effects against that staged state, including announced choices
and any applicable boundary replacements. Commit the prefix and prepared
remainder as one transaction. Do not rerun replacements against the original
state, run state-based actions between the prefix and remainder, or grant
priority before finishing the ability. This uses the existing temporary
state-query view; it does not create another engine or commit a partial result.

Root and child regressions open Paralyze's payment or Power Leak's amount
choice before the payer concedes. They compare replay and checkpoint restores,
reject stale answers and preserve original-command retry behavior. They require
one new batch and one revision, then repeat with a one-step work budget,
restoring at each yield. Published state and history stay unchanged until
the complete transaction commits. Child cases compare the suspended parent's
gameplay state and account for retired physical cards entering its outside-game
pool.

The portable adapter now permits a concession to follow a suspended priority
pass. The binary-checkpoint regression reproduced its former demand for a
payment answer before testing both cards through the ordinary action grammar.
The final focused results follow in the prepared-payment batch below. Corrected
the yield test to call `submit_tracked`: `submit` drains work before returning
and cannot test intermediate yields. The test requires a yield, restores at
each one and compares the final production result with uninterrupted execution.

This adds two native identities and one adapter identity, bringing the pending
combined inventory review to 22 additions. Keep Shahrazad admission open:
concessions that remove the resolving ability, require a further choice, or
interrupt another resolution stage still need completion, as do payment
preparation, general choice reassignment and running-work interruption. Reuse
the preparation/commit boundary for those paths. Continue the remaining
implementation before the full workspace gate.

## Preserve payment preparation through concession

Extend the unpaid-resolution path to an open resource-payment choice. Validate
the cursor against the current payment candidates before accepting concession;
an unrelated object-selection stage cannot stand in for a payment. Keep the
resolving marker and previously committed preparation effects. Conclude the
unpaid branch in the departure transaction and preserve the preparation command's
acknowledgment on retry.

The root and child tests activate Bronze Tablet, resolve its initial exile
effects, then concede while its target's owner faces the life-payment choice.
They check that the source keeps its exiled incarnation, the departed player's
target leaves the game, life remains unchanged, and stale answers fail.
Both tests restore before concession and during bounded work; the binary
adapter test checkpoints on both sides of the concession. The adapter accepts
a concession after an activation settles to this choice.

Validation: 40 engine payment tests and four adapter payment tests pass after
a 31.14-second affected-package build; execution took 16.25 and 0.97 seconds.
The ten game-control adapter tests pass in 3.16 wall / 4.85 user / 0.13 system
seconds. Affected-package all-target/all-feature Clippy passes in 57.68 seconds,
and the architecture ratchet passes. The 13 replacement neighbors passed before
the resource-choice extension. No full workspace or publication gate ran.

Review 25 added test identities at the combined inventory build. Continue with
lost resolving objects and retained decision continuations, including a payer
who departs during preparation, general choice reassignment and running-work
interruption. The setup, return and admission matrix remains open. This batch
adds no persistent fields, wire tags or portable assertion facts.

## Finish payment resolution after its stack object leaves

Resume an interrupted unpaid ability from the reducer's game-scoped last-known
record if departure removes its stack object. Keep that typed reference in the
flow's resolving bookmark through the transaction and omit a second retirement.
Pass the typed source reference through effect creation,
including prevention and regeneration. Do not recreate a live stack object.

Root and child regressions cover Demonic Hordes and Cyclone. After the controller
concedes, Demonic Hordes taps its source under a survivor's control. Cyclone keeps
its prepared counter, but the departed player cannot sacrifice that survivor's
permanent. Both tests restore checkpoints, compare replay and bounded-work
execution, preserve command retries, and reject stale answers. The binary
adapter also checkpoints both cards before and after their owner concedes.

Fix the shared source-sacrifice lowering: guard the live source's controller,
then invoke `SacrificeObject` with sacrifice provenance. Use reserved target-spec
`u32::MAX` for this contextual guard; reject it without an ability controller.
Update the oracle decoder to require the guarded action. The renderer tests
check complete source-blind text and reject a weakened guard. Regenerate prior
draft cardpacks under the coordinated unpublished IR 89/ruleset 150 versions.

Validate prepared per-counter payment variables with the same calculation that
opens payment. Accept one nonnegative slot for a chosen any-amount payment.
Tests reject wrong counter amounts, negative amounts and undeclared slots;
Power Leak now covers concession both before and after choosing an amount.

Focused validation passes: ten engine tests, two compiler/renderer tests and
one binary adapter test. The build took 42.50 seconds; execution took 21.39,
0.03 and 0.75 seconds. The combined command used 64.89 wall / 151.75 user /
6.65 system seconds. Fixes to the test setup supplied the root player's mana
source and checked renderer coverage rather than token formatting errors.

Keep the full workspace suite deferred. Refresh the compiler census alongside
the draft artifacts at integration; the architecture check reports its stale
fingerprint after the lowering change. Review 28 added test identities at the
combined inventory build. Continue with further choices, departure during
preparation and running-work interruption. The remaining setup, return and
admission matrix still applies; Shahrazad is not ready for publication.

## Retain resolution through a replacement chooser

Store the resolving object as `ObjectReference`. Zone retirement rebases that
reference to its last-known record through the shared reducer. Validate its
game, original stack region and spell/ability role. Live and absent bookmarks
retain their previous wire bytes and state-hash encoding. Private `StackState`
field 3 adds the last-known alternative; hash tag 2 encodes that reference.
Keep these changes within the coordinated unpublished state 42/hash 30 boundary.
The existing start/stop event fields still identify the object incarnation.

If a chosen opponent concedes during a sacrifice choice, refresh the legal
opponents and candidates after departure cleanup. Ask the ability controller
to choose another opponent, or use the sole remaining opponent. Preserve an
earlier payment decline. Commit departure and its cleanup before asking the
survivor, but defer state-based actions, trigger placement and priority until
resolution finishes. Queue observed triggers for that later boundary.

Construct the new revision-fenced decision before committing the event journal.
A continuation-construction failure rolls back staged events and commit cursors.
The state regression checks this failure in checked and production modes, then
checks successful retirement and event replay.

The pending-target query now includes player choices. The binary adapter permits
concession after payment or opponent selection. Checkpoint validation connects
post-boundary answers to their command's committed batch and checks the pending
request against the cursor. A command and its answers retain their latest
outcome under the existing retry contract; retries cannot execute new events.

Focused validation passes three engine tests covering eight root/child,
three/four-player choice scenarios plus journal rollback. One portable-adapter
test covers four scenarios with checkpoints before and after concession and
after choosing a replacement opponent. The build took 36.91 seconds; these
groups took 36.84 and 1.38 seconds. Six neighboring wire tests pass, including
unchanged live-reference bytes, target selection, object costs, trigger order
and concession restore. The earlier typed-reference check passed 35 engine and
four wire tests before the choice extension; do not count it as a final gate.
Affected-package all-target/all-feature Clippy passes after a local parameter
rename and relocation of the codec test module. The final lint run took 19.10
seconds. Formatting, patch whitespace and migration JSON checks pass.

Review 32 added test identities with the combined inventory. Keep generated
artifacts and the full suite deferred. Finish other interrupted choice stages,
departure during preparation and running-work interruption, then complete the
setup/return policy and portable admission matrix above. Do not extend this
intermediate check into another full workspace run.

## Dispose instance state and retain typed history

Replace the instance arena payload with `Live(GameInstanceState)` or
`Retired(GameInstanceHistory)`. Gameplay lookup and iteration exclude history.
Retirement drops the child's player/team resources, regions, flows, designations,
knowledge and execution payload. Remove `subgame_retirement.rs`, including its
reset list and mirrored emptiness validator. The prior file remains in Git.
The current undo journal retains a clone until commit; moving that allocation
into the journal remains part of the ownership migration.

History records contain parentage, completion/outcomes, retirement sequence and
historical topology. Flow summaries preserve the final turn ordinal so an LKI
designation can retain a duration and player reference without a live turn
machine. Use the same region-kind/scope validation for live and historical zones.
Retired games cannot supply a gameplay `FlowContext`. Combat maintenance skips
a game that an earlier event in its current batch has retired; it still rejects
an unknown game identity.

Private snapshot field 33 stores retired histories; field 4 stores live games.
Reject old flat retired payloads, duplicate live/history IDs, missing/invalid
historical turns and invalid zone scopes. Keep codec and hash changes in the
coordinated unpublished state-42/hash-30 migration. The live-instance hash proof
compares old and wrapped encoding for both root and child. Starting-life fields,
not the wrapper, change the root known-answer vector.

Setup now preserves `starting_life` and optional team `starting_shared_life`
independently of current resources. Child creation uses those values and the
configured opening-hand size. A parent mulligan or fixture hand count does not
change child setup. Focused engine and binary snapshot tests cover this contract.

Focused validation passes 33 engine subgame tests, 59 state tests and all 131
wire-package tests; the groups overlap. The latest additions strengthen existing
identities with historical designation retention, invalid future-turn/foreign-
player rejection, live-hash parity and malformed retired topology. Affected-
package all-target/all-feature Clippy, repository structure, formatting, patch
whitespace and migration JSON checks pass. The full affected-package test build
took 35.36 seconds before the final validation adjustment. The wire-only retry
after fixing a missing test import took 15.02 seconds; subgame execution took
3.24 seconds under build contention. Final direct state and wire execution took
0.13 and 1.56 wall seconds, with 0.13 and 2.63 user seconds. Final Clippy took
42.44 seconds including its build-lock wait. Keep compilation, lock waits and
execution costs separate on this loaded host.

Review 34 added test identities with the final combined inventory, including
the two starting-resource tests. Global object/effect/relation/record payloads,
indexes and in-flight work still need runtime ownership and scoped access.
Allocator equivalence and retained-memory measurements remain open. No new
portable facts, frontend protocol bump, admission or deployment in this slice.
Keep the remaining Shahrazad acceptance matrix and final workspace gate open.

## Own relation payloads under each game

Add `GameRuntime` around the existing instance state and its game-owned relation
store. Match state retains a `GenerationalArena<RelationKey, GameInstanceId>`
directory with the existing free-stack and generation rules. Reuse that allocator;
do not introduce a second allocation algorithm. Store each relation payload once,
under its owning runtime. Keep relation IDs and flat snapshot slot order unchanged.

The trusted adapter supports reducers, validation, hash traversal and binary
snapshots. Decode distributes payloads to live runtimes and rejects missing owners.
Graph validation checks the directory and stores in both directions. Retirement
rejects unremoved live relations; the zone reducer handles their semantic removal.
The runtime destructor releases store memory after retirement commits.

`FlowContext` now exposes game-scoped relation reads. Queries for a source's
attachment use that source's game, including a suspended parent. Attachment
projection reads the selected game's store. Remaining global relation traversals
still need the broader scoped-access review; the storage split alone does not
enforce the final rule-module boundary.

Relation creation/removal journals retain the affected entry and allocator inverse
instead of cloning all relations. Zone-change rollback includes payloads in its
runtime snapshot and copies the ID-only directory. Attachment replacement planning
copies allocation metadata, with no gameplay payload clone.

Three native storage tests cover a 64-operation allocator/rollback sequence,
foreign and generation-exhausted removals, and a recorded parent/child transfer,
return, retirement and slot reuse. The latter compares flat/current hash encoding,
restores both live and retired layouts and replays the complete event sequence.
All 62 state tests and 36 subgame-filter tests pass, along with 131 wire tests,
10 attachment tests, two linked-exile tests and 34 player-departure tests. Groups
overlap. The final storage-test build took 35.17 seconds; the three tests took
0.05 seconds. The departure group took 64.34 wall / 120.89 user seconds while
Clippy ran. Keep that execution cost separate from build latency.

Final affected-package all-target/all-feature Clippy passes in 24.29 seconds.
Structure, formatting and patch-whitespace checks pass. The last direct state
run passes 62 tests in 0.18 wall / 0.21 user seconds; no full workspace test gate
ran in this slice.

Review 37 added test identities at the combined inventory gate. Object/effect
payloads, live records/bindings, indexes and game-local in-flight work remain open.
Measure the ordered store's root hot-path and retention costs before applying its
backing layout to object/effect families. No public protocol, event encoding,
card admission or deployment change accompanies this representation slice.

## Pack game-owned stores and migrate effects

Replace the relation prototype's ordered map with packed inline payloads and a
separate canonical-order vector. The existing arena still allocates identities;
its directory entries now carry an owner and derived packed position. Removal
updates the swapped payload's location. Wire slots, free-stack order, ID reuse
and canonical hashes stay unchanged. Logical equality ignores physical positions;
validation rejects corrupt positions, and restore tests compare different packings
after removal, rollback and reuse.

`scripts/probe-game-store.rs` imports the production store and builds against an
existing core rlib. Its optimized read probe found roughly 2–7 times flat-arena
lookup cost for the ordered map, reduced to 1.08–1.35 times with packed storage.
Mutation remains slower: 10,000 remove/reinsert pairs cost 2.47/4.06/10.53 ms at
64/512/4,096 entries, versus 0.43/0.46/0.71 ms for the flat arena. Record these
synthetic limits in the isolation plan; do not treat them as an engine performance
pass. The extended probe took 1.08 wall / 1.04 user seconds.

Move effect payloads into `GameRuntime.effects`, leaving only `effect_directory`
at match scope. Relations and effects share one typed adapter macro, not separate
allocation, rollback or serialization implementations. Preserve both existing
flat wire layouts and hash sections. Global zone-reference rewrites retain their
canonical traversal without allocating a temporary list of mutable references.
Effect changes reject an attempted owner-game change. Game-scoped effect reads
and active-effect enumeration visit only the selected runtime; broader consumer
and cache scoping remains open.

Two new effect storage tests cover foreign/stale IDs, packed restore/hash parity,
corrupt offsets, insertion/change/removal rollback, retirement with a live effect,
removal and retirement in one atomic batch, retired-owner rejection, slot reuse
and committed-event replay. Correct the combined-batch fixture to retain one
transaction identity across its planned removal and retirement events.

All 64 state tests pass. Reusing the built binaries passes 38 subgame-filter tests,
24 effect-filter tests, the parent-replacement isolation case, three text-word
tests, ten attachment tests, two phasing tests and all 131 wire tests. Groups
overlap. The final test build took 38.41 seconds; state execution took 0.17 seconds.
The subgame filter took 2.52 wall / 4.79 user seconds under Clippy contention.

Final affected-package all-target/all-feature Clippy passes in 23.89 wall /
43.48 user seconds; repository structure passes in 2.89 seconds. Formatting,
patch whitespace and migration JSON checks pass. No full workspace test gate ran.

Review 39 added test identities at the combined inventory gate. Objects, live
records/bindings, indexes and game-local in-flight work still need migration;
ordinary rule-module access is not yet restricted. Keep Shahrazad completion,
admission and the final combined gate open. This slice does not publish a new
protocol, codec version, frontend, card pack or deployment.

## Own object payloads under each game

Move live objects into `GameRuntime.objects` and retain match allocation metadata
in `object_directory`. Reuse the typed adapter shared with effects and relations.
Root and child zone changes remove old incarnations and insert successors in the
destination runtime. Physical components stay at match scope; their incarnation
bindings follow the zone events. Global reference rewrites preserve canonical
order without collecting temporary mutable references.

Keep object snapshot slots/free-stack and the existing object hash section.
Update the trusted wire and compliance fixture adapters, plus the sparse hash
benchmark. Scoped object reads now select the owning runtime before lookup;
active-object enumeration skips suspended parents' stores. Raw global adapters
remain available to rule modules until the access-boundary migration.

Add one native object-store test for parent/child transfer and return, foreign and
stale lookup rejection, rollback, flat-format hash parity, different packed
restore layouts and committed-event replay. Check unchanged parent payloads and
physical components apart from the transferred card's incarnation binding.
Malformed packed positions fail validation. Two older fixtures changed an object's
game field in place; replace those moves with the zone-transfer path, including
the binary nested-Ring ownership test.

The 65 state tests pass, along with 39 subgame-filter tests, 18 instance-isolation
tests, three text-word tests and ten attachment tests. Groups overlap. All 131
wire tests pass after the Ring fixture change. The last MTG test build took
28.21 seconds and state execution 0.11 seconds; the wire-only rebuild took 9.68
seconds and execution 1.39 seconds. Affected-package all-target/all-feature Clippy
passes in 24.14 wall / 45.29 user seconds. Downstream compliance/game-core target
checks and the structure check pass.

The targeted multiplayer compliance fixture passes after a 14.35-second build
and 0.32-second execution. Reuse that test binary for the bolt/land-legality and
attached-regeneration cases; both pass. Formatting, patch whitespace and migration
JSON checks pass. Keep the full workspace test gate deferred.

The debug ordinary-game benchmark uses `--workload o2 --replay-samples 3
--query-samples 7`, without instrumentation. Before/after binaries have SHA-256
`1dcb4efc380f421e921f2af30e23b99bc60cf7c34dc19e31ec7604b53148e4e2` and
`4351c0be99143826dda443aa102593b3fb36c2c5d5ded0cd65528e9807f15216`.
Both cover 120 live objects, 101 commands and 225 events. Retired instructions
increase 0.3%; peak RSS increases from 55.38 to 56.25 MB. Timings improve on this
host, but the debug comparison does not establish production performance. The
mass-token baseline rejects the pre-existing stale cardpack before running;
refresh it during combined artifact reconciliation, then measure mutation-heavy
and allocation workloads. Keep those gates open.

Review 40 added test identities at the combined inventory gate. Next, co-own
derived indexes with each runtime and partition records/bindings by their
retention contract. Checkpoint-only execution frames and restricted rule access
remain open, along with Shahrazad's remaining acceptance matrix and admission.
No new public schema, codec version, card admission or deployment in this slice.

## Own derived indexes and retirement rollback

Move the characteristic-effect, conditional-duration, proposal-effect and
static-source caches into `GameRuntime.indexes`. Candidate queries select their
game before building or reading an index. Cross-game proposal queries visit only
the games named by the event, and checked scans use those same scopes. Incremental
proposal/duration updates select the effect's owning runtime. Broader mutation
invalidation still spans live games; narrow it with the remaining scoped-access
migration.

Keep these caches outside logical equality, hashing and wire payloads. Runtime
clones discard them. Restore builds proposal/duration indexes from live stores;
characteristic/static indexes rebuild on demand. Two native tests cover foreign
candidates, warming one game without warming its parent, flat restore, hash
parity, retirement and late-failure rollback.

Retirement now moves the original boxed runtime into the existing transaction
journal. Add `UndoJournal::apply_exchange`: reserve capacity, prepare through a
read-only state borrow, then perform an infallible exchange that returns its
inverse. The lifecycle reducer prepares the history and validates retirement
before exchanging variants. Commit drops the displaced runtime; rollback restores
its allocation and warm caches. Remove the runtime clone from retirement undo
and the redundant global object/effect scans from its preconditions. Keep store
emptiness and live-descendant validation.

Three core tests use a non-cloneable payload to check allocation identity, commit
disposal, dropped-journal rollback, preparation failure, capacity exhaustion and
aborted-journal behavior. The engine test checks original allocation and cache
restoration, then compares checked and production retirement and rollback.

All 24 core tests, 67 state tests, 41 subgame-filter tests, 18 instance-isolation
tests, ten attachment tests, three text-word tests and all 131 wire tests pass.
The MTG groups overlap. The engine/wire build took 49.57 seconds; direct state
execution took 0.13 wall / 0.21 user seconds. The final production-parity test
build took 38.73 seconds and its two tests ran in 0.01 seconds. Final affected-package
all-target/all-feature Clippy passes in 19.48 wall / 17.49 user seconds. Structure,
formatting, patch whitespace and migration JSON checks pass. Keep the full
workspace suite deferred until the remaining implementation is complete.

Review 45 added test identities at the combined inventory gate. The isolation
plan records the next retention boundary: extension records and owner bindings
need explicit game/history handling before disposal. Execution-frame ownership
and restricted rule access remain open, along with Shahrazad's acceptance matrix,
admission and rollout. This increment changes no public schema or codec version.

## Own extension-record payloads and retain typed history

Move extension records from the match arena to append-only vectors under their
game runtimes. Keep a dense match ID directory with game/position entries. IDs
remain stable and non-reusable. Direct lookup uses the directory; scoped scans
visit the selected game's vector. `FlowContext` rejects foreign record IDs before
reading their payloads and excludes tombstones. Nested `RecordId` fields must
refer to the same game.

Retirement moves the record vector into the retired game's history and marks
remaining live records as tombstones at that event. Preserve the existing field
payload format and previous tombstone cursors. Prepare the live-record ID list
before exchanging the runtime; rollback restores statuses and transfers the
vector back without cloning its fields. The broader zone-change undo snapshot
remains unchanged. Stable physical ownership bindings keep their documented
match lifetime, including after their origin game retires.

Keep flat wire records and the canonical record section in global ID order.
Exclude backing vectors and directory positions from the instance hash. Mark
Records as dirty on retirement, alongside Instances. Decode reconstructs runtime
and historical stores and rejects live records attached to retired games.
Record the lifecycle semantics in the existing unpublished state-42/event-32/
hash-30 migration; add no public protocol fields or portable extension facts.

Fix zone-following retention at a game boundary: it follows a successor within
the record's game, otherwise it retains the origin tombstone. The previous code
could attach a parent-scoped record to a child object and fail ownership
validation. Any future cross-game field retention needs an explicit rule policy.

Two native tests cover interleaved game IDs, scoped/foreign/tombstone queries,
same-game following, cross-game expiry, nested-record scope, original allocations
after rollback, incremental/full hashes, checked/production replay, stable owner
bindings and allocation after retirement. The flat-restore helper now rebuilds
record storage too. A binary test round-trips retired-game record history and
checks that an injected live record fails storage validation before hash checking.

The 69 state tests and all 132 wire tests pass. Reused binaries also pass 43
subgame-filter tests, 18 instance-isolation tests, ten attachment tests and three
text-word tests; MTG groups overlap. The final state-test build took 40.65 seconds
and state execution took 0.16 seconds. The subgame filter took 2.42 wall / 4.62 user
seconds with about 20.72 billion retired instructions under host contention.
Keep these diagnostics separate from the final production performance gate.

Affected-package all-target/all-feature Clippy passes; its final warm check took
4.70 wall / 3.95 user seconds. Downstream compliance/game-core target checks pass
in 17.40 seconds. Structure, formatting, patch whitespace and migration JSON
checks pass. No full workspace suite ran.

Review 48 added test identities at the combined inventory gate. Continue with
checkpoint-only execution-frame ownership and restricted rules access, then
finish Shahrazad's remaining setup, departure and return acceptance matrix. The
full workspace/delivery gate, admission and rollout remain open. No main-worktree
mutation, publication or deployment occurs in this increment.

## Scope checkpoint work across game handoffs

The pending-work audit separates runtime continuations from the active command
transaction. Suspended parent programs already belong to runtime execution state.
Keep one active decision slot and one speculative command journal in the match
coordinator; that journal can span child return and parent aftermath. The updated
[isolation plan](game-instance-isolation.md#checkpoint-work-ownership) records the
field-lifetime rules without adding a second per-game executor.

Give `InFlightAction` an explicit game/flow address. Capture it in the central
constructor, include it in the private v2 resume hash and validate its live scope
alongside the existing match revision/event/RNG fence. Group boundary turn-start
and priority values with their address in `BoundaryGameFrame`. Use one validator
on restore and both resumption paths. Parent handoff replaces the whole frame
while retaining the command identity, events, observations and work counters.

Require private checkpoint addresses at InFlightAction tag 45 and BoundaryWork
tag 13. Record them in the existing unpublished state-42 migration; earlier drafts
with pending work but no owner fail closed. This slice changes no committed-state
hashes, public frontend messages or ordinary snapshot fields.

Three native tests cover child spell and object-free opening decisions, colliding
local flow IDs, missing games and stale flows, including rehashed corrupt cursors.
A budget-one child return continues through parent loss processing and retires
the child. Checkpoints at both scopes resume to the same single atomic batch in
checked and production modes. A seeded child turn-start value disappears with
its frame. Wire regressions reject absent/foreign/stale owners and retain the
existing decision and work-yield round trips.

All 496 engine tests and 132 wire tests pass. The engine/wire build took 63 seconds;
the three new tests ran in 1.16 wall / 1.04 user seconds. The complete engine package
ran in 51.33 wall / 266.83 user seconds; wire ran in 1.51 wall / 6.80 user seconds.
These are debug-suite diagnostics, not production performance measurements.
Affected-package all-target/all-feature Clippy passes in 29.98 seconds. Downstream
compliance/game-core all-target/all-feature checks pass in 15.11 seconds, and
structure passes in 1.20 seconds. Formatting, patch whitespace and migration JSON
checks pass. No full workspace suite ran.

Review 51 added test identities at the combined inventory gate. Restricted rule
access and precise cache invalidation remain open, followed by the remaining
Shahrazad acceptance cases and final combined gates. Leave main and the other
worktrees unchanged; this increment includes no publication or deployment.

## Restrict borrowed queries to their game and flow

Make `RulesQuery`'s match-state and flow-context fields private. Its constructors
capture a validated active or explicit flow; object and LKI queries check that
owner before exposing a value. Target predicates/offers, text substitutions,
untap selection and skip-turn selection now use scoped methods. Keep protection
and untap-restriction bridges inside the adapter module. Trigger placement keeps
its allocator/event planning outside the borrowed query interface.

Route public owner/characteristic reads and evaluator reference properties through
the same scope. Reject a foreign source even when it targets a player. Parent
inspection requires an explicit parent query; a query cannot change the scheduler.
The cross-game fixture transfer retains explicit lifecycle access. Its ordinary
child queries now reject the parent instead of reading its card through the
global arena. Compliance observations already select active-game objects and need
no behavioral adjustment.

Two native tests cover foreign live and historical objects, colliding flow IDs,
stale IDs, ownership, characteristics, target and untap predicates, reference
properties and borrowed-state identity. Extend the return regression to reject
queries against retired history. A third native test compiles the production
`RulesQuery` field declaration in its module topology, using unit aliases for
engine dependencies. Definition access compiles; match-state and context-field
access must produce E0616. This checks field privacy without compiling a second
engine or claiming that all remaining rule helpers use the restricted API.

The 498-test engine run and all 132 wire tests pass after the runtime changes.
The final three scope tests, including the added compiler check, pass in 0.41
wall / 0.26 user seconds. The build before the full run took 30.44 seconds; adding
the compiler test required a 26.13-second test-binary rebuild. Reuse that binary
instead of repeating the full engine run for the added field-privacy check.

The full engine run used 60.15 wall / 259.20 user seconds, versus 51.33 / 266.83
in the preceding increment on this loaded host. Both retired about 879.39 billion
instructions, but the suites differ by two tests; this is a development-loop
diagnostic, not a production performance comparison. Wire execution took 2.07
wall / 4.48 user seconds. Affected-package all-target/all-feature Clippy passes;
the final check took 20.26 wall / 18.45 user seconds. Downstream compliance/game-core
checks pass in 19.71 seconds. Structure, formatting, patch whitespace and migration
JSON checks pass. No full workspace suite ran.

Review 54 added test identities at the combined inventory gate. The
[query-boundary section](game-instance-isolation.md#borrowed-rules-query-boundary)
records the remaining scope: engine-based command/effect helpers still have raw
match access, and event invalidation still clears cache families across games.
Continue those migrations before the remaining Shahrazad acceptance cases and
combined delivery gates. This slice adds no codec or public protocol changes,
admission, main-worktree mutation or deployment.

## Scope event caches and rollback

Use one exhaustive event classification for derived-index invalidation. Effect,
attachment and representation events invalidate their owning game; explicit
effect events retain the existing incremental proposal/duration updates. Zone
changes and draws invalidate all four cache families in their entity-transfer
games, including effects that expire without a separate removal event. Whole-match
invalidation helpers now compile for tests/performance fixtures only.

Rollback invalidates caches that a query may have rebuilt from a staged copy,
face, attachment or effect change. Snapshot affected runtimes for zone rollback;
retain shared component, directory and LKI snapshots. Shuffle/reorder undo keeps
the selected game state and shuffle RNG, preserving entity stores and indexes.

The engine regression run caught an omitted dependency in the first narrowed
undo: child physical-card retirement appends to the current owner's root
outside-game pool. The reducer and journal now share the pool-owner resolver.
Retain additional pool owners' game state without cloning their entity stores or
invalidating their caches. Keep the yielded-concession regression and a reduced
retirement test covering changed ownership. This correction preserves atomic
committed state during work yields.

Nine new native tests cover the invalidation/rollback cases, cross-game transfer
with a third warm runtime, draw, shuffle/reorder knowledge and RNG restoration,
unknown-game errors, and physical retirement. The existing retirement test now
warms the proposal cache through a query before asserting its retained lifetime.
The knowledge fixture uses the required viewer-scoped event visibility.

The [isolation plan](game-instance-isolation.md#event-invalidation-and-rollback-scope)
records these scopes and the remaining allocation costs. No event bytes, state
hash contract, private codec or public protocol change in this increment. Remaining
raw-state rule consumers and Shahrazad acceptance/admission gates stay open.

Final verification passes: 508 engine tests, 132 wire tests and all-target/all-feature
Clippy for both packages. The 11 index-isolation tests, including nine additions,
take 0.12 wall / 0.31 user seconds. The final engine/wire build takes 87.40 wall /
261.04 user seconds. Engine execution takes 140.21 wall / 452.51 user seconds with
four test threads; wire takes 3.21 / 10.83. These loaded-host debug timings are
development diagnostics, not production performance evidence. Downstream
compliance/game-core checks pass in 58.12 wall / 65.54 user seconds. Structure,
changed-file formatting, patch whitespace and migration JSON checks pass.

Review 63 added test identities with the combined inventory. No full workspace
suite, artifact regeneration, commit, rebase, push or deployment ran in this
increment. Keep main and the other worktrees unchanged.

## Scope evaluator and trigger-condition queries

Implement `RuntimeQueries` on the opaque `RulesQuery` view and remove the
engine-wide implementation. The ability-target adapter now holds that view;
spell, entry, mana-trigger and aftermath evaluators use it. Trigger conditions
share the implementation instead of maintaining a second query adapter. Keep
stage verification and evaluate deferred parent observations against their
captured flow address.

Engine-backed views borrow history behind a private field. State-only views
report history queries as unavailable. Scope counter and activation reads,
current-incarnation lookup and lineage scans. Damage history must select the
recipient's game before querying source characteristics; otherwise a child can
fault while inspecting a parent's source. Death history must check the
successor's game as well as its graveyard region ID. A cross-game transfer can
reuse that numeric ID without counting as a death in the origin game.

Four new native tests execute counter, damage and death queries through verified
IR and a compiled Nether Shadow condition through the production trigger path.
They cover explicit parent reads, foreign/stale references, phased-out counters,
colliding region/turn IDs, missing history and deferred parent observations.
Extend the existing scope regression across runtime reference queries and current
incarnations. The compiler field test now rejects direct history access too.

All 512 engine tests and 132 wire tests pass. The seven scope tests take 1.09
wall / 0.76 user seconds; the engine/wire build takes 78.27 / 240.11. Engine
execution takes 130.89 / 426.80 with four threads; wire takes 3.37 / 9.97. Final
all-target/all-feature Clippy passes in 53.29 / 46.48. Downstream compliance and
game-core checks pass in 81.87 / 35.78, including build-lock wait. Treat these
loaded-host debug timings as development costs, not production speed evidence.

The test-helper lint cleanup preserves those assertions. Rebuilding its test
binary takes 46.02 wall / 71.40 user seconds; the final seven-test scope run
passes in 0.55 / 0.39. Structure, changed-file formatting, patch whitespace and
migration JSON checks pass. Format the pre-existing checkpoint-owner test too;
its assertions and the wire behavior remain unchanged.

The [query-boundary design](game-instance-isolation.md#borrowed-rules-query-boundary)
records the completed family and the remaining command/effect consumer audit.
Review 67 added test identities at the combined inventory gate. This increment
changes no schemas or public protocol and does not admit Shahrazad. No full
workspace suite, artifact regeneration, commit, rebase, push or deployment ran;
main and the other worktrees remain untouched.

## Scope effect planners and paid permissions

Move read-only effect construction and ordinary mutation planning onto
`RulesQuery`. This includes counter/stored-value changes, damage recipients,
sacrifice, target-based zone moves, resolution operands and captured trigger
references. Keep ID allocation, transaction staging and event publication in the
coordinator. Extract prevention and power/toughness constructors from the larger
resolution modules without adding a second implementation.

Scope effect lookup, iteration and duration evaluation. A child can no longer
look up a parent's paid prevention, delayed-effect cancellation or life-paid mana
permission by its effect ID. Reject those public special-action commands without
changing state or committed batches. Explicit parent views still construct parent
events while the child runs. Preserve phased-out exclusions for damage, sacrifice
and counter mutations.

Four native tests cover these paths, including foreign/stale target rejection,
independent parent/child counter, stored-value and life events, checked/production
parity and committed-event replay. The initial target test used a generation-zero
effect ID and failed before reaching its assertions. Allocate a valid fixture ID;
the final eleven-test query-scope run passes in 0.56 wall / 0.46 user seconds.

The broader engine run passes 515 tests in 62.27 wall / 202.66 user seconds with
four threads, excluding that fixture while correcting it. The final scope run
covers the corrected test and the other ten scope tests, for 516 distinct passing
engine tests across the two runs. No production code changed between those runs.
All 132 wire tests pass in 0.98 / 3.53. The final engine/wire test build takes
32.35 / 105.13. Treat these debug timings as development-loop measurements.

All-target/all-feature Clippy for engine and wire passes in 21.70 wall / 19.44
user seconds. Downstream compliance/game-core checks pass in 17.25 / 21.19.
Structure, changed-file formatting, patch whitespace and migration JSON checks
pass. Review 71 added test identities at the combined inventory gate.

The [effect-planning design](game-instance-isolation.md#effect-planning-and-paid-permissions)
records the implemented boundary and remaining consumers. Next audit prevention
resolution, scheduled observation and the ordinary resolution helpers that still
receive the engine. Check stack-exit builders alongside their callers; do not
mistake a scoped read API for validation of arbitrary event values. Preserve
declared parent lifecycle access. Shahrazad acceptance and admission remain open.
This batch changes no codecs or public protocol. No full workspace suite,
artifact regeneration, commit, rebase, push or deployment ran; main and the other
worktrees remain unchanged.

## Scope prevention and scheduled resolution

Move damage prevention and redirection onto `RulesQuery`. The command coordinator
checks the retained decision's game/flow and proposal, then passes its ordering
choices as values. Keep checkpoint storage out of the resolver. Check source
origins, recipient games and prevention IDs before matching, including player
recipients with the same numeric player ID in both games. Scope source live/LKI
reads, static restrictions, APNAP order and redirected player damage.

Scheduled one-shot planning now returns scoped observations and removals. The
coordinator retains trigger-ID allocation and enqueueing. Recurring observation
uses the same game/flow boundary and skips phased-out captured permanents. Scope
regeneration and destruction-replacement lookup too. Counter/destruction selection
ignores parent objects; graveyard and stack-exit builders return typed errors for
foreign/stale IDs. Validate ownership for graveyard moves and the spell role for
stack exits, preserving virtual spell-copy retirement and lifecycle transfers.

Four new native regressions cover independent parent/child shields, checked and
production execution, event replay, foreign damage sources/recipients, same-game
LKI, one-shot/recurring scheduling, trigger allocation and regeneration/destruction.
Extend the existing planner test with foreign/stale stack exits. The scheduling
test first expected both triggers to remain pending after a command boundary.
Correct that assertion: the parent keeps its suspended queue, and normal child
processing places the child's trigger on its own stack. Both identities remain
distinct. The 15 scope tests pass in 0.52 wall / 0.46 user seconds.

Extract prevention-family dispatch from the main spell-effect match after the
scoped calls cross its function-size limit. The helper delegates to the existing
constructors. Final all-target/all-feature Clippy for engine and wire passes in
17.00 wall / 30.92 user seconds. All 520 engine tests pass in 40.96 / 138.93 with
four threads; all 132 wire tests pass in 0.88 / 3.14. The final test build takes
36.02 / 114.44. Treat these debug timings as development-loop measurements.

Downstream compliance/game-core checks pass in 15.45 wall / 18.94 user seconds.
Structure, changed-file formatting, patch whitespace and migration JSON checks
pass. No validation process remains running for this batch.

The [isolation design](game-instance-isolation.md#effect-planning-and-paid-permissions)
records the implemented resolution boundary. Continue with non-scheduled trigger
observation and remaining ordinary action/decision/projection consumers, preserving
the coordinator's declared cross-game operations. Review 75 added test identities
at the combined inventory gate. Shahrazad acceptance and admission stay open.
No full workspace suite, artifact regeneration, codec/public-protocol change,
commit, rebase, push or deployment ran. Main and the other worktrees remain
unchanged.

## Scope ordinary trigger observation

Move boundary, state, damage, land-play, tap and zone matching onto `RulesQuery`.
Use the same scope for source/controller checks and intervening conditions.
Keep ancestor routing in the event coordinator. Parent observations retain their
captured address and wait in the suspended parent's queue; child observations
follow normal stack placement. The coordinator does not retarget the scheduler.

Fix damage-trigger totals that matched player IDs without checking the recipient's
game. Create damage-history markers under the source game's flow and turn, and
preserve assignment/recipient order during effect-ID allocation. Zone observers
use typed departure LKI and scoped arrival characteristics. State-trigger dedupe
checks the selected queue and stack, including the observation's flow address.

Capture the game/flow in transient mana-activation observations. Match nontap
activation causes by game and player, and use scoped trigger matching for both
ordinary and triggered-mana abilities. Resolve sacrificed sources through the
current transaction's zone-change records; remove the match-wide historical
fallback. Keep this transient context out of durable schemas.

Add eight native regressions: colliding player IDs in damage totals, parent land
plays, parent taps and phasing, explicit boundary observation, damage-history
turns and allocation order, nontap mana-event correlation, sacrificed mana-source
LKI, and independent mana multipliers. The damage test compares checked and
production execution. Event replay also covers land/tap observation, markers,
sacrificed mana sources and triggered mana. Existing zone-transfer and state-trigger
tests remain in the affected engine run.

The structure check caught `payment.rs` at 1,513 lines after the scoped arguments.
Extract its existing mana-production methods into `payment_mana_production.rs`,
preserving their engine-level visibility and behavior. The payment coordinator
now has 1,396 lines and passes the source-file limit.

Final validation uses one engine/wire library-test build: 31.25 wall / 103.72 user
seconds. All 528 engine tests pass in 51.98 / 173.55 with four threads; all 132 wire
tests pass in 1.17 / 4.19. The 23 scope tests pass in 0.52 / 0.56.
All-target/all-feature engine/wire Clippy passes in
26.46 / 47.46; downstream compliance/game-core checks pass in 18.85 / 22.09.
Changed-file formatting, structure, patch whitespace and migration JSON checks
pass. These loaded-host debug timings do not establish production performance.

The [isolation design](game-instance-isolation.md#ordinary-trigger-observation)
records the observer boundary. Next finish ordinary action/resolution and
decision/projection consumers, including planned tap mutations, while keeping
lifecycle access in the coordinator. Shahrazad's setup, departure and return
acceptance matrix, portable compliance and admission remain open. Review 83 added
test identities at the combined inventory gate. No validation process remains
running. No full workspace suite, artifact regeneration, codec/public-protocol
change, commit, rebase, push or deployment ran. Main and other worktrees remain
unchanged.

## Scope ordinary action planning

Move tap, counter, hand-reset, discard-replacement, loss, knowledge and ownership
planning onto `RulesQuery`. Spell-program and effective mana-ability methods now
delegate to one scoped implementation. Resource and life events use the selected
game's player state and game ID. Keep cursor allocation, RNG and event publication
in the coordinator.

Fix planned tap mutations that could accept a foreign permanent from a payment
plan. Validate the live object first, preserve its last planned tap state and
skip phased-out or departing objects. Ordinary tap effects and mass land tapping
share this implementation. Fix life-gain replacement matching a player without
checking the event game, and cover `post_middle` as well as the other three plan
segments. Discard replacement checks both origin scope and destination game.
Hand-reset queries reject unknown players without panicking.

Live knowledge grants validate object scope and viewers. Face-down casting and
entry use a distinct constructor for a proposed zone successor: check the
transfer's origin and destination, then let the reducer validate the grant after
creation. A grant without its preceding creation rejects with no state or batch
change. Ownership proposals use the canonical ownership builder behind the
private query adapter; physical-owner bindings retain their match lifetime.

Add six regressions covering pending tap state, scoped ownership and knowledge,
life replacement, hand/discard choices, planned successor knowledge, and mass land
tapping/mana changes. They cover explicit parent views while a child runs,
foreign/stale objects and phased-out permanents, with checked/production equality
and committed-event replay. Existing face-down casting and entry tests remain in
the complete affected engine run.

Final engine/wire library-test compilation takes 33.02 wall / 108.70 user seconds.
All 534 engine tests pass in 113.99 / 358.98 with four threads; all 132 wire tests
pass in 1.87 / 5.99. The 29 scope tests pass in 0.57 / 0.71. Engine/wire
all-target/all-feature Clippy passes in 26.25 / 43.77; downstream compliance and
game-core checks pass in 47.96 / 53.66. Structure, changed-file formatting, patch
whitespace and migration JSON checks pass. The backend worker also ran validation
on this host; these debug timings do not establish production performance.

The [isolation design](game-instance-isolation.md#ordinary-action-planning)
records the boundaries and next consumers. Scope stack-effect parameter reads
and resolution-choice queries next, then staged-spell and projection consumers.
Keep coordinator allocation, decision fences, parent history and permitted
cross-game transfers distinct from ordinary reads. Shahrazad setup/departure/
return acceptance, portable compliance and admission remain open. Review 89 added
test identities at the combined inventory gate. No validation process remains
running in this worktree. No full workspace gate, artifact regeneration, schema
change, commit, rebase, push or deployment ran in this increment. Main and other
worktrees remain unchanged by this lane.

## Scope stack evaluation and resolution choices

Extract stack-program input construction and evaluation into
`triggers_evaluation.rs`. Pass one scoped query through activated, triggered and
linked-program inputs, verified evaluation and text substitutions. Reject foreign
source/captured information and unknown player inputs. Ordered object-set inputs
preserve their references and order while checking member scope. Linked targets
cannot substitute the source after a foreign-reference lookup fails.

Add `information_reference` behind the private query adapter. It checks the input
and the canonical helper's returned reference against the selected game. Preserve
last-available information for phased-out sources; sacrifice selection still
excludes phased-out permanents. Definition-only text substitutions receive the
cardpack, and attached-source queries use scoped live/LKI reads.

Move sacrifice/opponent candidate construction from `object_choice.rs` onto
`RulesQuery`. Engine methods delegate and retain command continuation. Pass the
deciding player as a value after checking the checkpoint address; reuse opponent
enumeration after a departure. Discard choice queries now reject foreign stack
objects and selected cards before inspecting the player's hand. Keep RNG,
identity allocation and publication in the coordinator.

Four new regressions cover foreign/stale source and captured references,
phased-source information, discard choices and opponent-selected sacrifice.
The fixture initially tried to place the child trigger after normal command
processing had placed it. Correct it to preserve ordinary child placement and
construct only the suspended parent's query fixture. Canonical reducer replay
checks both stores. This fixture does not grant execution rights to a suspended
parent. The sacrifice test also rejects a parent-addressed cursor and leaves
parent candidates unchanged when a child land phases out.

Final engine/wire test compilation takes 31.98 wall / 51.54 user seconds. All 538
engine tests pass in 90.57 / 278.64 with four threads; all 132 wire tests pass in
1.65 / 5.66. The 33 scope tests pass in 0.63 / 0.88. All-target/all-feature Clippy
passes in 23.64 / 21.55, and downstream compliance/game-core checks pass in
32.96 / 37.47. Structure, changed-file formatting, patch whitespace and migration
JSON checks pass. These loaded-host debug measurements do not establish production
performance. No validation process remains running in this worktree.

The [isolation design](game-instance-isolation.md#stack-evaluation-and-resolution-choices)
records the scoped interfaces. Continue with staged-spell read helpers, then the
remaining command/projection audit and Shahrazad acceptance matrix. Review 93
added test identities during the combined inventory gate. Portable compliance,
admission and deployment remain open. No full workspace gate, artifact refresh,
schema change, commit, rebase, push or deployment ran in this increment. Main
and the other worktrees remain unchanged by this lane.

## Scope staged spell resolution

Extract sacrifice/search candidates, controller selection, dynamic mana-value
queries and verified program execution into `resolution_staged_spell_queries.rs`.
Pass one `RulesQuery` through these reads. Keep checkpoint decisions, identity
allocation, mana-source activation and event publication in the coordinator.
Object-payment choices now accept the same view and check payer membership.

Require a same-game sacrifice snapshot before resuming a search. Payment needs
the declared snapshot/live-result pair; reject foreign, missing and malformed
captures. Fix `current_payment_choices` accepting a failed amount lookup as a
nonzero cost. Paid and declined completion reject a cursor addressed to another
game/flow without consuming it.

The no-eligible-search-result regression exposed a program evaluation fault:
the coordinator passed its proposed sacrifice snapshot into the object set before
the zone event created that snapshot. Query search candidates without requiring
the proposed capture. With no result, evaluate the empty selection while keeping
the sacrifice, snapshot and choice events in the same transaction. Resumed
choices still require committed history. Do not weaken scoped history lookup or
add a second evaluator for this branch.

Five new regressions cover child sacrifice/search/payment, parent and child
no-result paths, foreign/missing captures and mismatched completion cursors.
Restore checkpoints at sacrifice, search and payment; compare checked/production
outcomes, replay repeated answers and replay the committed event stream. Keep the
parent unchanged. Reuse the isolation transfer fixture from both test families;
the fixture constructs a child context and does not claim Shahrazad lifecycle
coverage. The existing child object-payment test now queries the suspended
parent through an explicit view instead of retargeting a cloned scheduler.

All nine staged-spell tests pass in 0.53 wall / 1.12 user seconds. Final engine/wire
test compilation takes 40.85 / 144.67. All 543 engine tests pass in 144.09 / 452.18
with four threads; all 132 wire tests pass in 3.14 / 9.55. The existing 33 scope
tests pass in 2.00 / 2.65. All-target/all-feature Clippy passes in 57.45 / 98.21;
downstream compliance/game-core checks pass in 59.39 / 64.85. Structure,
changed-file formatting, patch whitespace and migration JSON checks pass.
These loaded-host debug timings do not establish production performance.

The [isolation design](game-instance-isolation.md#staged-spell-sacrifice-search-and-payment)
records the boundaries. Finish resource-payment reads, then the remaining
command/projection audit and lifecycle acceptance matrix. Review 98 added test
identities at the combined inventory gate. Portable compliance, admission and
deployment remain open. No validation process remains running in this worktree.
No full workspace gate, artifact refresh, schema change, commit, rebase, push or
deployment ran in this increment. Main and other worktrees remain unchanged.

## Scope resource payments and projection

Move resource-payment reads and prepared counter quantities onto `RulesQuery`.
Check stack/source scope and player membership before offering a payment. A
phased-out source contributes zero to a prepared per-source counter cost. Keep
mana activation, checkpoint continuation and publication in the coordinator.

Project card identities, permanents, stack sources, targets and attachments
through scoped lookups. Allocate handles after validating card definition and
ownership. Trigger-order candidates reuse stack-source visibility and rules-text
rendering. Direct checkpoint projections check game/flow ownership, including
outside-game component choices. Keep the existing component-selection coordinator;
ordinary source projection does not gain access to parent objects or history.

Extract scoped object/component and controlled-player knowledge reads into
`projection_knowledge.rs`. Remove the duplicate knowledge-duration implementation
and use the shared scoped duration query. Resolve visible regions within the
selected game and check search/reorder cursor ownership before revealing cards.
Track hidden epochs for the displayed game so parent-only changes do not rotate
child handles. Child epoch changes still rotate them.

Add three projection regressions for foreign live/LKI sources, knowledge scope
and parent/child epoch separation. Add two resource-payment regressions for
independent counter costs, foreign and phased-out sources, and child payment
restore/replay with the parent unchanged. The first payment fixture bypassed
command bookkeeping and rejected its answer with `NoPendingCommand`; replace
the direct resolution call with ordinary priority passes. The corrected case
uses the production submit/resume path. Existing stack text tests still pass.

Final engine/wire test compilation takes 48.76 wall / 160.43 user seconds. All 548
engine tests pass in 91.37 / 292.19 with four threads; all 132 wire tests pass in
2.54 / 7.41. The 52 scope-related tests pass in 1.05 / 2.85, and five existing
rules-text projection tests pass in 0.09 / 0.14. All-target/all-feature Clippy
passes in 35.77 / 61.79; downstream compliance/game-core checks pass in
30.70 / 35.42. Structure, changed-file formatting, patch whitespace and migration
JSON checks pass. These debug timings on a loaded host do not establish
production performance. No validation process remains running in this worktree.

The [isolation design](game-instance-isolation.md#resource-payments-and-viewer-projection)
records the boundaries. Start the missing portable subgame cases and canonical
ARN Shahrazad case next, exercising the compiled operation through the adapter.
Close remaining library/controlled-play access and lifecycle policy gaps against
that matrix. Keep field-boundary enforcement, departure/return acceptance and
final delivery gates required. Review 103 added test identities at the combined
inventory gate. No full workspace gate, aggregate refresh, schema change, commit,
rebase, push or deployment ran in this increment. Main and other worktrees remain
unchanged by this lane.

## Portable subgame acceptance

Add nine foundation `.mtg`/`.check` pairs and `set.ARN.shahrazad`. The cases use
the compiled card and ordinary commands. They cover fresh opening hands, either
short-library loser, a drawn child, mulligan bottoming, isolated child casting,
exile return and two nested suspended resolutions. Ring of Ma'rûf retrieves
the suspended parent spell in the source-removal case; its aftermath still
halves the nonwinner's life after return. Checkpoint the named interior states
and use suite policy for final restoration and command replay.

Add a non-default `staged-subgames` build feature to exercise these cases before
admission. It adds `Subgames` to the frozen ruleset and changes its hash. Normal
source and artifact builds retain the admission guard. The compiler, evaluator,
reducer and codecs share their production implementations. The
[acceptance README](../../compliance/cases/foundation/subgames/README.md) records
the commands and requires removing staging and the native fixture bypass at
admission. Do not deploy this feature or an all-feature build.

The wider compliance run found three defects. Mana observations retained the
fixture's original pool, including during child play; serialize the active
game's current pool and preserve live/LKI source identity. A bounded source-
counter ability faulted after its source departed; recognize its own scoped
last-known source as having zero current counters without accepting a foreign
source. A concession faulted while finishing a retired resolution; allow the
exact recorded ability in the selected flow to finish its sacrifice branch.
Keep arbitrary stale sources rejected. Three new adapter tests cover mana, and
one engine regression checks retired-source counter scope. The existing
departure and concession regressions now pass.

The staged cardpack's ten tests pass; the normal build's admission rejection
passes too. The adapter's 29 execution tests and three mana tests pass. The
engine's 36 query-scope tests and 55 subgame-filtered tests pass, including the
new foreign-history counter rejection. The 65 portable mana cases pass. The
final ARN suite, including foundation dependencies, passes all 745 cases.
Corpus validation accepts 1,096 cases with the exact pending ARN case flag.
All-target/all-feature package Clippy and structure/changed-file format checks
pass. The normal, unstaged game-core all-target compile check passes too.

Final staged test compilation takes 32.39 wall / 110.05 user seconds. The 29
adapter execution tests take 5.23 / 16.94; mana tests take 0.38 / 0.87; scoped
engine tests take 0.81 / 1.30; subgame tests take 2.39 / 8.05. The final adapter
build takes 7.72 / 11.53, followed by ARN execution at 41.34 / 76.67. Clippy takes
31.45 / 60.97 and normal game-core checking takes 24.49 / 34.84. These loaded-host
debug timings do not establish production performance. No validation process
remains running. Keep the full workspace gate and aggregate refresh deferred.

Close the access and lifecycle-policy gaps listed above. Review 107 added
Rust test identities and the admission-test rename at the combined inventory
gate. This increment changes no public schema, deployment or other worktree.

## Return acceptance and ante setup

Add four portable cases for phased-out return, deferred parent triggers,
ownership changes and empty-library ante setup. Oubliette's phased creature
returns to its owner's parent library without phasing or tap state. Ring of
Ma'rûf retrieves the parent's Animate Dead; its departure trigger waits until
Shahrazad halves 21 life to 10, then sacrifices Onulet for a final 12 life.
These checks use ordinary state facts and existing command/checkpoint syntax.

The changed-owner case exposed a setup defect: child creation discarded the
ante variant. Copy the enabled shared-zone configuration into the fresh child,
then use the ordinary shuffle/ante/deal routine. That routine now skips an
empty library during ante and records its short opening draw. The first-upkeep
loss procedure decides the outcome. Child ante ownership changes precede card
return, so the new owner receives the card in their parent library. The parent's
ante remains untouched. A native setup test checks normal and ante games with
full, single-card and empty libraries, including restoration and event replay.

Do not remove the team guard just by copying `starting_shared_life`. The current
life query reads individual player life, and the general life-change path lacks
a shared-pool mutation. A shared-life variant needs that common resource policy
before subgame support. Command-zone and supplementary-deck exceptions also
remain open; their implementation needs typed variant identities rather than
card-name or layout guesses. These gaps remain admission requirements.

Verification: 13 portable subgame foundation cases and the canonical ARN case
pass, as do 11 ante-related foundation cases. Corpus validation accepts 1,100
cases in six suites. The 56 native subgame tests, eight root setup tests and
29 adapter execution tests pass. Package Clippy passes with all targets and
features; the structure and changed-file format checks pass. The staged adapter
build takes 31.25 wall / 65.03 user seconds; affected test compilation takes
33.35 / 70.39. Subgame engine tests take 1.63 / 5.47, adapter execution takes
3.73 / 12.20 and Clippy takes 22.67 / 45.19. Use these as loaded-host debug
measurements, not production performance evidence.

The normal game-core all-target check also passes (12.22 wall / 12.03 user
seconds), without enabling staging. No validation process remains running.

Review 108 added Rust test identities and the existing admission-test rename at
the combined inventory gate. Keep aggregate generation and the full workspace
gate deferred. This increment adds no schema fields, public extension facts or
deployments, and leaves main and the other worker's tree unchanged.

## Library choices and controlled resolution

Move search, top-card ordering, ordered zone returns and controlled-hand planning
behind `RulesQuery`. A shared stack-spell lookup requires a live source in the
selected game's selected stack. Keep mutation, ID allocation and pending-command
storage in the existing coordinators. Move physical-lineage matching into the
query adapter and keep the public engine method as a delegate.

Use one scoped resolver for controlled-spell authority. Match its effect's flow,
duration, subject and source within the selected game. Ignore a pending authority
record whose address belongs to another flow. Both ordering continuations reject
a foreign address before reading choices or mutating the continuation, even if
that record contains valid child object IDs.

Four native regressions exercise Demonic Tutor, Natural Selection, Word of
Command and Drafna's Restoration in independent parent/child contexts. They check
foreign and stale sources, rejected search answers without mutation, stale
ordering cursors, authority isolation and valid resumption. Commit the successful
search and authority effects through the reducer and verify replay; restore the
authority fixture through the engine's checkpoint record.

The portable `controlled-parent-resolution` case casts Word of Command, has its
controller choose the opponent's Shahrazad, and checkpoints child setup. Each
player makes their own opening-hand choice. The opponent concedes the child,
returns to the parent as a playing participant and loses half their parent life.
Both players regain their own decision authority after the parent resolution.
No new compliance facts or action syntax are needed.

Verification: all 40 query-scope tests and 56 subgame-filtered tests pass. The
eight final-lane tests, including Word of Command's controlled Natural Selection,
and 29 adapter execution tests pass. The staged adapter passes 14 subgame
foundation cases and eight selected card/ordered-return cases, including the
canonical Shahrazad case. Corpus validation accepts 1,101 cases in six suites.
Clippy passes for the affected packages with all targets and features. The normal
game-core all-target build, structure check and changed-file format checks pass.

The final staged test build takes 34.61 wall / 116.15 user seconds; adapter build
takes 7.33 / 10.92. Query-scope tests take 0.64 / 1.40, subgame tests 1.08 / 3.62,
adapter execution 3.86 / 13.28 and the portable subgame group 5.39 / 4.78. Clippy
takes 22.07 / 44.48 and normal game-core/structure checking 12.51 / 13.43. These
loaded-host debug runs do not establish production performance. No validation
process remains running.

Review 112 added Rust test identities and the existing admission-test rename at
the combined inventory gate. Departure acceptance, variant setup/return policies,
remaining command access and final delivery checks stay open. No full workspace
gate, aggregate regeneration, schema change, commit, rebase, push or deployment
ran in this increment. Main and the other worktrees remain unchanged by this lane.

## Surviving payment decisions after departure

Reproduced `DecisionPending` in root and child games when another player concedes
during a survivor's payment choice. Extend the existing departure transaction to
pause on a refreshed decision after cleanup. Preserve the chosen amount and
committed preparation effects. Keep surviving mana-source proposals; discard
proposals whose sources leave. Give the continuation a fresh decision identity
and validate it through the same validator used for checkpoint restore.

Keep the speculative refresh read-only. The coordinator stages departure through
the reducer, validates the proposed continuation and publishes the events with
that continuation. Reuse the current in-flight mana fields; no new checkpoint
fields or compliance facts are needed. The adapter now reacquires payment and
variable prompts after concession. Share variable-prompt construction with the
ordinary suspension path.

Four native test identities cover root/child payment continuation and mana-source
selection. They exercise Paralyze, Power Leak before and after amount selection,
and Cyclone's committed preparation. Verify stale-answer rejection, idempotent
retry, production replay and checkpoint restore. The portable
`foundation.life.concession_during_resolution_payment` case checkpoints before
and after C concedes, then B pays for Cyclone. One wind counter, one damage on
Grizzly Bears and 19 life for both survivors distinguish correct continuation
from repeated preparation. An adapter test also resumes Power Leak's amount
choice through binary checkpoints.

The broader departure run exposed four stale assertions after the earlier ante
setup fix. Account for CR 800.4n: the departed player's ante card stays in the
child while their other cards enter the outside-game pool. At child completion,
the winner gains ante ownership before those cards return. Keep exact parent
state comparisons and verify the winner's resulting library count.

Remaining work at this checkpoint (the next entry addresses cancellation and
the retired-subject payment path):

- Power Leak's locked-amount payment cancellation skips the damage effect.
  Choosing zero and paying the selected amount work. The generic declined path
  does not execute this card's paid-only program. Review the payment contract and
  compiler lowering; do not treat all `AnyAmount` definitions as paid on decline,
  since the typed model also permits a distinct unpaid branch.
- A refreshed choice still requires a valid live stack subject. A source owner
  or ability controller leaving can require LKI-backed continuation and changed
  candidates. An invalid remaining choice still returns `DecisionPending`;
  this increment does not complete general departure handling.
- Running-work interruption, remaining game-context consumers, variant policies
  and final admission/delivery checks remain open. Keep the full workspace gate
  and aggregate publication deferred.

Verification: 38 departure tests, 56 subgame tests, 40 query-scope tests, eight
final-lane tests and three variable-filtered tests pass. All 30 adapter execution
tests pass, including the new binary-checkpoint case. The portable foundation
case and 14 subgame foundation cases pass, as do the canonical Shahrazad,
Cyclone, Paralyze, Power Leak and Word of Command cases. Corpus validation accepts
1,102 cases in six suites. Affected-package Clippy, changed-file formatting,
structure checks and the normal, non-staging game-core build pass.

The final affected test build takes 39.34 wall / 63.25 user seconds. The complete
departure group takes 66.49 / 341.79; query-scope tests take 0.72 / 1.77 and
subgame tests take 1.35 / 7.67. Clippy takes 50.66 / 37.29; the normal
game-core/structure check takes 15.05 / 15.98. These are loaded-host debug
measurements from `time -lp`, not production performance evidence. The departure
group's CPU cost warrants measurement after correctness closeout.

The final staged adapter build takes 28.27 wall / 57.13 user seconds. Its 14-case
subgame group passes in 6.15 / 5.60; the six selected foundation/card cases pass
in 4.10 / 3.71. No validation process remains running.

Review 117 added Rust test identities and the existing admission-test rename at
the combined inventory gate. This increment adds four engine tests and one
adapter test; it changes no persistent schema or public fact grammar. Leave main,
the other worktrees and deployment unchanged.

## Continue payment from a retired resolving ability

Reproduced two defects: the departure coordinator rejected a surviving payer's
decision after the ability controller left, and resolution then skipped damage
because a frozen ability snapshot still referred to its retired live source.
The source and stack ability can leave in the same departure batch. Do not
change departure ordering or rewrite that historical snapshot to repair execution.

Add a scoped resolution lookup. It accepts a live stack object or the selected
flow's current last-known resolving incarnation. Check the game, stack location,
role and exact object generation. Ordinary object lookup still requires a live
object; completing resolution removes access through the continuation lookup.
Reuse the existing payment validator, planner and finalizer with that reference.
Do not recreate the stack object or retire it a second time.

For a retired ability, construct an execution view with current information
references. Share the information-reference visitor with the zone-change reducer
so source, captured objects and payment provenance follow one traversal. Leave
target choices unchanged: a target that left its zone must fail target validation.
Borrow live abilities without cloning; clone only a retired execution view.

`LastKnownStore` owns the existing dense snapshots and an exact-incarnation
index. An append records the preceding index value so rollback takes bounded
work without scanning history. Checkpoint restoration rebuilds the index from
the snapshots. Keep its metadata out of serialization and canonical hashes.
The new index test covers repeated snapshots, object generations, rejected
rollback, successful rollback and rebuilding from records. Include index memory,
append cost and clone cost in the final retention/performance measurements.

Power Leak's cancelled payment required a compiler fix too. Emit a separate
unpaid damage program through the existing alternate-effect field. Keep the
generic `AnyAmount` payment semantics: other definitions may have different
unpaid effects. The Oracle renderer now checks the paid and unpaid damage
amounts and rejects missing, mismatched or extra-preparation programs. Generic
source-blind tests round-trip amounts two and five through compiler and renderer.

The real-card case `set.2ED.power_leak_cancel_payment` selects a mana source,
then cancels. Assert two damage and an untapped source. Its native counterpart
also restores mid-payment, compares production replay and retries the answer.
Root and child departure tests exercise zero, paid and cancelled amounts after
the ability controller leaves. They check immutable history, foreign-parent
rejection, stale generations and removal of continuation access after completion.
The binary adapter now tests both an unrelated player's and the ability
controller's concession before the surviving payer answers.

Focused verification passes 40 departure tests, 56 subgame tests, 40 query-scope
tests, ten transition tests and the cancellation test. Three compiler/renderer
tests and all 30 adapter execution tests pass. Affected-package all-target,
all-feature Clippy passes. The departure groups ran with two test threads:
surviving payments took 42.26 wall / 78.72 user seconds, the remaining group
58.11 / 110.31, and the two trigger-order tests 1.30 / 1.90. Query-scope tests
took 0.77 / 1.25; subgame tests took 2.40 / 4.56. These `time -lp` debug samples
on a loaded host do not establish a production performance result.

The six selected portable cases and all 14 subgame foundation cases pass in
3.12 wall / 2.55 user and 3.75 / 3.49 seconds. Corpus validation accepts 1,103
cases in six suites. Normal, non-staging game-core and structure checks pass
in 13.73 / 14.58 seconds. Clippy's final run takes 8.59 / 19.12 seconds. The
staged adapter build takes 7.69 / 12.12 seconds. No validation process remains
running.

Review 123 added Rust test identities at the combined inventory gate. This
increment adds four engine tests and two compiler/renderer tests, plus one
portable card case. It adds no wire fields or public compliance facts. Existing
compiled Power Leak artifacts still lack the unpaid branch: regenerate them,
the compiler census and coverage inventories at the deferred aggregate gate.
The stricter renderer must not certify those old definitions as exact text.

Keep running-work interruption, further payment/choice kinds, remaining context
consumers, variant setup/return policy and final admission checks open. Continue
through the shared resolution path; this payment coverage does not prove those
other continuations. Main, other worktrees and deployment remain untouched.

## Life and counter payments across departure

Reproduced `DecisionPending` on a concession during Bronze Tablet's prepared
life payment and during a generic source-counter quantity payment. Use the
scoped resolving-ability query for resource costs and number-choice bounds.
Keep the old stack incarnation as the decision subject without recreating a
live stack object. Refresh variable bounds through the same query used to
validate checkpoint decisions, after applying departure to staged state.

Four new native tests exercise root games and children. The life-payment tests
cover accepting and declining after the ability controller leaves. They check
the surviving payer's projected prompt, stale-answer rejection and the result
of each branch. Bronze Tablet gives two ownership instructions; do not impose
the all-or-nothing exchange rule on its unpaid program. Keep the target's
exiled incarnation and the source's completed preparation.

The counter tests cover departure of the source owner, the payer and an
unrelated player. Removing the source reduces the remaining range from zero
through three to zero. An unrelated departure preserves that range and permits
payment of two counters for two tokens. A departed payer pays nothing. Restore
the renewed decisions and replay the completed batches through the production
reducer. Compare normal concession processing with work-budget-one processing,
restoring at each yield and checking that committed state remains unchanged
until completion.

The existing binary-checkpoint adapter test now covers both surviving-payer
answers after the controller leaves, alongside its departed-payer case. No new
wire fields, rule operations or public compliance facts are needed.

Focused verification passes 44 departure tests, 56 subgame tests, 40 query-scope
tests, seven counter-payment tests and all 30 adapter execution tests. The eight
selected portable card/foundation cases and 14 subgame foundation cases pass.
Affected-package all-target/all-feature Clippy, normal game-core/structure
checks, changed-file formatting and `git diff --check` pass. The test binaries
contain 566 engine tests and 136 adapter tests; no full workspace gate ran.

The affected test build took 40.67 wall / 133.42 user seconds. The expanded
adapter test rebuilt and passed in 11.98 / 18.91. The broad departure run took
211.93 / 397.43 with two test threads; the subgame, scope, counter and adapter
groups took 3.79 / 7.15, 1.20 / 1.91, 1.15 / 2.13 and 12.71 / 22.49.
Clippy took 43.07 / 84.56, normal checks 27.04 / 27.42 and the staged adapter
build 15.55 / 21.93. Portable groups took 7.04 / 5.55 and 8.82 / 7.92.
These `time -lp` samples came from debug binaries on a loaded host, with some
groups overlapping; they do not establish production performance. No validation
process remains running.

Running-work interruption remains open. `BoundaryWork` holds an uncommitted
transaction; dropping it at a CPU-budget yield could discard accepted effects
and make command order depend on scheduling. Queuing a concession behind that
work also needs a game/flow fence: the work can start or return from a child
before the concession runs. Define and test that ordering before changing the
busy-command path. These payment tests start concession at an input boundary;
their yielded-concession checks do not prove interruption of another command.

Continue with other choice kinds and the remaining scoped-access audit, then
setup/return policy and final acceptance. Keep the aggregate artifact refresh,
normal-host/WASM checks and admission gate deferred. Review 127 added Rust test
identities, including these four, at the combined inventory gate. Leave main,
other worktrees and deployment unchanged.

## Concession admission and scoped number choices

Reproduced two defects. Submitting a concession during another command's yielded
work inserted a permanent `DecisionPending` result into command deduplication.
Retrying that request could not reach revision validation. The stored-integer
resolution query also accepted a stack ability from the suspended parent.

Keep busy concessions unadmitted: return the transient rejection without adding
a deduplication record. Preserve the pending transaction, its command identity
and checkpoint bytes. After completion, validate the original request against
the current revision. Do not cancel speculative work or retarget a concession
to the game selected after a handoff.

The new engine test submits duplicate concessions at each yielded slice during
child completion and parent aftermath. It restores between slices, compares
both execution modes with the unsliced command, replays the batches and rejects
the old child request at the parent revision. The existing binary-checkpoint
test checks unchanged bytes during busy retries and stale rejection after
restore/resume.

Use `RulesQuery::resolution_ability` for stored-integer metadata and for both
number-choice completion branches. The new scope test rejects parent and stale
incarnations while preserving the child's range. Existing number, counter and
entry-characteristic tests cover the accept/cancel paths. This accessor change
does not implement departure reassignment for a stored-integer chooser.

The Cloudflare host already retains deferred browser inputs as exact bytes in
`deferred_browser_input`. It drains them after the pending transaction. The
game-core browser adapter checks the sender's revision and projected event
before resolving a command. The extended browser test rejects an old concession,
including attempts that refresh just one fence, without changing checkpoint
bytes; a new request using both current values succeeds. Preserve these checks.
No additional game-address field or second engine queue is needed for this
fail-stale policy. Actual deferred delivery across a subgame handoff and the
local host's busy-input behavior remain acceptance work; do not count this
adapter test as a hosted queue or browser run.

Focused verification passes after separating action admission from decision-answer
routing to satisfy the function-size limit. The final run covers 57 subgame tests,
41 query-scope tests, three entry-characteristic tests, three number-query tests,
seven counter-payment tests, two deduplication tests, the expanded wire test and
12 game-core tests. That is 126 executions with one overlapping scope/number
test. The two departure counter-range tests also pass. The engine binary contains
568 tests; the adapter contains 136. This increment does not rerun the portable
corpus or the full workspace gate.

Affected-package all-target/all-feature Clippy, normal game-core/structure checks,
changed-file formatting and `git diff --check` pass. The final affected test build
took 59.59 wall / 242.08 user seconds. Subgame and scope groups took 4.41 / 8.27
and 1.27 / 2.06; the two departure-range tests took 23.34 / 31.15. Clippy took
29.00 / 65.69 after the dispatcher extraction, and normal checks took
22.60 / 23.19. These `time -lp` debug samples include concurrent host load and
do not establish production performance. No validation process remains running.

Review 129 added Rust test identities at the combined inventory gate, including
the two new engine tests here. The wire and game-core changes extend existing
tests. No new wire fields, rule operations or public compliance facts were added.
Keep remaining choice/departure paths, scoped-access enforcement, variant
setup/return policy and admission open. Main, other worktrees and deployment
remain unchanged.

## Non-payment number choices across departure

Reproduced `DecisionPending` on a concession during Shapeshifter's optional upkeep
number choice, in both a root game and a child. Renew the surviving player's
decision after reducer-staged departure through the same validation helper as
payments. The helper now lives in `concession_resolution_refresh.rs`. Preserve
the original stack subject and bounds, issue a fresh decision identity and keep
priority unavailable until the player answers.

Accepting that choice after its source owner left exposed a second fault:
`SetStoredInteger` attempted to update the vanished source incarnation. Both spell
and ability effect planners now use the shared optional stored-value mutation.
Skip unavailable or phased-out objects without substituting their successors.
Keep the strict event constructor for callers that require a live object. Scope
tests cover foreign and stale IDs as well as phased-out objects.

Two new engine tests cover root/child play, an unrelated departure or departure
of the source owner, and acceptance or cancellation. They restore the renewed
choice, reject the old answer, retry the accepted answer, compare a budget-one
concession with normal execution and replay the completed batches. The new
adapter test repeats both answer paths with binary checkpoints. Two portable
foundation cases check the resulting characteristics or absent battlefield,
participation and empty stack through existing observation facts.

Focused verification passes 113 engine test executions (one overlapping
scope/number test) and all 31 adapter execution tests. This includes both new
engine tests, 57 subgame tests and 41 scoped-query tests. The five selected
portable cases, including both new cases and canonical Shahrazad, pass; all
14 subgame foundation cases pass too. Corpus validation accepts 1,105 cases
in six suites. The binaries contain 570 engine tests and 137 adapter tests.

The build plus two new engine tests took 49.21 wall / 135.47 user seconds;
the tests finished in 16.31 wall seconds. Scope and subgame groups took
0.68 / 1.11 and 2.27 / 4.21. Rebuilding and running the adapter execution group
took 14.40 / 24.99. Selected portable and subgame runs took 2.77 / 2.43 and
4.36 / 4.05. Affected-package Clippy passed in 22.24 / 44.36, normal
game-core/structure checks in 12.91 / 13.78 and the staged CLI build in
7.58 / 11.60. Formatting and `git diff --check` pass. These `time -lp` debug
samples do not establish production performance. No validation process remains
running.

Keep departed-chooser handling open. CR 800.4g requires selection of another
chooser for a non-payment choice; CR 800.4f's unpaid-cost result does not apply.
Represent that selection without changing the resolving ability's controller,
source or prior choices. A surviving chooser and an unavailable source, covered
here, do not prove that replacement procedure. Other choice kinds, scoped-access
enforcement, setup/return policies and final admission remain open.

Review 132 added Rust test identities at the combined inventory gate: this
increment adds two engine tests and one adapter test. It adds no wire fields,
rule operations or compliance fact kinds. Keep aggregate artifact publication
and the full workspace gate deferred. Main, other worktrees and deployment
remain unchanged.

## Replace a departed number chooser

Implemented the two decisions required by CR 800.4g–h for stored-integer
resolution choices. After the original controller leaves, the next surviving
player in turn order selects an answerer. That player can select themself.
The selected player then answers the original number question. A further
departure refreshes the selection or reopens it if the answerer leaves.
The ability retains its original controller, source and activation choices.
Payment decisions keep their separate unpaid-cost rule.

`PlayerChoicePurpose` replaces the optional target-choice payload with explicit
sacrifice, target-chooser and resolution-number continuations. The existing
decision router, hash and checkpoint codec carry those values. Private field 3
adds the number continuation; fields 1–2 and the old purpose hash tags retain
their encodings. Keep this within the unpublished state-42 migration. No new
IR operation or public compliance fact is needed.

The adapter now retains a number decision returned from a player selection.
Its source matcher uses scoped engine access to the current retired resolving
ability, so a source alias can identify the choice after the stack object leaves.
It does not search arbitrary historical abilities or another game's objects.

Two engine tests cover root and child play, accept/cancel, further departures
during selection and after selection, stale answers, retry identity, budget-one
concessions and checkpoint/replay. The source returns to its surviving owner;
accepting the answer still changes that source's characteristics. One portable
foundation case repeats chooser departure with the source exiled. The adapter
test covers acceptance and cancellation with binary checkpoints before and
after selection. Existing scope and wire tests also cover the new accessor and
typed purpose payloads.

Focused validation passes: eight departure-resolution tests, 41 scoped-query
tests, six opponent-choice neighbors, 57 subgame tests, seven wire tests and
32 adapter execution tests. All six selected portable cases and 14 subgame
foundation cases pass. Corpus validation accepts 1,106 cases in six suites.
The binaries contain 572 engine tests, 132 wire tests and 138 adapter tests.
All-target/all-feature Clippy for the affected packages, normal game-core and
structure checks, formatting and `git diff --check` pass.

The final affected test build took 30.62 wall / 130.09 user seconds. The departure
group took 103.82 / 192.65; it restores and replays at decision boundaries and
each budget-one concession slice. Scope and subgame groups took 1.21 / 1.80 and
2.95 / 5.60. Clippy took 27.13 / 58.79, normal checks 21.85 / 36.08 and the staged
CLI build 10.03 / 15.12. Selected portable cases took 3.50 / 2.82 and the subgame
foundation group 4.95 / 4.59. These `time -lp` debug samples include concurrent
host load and do not establish production performance. No validation process
remains running.

Review 135 added Rust test identities at the combined inventory gate, including
two engine tests and one adapter test here.
The departed-chooser work here covers stored-integer questions whose original
chooser is the ability controller. Other non-payment choice kinds, opponent
eligibility, scoped-access enforcement, variant setup/return and hosted running
work remain open. Keep final admission, aggregate publication and the full
workspace gate deferred. Main, other worktrees and deployment remain unchanged.
