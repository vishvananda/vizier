# Transition to internal and recipient engine state

Status: active

Scope: accepted direction; phased implementation plan, 10 September 2026

## Objective and scope

Provide two serializable forms of the engine: exact internal execution state and
recipient information state. The bot owns the recipient form, advances it from
observations and branches it for search using the existing production rules.
The recipient form includes private information this player may see; it is not
a single public view shared by every seat.

This plan supersedes the reconstruction and history assumptions in the earlier
[generic-state design](bot-generic-state.md) and
[interoperability review](bot-state-interoperability.md). Their source audits and
implemented components remain useful. This is a migration plan, not a claim
that either complete new checkpoint contract is already implemented.

Card definitions, authoring, compiler lowering and compiled card programs remain
unchanged during this transition. The work belongs in state/checkpoint,
observation, construction and search infrastructure. Card workers can continue
publishing against the existing engine and content contracts.

## Contracts

### Internal form

An internal checkpoint restores the concrete engine, including hidden identities
and order, RNG state, rules-bearing history, effects, pending work and execution
fences. Restoring against the same compatible rules/content must reproduce
future execution for the same commands. Runtime caches may be rebuilt; all
inputs needed to rebuild them must be available before execution resumes.

Reuse and audit the existing checkpoint codec and production state. Do not
introduce a competing internal state model or a second event reducer.

### Recipient form

A recipient checkpoint restores rules-complete information state: current
permitted facts, unknowns and constraints, retained rules context and optional
accumulated observer memory. It carries no authoritative hidden assignments,
RNG state or private allocator/identity correlations.

A fresh checkpoint derived from current internal state must always be usable
for the engine's supported rules, without requiring prior observations. It
includes the recipient's current entitlements, such as their own hand and
currently inspectable cards. It may be weaker than a checkpoint accumulated
from the full observation history. Missing optional memory broadens uncertainty;
missing required rules context is an implementation defect, not weaker play.

Hidden rules-bearing values remain unknown with sufficient constraints and
semantic context to continue consistently. They are not zeroed or dropped.
A finite sample of worlds is a search approximation, not the checkpoint's
complete semantics. In particular, never claim the true world remains in a
finite sample; it must remain compatible with the underlying information state.

The final contract is comprehensive for the supported production rules. During
migration, publish explicit partial capabilities and refusals. Do not label the
partial replacement generally usable until its required coverage passes.

### Observations and transitions

An initial recipient state plus a complete ordered recipient observation stream
is sufficient to construct current recipient state. Observations include all
permitted rules-bearing outcomes and knowledge updates, not only command names,
UI log strings or deltas to visible card statistics.

Use typed audience-scoped observations with session, schema, recipient sequence,
revision/batch boundaries and compatible rules/content identity. Avoid exposing
private event-counter gaps. Preserve observable identity continuity, but break
hidden tracking links when rules/visibility require it. Represent concealed
outcomes without publishing their values. Corrections, duplicate delivery,
reordering and gaps need explicit handling.

Retain the full permitted stream initially for replay and diagnosis. Incremental
processing and recipient checkpoints avoid replaying it for every decision.
Actual observations and simulated observations use the same knowledge-update
semantics but separate sessions and provenance; simulation cannot modify the
live recipient state or submit fabricated authoritative results.

### Rules history versus knowledge

Retained rules facts include usage counters, effect durations, previous choices,
source LKI, payments, turn/combat history and pending continuation context.
Record them even when only a card played later could query them. Retention is
based on supported rule consumers, not a fixed number of turns or only currently
active effects. Some facts last a step; others last the game.

Observer memory includes previous reveals and known positions. Its accumulator
maintains certainty/constraints as cards move, become indistinguishable or are
randomized. Probabilistic beliefs and opponent modeling sit above those facts.
A fresh snapshot may lose optional remembered information but must retain
currently permitted facts and all necessary rules context. A reconnect with a
gap either restores a complete checkpoint or explicitly restarts from a fresh,
weaker checkpoint; never pretend an incomplete stream retained full memory.

### Future-turn references

Engine turn identities are allocated when a turn begins, so a fact about a turn
that has not started cannot name one. A reference to a future turn is relative:
player P's k-th next turn, counting from the turn in progress and excluding it.
The count includes every turn P takes, including extra turns granted later, and
turns that are then skipped still count. This matches rules text such as "skip
your next turn" and "during your next upkeep". It is also stable when the
recipient allocates different turn identities, and discloses nothing private.

When a referenced turn begins, the reference resolves to that turn's identity.
Every other reference to P's future turns shifts down by one. A reference to a
player who leaves the game expires with that player. The recipient graph and
checkpoint carry the relative form. No production state currently stores a
future turn, since skipped turns have no producer. Until a producer exists,
graph export rejects a turn identity beyond the current turn, as it does today.

## Shared execution architecture

```text
compiled cardpack ─────────── shared production rules machinery
                                      │
                  internal state <── commands/choices ── concrete branch
                       │                                  ▲
           permitted checkpoint / observations            │
                       ▼                                  │
              recipient engine ── constrained hypothesis ─┘
                       ▲                  │
                       └── permitted simulated observations
```

Two modes do not require every existing rules function to accept an `Unknown`
value. Initially keep the interpreter/reducer concrete: the recipient engine
owns constraints and constructs persistent independent hypothetical engines
through shared setup. When an action depends on unresolved information, branch
or sample consistently. Add a symbolic operation only if needed and with the
same production semantic owner; do not build a symbolic duplicate of Magic.

A branch retains its hidden assignment across transitions. Search sees only its
acting recipient's information and couples actions across indistinguishable
worlds. Candidate availability must not disclose a sampled secret. A real
observation conditions knowledge; a search hypothesis does not become live fact.

## Phases and acceptance gates

The [checkpoint baseline audit](recipient-checkpoint-audit.md) records current
Phase 0/1 source findings, evidence and outstanding nested coverage.

### Phase 0 — Inventory and ownership fence

Map production state fields and nested variants, transition readers, checkpoint
codec coverage and projection owners using the existing
[state ledger](bot-state-coverage.md) and [effect audit](bot-effect-state.md).
Add a historical-fact ledger with producer, consumer, visibility, retention,
expiry, reconstruction and test owners. Classify derived caches separately.

Define the two checkpoint envelopes and observation responsibilities in a design
review before changing wire formats. Specify version/capability negotiation,
bounds, content compatibility and behavior for absent fields. The
[envelope review](recipient-checkpoint-envelopes.md) records these decisions.

Exit: every inventoried family has an owner and explicit outstanding work;
no field is called optional merely because an importer does not support it.
Identify gaps in the internal checkpoint as well as the recipient projection.
This is an inventory gate, not a completeness certificate.

### Phase 1 — Exact internal checkpoint baseline

Audit existing engine/wire encode/decode paths, restoring full in-flight work,
effects, historical references, RNG and execution metadata. Reuse their existing
schema and migration owners. Repair omissions additively where possible.

Test save/restore at stable decisions and supported paused transactions against
uninterrupted execution, comparing subsequent events, legal decisions and
outcomes. Rebuild caches before settlement. Reject incompatible checkpoints
rather than guessing historical values. Include source departure, layered
lethal damage, combat history, paid costs and delayed work.

Exit: an explicit supported boundary matrix and exact continuation tests pass.
Existing authoritative execution and old supported saves remain compatible.
The audit's [continuation sweep](recipient-checkpoint-audit.md#continuation-sweep)
records that matrix and its named limits.

### Phase 2 — Complete permitted observation stream

Use the [observation boundary contract](recipient-observation-contract.md) for
source disclosure, knowledge operations, sequencing and hot-path constraints.

Build the typed recipient observation boundary alongside existing frontend
projections. Keep UI payloads compatible. Record observable transitions and
semantic retained facts sufficient to maintain rules state, plus reveal/look,
concealment, ordering and identity-continuity information for memory.

Add a rules-state observation reducer and replay harness using production types.
Do not replay resource payments or historical entry triggers to install facts.
Batch changes atomically before derived settlement. Specify initial observation
and reconnect behavior; require contiguous streams when claiming full replay.

Exit: live accumulation and replay agree at each supported decision. Hidden
state twins produce identical permitted records where the recipient cannot
distinguish them. Duplicate/gap/batch tests pass. Retain full stream fixtures.

### Phase 3 — Serializable recipient engine and fresh checkpoints

Finish native semantic object/effect/history/turn/choice closure, reusing current
reference graph and typed mappings. Add explicit unknown/constraint ownership
and a serializable recipient state. Implement both fresh export from internal
state and restore of accumulated recipient state.

Keep required rules history distinct from optional observation memory in the
schema. A fresh checkpoint is a valid conservative information state. The
exporter may read internal state to apply visibility, but cannot smuggle hidden
values through constraints, IDs, ordering or serialized continuation payloads.

Exit: recipient encode/decode preserves information state; fresh checkpoints
are usable without earlier events across the declared coverage. Full-history
knowledge refines the fresh state without losing any allowed true assignment.
Test current inspection rights separately from earlier reveals. Missing rules
facts reject partial implementations; missing memory alone does not.

### Phase 4 — Branchable public-mode execution

Expose recipient-mode operations for applying observations, restoring/checkpointing
and simulating actions. Reuse `SemanticSetup`, shared validators and the concrete
production engine for branch transitions. Construct effects and related objects
atomically before state-based actions. Resume choices without repayment/refund.

Implement constraint-consistent hidden sampling, persistent branch assignments,
fresh branch RNG and hypothesis-local opponent observations. Share information
keys across indistinguishable worlds; retain coupled decisions and reversible
choice sequences. Separate exact state semantics from bounded sampling/search.

Exit: projected concrete transitions agree with public-mode successors for
fixtures; hidden changes do not alter the bot's information or policy inputs.
Repeated draws, reveals and zone transitions remain consistent within branches.
No live-engine reference is available to search after permitted export.

### Phase 5 — Bot replacement and portable rollout

Connect the new recipient engine to search behind an opt-in path. Advance live
bot state incrementally; restore checkpoints and replay tails on reconnect.
Separate rules reconstruction failures, bounded search incompleteness and weak
evaluation in diagnostics. Keep the existing bot/default path during validation.

Run unchanged monster and starter decks, both seats, nonempty stacks, ability
choices and full duels. Require native/WASM parity, bounded transport/memory,
measured end-to-end deadlines and strength comparisons. Do not relax existing
budgets to conceal regressions. Roll out optionally before changing defaults;
remove old instruction-shape admission only after replacement coverage passes.

Exit: full required deck/capability suite and portable gates pass, with a concrete
rollback path. Completing reference export alone is not bot completion.

### Phase 6 — Phase and Forge adapters

Implement source observation adapters and source action bindings around the same
recipient engine. Plan to rebuild from full recipient-visible history; use
source snapshots only where their completeness is demonstrated. Foreign logs
may require engine-side instrumentation to satisfy the observation contract.

Keep content/ability mapping and rule-version compatibility explicit. Do not
parse foreign scripts or render strings during bot rules execution. Test paired
source/Vizier continuations and action translation, not board/evaluation equality.
If history is missing and no sufficient snapshot exists, refuse faithful import;
do not claim our fresh-checkpoint guarantee extends to an incomplete foreign view.

Exit: published source/version/capability matrix, replay fixtures and differential
transition tests. Broaden by semantic capability, not individual card-name hacks.

## Parallel card development and integration

- Card workers retain ownership of definitions, authoring/compiler paths,
  cardpack publication and card-specific conformance work. This migration does
  not change their schema or require annotations on each card.
- Engine-mode work remains in the isolated bot worktree. Own state mappings,
  checkpoint/observation codecs, construction, recipient runtime and bot tests.
  Coordinate small shared engine changes at their existing semantic owners;
  avoid mass renames or wholesale genericization of production state.
- New cards using existing primitives inherit representation support. A new
  primitive or historical query needs a state/observation coverage review and
  tests at that primitive's owner. Card work may continue on the existing path;
  the new bot reports the missing capability until implemented. This is temporary
  rollout isolation, not a permanent exception to recipient completeness.
- Pin content/rules revisions in fixtures and checkpoints. Rebase and run the
  combined card/engine gates at integration checkpoints. Changes to runtime
  contracts or budgets update `spec.md` and enforcement in the same code commit.
- Persisted codec versions may diverge on this branch. Bump state, event or
  checkpoint versions here as the transition requires, with local entries in
  `policy/version-migrations.json`; do not reserve numbers on main, where card
  publication keeps advancing them. At merge, renumber each bump above main's
  current value, rewrite the migration chain and rerun the compatibility gates.
- Place typed engine state/reducers in `vizier-magic`, wire codecs in the existing
  `vizier-magic-wire` owners, host delivery in host owners and policy/search in
  analysis owners. Keep compiler dependencies out of runtime. Add new modules
  by semantic responsibility; final names are chosen during the owning phase.

## Test layout, compatibility and completion

Follow the repository's 800/1,500-line file and 80/200-line function target/hard
limits and seven-parameter limit. Put codec round trips beside codec tests,
observation/replay tests beside recipient owners, construction tests beside
setup, and end-to-end fixtures in shared bounded test helpers. Avoid a single
large interop test module or a second card model in fixtures.

Use focused tests during edits and the existing format, library, workspace
Clippy and architecture gates before code commits. Add checkpoint-version and
observation-version fixtures, hidden-state twins, allocator renumbering,
knowledge refinement/forgetting, gap recovery and future-transition tests.
Never manufacture defaults for newly required history in old saves: migrate
from available evidence, restore a compatible engine, or report incompatibility.

The plan is complete when both engine forms round-trip, observations reconstruct
recipient state, every fresh supported recipient checkpoint is usable, search
uses only the recipient form with shared production transitions, and the bot's
required full-deck/portable gates pass. External adapters are a separate final
integration gate; card publication continues throughout.
