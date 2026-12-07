# Audit Reconciliation

Status: historical

## Result

The chapter audits agree on the main model boundaries. This document resolves
their naming and ownership conflicts. It supplies the canonical input for the
next implementation plan; it does not set implementation order.

## Canonical topology

Keep game instances and game flows as separate identity domains. A game
instance isolates a main game, subgame, or restarted game. A flow owns one turn
schedule, stack, priority window, combat record, and range-of-influence
snapshot. Grand Melee can run several flows inside one game instance.

```rust
struct MagicState {
    instances: Arena<GameInstanceId, GameInstanceState>,
    components: Arena<CardComponentId, CardComponentState>,
    objects: GenerationalArena<ObjectId, ObjectState>,
    effects: GenerationalArena<EffectId, EffectState>,
    relations: GenerationalArena<RelationId, RelationState>,
    last_known: Arena<LastKnownId, LastKnownState>,
    records: RecordStore,
    scheduler: FlowScheduler,
}

struct GameInstanceState {
    parent: Option<SuspendedParent>,
    players: DenseMap<PlayerId, PlayerState>,
    teams: DenseMap<TeamId, TeamState>,
    regions: Arena<RegionId, RegionState>,
    flows: Arena<FlowId, GameFlowState>,
    knowledge: KnowledgeState,
    execution: ExecutionState,
}

struct GameFlowState {
    turn: TurnMachineState,
    stack: StackState,
    priority: PriorityState,
    combat: Option<CombatState>,
    range: InfluenceSnapshot,
}
```

`FlowScheduler` records runnable `(GameInstanceId, FlowId)` pairs and their
stable order. Starting a subgame suspends the originating flow. Other flows in
the parent instance remain governed by their variant policy.

## Regions and ordered containers

`RegionState` owns one Magic zone instance. Some command-zone objects also
belong to an ordered planar, scheme, or Attraction pile. Model those piles as
region-owned containers instead of flattening them into region membership or
using unordered partitions.

```rust
struct RegionState {
    id: RegionId,
    address: ZoneAddress,
    loose_objects: Vec<ObjectId>,
    containers: Arena<RegionContainerId, RegionContainerState>,
    identity_epoch: u64,
}

struct RegionContainerState {
    id: RegionContainerId,
    kind: RegionContainerKind,
    order: RegionOrder,
    visibility: VisibilityPolicy,
    objects: Vec<ObjectId>,
    identity_epoch: u64,
}

struct ObjectLocation {
    region: RegionId,
    container: Option<RegionContainerId>,
}
```

An object occurs in either `loose_objects` or one container. Its reverse
location must agree. Face-down exile groups that need membership but no rules
order use an unordered container. Each flow owns a stack region whose contents
use the same object arena.

## Definitions, vocabularies, and characteristics

The cardpack owns immutable card, face, token, emblem, ability, cost, selector,
and program definitions. Merge the chapter sketches into one definition model.
Chapter 6's `AbilityDefinition` supplies the common ability record; the compiler
lowers Chapter 7 keyword forms into that record.

Closed control grammar uses Rust enums. The set includes zones, phases, steps,
object roles, effect layers, transaction stages, event families, and decision
shapes.

The frozen ruleset owns versioned registries for card types, supertypes,
subtypes, keyword abilities, keyword actions, counter kinds, designations, and
rule tags. Registry definitions bind each ID to its semantics and required
capability. `SubtypeDef` carries a set of applicable families because one
subtype may serve more than one card type. Closed enums do not use a catch-all
`RulesDefined` variant.

Definitions, copy state, face or cast profile, counters, designations, and live
effect contributions form the authoritative inputs to characteristic
derivation. Authoritative state stores no current-characteristics cache and no
raw power or toughness modifier.

## Components, objects, and ownership

One physical card uses one `CardComponentId` across zone changes. Each rules
existence uses a generational `ObjectId`. The object arena includes zone cards,
permanents, spells, tokens, spell copies, stack abilities, and emblems.
`ObjectRole` owns role-specific state.

Rules ownership is fixed for most components. Single-deck Planechase binds card
ownership to the planar controller, so the component record needs a typed
ownership binding:

```rust
enum ComponentOwner {
    Player(PlayerId),
    Binding(OwnerBindingId),
}
```

The component origin still records the deck registrant or player who supplied
the card. Commander designation, control, and effective rules ownership remain
separate facts. One ownership query resolves bindings; an event captures the
effective owner at its observation point.

Spells and stack abilities use `ObjectId`. Remove the independent `StackId`
identity and card-specific `StackKind`. A stack-ability role refers to an
`AbilityInstanceId`; spell and ability roles own costs, payments, modes,
variables, targets, and divisions. The stack region owns order, while
`StackState` owns resolution progress.

## Effects, relations, and modifiers

The effect arena stores continuous, replacement, prevention, delayed-trigger,
scheduled, permission, restriction, and query-override instances. One-shot
effects propose events and leave no persistent effect record. A static ability
contributes to characteristics or rules queries from live state; it receives an
`EffectId` only when it captures values, tracks duration, or consumes uses.

The relation arena owns first-class edges such as attachments, pairing,
protectors, goad links, and creator relations:

```rust
struct RelationState {
    id: RelationId,
    kind: RelationKind,
    from: RelationEndpoint,
    to: RelationEndpoint,
    source: RulesSource,
    created_at: Timestamp,
    duration: Duration,
}
```

Derived indexes may map either endpoint to relation IDs. A control-changing
effect stays in the effect arena and contributes to the controller query; the
relation arena does not store a second current controller.

## Events and provenance

Replace card-specific movement and stat events with semantic proposals and
committed occurrences. The event vocabulary must preserve simultaneity,
replacement history, cause, rules source, old and new object identities, last
known information, visibility, and parentage.

```rust
enum RulesSource {
    Object(ObjectReference),
    Ability(AbilityInstanceId),
    Rule(RulesTag),
    Format(FormatRuleId),
}

enum CauseRef {
    Command(ClientCommandId),
    Event(EventSeq),
    Action(ActionOccurrenceId),
    Rule(RulesTag),
}

struct EventProvenance {
    source: RulesSource,
    cause: CauseRef,
    parent: Option<EventSeq>,
    transaction: TransactionId,
}
```

Zone-change triggers consume committed transition records with pre-transition
LKI. State-based actions inspect one pre-batch state, commit simultaneous
results, collect triggers, and repeat to a fixpoint. Counters, life, damage,
draws, costs, and random operations keep distinct event families even when one
operation leads to another.

## Core fields and extension records

Core state owns identity, location, effective ownership, control inputs,
characteristic inputs, counters, statuses, relations, effects, turn flows,
execution, RNG, and knowledge. Designations, permissions, relations, and typed
progress records cover reusable mechanics.

Extension records store registered variant payloads such as Commander totals,
planar contexts, dungeon progress, and draft annotations. They cannot duplicate
a core fact or store JSON, opaque bytes, card-name keys, or native pointers.
Each schema declares field types, visibility, hashing, migration, and access
capabilities.

## Authoritative and projected schemas

Rust domain types own semantics. Protobuf provides separate families for
private snapshots, committed events, projected snapshots, projected events,
and client commands. Decoders validate private messages into domain state.

Clients send viewer-scoped handles for runtime entities. The server resolves
those handles to authoritative object, ability, effect, and definition IDs
under the viewer's knowledge policy. Player projections may materialize visible
current characteristics, while authoritative snapshots encode their derivation
inputs.

## Base model boundary

The implementation plan must include these base categories before it expands
card coverage:

- pinned configuration, participant topology, game instances, flows, and the
  deterministic flow scheduler;
- frozen definitions and versioned semantic registries;
- components, generational objects, roles, ownership bindings, regions, and
  ordered region containers;
- complete characteristic inputs, counters, statuses, designations, effects,
  and typed relations;
- semantic events, transition batches, LKI, rules sources, causes, and event
  provenance;
- turn scheduling, priority, combat, pending triggers, state-based actions,
  decisions, continuations, transactions, and deterministic RNG;
- mana lots, cost expressions, locked costs, and payment provenance; and
- knowledge, private snapshots, projected views, replay records, allocator
  state, canonical hashing, and typed extension records.

The first slices can reject unimplemented keyword programs, casual variants,
special actions, and effect templates through capability checks. Their decoded
state shapes and semantic IDs must remain valid without card-specific branches.

## Required changes to the existing design

The next plan must amend [Game State](../game-state.md) in four places:

1. replace one stack and turn per game instance with a flow arena and scheduler;
2. add ordered containers inside regions;
3. replace fixed component ownership with a typed ownership binding; and
4. add the relation arena plus canonical source, cause, and provenance types.
