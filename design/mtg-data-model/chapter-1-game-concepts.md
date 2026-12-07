# Chapter 1 Audit: Game Concepts

Status: historical

## Scope

This report audits Comprehensive Rules 100 through 123 from the August 7,
2026 rules snapshot. It compares those rules with `design/game-state.md`, the
current Rust types and reducer, the content compiler, and the Magic Protobuf
schema.

The current runtime proves a small two-player sequence. It models five zones,
simple colored mana, cards, creature permanents, spells, one trigger shape,
one target decision, priority passes, life, marked damage, and replay. The
state design already proposes generational objects, components, regions,
effects, turns, counters, mana units, and last known information. This audit
keeps those sound proposals and fills the Chapter 1 gaps.

## Rules coverage

| Rule | Current support | Required correction |
|---|---|---|
| 100. General | Setup accepts exactly two decks. The design names format hashes, teams, outside-game components, and variant records. | Add typed format and game-series configuration, deck and sideboard registrations, supplementary decks, game supplies, and card-set eligibility. Keep tournament administration outside rules state, but pin each rule that affects the game. |
| 101. Golden Rules | Command handlers contain local legality checks. The design proposes permission and restriction effects. | Route permissions and prohibitions through typed rule queries, with prohibition winning. Add partial-instruction execution and an APNAP choice coordinator that stages choices before simultaneous actions. |
| 102. Players | `MagicState` stores two players in vector order. It has no teams or departure state. | Support two or more players, stable seat, player, and team identities, a player ring, participation state, and derived opponent, teammate, and team queries. |
| 103. Starting the Game | The constructor chooses the first listed player, preserves supplied deck order, deals an optional hand, and skips all setup decisions. | Model the pregame as a replayable state machine: validate starting decks, choose the starting player or team, perform variant setup, shuffle, set resources, draw opening hands, run mulligan rounds, process opening-hand actions in APNAP order, then start turn one. |
| 104. Ending the Game | `winners: Option<Vec<PlayerId>>` ends a game after direct lethal damage. | Record wins, losses, draws, concessions, departures, team outcomes, state-based loss markers, mandatory loops, effect-declared results, and restarts. Separate player departure from whole-game completion. |
| 105. Colors | The compiler and engine define mana colors. Card definitions and objects expose no color characteristic. | Add `Color`, `ColorSet`, color indicators, characteristic-defining color inputs, and layer changes. Keep colorless as an empty set and mana type as a separate domain. |
| 106. Mana | `ManaPool` aggregates six counters. `ManaAdded` records a source, but payment discards source and restriction data. Mana lasts until a turn change. | Store mana in semantic lots with source, production event, restrictions, spend riders, and expiry. Empty pools at each step and phase boundary. Preserve those facts through doubling and mana transfer. |
| 107. Numbers and Symbols | Rules values use `i64` or `u32`. `ManaCost` supports generic and six simple symbols. | Add checked signed and nonnegative numeric domains, typed expressions and variable bindings, and a complete symbol model for hybrid, Phyrexian, snow, tap, untap, loyalty, energy, ticket, chapter, class, and modal symbols. |
| 108. Cards | A `CardObject` combines definition, ownership, object existence, controller, zone, and status. Zone changes increment its generation. | Separate immutable Oracle definition, physical card component, runtime object, and printing. Model traditional and nontraditional card classes, outside-game origin, ownership, and supplementary-deck membership. |
| 109. Objects | Cards use `ObjectId`; stack entries use a separate `StackId`. Abilities and emblems have no object identity. | Give cards, card copies, tokens, spells, permanents, stack abilities, and emblems runtime object roles. Store the complete characteristic set and keep owner, controller, status, targets, and attachments outside characteristics. |
| 110. Permanents | The battlefield stores cards with tapped state, damage, and two raw stat deltas. | Add all four status pairs, role-specific control, battlefield timestamp, derived characteristics, attachments, and effect-backed modifications. A zone change must clear status, counters, damage, and object-bound modifiers unless a rule names a retained fact. |
| 111. Tokens | The runtime has no token representation. The state design proposes token definitions and substrates. | Add token definitions, creation-time characteristic capture, token ownership, predefined-token IDs, copy tokens, double-faced tokens, and token cessation after a battlefield exit. Preserve the zone-change event long enough to trigger abilities. |
| 112. Spells | A card becomes a `StackObject`, while a successor `CardObject` also claims the stack zone. Spell choices contain only targets. | Represent each spell as one runtime object in the stack region. Store controller, cast origin, face or copy, modes, variables, costs, payments, divisions, and targets. Carry applicable characteristic-changing effects into the resulting permanent. |
| 113. Abilities | The compiler recognizes five card-specific ability families. The stack has one hard-coded trigger kind. | Define spell, activated, triggered, and static abilities as reusable typed definitions. Store active zones, source, controller rules, programs, and captured values. Add player abilities, mana and loyalty classifications, zone-function rules, independent stack objects, LKI, and add/remove/can't-have handling. |
| 114. Emblems | No runtime or protocol type represents an emblem. The state design names an emblem representation. | Create owned and controlled emblem objects in the command region. Capture their granted ability definitions and no other characteristics unless the creating effect defines them. |
| 115. Targets | The slice chooses one player, creature, or stack ID from a materialized list. | Compile target occurrences and predicates. Store original and current selections, duplicates by occurrence, expected object existence, divisions, and selected modes. Add atomic retarget operations and legality checks at proposal and resolution. |
| 116. Special Actions | `PlayLand` is a command with local timing checks. | Register typed special-action definitions and availability queries. Track per-turn and per-game use, costs, timing, source zones, and post-action priority. The model must cover rule-defined and effect-created special actions without card-name branches. |
| 117. Timing and Priority | The slice stores active player, priority player, and a consecutive-pass count. Empty-stack passes advance an entire turn. | Add phases, steps, no-priority windows, state-based-action and trigger fixpoints, APNAP stack placement, team priority, and pass sets over the live player ring. Resolve the top object or end only the current step or phase after all players pass. |
| 118. Costs | Casting spends a fixed `ManaCost` in a fixed color order. The engine records only pool before and after. | Represent mana and nonmana cost expressions, unpayable and zero costs, alternatives, additions, increases, reductions, minimums, X, hybrid choices, and resolution costs. Lock the computed cost and record each payment source. |
| 119. Life | Players have signed life; events combine damage loss with ordinary life changes. | Separate gain, loss, payment, setting, exchange, and damage results. Store typed causes and before/after values, enforce payment bounds, support team life, and emit no gain or loss occurrence for zero. |
| 120. Damage | The runtime handles direct player life loss and marked creature damage. It destroys a creature inside spell resolution. | Process simultaneous damage assignments through excess, replacement, prevention, and result stages. Preserve source and recipient characteristics or LKI, combat status, infect, wither, lifelink, toxic, loyalty, defense, and excess. Let state-based actions handle lethal results. |
| 121. Drawing | `DrawCard` moves one top card and rejects an empty library. It uses a global `draw_available` flag. | Treat draw as a semantic event distinct from a move. Sequence individual draws, support APNAP multi-player draws and replacement, record a failed draw for the next state-based check, and model cards held face down during casting or activation. |
| 122. Counters | Runtime objects and players have no counter bags. Raw stat deltas stand in for one temporary effect. | Add typed counter definitions and bags to objects, players, and teams. Emit atomic put, remove, and move events with before/after counts and placer. Connect counter kinds to layers, replacement effects, triggers, and state-based actions. |
| 123. Stickers | No state or protocol type represents sticker sheets or sticker instances. | Add sticker-sheet definitions, discrete sticker identities, player access, ticket costs, object placement, timestamps, name positions, and public-zone retention. Model meld and merge transfers as decisions. |

## Base types and identity

Chapter 1 requires four identity domains for card-like things. The engine must
not recover one identity from another.

```rust
struct CardDefId(u32);          // Oracle rules definition in the cardpack
struct CardComponentId(u32);    // physical card participating in the match
struct ObjectId { slot: u32, generation: u32 } // one rules existence
struct PrintingId(u32);         // presentation and product identity

struct AbilityDefId(u32);
struct ProgramId(u32);
struct EmblemDefId(u32);
struct TokenDefId(u32);
struct CounterKindId(u32);
struct StickerSheetDefId(u32);
struct StickerDefId(u32);
struct StickerId(u32);
```

`CardComponentId` owns rules ownership, definition, origin, and persistent
designations. `ObjectId` owns the current zone existence. A zone change creates
a new `ObjectId` and retains a link to the old existence for events and LKI.
Tokens, spell copies, stack abilities, and emblems have no physical component.

The current `move_object` implementation copies tapped state, damage, and raw
power and toughness modifiers into the successor object. That behavior violates
rules 110.5d and 122.2 and gives temporary effects an accidental unlimited
duration. The zone-transition reducer must construct a new role state from a
typed retention policy instead of cloning `CardObject`.

```rust
struct ZoneTransition {
    old: ObjectId,
    new: Option<ObjectId>,
    component: Option<CardComponentId>,
    from: RegionId,
    to: RegionId,
    cause: EventSeq,
    retention: RetentionPlan,
    last_known: LastKnownId,
}

struct RetentionPlan {
    component_designations: bool,
    public_zone_stickers: Vec<StickerId>,
    tracking_links: Vec<TrackingLink>,
    carried_effects: Vec<EffectId>,
}
```

The reducer must derive `RetentionPlan` from rules and replacement processing.
It must not copy counters, permanent status, marked damage, controller, or
object-bound effects by default.

## Game configuration, players, and lifecycle

The format policy owns setup values and enabled rule modules. The match pins
the policy hash before it creates card components.

```rust
struct MagicGameConfig {
    format: FormatPolicyId,
    player_topology: PlayerTopology,
    starting_life: ResourceOwner<GameInt>,
    starting_hand: GameNat,
    mulligan: MulliganPolicyId,
    deck_rules: DeckConstructionPolicyId,
    enabled_zones: ZoneSet,
    supplementary_decks: Vec<SupplementaryDeckSpec>,
    variant_records: Vec<InitialRecord>,
}

struct DeckRegistration {
    player: PlayerId,
    main: Vec<CardComponentId>,
    sideboard: Vec<CardComponentId>,
    supplementary: Vec<SupplementaryDeck>,
}

struct PlayerTopology {
    seats: OrderedRing<SeatId>,
    players: OrderedRing<PlayerId>,
    teams: Vec<TeamState>,
    starting_side: StartingSide,
}
```

`PlayerId`, `SeatId`, `TeamId`, and authenticated actor identity remain
distinct. Queries derive active player, nonactive players, opponents,
teammates, and “your team” from the active game instance. A player departure
leaves a tombstone in the ring so replay and APNAP order retain the same result.

The game needs a serialized pregame state. Constructors cannot perform hidden
randomness or player choices outside the event stream.

```rust
enum GameLifecycle {
    Pregame(PregameState),
    Running,
    Restarting { instruction: RestartInstruction },
    Complete(GameResult),
}

struct PregameState {
    stage: PregameStage,
    starting_player: Option<PlayerId>,
    starting_team: Option<TeamId>,
    mulligan_round: GameNat,
    mulligans: DenseMap<PlayerId, MulliganState>,
    opening_actions: ApnapActionQueue,
}

enum PregameStage {
    ChooseStartingSide,
    ApplyVariantSetup,
    ShuffleDecks,
    DealOpeningHands,
    Mulligans,
    OpeningHandActions,
    StartFirstTurn,
}
```

Each shuffle consumes the pinned RNG and commits its permutation. Mulligan
declarations form one simultaneous choice group; the engine reveals them only
after each required player answers. The engine handles bottom-card ordering as
a separate private decision. Opening-hand actions follow APNAP order and retain
their reveal duration through the first turn boundary.

The result model must distinguish a player's outcome from game completion.

```rust
enum PlayerParticipation {
    Playing,
    Left {
        outcome: WinLossDraw,
        reason: PlayerExitReason,
        at: EventSeq,
    },
}

struct GameResult {
    outcomes: Vec<PlayerOutcome>,
    reason: GameEndReason,
    ended_at: EventSeq,
}

struct PendingStateBasedFacts {
    failed_draws: OrderedSmallSet<PlayerId>,
}
```

The state-based-action pass consumes pending loss facts before priority. A
concession bypasses prohibition and priority. Multiplayer games can remove one
player and continue. Effects that declare a win, loss, or draw propose the
outcome during resolution rather than waiting for state-based actions. A restart
closes the old game instance, creates a new instance, and records which
components and facts the restart rule carries.

## Characteristics and noncharacteristic state

The content pipeline must parse the complete characteristic schema even while
the behavior compiler rejects unsupported abilities. The current `TypeLine`
stores strings and treats every token before the dash as a card type; it loses
the supertype distinction in text such as `Basic Land`. The cardpack then
reduces each definition to `Land`, `Creature`, or `Instant` and discards name,
color, type line, rules text, abilities, loyalty, and defense.

```rust
struct TypeLine {
    supertypes: OrderedSmallSet<SupertypeId>,
    card_types: OrderedSmallSet<CardTypeId>,
    subtypes: OrderedSmallSet<SubtypeId>,
}

struct Characteristics {
    name: Option<CardNameId>,
    mana_cost: Option<ManaCostExprId>,
    colors: ColorSet,
    color_indicator: Option<ColorSet>,
    type_line: TypeLine,
    rules_text: RulesTextModelId,
    abilities: Vec<AbilityInstance>,
    power: Option<GameInt>,
    toughness: Option<GameInt>,
    loyalty: Option<GameInt>,
    defense: Option<GameInt>,
    hand_modifier: Option<GameInt>,
    life_modifier: Option<GameInt>,
}

enum Color { White, Blue, Black, Red, Green }
struct ColorSet(u8); // empty means colorless
```

The cardpack owns base and copiable inputs. The layer evaluator produces current
characteristics from definitions, face state, copy state, counters, stickers,
and continuous effects. It evaluates color from mana cost, color indicator,
characteristic-defining abilities, and layer changes. `ManaType::Colorless`
does not enter `ColorSet`.

`ObjectRole` determines noncharacteristic state:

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
    entered_at: Timestamp,
}

struct PermanentStatus {
    tapped: bool,
    flipped: bool,
    face: FaceOrientation,
    phased: PhaseStatus,
}
```

Owner, controller, targets, attachments, status, counters, and damage do not
belong in `Characteristics`. Only battlefield and stack roles have a controller,
apart from the exceptions that their role records state. A query for a card's
controller outside those zones returns its owner under rule 108.4a without
inventing authoritative control state.

Effects that change characteristics need an effect identity, timestamp,
duration, selector, and layer operations. A modifier that lasts without an end
time still ends when its duration or tracked object existence ends. The engine
must replace `power_modifier` and `toughness_modifier` with this model.

```rust
struct ContinuousEffect {
    id: EffectId,
    source: ObjectReference,
    controller: Option<PlayerId>,
    timestamp: Timestamp,
    duration: Duration,
    selector: SelectorId,
    parts: Vec<LayerOperation>,
    captured: TypedValueSet,
}
```

Static abilities supply indexed effect candidates while their source and
active-zone conditions hold. One-shot effects create `ContinuousEffect`
instances when their result has a duration. Neither form mutates base
characteristics.

## Objects, tokens, abilities, and emblems

One object arena should own cards, card copies, tokens, spells, permanents,
stack abilities, and emblems. The stack region should contain `ObjectId` values.
The separate runtime `StackId` and `StackKind` cannot represent an activated or
triggered ability independently of a card-specific enum.

```rust
enum ObjectRepresentation {
    CardComponent(CardComponentId),
    CardCopy(CopiedCharacteristics),
    Token(TokenState),
    Ability,
    Emblem,
}

struct TokenState {
    owner: PlayerId,
    definition: TokenOrigin,
    copiable: CopiableValues,
    created_by: EventSeq,
}

enum TokenOrigin {
    Defined(TokenDefId),
    NamedCard(CardDefId),
    CopyOf(ObjectReference),
    SpellCopyResolution(ObjectReference),
}
```

Token creation captures every characteristic that the instruction defines and
leaves the rest absent. The engine creates no token when an entry prohibition
blocks its defining characteristics. A token that leaves the battlefield
creates a successor object in the destination zone, generates zone-change
triggers, then ceases to exist during the next state-based-action pass. The
engine must retain its transition and LKI after cessation.

Abilities need stable definition identity and runtime source context.

```rust
enum AbilityKind { Spell, Activated, Triggered, Static }

struct AbilityDefinition {
    id: AbilityDefId,
    kind: AbilityKind,
    active_zones: ZonePredicate,
    cost: Option<CostExprId>,
    trigger: Option<EventPatternId>,
    target_spec: Option<TargetSpecId>,
    program: ProgramId,
    traits: AbilityTraits,
}

struct StackAbilityState {
    ability: AbilityDefId,
    source: ObjectReference,
    owner: PlayerId,
    controller: PlayerId,
    choices: StackChoices,
    captured: TypedValueSet,
}
```

`AbilityTraits` marks mana and loyalty abilities and carries the declared
source and active-zone rules. Player-granted abilities use an effect or a
host-owned ability instance attached to `PlayerId`; players do not become
objects. Add, remove, and can't-have operations remain distinct layer
operations because rule 101.2 does not arbitrate ability addition and removal.

An emblem uses a normal object identity in the command region:

```rust
struct EmblemState {
    owner: PlayerId,
    controller: PlayerId,
    definition: EmblemDefId,
    abilities: Vec<AbilityInstance>,
    created_by: EventSeq,
}
```

The emblem definition contains only abilities unless the creating effect
defines another characteristic. The command-zone ability index includes emblem
abilities without special card-name handling.

## Mana, numbers, and costs

The engine must distinguish color, mana type, mana symbol, and cost choice.

```rust
enum ManaType { White, Blue, Black, Red, Green, Colorless }

struct ManaLot {
    kind: ManaType,
    amount: GameNat,
    source: ObjectReference,
    produced_by: EventSeq,
    restrictions: Vec<ManaRestrictionId>,
    spend_riders: Vec<ManaSpendRiderId>,
    expiry: ManaExpiry,
}

enum ManaExpiry {
    EndOfStepOrPhase,
    ThroughTurn,
    Duration(Duration),
}

struct PaymentRecord {
    cost: LockedCost,
    payments: Vec<ComponentPayment>,
    mana: Vec<ManaPayment>,
}

struct ManaPayment {
    lot: ManaLotId,
    amount: GameNat,
    symbol: CostComponentId,
}
```

The pool may merge lots only when each semantic field matches. A mana-transfer
event changes the pool owner and preserves source, restriction, rider, and
production event. A production replacement copies restrictions and creates
the required per-mana rider instances. Spending runs eligibility queries before
the transaction removes units, then emits rider and delayed-trigger work from
the payment record.

The rules evaluator needs checked numeric values and expressions:

```rust
struct GameInt(i64);
struct GameNat(u64);
struct VariableId(u16);

enum NumberExpr {
    Constant(GameInt),
    Variable(VariableId),
    Query(NumberQueryId),
    Add(NumberExprId, NumberExprId),
    Multiply(NumberExprId, NumberExprId),
    RuleRounded { value: NumberExprId, direction: RoundDirection },
}

struct VariableBindings {
    values: DenseMap<VariableId, GameInt>,
    provenance: DenseMap<VariableId, VariableOrigin>,
}
```

The evaluator uses zero for an indeterminate value where rule 107.2 requires
it. It clamps a negative effect result only at the operation boundary named by
rule 107.1b. It must not saturate all `GameInt` arithmetic.

```rust
enum ManaSymbol {
    Colored(Color),
    Colorless,
    Generic(GameNat),
    Variable(VariableId),
    Hybrid(ManaAlternative, ManaAlternative),
    Phyrexian(ColorSet),
    Snow,
}

enum CostExpr {
    Mana(Vec<ManaSymbol>),
    PayLife(NumberExprId),
    Tap(ObjectSelectorId),
    Untap(ObjectSelectorId),
    RemoveCounters { kind: CounterKindId, count: NumberExprId },
    Sacrifice(ObjectSelectorId),
    Discard(ObjectSelectorId),
    Composite(Vec<CostExprId>),
    RulesDefined(RulesTag),
    Unpayable,
}
```

The cast or activation transaction chooses X, symbol branches, one alternative
cost, optional additional costs, and ordering before it calculates a
`LockedCost`. Cost modifiers operate on that typed value. The payment planner
checks the complete payment before it mutates state and records each component.
Paying `{0}` still commits an acknowledgment. An absent mana cost maps to
`Unpayable`, not zero.

Tap, untap, loyalty, energy, ticket, chapter, class-level, and pawprint symbols
compile to typed ability, cost, trigger, or mode structures. Presentation code
renders them from those structures. The engine never reparses the printed
symbol.

## Queries, instructions, choices, and priority

The golden rules require one query path for base rules and card effects.

```rust
enum RuleQuery {
    MayPerform(ActionContext),
    MayChoose(ChoiceContext),
    MayTarget(TargetContext),
    CostFor(CostContext),
    Characteristics(ObjectReference),
    Controller(ObjectReference),
    ManaTypesCouldProduce(ObjectReference),
}

struct PermissionResult {
    base: BasePermission,
    permissions: Vec<EffectId>,
    prohibitions: Vec<EffectId>,
}
```

Any applicable prohibition makes `MayPerform`, `MayChoose`, or `MayTarget`
false. A specific permission may override a base timing or zone rule only when
its typed operation declares that scope. Concession remains a host command that
no rule effect can prohibit.

The instruction interpreter must attempt each independent instruction part in
order and skip only an impossible part. It records whether a cost began, a cost
completed, an event changed through replacement, and an instruction did
something. Those facts differ under rules 101.3 and 118.11 through 118.12.

APNAP processing needs a serializable choice group:

```rust
struct SimultaneousChoiceState {
    id: DecisionGroupId,
    order: Vec<PlayerId>,
    current: usize,
    choices: DenseMap<PlayerId, SealedChoice>,
    visibility: ChoiceVisibility,
    restart_count: GameNat,
    continuation: ContinuationId,
}
```

The engine gathers choices in player-ring order, applies the hidden-zone rule,
restarts outstanding APNAP choices when rule 101.4d requires it, and commits
the resulting actions as one simultaneous event group. Team-turn formats use a
team order plus a team-local ordering decision.

The turn machine proposed in `design/game-state.md` supplies phase and step
identity. The priority machine must hold `Unavailable` during setup, turn-based
actions, state-based actions, trigger placement, mana ability resolution, and
spell or ability resolution. After all live players pass, it resolves the top
stack object or advances one step or phase. It must not advance an entire turn
from an empty stack.

Special actions use registered semantics:

```rust
struct SpecialActionDefinition {
    kind: SpecialActionKind,
    source_zones: ZonePredicate,
    availability: PredicateId,
    cost: Option<CostExprId>,
    program: ProgramId,
    usage: UsageKey,
}
```

The base enum covers play-land and face-up actions. Mechanic packages register
suspend, companion, foretell, planar die, conspiracy, plot, and unlock actions
through stable rule tags. A legal-action query returns instances with typed
sources and costs. Completing one clears consecutive passes and returns
priority to the acting player.

## Targets and stack choices

Each use of the word “target,” including uses supplied by keyword rules, gets a
stable occurrence ID. The stack object stores selection history that target
change rules can inspect.

```rust
struct TargetSelection {
    occurrence: TargetOccurrenceId,
    restriction: TargetSpecId,
    original: Vec<TargetRef>,
    current: Vec<TargetRef>,
    minimum: GameNat,
    maximum: GameNat,
    allow_duplicate_across_occurrences: bool,
}

enum TargetRef {
    Object(ObjectId),
    Player(PlayerId),
}

struct StackChoices {
    modes: Vec<ModeId>,
    variables: VariableBindings,
    targets: Vec<TargetSelection>,
    divisions: Vec<DivisionAssignment>,
    cost: LockedCost,
    payment: PaymentRecord,
}
```

`ObjectId` encodes the expected object existence. A zone change invalidates a
target without a special zone field. Target predicates state which zone and
role they accept. “Any target” compiles to the union of player, creature,
planeswalker, and battle predicates.

A retarget operation builds a candidate `StackChoices`, checks the complete
final set, preserves divisions and modes, then commits one atomic event. It
keeps target occurrence count even after targets become illegal so rules 115.9a
and 115.9c can inspect the chosen occurrences. Queries that inspect current
targets ignore departed objects and do not use LKI under rule 115.9b.

## Life, damage, and draws

Life changes need semantic causes:

```rust
enum LifeOperation {
    Gain,
    Lose,
    Pay,
    Set,
    Exchange,
    DamageResult { damage: DamageEventId },
}

struct LifeChangeProposal {
    player: PlayerId,
    operation: LifeOperation,
    amount_or_value: GameInt,
    source: Option<ObjectReference>,
}
```

The rules pipeline applies can't-gain and can't-lose restrictions before it
commits exchanges or redistributions. It checks life payment against the player
or team's current resource. A zero gain or loss changes no state and emits no
gain or loss trigger event, while a zero payment still satisfies a legal zero
cost.

Damage starts as a simultaneous assignment set:

```rust
struct DamageProposal {
    id: DamageEventId,
    cause: EventSeq,
    assignments: Vec<DamageAssignment>,
}

struct DamageAssignment {
    source: ObjectReference,
    recipient: DamageRecipient,
    amount: GameNat,
    combat: Option<CombatDamageContext>,
}

enum DamageRecipient {
    Player(PlayerId),
    Permanent(ObjectId),
}

struct DamageResult {
    assignment: DamageAssignmentId,
    prevented: GameNat,
    excess: GameNat,
    consequences: Vec<DamageConsequence>,
}
```

The engine computes excess first, applies damage replacement and prevention,
derives results from source and recipient characteristics, applies replacements
to those results, then commits the complete damage occurrence. The event keeps
combat status, source controller, relevant keyword results, and LKI. Zero
assignments produce no damage occurrence. State-based actions, rather than the
damage resolver, destroy creatures and handle zero loyalty or defense.

Marked damage belongs to the permanent role and remains there even if the
permanent stops being a creature. Cleanup and regeneration clear it through
events. Loyalty and defense losses remove counters; infect, wither, toxic, and
lifelink produce linked counter or life events.

A draw operation remains distinct from a generic zone move:

```rust
struct DrawSequence {
    player_order: Vec<PlayerId>,
    remaining: DenseMap<PlayerId, GameNat>,
    continuation: ContinuationId,
}

enum DrawEvent {
    Drew { player: PlayerId, old: ObjectId, new: ObjectId },
    Failed { player: PlayerId },
}
```

The replacement pipeline first changes an instruction's draw count, then
processes one proposed draw at a time. `Failed` sets a pending state-based loss
fact instead of rejecting the command. A plain library-to-hand move does not
emit `Drew`.

If a draw occurs during casting or activation, the casting continuation tracks
the new object under a temporary face-down knowledge profile. The object has no
usable characteristics for the unfinished payment. The engine delays a
requested reveal until the spell becomes cast or the ability becomes activated.

## Counters and stickers

Counters use a registry-backed semantic kind and a compact bag. They never
receive object identity.

```rust
struct CounterKindDefinition {
    id: CounterKindId,
    name: CounterNameId,
    semantics: CounterSemantics,
}

enum CounterSemantics {
    PowerToughness { power: GameInt, toughness: GameInt },
    Keyword(KeywordAbilityId),
    Loyalty,
    Defense,
    Shield,
    Stun,
    Finality,
    Poison,
    Rad,
    Hone,
    RulesDefined(RulesTag),
}

struct CounterBag {
    counts: OrderedSmallMap<CounterKindId, GameNat>,
}
```

Objects, players, and teams own separate bags. `CounterChange` events record
the recipient, kind, old and new counts, amount, cause, and placing player.
Entering-with-counters uses the same proposal inside the zone-transition
transaction. A counter move validates removal and placement as one operation;
failure changes neither object. The event's before and after values support
Nth-counter triggers. LKI captures a departing object's counter bag for rules
122.8 and 122.9.

Counter semantics register subscriptions instead of mutating generic fields.
Power and toughness and keyword counters feed the layer evaluator. Shield,
stun, and finality counters provide indexed replacement or prevention
candidates. Loyalty, defense, poison, and opposing power/toughness counters
feed the state-based-action pass. Rad counters register their phase trigger.

Stickers need identity because two stickers with matching text remain distinct:

```rust
struct StickerSheetDefinition {
    id: StickerSheetDefId,
    stickers: Vec<StickerDefId>,
}

struct StickerState {
    id: StickerId,
    definition: StickerDefId,
    access_player: PlayerId,
    sheet: StickerSheetDefId,
    location: StickerLocation,
}

enum StickerLocation {
    Available,
    OnObject {
        object: ObjectId,
        placed_at: Timestamp,
        name_position: Option<GameNat>,
    },
}

enum StickerKind {
    Name { text: StickerTextId },
    Ability { ability: AbilityDefId },
    PowerToughness { power: GameInt, toughness: GameInt },
    Art,
}
```

The player setup record stores all submitted sheets and the chosen revealed
sheets. Constructed selection uses a recorded random choice; limited selection
uses a decision. A placement decision checks access, availability, object
ownership, ticket payment, and name position. Moving an attached sticker has
no ticket cost.

A transition to a hidden zone returns stickers to `Available`. A transition to
a public zone moves each sticker to the successor `ObjectId` and preserves its
timestamp and name position. Meld and merge collect sticker identities. A split
into multiple public-zone objects asks the owner to choose one destination.
Name, ability, and power/toughness stickers feed their named layer operations;
art stickers remain queryable markers.

## Engine events, queries, and decisions

The base model must reserve typed families, not one event per card:

| Family | Events or proposals | Queries or decisions |
|---|---|---|
| Setup | starting side chosen, component assigned, shuffled, opening hand drawn, mulligan taken, opening action performed | starting side, mulligan declaration, bottom order, opening action order, sticker sheets |
| Lifecycle | player conceded, player lost, player drew, player left, game ended, game restarted | win/loss prohibition, mandatory-loop resolution, team outcome |
| Objects | object created, zone transition, object ceased, token created, emblem created, status changed | characteristics, owner, controller, zone role, retention plan |
| Abilities | ability activated, ability triggered, pending trigger queued, stack ability created, ability resolved | availability, source, controller, APNAP trigger order |
| Mana and costs | mana produced, lost, transferred, spent; cost locked and paid | mana choice, X, alternatives, additions, hybrid branch, payment plan |
| Rules flow | phase or step began and ended, priority changed, special action taken, SBA batch committed | legal actions, APNAP choices, team order, effect-created action |
| Targets | targets chosen or changed | modes, target occurrences, divisions, retarget set |
| Values | life changed, damage processed, draw attempted, counter changed, sticker moved | replacement order, prevention choice, life exchange, counter placer, sticker destination |

Each committed event records source, cause, affected identities, semantic
before and after facts, applied replacements, visibility, and parent event. A
transaction may group simultaneous consequences, but the reducer still needs a
stable order for encoding. Trigger detection consumes committed semantic events
and their LKI rather than comparing two snapshots.

## Snapshot, replay, and client protocol

The current Protobuf state mirrors the slice: exactly two players, five zones,
aggregate mana, card-only objects, a separate stack list, one pending target,
and winner IDs. Extending the Rust types without replacing that schema would
leave snapshots unable to resume a legal game.

The authoritative snapshot schema needs messages for:

- the pinned `MagicGameConfig`, game lifecycle, player and team rings;
- component, object, region, effect, LKI, counter, and sticker arenas;
- spell and stack-ability roles with complete choices and payments;
- turn, phase, step, priority, combat, pending triggers, and SBA facts;
- pregame, instruction, replacement, damage, draw, and APNAP continuations;
- mana lots, typed extension records, RNG state, and allocator generations.

The event schema needs stable tags for the event families above. It should
encode the old and new object IDs for each zone transition and include LKI or a
typed reference to retained LKI. Replay must rebuild all authoritative state by
applying committed events. Audit replay must also consume recorded decisions,
RNG draws, replacement choices, payment choices, and APNAP ordering.

Player snapshots and deltas need separate projected types. Projection must:

- replace authoritative object, component, sticker, effect, and decision IDs
  with viewer-scoped handles where identity is visible;
- hide deck order, opponent hands, sealed APNAP choices, and face-down draw
  characteristics while preserving public counts;
- expose public statuses, counters, attachments, emblems, sticker sheets,
  stickers, stack choices, phases, priority, and outcomes;
- expose mana information that rules require a player to announce after a
  payment or priority pass, including relevant restrictions and riders;
- rotate handles after a shuffle or another identity-forgetting transition.

The first complete schema should use a new state and event codec version. Old
vertical-slice replays should retain their pinned decoder and reducer unless a
reviewed upcaster can supply every new semantic fact without guessing.

## Base model now and deferred behavior

| Build into the base model now | Behavior that a later slice may implement |
|---|---|
| Format-pinned setup, player and team topology, pregame lifecycle, and typed game outcomes | Tournament administration, match pairing, and best-of-series policy |
| Card definitions, components, generational objects, all object roles, complete characteristics, and permanent status | Full rules for each card layout, token family, and nontraditional card |
| All standard zones and region scopes | Ante policy and casual supplementary-deck behavior |
| Turn, phase, step, priority, pending trigger, SBA, and continuation records | Extra turns, shared team turns, and each unusual special action |
| Ability definitions, active-zone rules, effect arena, query arbitration, LKI, and layer-operation records | Full layer dependency evaluation and each keyword ability |
| Mana lots, complete symbol and cost syntax, locked costs, and payment provenance | Every cost modifier, “could produce” interaction, and spend rider |
| Target occurrences, modes, variables, divisions, and retargetable stack choices | Every target predicate and retargeting effect |
| Life, damage, draw, counter, and sticker state and event shapes | Infect, wither, toxic, replacement chains, all counter mechanics, and sticker actions |
| Authoritative and projected Protobuf families with version pins | Compatibility upcasters for releases that have not shipped |

The base types may carry variants that the first engine slice rejects through
capability checks. They cannot discard a fact and expect a later mechanic to
reconstruct it from Oracle text, an event label, or prior state.

## Cross-chapter dependencies

| Chapter | Dependency or reconciliation point |
|---|---|
| 2. Parts of a Card | Finalize the characteristic field types, card faces, names, mana costs, type lines, rules text, numeric expressions, and printing separation. Chapter 2 must correct the missing supertype parse in `vizier-content-magic`. |
| 3. Card Types | Define typed card, supertype, and subtype registries; permanent eligibility; loyalty, defense, Aura, Equipment, battle, and Vehicle semantics. |
| 4. Zones | Finalize region ownership, visibility, public versus hidden classification, zone-transition retention, outside-game boundaries, stack and command regions, and token cessation. |
| 5. Turn Structure | Supply phase and step enums, mana expiry boundaries, turn-based draw, cleanup damage removal, priority windows, and rad-counter timing. |
| 6. Spells, Abilities, and Effects | Finalize casting and activation continuations, ability sources and controllers, triggers, continuous effects, replacement and prevention, cost calculation, and resolution. |
| 7. Additional Rules | Supply state-based actions, copy and face-down rules, LKI details, loops, illegal-action rollback, counters, meld, merge, stickers, and restart behavior. |
| 8. Multiplayer | Finalize teams, player departure, APNAP and team ordering, range of influence, shared life, shared priority, and multiplayer outcomes. |
| 9. Casual Variants | Define Commander damage and starting resources, planar and scheme decks, Vanguard modifiers, command-zone setup, and variant special actions. |
| Glossary | Reconcile semantic aliases and ensure selectors distinguish card, permanent, permanent card, permanent spell, source, owner, controller, and “you.” |

## High-risk corrections

1. Replace clone-based zone moves before adding counters, status, or continuous
   effects. The current move preserves state that a new object must lose.
2. Replace aggregate mana before adding restricted mana. Pool totals cannot
   recover source, restriction, rider, expiry, or payment provenance.
3. Unify stack contents with the object arena before adding activated and
   triggered abilities. `StackKind` cannot scale to general abilities.
4. Add pregame, phase, step, state-based-action, and trigger-boundary states
   before growing command legality. Local command checks cannot express the
   priority rules.
5. Promote complete characteristics and component identity into the cardpack
   and runtime boundary before importing more cards. The current classifier
   discards facts that later mechanics need.

These five changes establish the seams that the remaining chapter audits can
refine without replacing the model again.
