# Authoritative Game State Representation

Status: normative

## Purpose

This document defines the in-memory and serialized shape of a Vizier match. It
covers the game-neutral kernel and the Magic rules state. The type sketches show
semantic ownership; crate boundaries and field packing may change after
measurement.

The state model has five requirements:

1. preserve enough information to apply the pinned rules without consulting
   display text or client state;
2. distinguish a card definition, a physical card, and each runtime object that
   card becomes;
3. serialize, hash, replay, and resume a match at any supported suspension point;
4. project hidden information for each viewer without serializing authoritative
   records; and
5. accept new mechanics through typed, versioned records rather than adding a
   field to the root state for each card.

`MUST`, `MUST NOT`, `SHOULD`, and `MAY` are normative.

[MTG Storage and Rust Patterns](mtg-data-model/storage-and-patterns.md) fixes
the arena, trait, mutation, serialization, and crate patterns used by these
records.

## 1. State boundaries

Vizier separates four data domains:

| Domain | Owner | Lifetime | In the rules hash |
|---|---|---|---:|
| Definitions | Frozen ruleset and cardpack | Many matches | By content hash |
| Authoritative rules state | Match actor | One match or subgame | Yes |
| Derived indexes and caches | Match actor | Rebuildable | No |
| Viewer delivery state | Connection and projection service | Session/reconnect | No |

Definitions contain Oracle characteristics, faces, ability programs, token
definitions, rule operation schemas, and display sidecars. Live match records
refer to definitions by dense typed IDs. They MUST NOT copy names, Oracle text,
art, localization, or printing metadata into the match state.

Authoritative state contains each fact that can change a legal action, event,
choice, projection entitlement, outcome, RNG result, or future allocation. A
snapshot MUST contain this state plus the pinned version tuple.

Indexes and caches may duplicate facts for speed. The engine MUST rebuild them
from authoritative state, validate them in checked mode, and exclude them from
the canonical state hash.

Viewer delivery state contains public handles, acknowledged revisions, and
delta baselines. Rules code MUST NOT read it.

## 2. Identity and scalar domains

Each identity domain uses a distinct Rust newtype. The following list is the
minimum set, not a required integer width:

```rust
struct MatchId(u128);
struct GameInstanceId(u32);
struct FlowId { slot: u32, generation: u32 }
struct PlayerId(u8);
struct TeamId(u8);
struct SeatId(u8);

struct CardDefId(u32);
struct FaceDefId(u32);
struct CardNameId(u32);
struct TokenDefId(u32);
struct AbilityDefId(u32);
struct ProgramId(u32);

struct CardComponentId(u32);
struct OwnerBindingId(u32);
struct ObjectId { slot: u32, generation: u32 }
struct RegionId(u32);
struct RegionContainerId { slot: u32, generation: u32 }
struct EffectId { slot: u32, generation: u32 }
struct RelationId { slot: u32, generation: u32 }
struct AbilityInstanceId(u64);
struct TriggerId(u64);
struct DecisionId(u64);
struct ContinuationId(u64);
struct TransactionId(u64);
struct ActionOccurrenceId(u64);
struct DesignationOccurrenceId(u64);
struct CombatId(u32);
struct TurnId(u64);
struct LastKnownId(u32);
struct ObjectLineageId(u64);
struct RecordId(u32);
struct ViewHandle(u64);

struct EventSeq(u64);
struct StateRevision(u64);
struct Timestamp(u64);
struct RulesTag(u32);
struct StateSchemaId(u32);
struct OwnerBindingKindId(u32);
struct FormatRuleId(u32);
struct DesignationKindId(u32);
```

The implementation uses generic `DenseId<K>` and `EntityId<K>` representations
from `vizier-core`, with a distinct zero-sized key type for each domain above.
The expanded structs show the serialized fields, not permission to interchange
identity domains.

The engine MUST use checked numeric types for life, damage, power, toughness,
counters, mana amounts, choices, and iteration counts. Rust integer overflow,
wrapping, saturation, pointer width, and enum layout MUST NOT define game
semantics.

An arena ID includes a generation. A transition that destroys an object
invalidates its ID. A zone change that creates a new object allocates a new ID,
even when the same physical card component represents it.

### 2.1 Card and ability definitions

Card definitions live in the immutable cardpack, but runtime state cannot be
understood without their schema.

```rust
struct CardDefinition {
    id: CardDefId,
    oracle_key: OracleKey,
    layout: CardLayout,
    faces: ArenaRange<FaceDefId>,
    default_face: FaceDefId,
    color_identity: ColorSet,
    component_rule: ComponentRule,
    related: DefinitionLinks,
    deck_facts: DeckConstructionFacts,
}

struct FaceDefinition {
    id: FaceDefId,
    card: CardDefId,
    name: CardNameId,
    mana_cost: CostExprId,
    base_colors: ColorSet,
    color_indicator: ColorSet,
    type_line: TypeLine,
    rules_text: StringId,
    base_power: Option<NumberExprId>,
    base_toughness: Option<NumberExprId>,
    base_loyalty: Option<NumberExprId>,
    base_defense: Option<NumberExprId>,
    abilities: ArenaRange<AbilityDefId>,
}

struct AbilityDefinition {
    id: AbilityDefId,
    kind: AbilityKind,
    active_zones: ZoneSet,
    cost: Option<CostExprId>,
    condition: Option<PredicateId>,
    target_spec: Option<TargetSpecId>,
    program: ProgramId,
    capabilities: CapabilitySet,
    source_map: SourceMapId,
}
```

`TypeLine` stores supertypes, card types, and subtypes as typed IDs.
`DefinitionLinks` stores token, meld, partner, specialize, and other declared
definition relations. The layout and component rule describe how faces and
physical components combine; they do not reduce unusual cards to a front/back
flag.

`CardNameId` supplies canonical name equality for rules queries and points to a
display string sidecar. `rules_text` and source maps support display and
diagnostics. The compiled ability kind, selectors, costs, predicates, and
program own executable semantics. Runtime rules code MUST NOT parse display
fields.

The cardpack also stores token definitions, effect constants, rule tags, and
native operation IDs under stable schemas. Printing-specific collector data,
art, prices, and localized text remain in presentation sidecars.

A token definition contains the same typed name, mana, color, type-line,
numeric, face/layout, and ability fields needed to construct its base and
copiable characteristics. It also declares any creation-time choices. A token
copy stores captured `CopiableValues` on the runtime object instead.

## 3. Root topology

The match actor owns one `MatchState`. Magic supplies the `MagicState` payload.

```text
MatchState
├── MatchHeader and version tuple
├── deterministic allocators and RNG
├── seat and player bindings
├── MagicState
│   ├── game-instance tree, players, and teams
│   ├── card components, owner bindings, objects, effects, and relations
│   ├── per-instance regions, flows, knowledge, and execution
│   ├── per-flow stack, turn, priority, combat, and pending triggers
│   ├── deterministic flow scheduler
│   └── typed variant and extension records
├── canonical event cursor and event-chain hash
└── terminal result
```

```rust
struct MatchState<G> {
    header: MatchHeader,
    revision: StateRevision,
    next_event: EventSeq,
    allocators: AllocatorState,
    rng: RngState,
    participants: ParticipantState,
    game: G,
    result: GameStatus,
    event_chain_hash: ContentHash,
}

struct MagicState {
    root_game: GameInstanceId,
    instances: DenseArena<GameInstanceId, MagicGameInstanceState>,
    components: DenseArena<CardComponentId, CardComponentState>,
    owner_bindings: DenseArena<OwnerBindingId, OwnerBindingState>,
    objects: GenerationalArena<ObjectId, ObjectState>,
    effects: GenerationalArena<EffectId, EffectState>,
    relations: GenerationalArena<RelationId, RelationState>,
    last_known: DenseArena<LastKnownId, LastKnownState>,
    records: RecordStore,
    scheduler: FlowScheduler,
}

struct MagicGameInstanceState {
    id: GameInstanceId,
    parent: Option<SuspendedParent>,
    status: GameInstanceStatus,
    players: DenseMap<PlayerId, PlayerState>,
    teams: DenseMap<TeamId, TeamState>,
    player_ring: OrderedRing<PlayerId>,
    team_ring: OrderedRing<TeamId>,
    decision_authority: DenseMap<PlayerId, DecisionAuthority>,
    regions: DenseArena<RegionId, RegionState>,
    flows: GenerationalArena<FlowId, GameFlowState>,
    designations: DesignationSet,
    knowledge: KnowledgeState,
    execution: ExecutionState,
}

struct GameFlowState {
    id: FlowId,
    status: FlowStatus,
    turn: TurnMachineState,
    stack: StackState,
    priority: PriorityState,
    combat: Option<CombatState>,
    pending_triggers: VecDeque<PendingTrigger>,
    range: InfluenceSnapshot,
}

struct SuspendedParent {
    game: GameInstanceId,
    flow: FlowId,
    continuation: ContinuationId,
}

struct FlowScheduler {
    runnable: VecDeque<FlowAddress>,
    current: Option<FlowAddress>,
    next_ticket: u64,
}

struct FlowAddress {
    game: GameInstanceId,
    flow: FlowId,
}

struct InfluenceSnapshot {
    players: OrderedSmallSet<PlayerId>,
    teams: OrderedSmallSet<TeamId>,
    policy: RulesTag,
    captured_at: StateRevision,
}

struct MatchHeader {
    match_id: MatchId,
    root_game: GameInstanceId,
    engine_build: EngineBuildId,
    ruleset_hash: ContentHash,
    cardpack_hash: ContentHash,
    format_hash: ContentHash,
    extension_hashes: Vec<ContentHash>,
    rng_version: RngVersion,
    state_codec_version: CodecVersion,
    event_codec_version: CodecVersion,
}

enum GameStatus {
    InProgress,
    Ended {
        event: EventSeq,
        outcomes: Vec<PlayerOutcome>,
        reason: MatchEndReason,
    },
}

struct PlayerOutcome {
    player: PlayerId,
    result: WinLossDraw,
}

enum GameInstanceStatus {
    Running,
    Complete {
        event: EventSeq,
        outcomes: Vec<PlayerOutcome>,
        reason: GameEndReason,
    },
}

enum FlowStatus {
    Runnable { ticket: u64 },
    AwaitingDecision { decision: DecisionId },
    SuspendedBySubgame { child: GameInstanceId },
    Complete { event: EventSeq },
}
```

`AllocatorState` records generation tables, deterministic free stacks, and
monotonic ID counters. Future IDs affect events and continuations, so snapshots
and state hashes MUST include allocator state.

`event_chain_hash` binds the state to the committed event prefix. A snapshot
envelope stores the canonical state hash outside `MatchState`, avoiding a hash
that includes itself.

The scheduler runs one flow transition at a time in ascending ticket order. It
records each runnable `(GameInstanceId, FlowId)` pair once. A transition either
returns the flow with a new ticket, blocks it on a decision, suspends it for a
subgame, or completes it. Snapshot and hash traversal include queue order,
`current`, and `next_ticket`.

The root instance starts with one flow. Grand Melee and other variants may add
flows to the same instance. A rule that creates a subgame stores the parent
flow and continuation in `SuspendedParent`, suspends that flow, and schedules a
child flow. Other parent flows retain the status required by variant policy.
Each instance has separate players, zones, flows, effects, and knowledge.
Physical components remain match-owned and may acquire objects in a child game
according to the subgame rules.

## 4. Participants, seats, players, and teams

Account identity stays outside rules state. A seat binds an authenticated actor
to a player before the match, while effects may give another player authority
over that player's decisions.

```rust
struct ParticipantState {
    seats: Vec<SeatState>,
}

struct SeatState {
    seat: SeatId,
    player: PlayerId,
}

enum DecisionAuthority {
    SelfControlled,
    ControlledBy { player: PlayerId, source: ObjectReference },
}
```

Each game instance owns its player and team rings plus decision-authority map.
A ring retains stable order when a player leaves. A tombstone records the
departure event so APNAP order, turn ownership, and replay do not depend on
vector compaction.

```rust
struct PlayerState {
    id: PlayerId,
    participation: PlayerParticipation,
    life: GameInt,
    counters: CounterBag,
    designations: DesignationSet,
    mana_pool: ManaPool,
    regions: PlayerRegions,
    outside_game: OrderedSmallSet<CardComponentId>,
    turn_usage: PlayerTurnUsage,
}

enum PlayerParticipation {
    Playing,
    Lost { reason: LossReason, event: EventSeq },
    Conceded { event: EventSeq },
    Left { event: EventSeq },
}

struct PlayerRegions {
    library: RegionId,
    hand: RegionId,
    graveyard: RegionId,
}

struct PlayerTurnUsage {
    turn: TurnId,
    lands_played: GameInt,
    cards_drawn: GameInt,
    spells_cast: GameInt,
    life_gained: GameInt,
    life_lost: GameInt,
    attacks_declared: GameInt,
    special_actions: TypedCountSet,
}
```

`CounterBag` stores nonzero `(CounterKindId, GameInt)` pairs in stable tag
order. Life and counters stay separate because damage, life loss, poison, and
counter placement use different event and replacement rules.

`outside_game` contains match-owned components that the format lets a rule
bring into the game. It is not a Magic zone. Moving a component from that pool
creates its first runtime object and removes the component from the pool in one
transaction.

`PlayerTurnUsage` contains facts queried by the pinned ruleset. New mechanics
add a declared field to a versioned state record when the base set lacks a
matching semantic field. The engine MUST NOT add a card name or Oracle phrase
to this structure.

```rust
struct TeamState {
    id: TeamId,
    members: OrderedSmallSet<PlayerId>,
    participation: TeamParticipation,
    shared_life: Option<GameInt>,
    counters: CounterBag,
    designations: DesignationSet,
}
```

Rules that do not use teams leave the team arena empty. A format declares which
resources and outcomes belong to a team rather than a player.

## 5. Regions and Magic zones

The game-neutral kernel calls an ordered container a region. The Magic module
assigns zone semantics to regions.

```rust
struct RegionState {
    id: RegionId,
    game: GameInstanceId,
    kind: ZoneKind,
    scope: RegionScope,
    order: RegionOrder,
    base_visibility: VisibilityPolicy,
    loose_objects: Vec<ObjectId>,
    containers: GenerationalArena<RegionContainerId, RegionContainerState>,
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

struct RegionContainerRef {
    region: RegionId,
    container: RegionContainerId,
}

struct ObjectLocation {
    region: RegionId,
    container: Option<RegionContainerId>,
}

enum RegionScope {
    Shared,
    Player(PlayerId),
    Team(TeamId),
    Flow(FlowId),
}

enum ZoneKind {
    Library,
    Hand,
    Graveyard,
    Battlefield,
    Stack,
    Exile,
    Command,
    Ante,
}

enum RegionOrder {
    Unordered,
    TopAtEnd,
    TopAtStart,
    Cyclic,
}

enum RegionContainerKind {
    OrderedPile(OrderedPileKind),
    FaceDownGroup,
    Sprocket,
}
```

Each game instance creates the region instances required by its ruleset. A
standard Magic game creates one library, hand, and graveyard per player, plus
shared battlefield, stack, exile, command, and ante regions when the format
enables them. A subgame receives distinct regions under a new `GameInstanceId`.

`RegionState.loose_objects` owns the zone's base order. A region container owns
the order and visibility of a nested pile or group such as a planar deck,
scheme deck, Attraction deck, Contraption sprocket, or face-down exile group.
An object occurs in either `loose_objects` or one live container. Each object
stores `ObjectLocation`, and mutators MUST update both sides in one reducer
event. A derived position index may speed up removal but does not own order.

A container ID has meaning only with its parent `RegionId`. The engine uses
`RegionContainerRef` outside `ObjectLocation`, including commands, events, and
relations. Removing a container requires it to be empty and invalidates its
generation.

An unordered region still uses a deterministic storage order for encoding and
replay. Rules code MUST NOT use that storage order to choose an object.

The applicable `identity_epoch` advances when a shuffle or another rule action
breaks viewer-trackable identity. A container epoch governs objects inside the
container; the region epoch governs loose objects. Projection code uses it to
rotate hidden object handles. It does not erase knowledge that a rule says a
viewer retains.

A group of cards placed into a region in an unknown or random internal order
uses a typed `MoveGroup` in the event. The state stores the resulting order;
projected events hide that order from viewers who lack access.

Phasing does not move a permanent to another region. A phased-out permanent
stays on the battlefield and carries phased status.

## 6. Card components

A card component represents one physical card participating in the match. It
survives the zone changes that create new runtime objects.

```rust
struct CardComponentState {
    id: CardComponentId,
    owner: ComponentOwner,
    definition: CardDefId,
    origin: ComponentOrigin,
    current_object: Option<ObjectId>,
    designations: DesignationSet,
}

enum ComponentOwner {
    Player(PlayerId),
    Binding(OwnerBindingId),
}

struct OwnerBindingState {
    id: OwnerBindingId,
    game: GameInstanceId,
    kind: OwnerBindingKindId,
    effective_owner: PlayerId,
    source: RulesSource,
    changed_at: EventSeq,
    status: OwnerBindingStatus,
}

enum OwnerBindingStatus {
    Live,
    Retired { event: EventSeq },
}

enum ComponentOrigin {
    Deck { seat: SeatId, deck_slot: u32 },
    OutsideGame { source: OutsideGameSource },
    CreatedByRule { event: EventSeq },
    CarriedIntoRestart { event: EventSeq },
}

```

`definition` selects the immutable multi-face card definition. A chosen face,
cast alternative, face-down state, and copy effect belong to the runtime object
because they can change after the match starts.

Most components store `ComponentOwner::Player`. A shared planar deck and other
rules that bind ownership to a changing player use an owner binding. The
binding stores its current effective owner, policy kind, source, and last
change. The reducer updates that value through a semantic ownership event. An
ownership query resolves one binding and an observing event captures the
effective owner. Control remains a separate fact.

`ComponentOrigin` records the player, seat, or rule that supplied the component
and does not change with a binding. Tokens and copies of spells have no physical
component; their runtime representation records an owner under the applicable
rule.

`designations` holds component-persistent facts such as commander or companion
status. The commander designation uses the registered commander kind and a
`DesignationValue::Colors` color identity. It does not hold tapped status,
damage, counters, targets, or continuous modifications.

Each live component belongs to at most one runtime object. A merged permanent
may contain several components, and a melded permanent contains the two named
components. A zone change creates the required new object or objects and
updates each component's `current_object` link.

The component arena appends physical-card identities for the match lifetime and
does not reuse an ID. Tokens and virtual cards use object substrate records,
not component IDs. An owner binding remains live while a component, LKI record,
event, or extension record refers to it.

## 7. Runtime objects

`ObjectState` identifies one existence of a card, token, spell copy, ability,
permanent, or emblem. It combines a representation with a zone-specific role.

```rust
struct ObjectState {
    id: ObjectId,
    game: GameInstanceId,
    location: ObjectLocation,
    representation: Representation,
    role: ObjectRole,
    counters: CounterBag,
    designations: DesignationSet,
    provenance: ObjectProvenance,
    created_at: Timestamp,
    entered_location_at: Timestamp,
}

enum Representation {
    CardLike(CardLikeRepresentation),
    Ability,
    Emblem {
        definition: RulesTag,
        owner: PlayerId,
        source: ObjectReference,
    },
}

struct CardLikeRepresentation {
    substrate: CardSubstrate,
    face: FaceState,
    copy: Option<CopyState>,
}

enum CardSubstrate {
    Components {
        components: SmallVec<CardComponentId>,
        arrangement: ComponentArrangement,
    },
    Token {
        definition: TokenDefId,
        owner: PlayerId,
        created_by: ObjectReference,
    },
    Virtual {
        owner: PlayerId,
        kind: VirtualObjectKind,
        created_by: EventSeq,
    },
}

struct CopyState {
    copiable: CopiableValues,
    copied_from: ObjectReference,
    established_at: Timestamp,
    beneath: Vec<CopyState>,
}

enum ComponentArrangement {
    Single { component: CardComponentId },
    Merged { top: CardComponentId },
    Melded { result: CardDefId },
}
```

`CardSubstrate` records whether card-like data comes from physical components,
a token definition, or a rules-created virtual card or spell copy. `CopyState`
overlays copied values without erasing that substrate. `CopiableValues` is a
typed characteristic record captured under the copy rules. It is not a pointer
to the copied object's current characteristics. A copy effect that can end
keeps the older copy layers in `beneath`. When it ends, its layer is removed
and the layer below shows again.

```rust
enum ObjectRole {
    ZoneCard,
    Permanent(PermanentState),
    Spell(SpellState),
    StackAbility(StackAbilityState),
    Emblem(EmblemState),
}

struct PermanentState {
    base_controller: PlayerId,
    status: PermanentStatus,
    damage: DamageState,
    battlefield_timestamp: Timestamp,
}

struct PermanentStatus {
    tapped: bool,
    flipped: bool,
    phased: PhaseStatus,
    face_orientation: FaceOrientation,
}

struct EmblemState {
    controller: PlayerId,
}
```

The representation makes ownership queries explicit through a component,
token, virtual-card, stack-ability, or emblem record. The role determines
whether the object has a controller. Rules code MUST ask these typed APIs
instead of reading a nullable universal controller field.

`PermanentState.base_controller` records control before continuous
control-changing effects. The layer evaluator derives the current controller.
Spell, stack-ability, and emblem roles store their current controller.

Card-like representations use `FaceState` to record the current face,
face-down rules profile, transform state, and cast alternative. It uses IDs and
enums. The engine derives base, copiable, and current characteristics as
separate values:

```rust
struct CharacteristicViews {
    base: BaseCharacteristics,
    copiable: CopiableValues,
    current: CurrentCharacteristics,
}
```

Only inputs to derivation belong in authoritative state. The engine may cache
`current` with a complete dependency epoch.

Definitions, face and cast profiles, copy state, counters, designations, and
live effect contributions form the complete characteristic input set. A static
ability contributes from its live source without storing a second current
value. A lasting or perpetual modifier uses an `EffectState` whose selector can
bind to an object, component, or lineage and whose duration states the retention
rule. The model does not store raw power, toughness, type, color, ability, or
controller deltas on an object.

`ObjectProvenance` records the creating event, prior object, and rule-defined
tracking links that survive a zone change. It MUST NOT make a stale `ObjectId`
live again.

```rust
struct ObjectProvenance {
    created_by: EventSeq,
    prior_object: Option<ObjectId>,
    lineage: ObjectLineageId,
    retained_links: SmallVec<TrackingLink>,
}
```

## 8. The stack

Each game flow owns one stack region. The last loose object in that region is
the top item. `StackState` adds resolution state without copying the order.

```rust
struct StackState {
    region: RegionId,
    resolving: Option<ObjectId>,
}
```

The stack region uses `RegionScope::Flow` and accepts no nested containers.
Its scope must name the flow that owns `StackState`. A stack object belongs to
that flow until resolution, countering, or another zone transition retires it.

A spell object carries the choices fixed during casting:

```rust
struct SpellState {
    controller: PlayerId,
    cast_from: RegionId,
    cast_via: CastMethod,
    program: ProgramId,
    choices: StackChoices,
    cost: LockedCost,
    payment: PaymentRecord,
    cast_event: EventSeq,
}

struct StackAbilityState {
    instance: AbilityInstanceId,
    owner: PlayerId,
    controller: PlayerId,
    kind: StackAbilityKind,
    ability: AbilityDefId,
    source: ObjectReference,
    program: ProgramId,
    choices: StackChoices,
    activation_cost: Option<LockedCost>,
    payment: PaymentRecord,
    created_by: EventSeq,
}

enum StackAbilityKind {
    Activated,
    Triggered { trigger: TriggerId },
    ReflexiveTriggered { trigger: TriggerId },
}
```

`StackChoices` stores each mode, value of X, alternative or additional cost,
target occurrence, target set, division, and ordering choice. It preserves the
grouping required to check targets on resolution.

```rust
struct StackChoices {
    modes: SmallVec<ModeId>,
    variables: TypedValueSet,
    targets: Vec<TargetGroup>,
    divisions: Vec<DivisionAssignment>,
    ordered_objects: Vec<ObjectReference>,
}

struct TargetGroup {
    occurrence: TargetOccurrenceId,
    targets: Vec<TargetRef>,
    restriction: TargetSpecId,
}

enum TargetRef {
    Object(ObjectId),
    Player(PlayerId),
    Team(TeamId),
}
```

Mana abilities that do not use the stack emit events during their containing
transaction. They do not create a stack object.

## 9. Turn, phase, step, and priority

Magic stores turn progression per game flow. Timers submit policy commands and
do not advance this state themselves.

```rust
struct TurnMachineState {
    turn: TurnId,
    ordinal: u64,
    active_player: Option<PlayerId>,
    phase: PhaseKind,
    step: Option<StepKind>,
    step_ordinal: u64,
    cleanup_iteration: u32,
    upcoming_turns: VecDeque<TurnGrant>,
    skipped: OrderedSmallSet<ScheduledPart>,
    extra_phases: VecDeque<PhaseGrant>,
    history: TurnHistory,
}

struct TurnGrant {
    player: PlayerId,
    source: Option<ObjectReference>,
    created_at: Timestamp,
}

enum PhaseKind {
    Beginning,
    PrecombatMain,
    Combat,
    PostcombatMain,
    Ending,
}

enum StepKind {
    Untap,
    Upkeep,
    Draw,
    BeginningOfCombat,
    DeclareAttackers,
    DeclareBlockers,
    CombatDamage(CombatDamageStepKind),
    EndOfCombat,
    End,
    Cleanup,
}

enum CombatDamageStepKind {
    FirstStrike,
    Regular,
}

enum PriorityState {
    Unavailable { reason: NoPriorityReason },
    Window {
        holder: PlayerId,
        started_with: PlayerId,
        passed: OrderedSmallSet<PlayerId>,
        revision: StateRevision,
    },
}
```

The turn machine handles extra turns, skipped turns and steps, reversed turn
order, cleanup repetition, and a turn whose active player has left. The player
ring supplies the next participating player.

`passed` records consecutive passes in ring order. Casting, activating, or
taking a special action clears the pass set according to the rules. Resolution
and mid-resolution decisions set priority to `Unavailable`.

Only the scheduler's current flow may advance its turn, stack, priority,
combat, or boundary work. A flow blocked on a decision keeps these records and
leaves the runnable queue. The instance execution state prevents another flow
from observing its unpublished transaction. Resuming the decision commits or
rolls back that transaction, then returns the same flow to the queue with a new
scheduler ticket. A range-of-influence snapshot fixes which players and objects
that flow can affect at the boundary required by its variant.

## 10. Mana, costs, and payment

Mana units retain the facts that later rules can inspect.

```rust
struct ManaPool {
    units: SmallVec<ManaUnit>,
}

struct ManaUnit {
    kind: ManaKind,
    amount: GameInt,
    source: ObjectReference,
    produced_by: EventSeq,
    restrictions: SmallVec<ManaRestrictionId>,
    riders: SmallVec<ManaRiderId>,
    expires: ManaExpiry,
}
```

The engine may coalesce units only when all semantic fields match.

`LockedCost` keeps mana and nonmana components, alternatives, additions,
increases, reductions, minimums, chosen X, and the ordering used to calculate
the final cost. `PaymentRecord` maps each paid component to its source event or
object. The engine needs this provenance for effects that inspect how a spell
was cast or paid for.

## 11. Effects, triggers, and rule subscriptions

The effect arena stores runtime rule instances that have identity, duration,
consumption, or captured values. Static abilities may generate effect
candidates from their source object without allocating a permanent instance.

```rust
enum EffectState {
    Continuous(ContinuousEffect),
    Replacement(ReplacementEffect),
    Prevention(PreventionEffect),
    Permission(RuleQueryEffect),
    Restriction(RuleQueryEffect),
    DelayedTrigger(DelayedTriggerEffect),
    Scheduled(ScheduledEffect),
}

struct EffectHeader {
    id: EffectId,
    game: GameInstanceId,
    flow: Option<FlowId>,
    source: ObjectReference,
    controller: Option<PlayerId>,
    created_at: Timestamp,
    duration: Duration,
    program: ProgramId,
    captured: TypedValueSet,
}
```

A continuous effect adds selectors, layer parts, timestamps, dependency
read/write sets, and any rule-defined locked object set. A replacement or
prevention effect adds its event pattern, priority class, remaining shield or
uses, and replacement program. A delayed trigger records its event pattern,
trigger condition, expiry, and source snapshot policy.

```rust
struct PendingTrigger {
    id: TriggerId,
    ability: AbilityDefId,
    source: ObjectReference,
    controller: PlayerId,
    caused_by: EventSeq,
    captured: TypedValueSet,
    intervening_if: Option<PredicateId>,
    apnap_group: ApnapGroupId,
    visibility: VisibilityScope,
}
```

Pending triggers wait outside the stack until the next rule-defined placement
point. The trigger queue preserves occurrence order. APNAP ordering choices
produce events before the engine creates stack objects.

The state-based-action evaluator owns no card-specific mutable state. At a
priority boundary it computes candidates from the current state, commits the
simultaneous batch, repeats to a fixpoint, and then places waiting triggers.
An open continuation stores progress only if a bounded execution slice ends.

## 12. Relations, damage, designations, and combat

The relation arena owns each live rules relationship so both endpoints share
one fact. Attachments, pairing, protectors, goad, and creator links use this
arena. Control-changing effects stay in the effect arena.

```rust
struct RelationState {
    id: RelationId,
    game: GameInstanceId,
    kind: RelationKind,
    from: RelationEndpoint,
    to: RelationEndpoint,
    source: RulesSource,
    created_at: Timestamp,
    duration: Duration,
}

enum RelationKind {
    Attachment(AttachmentKind),
    Paired,
    Protector,
    Goad,
    Creator,
}

enum RelationEndpoint {
    Object(ObjectId),
    Component(CardComponentId),
    Player(PlayerId),
    Team(TeamId),
    Region(RegionId),
    Effect(EffectId),
}

struct DesignationSet {
    values: Vec<DesignationState>,
}

struct DesignationState {
    id: DesignationOccurrenceId,
    kind: DesignationKindId,
    value: DesignationValue,
    source: RulesSource,
    created_at: Timestamp,
    duration: Duration,
}

enum DesignationValue {
    Flag,
    Player(PlayerId),
    Team(TeamId),
    Object(ObjectReference),
    Component(CardComponentId),
    Color(Color),
    Colors(ColorSet),
    CardName(CardNameId),
    Number(GameInt),
}
```

Indexes from either endpoint to relation IDs are derived. The reducer checks
endpoint identity, game scope, relation-specific endpoint kinds, and duration
when it creates an edge. The engine checks current rule legality during the
state-based-action pass. Removing an edge invalidates its generation and emits
a semantic relation event.

Relation kinds form closed engine grammar. A ruleset update adds a new
fundamental relation kind and its endpoint contract. An extension record may
refer to relation IDs, but it cannot create an untyped edge or duplicate a core
relation.

```rust
struct DamageState {
    marked: GameInt,
    deathtouch_sources: SmallVec<ObjectReference>,
    last_marked_at: Option<EventSeq>,
}
```

Damage marked on a permanent stays distinct from loss of life and loss of
loyalty or defense counters. The damage event records lifelink, infect, wither,
combat status, excess damage, and prevention results; only facts needed by
future rules remain in `DamageState`.

The combat record exists from the beginning through the end of a combat phase:

```rust
struct CombatState {
    id: CombatId,
    phase_owner: PlayerId,
    defending_players: OrderedSmallSet<PlayerId>,
    stage: CombatStage,
    attackers: Vec<AttackerAssignment>,
    blockers: Vec<BlockerAssignment>,
    damage_step: DamageStepState,
}

struct AttackerAssignment {
    attacker: ObjectId,
    defender: DefenderRef,
    declared_at: EventSeq,
}

struct BlockerAssignment {
    blocker: ObjectId,
    attackers: SmallVec<ObjectId>,
    declared_at: EventSeq,
}
```

`DamageStepState` records whether first-strike damage occurred and any current
damage divisions that a player has locked. It does not retain a historical
damage-assignment order from an older rules release.

`DesignationSet` stores `DesignationState` values in occurrence order on the
game instance, player, team, component, or object that owns the fact. The frozen
designation registry fixes the allowed owner scope, value variant,
cardinality, visibility, and retention rule. Commander status stays on the
component; monarch and initiative stay on the player; chosen values stay on
their selecting object, effect, or extension record. A boolean field on an
object is appropriate only when the base rules define one stable object status.

## 13. Events and last known information

The durable event stream lives outside the state snapshot. `next_event` and
`event_chain_hash` bind the state to its stream position. An open transaction
carries an unpublished event batch.

A committed event contains its kind, sequence, affected identities,
before-and-after semantic facts, visibility scope, RNG references, and typed
provenance. The reducer must be able to apply it without parsing prose.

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

struct CommittedEvent {
    sequence: EventSeq,
    provenance: EventProvenance,
    visibility: VisibilityScope,
    kind: MagicEventKind,
}
```

Zone changes commit as one semantic batch when the rules move several objects
at once:

```rust
struct ZoneChangeBatch {
    transitions: Vec<ZoneTransition>,
    simultaneous: bool,
}

struct ZoneTransition {
    component_lineage: Vec<CardComponentId>,
    old_object: ObjectId,
    new_object: Option<ObjectId>,
    from: ObjectLocation,
    to: Option<ObjectLocation>,
    last_known: LastKnownId,
    retained_relations: Vec<RetainedRelation>,
}

struct RetainedRelation {
    old_relation: RelationId,
    new_relation: Option<RelationId>,
    kind: RelationKind,
    from: RelationEndpoint,
    to: RelationEndpoint,
}
```

The proposal builder observes one pre-batch state, allocates each new object,
and captures LKI before the reducer changes membership. The committed event
records final IDs, locations, container positions, effective owner at the
observation point, and relation retention. Zone-change triggers consume this
record instead of inferring a transition from the resulting state.

`MagicEventKind` keeps separate variants for zone-change batches, counter
changes, mana production and spending, life changes, damage, draw attempts and
draws, status changes, relation changes, effect lifecycle, stack actions, turn
progression, decisions, random operations, and game results. A reducer variant
contains the before-and-after values needed to reject an event applied to the
wrong base state. One event may cause another through `CauseRef`; it does not
collapse the caused event into an untyped payload.

Rules that refer to an object after it leaves use an `ObjectReference`:

```rust
enum ObjectReference {
    Live(ObjectId),
    LastKnown(LastKnownId),
}

struct LastKnownState {
    id: LastKnownId,
    game: GameInstanceId,
    lineage: ObjectLineageId,
    observed_at: EventSeq,
    location: ObjectLocation,
    effective_owner: PlayerId,
    role: LastKnownRole,
    characteristics: CurrentCharacteristics,
    object_status: LastKnownStatus,
    relationships: LastKnownRelationships,
    visibility: VisibilityScope,
}
```

The engine captures last known information at the observation point named by
the trigger or effect. The dense arena retains the immutable record for the
match lifetime; durable events that refer to it also encode the required LKI
value. A future snapshot compactor may remove unreachable records only under a
new codec and hash profile. A last-known record is a value snapshot and cannot
pass a live-object lookup.

## 14. Transactions, decisions, and continuations

Each game instance has one execution state because its flows share one
authoritative state and reducer. The scheduler may select a flow only while the
instance is `Ready`. A running transaction, boundary pass, open decision, or
subgame continuation records the owning flow. The actor accepts a player
command only at a command boundary or as the answer to the open decision.

```rust
enum ExecutionState {
    Ready,
    Running {
        flow: FlowId,
        transaction: TransactionState,
    },
    AwaitingDecision {
        flow: FlowId,
        transaction: TransactionState,
        decision: DecisionState,
        continuation: ContinuationState,
    },
    AwaitingSubgame {
        flow: FlowId,
        transaction: TransactionState,
        child: GameInstanceId,
        continuation: ContinuationState,
    },
    BoundaryWork {
        flow: FlowId,
        state: BoundaryWorkState,
    },
    Faulted {
        flow: Option<FlowId>,
        fault: EngineFault,
    },
}
```

`TransactionState` contains its `TransactionId`, initiating command, base
revision, undo journal, staged events, consumed replacement instances, event
proposal stack, and RNG checkpoint. No client observes staged state. A private
checkpoint and canonical hash cover an open transaction because its contents
affect future results.

```rust
struct DecisionState {
    id: DecisionId,
    kind: DecisionKind,
    subject: PlayerId,
    authority: PlayerId,
    schema: ChoiceSchema,
    context: DecisionContext,
    visibility: VisibilityScope,
    expected_revision: StateRevision,
}

struct ContinuationState {
    id: ContinuationId,
    program: ProgramId,
    instruction: InstructionId,
    frames: Vec<FrameState>,
    registers: TypedRegisterFile,
    live_objects: SmallVec<ObjectId>,
    proposal_state: Option<ReplacementPipelineState>,
    semantic_work: u64,
}
```

`ChoiceSchema` describes legal value kinds, cardinality, ordering, duplicates,
and option generation. The server may send a projected option list, but the
resume path regenerates or validates the answer against authoritative state.

The continuation stores only typed values that its verified program declared
live across suspension. A sandboxed rule module exports the same information
through its host-owned continuation schema. VM linear memory is not match
state.

## 15. RNG state

```rust
struct RngState {
    algorithm: RngVersion,
    key: SecretSeed,
    commitment: ContentHash,
    stream: u64,
    draw_position: u128,
}
```

Rules code requests randomness through typed operations such as shuffle,
uniform choice, random permutation, or weighted choice. Each operation records
its domain, position range, and result in the private event stream. The public
projection exposes only the result allowed by the rules.

The engine MUST include the RNG algorithm, key commitment, stream, and draw
position in snapshots and canonical hashing. It MUST keep the secret key and
future values out of player projections.

## 16. Knowledge and viewer projection

Knowledge records rules-granted access. Zone visibility supplies the baseline;
object and component grants add exceptions.

```rust
struct KnowledgeState {
    viewers: DenseMap<PlayerId, ViewerKnowledge>,
}

struct ViewerKnowledge {
    controlled_players: OrderedSmallSet<PlayerId>,
    object_grants: Vec<ObjectKnowledgeGrant>,
    component_grants: Vec<ComponentKnowledgeGrant>,
    region_grants: Vec<RegionKnowledgeGrant>,
}

struct ObjectKnowledgeGrant {
    object: ObjectId,
    facts: KnowledgeMask,
    source: ObjectReference,
    duration: Duration,
}
```

`KnowledgeMask` distinguishes existence, definition, face, characteristics,
position, order, and permission to inspect. A single public/private bit cannot
represent face-down exile, searched cards, controlled-player access, or known
top cards.

Projection state maps authoritative identities to `ViewHandle` values per
viewer and identity epoch. It stores the last acknowledged revision and delta
baseline for reconnects. Projection state sits outside rules state. A server
MUST persist enough delivery data to avoid reusing a hidden handle in a way
that leaks identity.

Spectators, logs, traces, rejected-command errors, and admin views use an
explicit viewer policy. None may serialize `MatchState` or `MagicState`.

## 17. Formats, Commander, and extension records

Format modules store state through registered schemas. Commander needs these
records at minimum:

```rust
struct CommanderState {
    command_zone_casts: DenseMap<CardComponentId, GameInt>,
    combat_damage: DenseMap<(CardComponentId, PlayerId), GameInt>,
}
```

The registered commander value in `CardComponentState.designations` owns
commander identity and color identity through zone changes. `CommanderState`
stores per-game counters. Combat-damage totals use commander component and
damaged player, not the current `ObjectId` or card name.

Planechase, Archenemy, day/night, monarch, initiative, dungeons, attractions,
and future mechanics use the same record system when their state does not fit a
base semantic type.

```rust
struct RecordStore {
    records: DenseArena<RecordId, ExtensionRecord>,
}

struct ExtensionRecord {
    id: RecordId,
    schema: StateSchemaId,
    owner: RecordOwner,
    fields: DenseTypedFields,
    status: RecordStatus,
}

enum RecordOwner {
    Game(GameInstanceId),
    Flow { game: GameInstanceId, flow: FlowId },
    Player { game: GameInstanceId, player: PlayerId },
    Team { game: GameInstanceId, team: TeamId },
    Region { game: GameInstanceId, region: RegionId },
    RegionContainer {
        game: GameInstanceId,
        container: RegionContainerRef,
    },
    Component(CardComponentId),
    OwnerBinding(OwnerBindingId),
    Object(ObjectId),
    Effect(EffectId),
    Relation(RelationId),
}

enum RecordStatus {
    Live,
    Tombstone { removed_at: EventSeq },
}
```

The frozen ruleset defines each field tag, type, cardinality, default,
visibility, hash behavior, migration rule, and capability that may read or
write it. `DenseTypedFields` stores values in schema order. It MUST NOT contain
JSON, `dyn Any`, native pointers, card-name keys, or module-owned byte blobs.

Allowed values include checked integers, booleans, fixed enums, semantic IDs,
object references, bounded lists, ordered sets, and nested records declared by
the same schema. A custom module changes a record through checked host events.

## 18. Derived indexes and caches

The engine may maintain these rebuildable structures beside the authoritative
state:

- object position by `(RegionId, ObjectId)`;
- objects by owner, controller, role, type, subtype, keyword, and status;
- relations in each direction and by kind;
- trigger candidates by event kind and source region;
- replacement and prevention candidates by event kind;
- continuous effects by layer and dependency fact;
- legal-action candidates by priority holder;
- current-characteristic results by dependency epoch; and
- projection dependencies by viewer and changed fact.

Each index declares its source facts and invalidation rules. Checked mode
rebuilds or scans the authoritative state and compares results. Snapshot loading
rebuilds indexes after it validates canonical records.

An index MUST NOT assign semantic order. Candidate selection sorts by the rule's
typed timestamp, APNAP position, priority class, or explicit sequence after the
index returns a complete set.

## 19. Canonical serialization and validation

The canonical encoder uses explicit stable tags, fixed integer domains, and
declared collection order. It includes:

- the full version tuple, game-instance tree, flows, and scheduler queue;
- live arena entries, generations, free stacks, and ID counters;
- participants, regions, containers, objects, components, owner bindings,
  effects, and relations;
- turn, priority, combat, pending triggers, knowledge, variant, RNG, and
  execution state;
- referenced last-known records and typed extension records; and
- event cursor, result, and event-chain hash.

It excludes immutable definition bytes, derived indexes, characteristic caches,
traces, metrics, wall-clock deadlines, sockets, account credentials, public
handles, and projected DTOs. Definition and module hashes bind immutable data.

The validator enforces these invariants before a snapshot enters production:

1. every typed ID belongs to the expected arena and generation;
2. each live object occurs in one region's loose list or one live container,
   and its reverse `ObjectLocation` agrees;
3. each container belongs to its enclosing region, uses a permitted kind and
   order, and contains no duplicate object;
4. each card component belongs to at most one object, and each representation
   names its components once;
5. each component owner binding exists, belongs to the required game, and
   resolves to a participating player when the rules require one;
6. every runnable scheduler entry names one runnable flow, queue entries are
   unique, tickets preserve queue order, and `current` agrees with execution;
7. each flow's stack region has matching flow scope, contains only spell or
   stack-ability roles, and names the resolving top item when one exists;
8. role-specific owner and controller data exists for each applicable object;
9. relation, combat, target, effect, trigger, and last-known references have
   valid generations, endpoint kinds, game scopes, and durations;
10. player and team rings contain each participating member in stable order;
11. the open decision, transaction, and continuation agree with the execution
   state, owning flow, program, revision, and authority;
12. definition and semantic IDs exist in the pinned cardpack or registry and
   require capabilities supplied by the ruleset;
13. extension records match the pinned schema, owner lifetime, and visibility
   contract;
14. numeric values fit their declared domains and collections stay within the
    ruleset's bounds; and
15. the snapshot envelope's canonical hash matches the decoded state, event
    cursor, and event-chain hash.

The reducer may pass through a rules-illegal position before the next
state-based-action boundary. Structural invariants still hold during that
transition. Snapshot validation distinguishes structural corruption from a
legal suspended position and from a position that must reach the next rules
fixpoint before a player receives priority.

## 20. Field contract summary

The `Hash` column states whether the canonical state hash covers the field or a
pinned content hash. The `Projection` column names the maximum exposure; the
knowledge policy may reveal less.

| Fact | Canonical owner | Identity and lifetime | Hash | Projection | Transition retention |
|---|---|---|---:|---|---|
| Version tuple and format policy | `MatchHeader` | Match lifetime; immutable | Yes | Public content versions | Snapshot and match metadata |
| Participants and seats | `ParticipantState` | Match lifetime; seat IDs never reused | Yes | Public player and seat facts allowed by format | Departure remains a tombstone |
| Player and team resources | Game-instance player and team maps | Game-instance lifetime; dense IDs | Yes | Public unless a rule marks a typed field private | Before and after values in semantic events |
| Oracle characteristics and programs | Frozen cardpack | Ruleset lifetime; dense definition IDs | By cardpack hash | Visible definition facts only | Definitions remain in pinned cardpack |
| Semantic vocabulary | Frozen ruleset registries | Ruleset lifetime; dense local IDs | By ruleset hash | Stable public tags when revealed | Removed stable tags remain reserved |
| Physical components | Match component arena | Match lifetime; append-only component ID | Yes | Definition and designation only under knowledge policy | Component and origin survive zone changes and game restarts |
| Effective component owner | Component or owner-binding arena | Component or binding lifetime | Yes | Public when the rules expose ownership | Events capture the resolved owner at observation time |
| Runtime object existence | Object arena | One rules existence; generational ID | Yes | Viewer handle plus permitted facts | Zone change retires old ID and records LKI and lineage |
| Object role and representation | Runtime object | Object lifetime | Yes | Current visible characteristics and role | New object receives retained face, copy, and component facts under zone rules |
| Region identity | Game-instance region arena | Game-instance lifetime; append-only ID | Yes | Zone address and allowed counts or contents | Region persists through object movement |
| Loose zone order | `RegionState.loose_objects` | Region lifetime | Yes | Order only when visible | Zone event records insertion or removal position |
| Nested pile or group order | `RegionContainerState.objects` | Container lifetime; generational ID | Yes | Container visibility policy | Movement records container reference and position; empty removal retires ID |
| Game instance | Match instance arena | Match lifetime; append-only ID | Yes | Result and public topology | Completed and restarted instances remain tombstones with parentage |
| Turn flow | Game-instance flow arena | Flow lifetime; generational ID | Yes | Public turn, priority, combat, and stack facts | Completion or subgame suspension records status event |
| Scheduler order | `FlowScheduler` | Match lifetime; monotonic tickets | Yes | No direct projection | Snapshot retains queue, current flow, and next ticket |
| Permanent status and damage | Permanent role | Object lifetime | Yes | Public on a visible permanent | LKI captures values before retirement |
| Counters and designations | Owning game, player, team, component, or object | Owner lifetime or declared duration | Yes | Registry visibility contract | Semantic event records prior and resulting value |
| Spell choices, cost, and payment | Spell role | Spell-object lifetime | Yes | Public choices under stack visibility | LKI and resolution event retain required values |
| Stack-ability choices and captures | Stack-ability role | Stack-object lifetime plus ability-instance ID | Yes | Public choices under stack visibility | Resolution or removal event retains required values |
| Stack order and resolution | Flow stack region and `StackState` | Flow lifetime | Yes | Public for normal Magic stack | Transition records old and new object identities |
| Turn, phase, step, and priority | `GameFlowState` | Flow lifetime; typed state machine | Yes | Public | Semantic events record each procedure transition |
| Combat assignments | Flow combat record | One combat phase; combat ID | Yes | Public except typed hidden choices | Damage events retain source and assignment provenance |
| Effect state | Effect arena | Declared duration; generational ID | Yes | Only visible effects and consequences | Expiry or consumption event retains source and captured values |
| Relation state | Relation arena | Declared duration; generational ID | Yes | Relation-specific visibility | Zone batch names removed or recreated relation IDs |
| Pending triggers | Flow trigger queue | Until countered, placed on stack, or removed by a rule | Yes | Project only revealed occurrences | Stack object retains trigger and ability-instance identity |
| Transactions and execution | Game-instance `ExecutionState` | One command, boundary pass, or suspension | Yes while open | Only projected decision and progress allowed by rules | Private checkpoint retains journal, proposal state, and continuation |
| RNG state | `MatchState.rng` | Match lifetime; pinned algorithm | Commitment and position | Revealed result only | Private random event retains domain, draw position, and result |
| Last known information | Match LKI arena | Match lifetime; append-only ID | Yes | Original visibility scope | Immutable value also appears in events that depend on it |
| Rule-granted knowledge | Game-instance `KnowledgeState` | Grant duration and game lifetime | Yes | Each viewer receives only that viewer's grants | Knowledge events and identity epochs preserve or revoke access |
| Extension state | Host-owned `RecordStore` | Owner lifetime or schema retention; append-only record ID | Schema contract | Schema visibility contract | Mutation event carries typed field changes; removal leaves tombstone |
| Event history | Durable event store | Match retention policy; `EventSeq` order | Event-chain hash | Projected event family only | Append-only committed batches contain provenance and LKI |
| Viewer handles and delivery cursors | Connection projection state | Viewer epoch and reconnect lifetime | No | Visible to owning connection | Epoch rotation invalidates hidden mappings |
| Derived indexes and caches | Match actor sidecar | Rebuildable | No | Never projected | Reducer change sets invalidate or rebuild entries |

No card handler, extension, codec, or projection may maintain a second
authoritative copy of these facts.
