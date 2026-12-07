# MTG Data Model Implementation Tracker

Status: active

## Goal

Replace the vertical slice's narrow Magic state with the reconciled base model
while preserving its working game, replay, checkpoint, projection, and protocol
paths. The base structures must represent later rules without claiming that the
engine executes those rules yet.

Use [Audit Reconciliation](reconciliation.md) as the model boundary and
[Game State](../game-state.md) as the document that will receive the final
storage design. The chapter reports remain the requirements index.

## Working rules

- Keep one production domain model. Do not maintain legacy and complete Magic
  state models as independent execution paths.
- Make unsupported behavior fail through typed capability checks.
- Keep domain state independent from Protobuf, viewer DTOs, caches, and storage
  records.
- Preserve a green vertical slice after each migration phase.
- Prefer standard-library collections and project-owned types until a measured
  need supports another dependency.

## Phase 1: Storage and patterns

Status: Complete

Use [Storage and Rust Patterns](storage-and-patterns.md) before changing domain
types. It assigns one storage owner and one implementation pattern to every
base-model family.

The document must settle these choices:

1. **Storage layers:** process-shared immutable cardpack data, authoritative
   match state, rebuildable indexes and caches, connection-owned projection
   state, committed event history, and durable Protobuf records.
2. **Entity storage:** typed dense or generational arenas for components,
   objects, effects, relations, LKI, game instances, and flows. State whether
   Vizier uses an explicit entity model or a general ECS and explain entity
   composition, lookup, deletion, and stale-ID behavior.
3. **Concrete data:** plain structs and enums for authoritative records. State
   where tagged unions, state machines, typed bags, ordered containers, and
   schema-backed extension records apply.
4. **Traits:** name each trait boundary and its ownership rules. Distinguish
   game-neutral algorithms, reducers, queries, projections, codecs, and
   registered mechanic handlers from stored entities. Decide whether any trait
   object may enter authoritative state or a snapshot.
5. **Extensibility:** versioned registries for semantic vocabularies and handler
   capabilities, plus the boundary between core fields and extension records.
6. **Mutation:** event proposals, committed events, the canonical reducer,
   transactions, and derived-index invalidation.
7. **Serialization:** canonical hashing, private snapshots, committed replay,
   projected views, and client handles. Protobuf remains a boundary format.
8. **Crate ownership:** place reusable arena and transaction machinery in
   `vizier-core`, Magic records and systems in `vizier-magic`, immutable compiled
   definitions in `vizier-content-magic`, and wire adapters in `vizier-protocol` or
   Magic's protocol adapter.

Include a matrix with these columns:

| State family | Canonical owner | In-memory representation | Behavior pattern | Serialized form | Derived indexes |
|---|---|---|---|---|---|

The design must also record rejected options. At minimum, compare a full ECS,
trait-object entities, tagged entity roles in typed arenas, and schema-backed
component records.

Exit gate: every reconciled base category has one storage owner, Rust pattern,
mutation path, serialization boundary, and crate owner. No implementation task
depends on an unresolved choice between traits, enums, arenas, ECS storage, or
extension records.

## Phase 2: Freeze the domain design

Status: Complete

Update [Game State](../game-state.md) from the Phase 1 decisions and the audit
reconciliation. Define field-level records and invariants for:

- game instances, concurrent flows, and deterministic scheduling;
- definitions, registries, components, objects, roles, and ownership bindings;
- regions, ordered region containers, effects, relations, and LKI;
- characteristics inputs, counters, statuses, designations, and mana lots;
- turns, priority, combat, triggers, execution, decisions, and continuations;
  and
- knowledge, extension records, allocator state, canonical hashing, and viewer
  handles.

Resolve the four required changes named in the reconciliation: flow storage,
ordered zone containers, dynamic owner bindings, and canonical relation and
provenance records.

Exit gate: the design names each authoritative field, owner, lifetime, identity,
validation rule, hash status, visibility class, and zone-change retention rule.

## Phase 3: Core storage

Status: Complete

Implement the storage foundations without adding new card behavior:

- checked scalar and identity types;
- typed dense and generational arenas with deterministic allocation state;
- immutable semantic registries and dense runtime ID remapping;
- game-instance, flow, region, and ordered-container stores;
- component, object-role, effect, relation, and LKI arenas; and
- structural validation plus canonical traversal.

Tests must cover stale IDs, allocation replay, unique region membership,
component conservation, container order, flow ownership, relation endpoints,
and encode/decode validation.

Exit gate: Rust can construct, validate, hash, clone for tests, and snapshot a
minimal two-player state using only the new storage model.

## Phase 4: Semantic state

Status: Complete

Move compiled definitions and mutable Magic facts onto the new stores:

- complete faces, mana-cost expressions, colors, supertypes, card types,
  subtypes, abilities, and numeric characteristic expressions;
- copy and face profiles, permanent status, counters, damage, designations,
  attachments, and other typed relations;
- semantic mana units with restrictions, riders, expiry, source, and payment
  provenance; and
- effect, trigger, permission, restriction, and characteristic-derivation
  inputs.

The reference characteristic evaluator should read these inputs without a
cache. The cardpack must stop reducing definitions to `Land`, `Creature`, or
`Instant` variants.

Exit gate: every card in the current fixture pack loads into the complete
definition model, and the engine derives the characteristics used by the slice.

## Phase 5: Transitions and execution

Status: Complete

Replace card-specific mutation paths with the common execution structures:

- generic zone-change proposals and committed batches with new object identity,
  simultaneous changes, LKI, retained links, and provenance;
- semantic counter, mana, life, damage, draw, status, relation, and stack
  events;
- turn, phase, step, priority, pending-trigger, and boundary-work state;
- transactions, rollback, decisions, continuations, and deterministic RNG; and
- stack spell and ability roles stored in the object arena.

Implement only the behavior needed by the current slice, but run it through the
general structures. Remove index-based client intentions and legacy mutation
events as their replacements land.

Exit gate: direct execution of the initial Magic scenario produces the expected
semantic results on the new reducer with no legacy `CardObject`, `StackKind`,
aggregate `ManaPool`, or raw stat-modifier state.

## Phase 6: Boundary schemas

Status: Complete

Version the Protobuf families for:

- private authoritative snapshots and in-flight checkpoints;
- committed events and replay batches;
- projected snapshots and projected events; and
- commands and decisions that use viewer-scoped handles.

Add domain validation, canonical hash coverage, unknown-field and bounds tests,
and projection redaction tests. Do not retain unpublished vertical-slice codecs
or speculative compatibility readers.

Exit gate: snapshot restore and event replay reproduce the same new domain
state and hashes, while both players receive correct projected information.

## Phase 7: Vertical-slice migration

Status: Complete

Run the existing card pack and scripted game through every production path:

1. direct command execution;
2. private snapshot checkpoint and restore;
3. committed-event replay;
4. text-format scenario execution;
5. protocol framing and duplicate-command handling;
6. disconnect and resume; and
7. both player projections.

Remove legacy domain, reducer, codec, and fixture adapters after all paths use
the new model. Record any intentional event or hash version change in fixtures.

Exit gate: workspace tests and strict Clippy pass, the scenario reaches the same
game result in every mode, replay hashes agree, private facts stay redacted, and
the old execution model has no production callers.

## Phase 8: Complete-game simulation

Status: Complete

The retained combat-and-spell and empty-library scenarios begin with complete
match setup and exercise commands, checkpoints, semantic replay, text fixtures,
protocol frames, and both player projections.

Extend the migrated slice until the engine can play a legal two-player Magic
game from match setup to a terminal result. Use the production command, decision,
event, reducer, and turn-procedure paths. Test code may supply player choices,
but it must not mutate game state after setup.

The slice must support:

- match setup that gives each player 20 life, initializes the ordered test
  libraries and opening hands, chooses the starting player, and records each
  player's opening-hand decision;
- the standard turn, phase, step, active-player, and priority state, including
  the first-turn draw rule for a two-player game;
- enough land play, mana payment, casting, resolving, and permanent behavior to
  play the test decks;
- creature attacks, blocker declarations, combat damage, and damage from
  spells;
- life changes that can reduce a player below zero; and
- terminal checks that make a player lose at zero or less life or when that
  player attempts to draw from an empty library.

Add at least two deterministic end-to-end scenarios. One game must include
combat damage and spell damage before a player loses with zero or less life.
Another game must end when a player attempts to draw from an empty library.
Each scenario must begin through match setup with both players at 20 life and
reach its result through legal player commands and engine-managed transitions.

Run both scenarios through direct execution, snapshot restore, committed-event
replay, text-format fixtures, protocol framing, and both player projections.
Check the winner, loss reason, final life totals, event sequence, canonical
hash, and hidden-information boundaries. The engine must reject further game
commands after recording the terminal result.

Exit gate: the two complete-game scenarios produce the same terminal result and
canonical hash in each execution mode, workspace tests and strict Clippy pass,
and no test-only state mutation bypasses the production rules pipeline.

## Later work

After the complete-game slice, split the remaining baseline plan into focused
trackers:

1. remaining casting, activation, cost, decision, and two-player combat
   families;
2. triggers, state-based actions, continuous effects, replacement, and
   prevention;
3. multiplayer topology, player departure, team policies, and multiplayer
   combat;
4. copying, complex layouts, Commander, Planechase, Archenemy, draft, restart,
   and subgames;
5. Oracle compiler growth, cardpack coverage, conformance, fuzzing, and
   determinism; and
6. durable storage, match actors, network service, browser integration,
   operations, and release hardening.

Each tracker should add mechanics by dependency frequency and keep unsupported
cards out of admitted decks until their complete behavior passes conformance.
