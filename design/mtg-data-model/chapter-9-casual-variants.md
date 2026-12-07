# Chapter 9 Audit: Casual Variants

Status: historical

## Finding

The source adapter recognizes planar, Vanguard, and scheme layouts, but the
compiler rejects each non-normal layout and the cardpack admits no casual
variant card type. Runtime state has no supplementary decks, command-zone
piles, planar die, commander designation, draft state, or variant action.

The base model should compose typed variant modules with the normal Magic
rules. Each module receives registered state schemas, operations, queries, and
setup hooks. A module must use the common component, object, zone, event,
decision, RNG, projection, and replay systems.

## Section coverage

| Rules | Current slice | Base model required now | Behavior that can wait |
|---|---|---|---|
| 900 | `MagicEngine` constructs two decks and five zones from fixed arguments. It cannot enable supplemental cards, zones, dice, or setup rules. | Pin an ordered casual-module set and typed configuration in `MagicGameConfig`. Add supplementary components, command-zone piles, game implements, and pregame or draft lifecycle states. | Custom casual modules and variant-specific setup execution. |
| 901 | The compiler rejects planar layouts. State has no plane or phenomenon object, planar pile, planar controller, die, roll usage, or planeswalk event. | Add personal or communal planar piles in the command zone, dynamic rules ownership for a communal pile, one or more planar contexts, typed die state, special-action usage, face transitions, global influence exemption, and source-less rule abilities. | Setup reveal suppression, die rolling, chaos, planeswalking, phenomenon handling, Two-Headed Giant, Grand Melee, and communal-deck behavior. |
| 902 | The compiler rejects Vanguard layout and definitions discard hand and life modifiers. | Add one face-up command object per player, immutable modifier fields, setup resource formulas, maximum-hand-size adjustment, and command-zone ability activity. | Vanguard setup, mulligans, cleanup limits, and card abilities. |
| 903 | `design/game-state.md` sketches commander designations, command-zone cast counts, and combat-damage totals. Implementation has none. | Put commander identity on components, allow a player to designate a set of commanders, pin color identity and pregame choices, count command-zone casts per component, attribute combat damage to commander components, retain starting-deck facts, and configure deck or outcome policy. | Commander replacement and state-based choices, tax, deck validation, damage loss, outside-game admission, Brawl, and Commander Draft. |
| 904 | The compiler rejects scheme layout. State has no teams, shared turns, scheme pile, archenemy designation, or set-in-motion action. | Add archenemy designations, one scheme pile per archenemy, face-up scheme objects, ongoing status, a precombat turn action, pending-scheme-trigger tracking, and composable life, team, poison, and deck constraints. | Archenemy, Supervillain Rumble, Archenemy Commander, scheme abilities, and abandonment. |
| 905 | State begins after decks exist. The engine cannot run a draft, hide picks, execute draft abilities, record noted information, or carry conspiracy cards into setup. | Add a replayable draft session with packs, picks, visibility, annotations, RNG ordering, card pools, and draft-active abilities. Carry component records into deck registration and command-zone conspiracy selection. | Conspiracy draft actions, hidden agenda reveal, deck construction, and game setup. |

## Variant composition

The ruleset builder should resolve the module list and freeze its order before
match or draft creation.

```rust
struct CasualVariantPolicy {
    modules: Vec<VariantModuleConfig>,
    supplementary: Vec<SupplementaryDeckSpec>,
    implements: Vec<GameImplementSpec>,
    setup: VariantSetupPolicy,
}

struct VariantModuleConfig {
    kind: VariantKind,
    schema: StateSchemaId,
    parameters: DenseTypedFields,
}

enum VariantKind {
    Planechase,
    Vanguard,
    Commander,
    Archenemy,
    ConspiracyDraft,
    RulesDefined(RulesTag),
}

enum VariantLifecycle {
    Draft(DraftSessionState),
    Pregame(PregameState),
    Game(MagicGameInstanceState),
    Complete(VariantResult),
}
```

The policy validator applies composition rules. Archenemy Commander combines
Commander deck and designation rules with Archenemy teams, schemes, starting
life, and poison policy. It does not create a separate engine mode. Brawl and
Commander Draft modify a typed `CommanderPolicy`.

Each module declares required card types, zones, state schemas, event and query
kinds, RNG operations, protocol messages, and projection facts. Match creation
fails before setup if the ruleset lacks one of those capabilities.

## Supplementary cards and command-zone piles

Planar and scheme decks contain live objects in the command zone even while
face down in an ordered deck. The command region needs nested ordered piles:

```rust
struct SupplementaryDeckSpec {
    kind: SupplementaryDeckKind,
    owner: SupplementaryOwnerSpec,
    card_predicate: PredicateId,
    constraints: Vec<SupplementaryDeckConstraint>,
}

enum SupplementaryDeckKind { Planar, Scheme, RulesDefined(RulesTag) }

enum SupplementaryDeckConstraint {
    Size(SizeConstraint),
    UniqueEnglishNames,
    MaximumCopiesPerName(GameNat),
    MaximumCardType { card_type: CardType, count: GameNat },
    RulesDefined(RulesTag, DenseTypedFields),
}

struct SupplementaryComponentState {
    component: CardComponentId,
    registered_by: Option<PlayerId>,
    owner_binding: OwnerBinding,
    home_pile: PileId,
}

struct ZonePileState {
    id: PileId,
    region: RegionId,
    kind: SupplementaryDeckKind,
    owner_binding: OwnerBinding,
    objects: Vec<ObjectId>,
    identity_epoch: u64,
}

enum OwnerBinding {
    Fixed(PlayerId),
    VariantQuery { record: RecordId, query: RuleQueryKind },
}

struct CommandObjectState {
    controller: Option<PlayerId>,
    face: ZoneFaceState,
    pile: Option<PileId>,
    records: OrderedSmallSet<RecordId>,
}
```

`RegionState` owns loose command objects and `ZonePileState` owns pile order.
`ObjectState.region` and `CommandObjectState.pile` act as reverse links. One
object cannot appear in both collections.

`OwnerBinding` handles the communal planar-deck rule. The planar controller is
the rules owner of those components at query time, including a face-up object
that has left its pile. `SupplementaryComponentState` records the binding and
registration origin for conservation and audit. Player departure resolves
variant ownership before it removes owned objects.

The loader validates size, card type, name uniqueness or copy limit,
phenomenon count, owner scope, and pile order. Setup commits shuffles through
the match RNG and rotates hidden handles through `identity_epoch`.

## Planechase

Planechase needs variant state that also works with shared team turns and Grand
Melee:

```rust
struct PlanechaseState {
    deck_mode: PlanarDeckMode,
    contexts: Arena<PlanarContextId, PlanarContext>,
    die: GameImplementId,
    rolls_as_action: DenseMap<(TurnId, PlayerId), GameNat>,
}

enum PlanarDeckMode {
    Personal(DenseMap<PlayerId, PileId>),
    Communal(PileId),
}

struct PlanarContext {
    id: PlanarContextId,
    flow: FlowId,
    controller: PlayerId,
    face_up: OrderedSmallSet<ObjectId>,
}

enum PlanarDieFace { Blank, Chaos, Planeswalker }

enum AbilitySource {
    Object(ObjectReference),
    Rule { kind: RulesTag, controller: PlayerId },
}
```

One ordinary game uses one planar context. Grand Melee assigns contexts to turn
marker flows and can keep several plane or phenomenon objects face up. A
planeswalk batch records each object turned face down, its replacement object
identity, the destination pile position, each object turned face up, and the
from and to planes. It can move away from several planes in one batch.

The planar die uses the deterministic RNG API. A roll event records the die,
roller, cause, draw position, and typed face. Only a roll taken as the special
action increments `rolls_as_action`; an effect-caused roll still emits a die
roll event. Numerical-result queries reject planar die results.

The setup continuation suppresses triggers while it exposes cards until it
finds a starting plane. Normal planeswalking enables encounter, planeswalk,
and source-specific triggers. The rules engine represents the inherent
planeswalking ability with `AbilitySource::Rule` and a controller; it does not
invent an object source.

Planar controller transfer happens before a player or team leaves. Stack
abilities from a departed player's phenomena retain existence and change to
the new planar controller. A pending planeswalking ability ceases if its plane
leaves. Two-Headed Giant maps `you` from a planar source to both members of the
controller's team through a typed subject-scope query.

## Vanguard

```rust
struct VanguardState {
    cards: DenseMap<PlayerId, CardComponentId>,
}

struct VanguardDefinition {
    face: FaceDefId,
    hand_modifier: GameInt,
    life_modifier: GameInt,
}
```

Setup creates one face-up command object for each component, fixes its owner
and controller, applies the life and opening-hand formulas, and registers its
abilities as active in the command zone. The maximum-hand-size query includes
the same hand modifier after setup. Multiplayer mulligan policy still decides
how many cards a player returns or bottoms.

The snapshot stores the command object and pinned modifiers through the
definition hash. Projections expose the card and both modifiers to each viewer.

## Commander

Commander identity belongs to physical components, including components of a
melded or merged permanent.

```rust
struct CommanderPolicy {
    deck_size: SizeConstraint,
    duplicate_names: DuplicateNamePolicy,
    sideboard: SideboardPolicy,
    starting_life: GameInt,
    commander_damage_threshold: Option<GameNat>,
    commander_predicate: PredicateId,
    outside_game: OutsideGamePolicy,
}

struct PlayerCommanderState {
    player: PlayerId,
    commanders: OrderedSmallSet<CardComponentId>,
    color_identity: ColorSet,
    command_zone_casts: DenseMap<CardComponentId, GameNat>,
    combat_damage: DenseMap<(CardComponentId, PlayerId), GameNat>,
    starting_deck: StartingDeckFacts,
}

struct CommanderDesignation {
    component: CardComponentId,
    player: PlayerId,
    color_identity: ColorSet,
    pregame_choices: TypedValueSet,
}

struct CommanderAttribution {
    components: OrderedSmallSet<CardComponentId>,
}
```

The compiler calculates color identity from all faces and alternative
characteristics, mana symbols in executable rules text, color indicators, and
characteristic-defining abilities. Setup validates and records pregame color
choices before it freezes the designation. Runtime color changes do not alter
that value.

A merged or melded object derives `CommanderAttribution` from all designated
components in its substrate. Each combat-damage event captures that attribution
and increments the applicable component and damaged-player totals. A copy of a
commander receives no component designation.

Casting from the command zone increments the counter for the designated
component and uses the prior value to add commander tax. Zone replacement and
state-based choices operate per commander component, so a merged object can
split its commander and noncommander components between destinations.

`StartingDeckFacts` retains canonical name-equivalence IDs and color identities
for outside-game admission. It stays separate from current ownership. The
rules query for a commander's characteristics can inspect authoritative hidden
zones without exposing those facts through a player projection.

Brawl changes policy fields for commander eligibility, deck size, starting
life, first mulligan, basic-land choice, and commander-damage state action.
Commander Draft supplies a draft-produced card pool and its deck constraints
to the same setup validator. Format data names any definitions that a draft may
inject and any temporary partner grants; engine code does not branch on their
printed names.

## Archenemy

```rust
struct ArchenemyPolicy {
    team_policy: MultiplayerPolicy,
    starting_life: DenseMap<TeamRole, GameInt>,
    poison_policy: ResourcePolicy,
    scheme_constraint: SupplementaryDeckSpec,
}

struct ArchenemyState {
    archenemies: OrderedSmallSet<PlayerId>,
    scheme_piles: DenseMap<PlayerId, PileId>,
    face_up_schemes: DenseMap<PlayerId, OrderedSmallSet<ObjectId>>,
}
```

The normal variant designates one archenemy and gives the opposing team shared
turns. Supervillain Rumble designates each player and gives each one a pile.
Archenemy Commander composes Commander state with team life and individual
poison rules.

The turn schedule registers `SetSchemeInMotion` after the archenemy's precombat
main phase begins. That turn-based action moves the top pile object face up,
allocates the new object identity, and emits the semantic event that triggers
scheme abilities. It does not use the stack.

At a priority boundary, the state-based evaluator returns each non-Ongoing
scheme only after no pending or stacked trigger from any scheme remains. The
event turns the object face down, allocates a new identity, and places it on the
bottom of its owner's pile. Ongoing schemes remain face up until an abandon
operation moves them.

## Draft state and Conspiracy

Commander Draft and Conspiracy Draft need a common deterministic draft model:

```rust
struct DraftSessionState {
    id: DraftId,
    ruleset_hash: ContentHash,
    seats: OrderedRing<PlayerId>,
    stage: DraftStage,
    round: GameNat,
    direction: PassDirection,
    packs: Arena<DraftPackId, DraftPackState>,
    drafted: DenseMap<PlayerId, DraftedPool>,
    pending: SimultaneousDraftChoices,
    action_queue: DraftActionQueue,
    rng: RngState,
}

struct DraftedComponentState {
    component: CardComponentId,
    face_up: bool,
    annotations: DenseTypedFields,
}

enum DraftStage { OpenPacks, ChooseCards, ResolveDraftActions, BuildDecks, Complete }
enum PassDirection { Left, Right }
```

The draft has no active player and no priority. Each pick round seals player
choices, commits picks, passes packs in seat order, then runs draft actions. If
players request actions at the same time and cannot agree, the RNG produces and
records their order.

Ability definitions need an active context in addition to active zones:

```rust
enum AbilityContext { GameZone(ZoneSet), Draft, DeckConstruction, Pregame }
```

Draft abilities use typed programs and host queries over the draft state.
Annotations record chosen colors, numbers, names, and component links under a
schema declared by the ability. The game setup copies no prose or opaque bytes;
it carries the typed component records into match state.

Projection reveals the current pack and drafted cards to their authorized
player, face-up drafted cards and rule-public annotations to all players, and
only counts for other hidden pools. Replay records pack contents, pick answers,
pass direction, RNG order, reveal changes, and annotation events.

Conspiracy setup builds decks and sideboards from the drafted pool, then lets
each player choose conspiracy components for the command zone. Hidden-agenda
objects enter face down with owner-only inspection. Turning one face up uses a
registered special action and a committed identity-reset event.

## Engine, events, and decisions

The engine needs typed queries for enabled modules, supplementary pile,
variant owner and controller, planar subject scope, special-action cost,
commander attribution and color identity, scheme trigger presence, draft
visibility, and command-object ability activity.

Committed events need these families:

- supplementary state: pile shuffled, top object exposed, object returned to
  bottom, face changed, and variant controller changed;
- Planechase: die rolled, chaos ensued, planeswalk batch committed, planar
  controller transferred, and planar duration expired;
- Commander: component designated, color choice fixed, command-zone cast
  counted, destination choice made, and commander damage accumulated;
- Archenemy: archenemy designated, scheme set in motion, scheme abandoned, and
  scheme returned;
- draft: packs opened, picks sealed and committed, pack passed, draft action
  ordered, annotation changed, card revealed, and card pool completed.

Decisions cover starting plane setup, planar pile choice, commander and color
choice, commander destination, life-setting team member, draft picks and action
order, conspiracy selection, and hidden-agenda reveal inputs. Each answer names
the variant record, authority, state revision, and visibility.

## Snapshot, protocol, projection, and replay

The private Protobuf schema needs module configuration, supplementary
components and piles, game implements, planar contexts, die state and usage,
Vanguard mapping, Commander designations and totals, Archenemy state, draft
session state, annotations, and open variant continuations. Stable tags bind
each record to its registered schema and module hash.

Player snapshots expose public command objects, face-up plane or schemes,
planar controller, planar die result, Vanguard modifiers, commander
designations, command-zone cast count, commander damage, archenemy roles, and
draft facts allowed by the viewer policy. They hide pile order, face-down
conspiracies, future RNG, sealed picks, and private annotations.

Protocol commands express variant intentions: roll the planar die, answer a
commander move, reveal a conspiracy, choose draft cards, or order a draft
action. Clients do not submit die results, pile order, derived commander tax,
or resolved scheme effects.

Production replay applies typed committed events to the same variant records.
Audit replay loads the pinned module set and validates setup, RNG draws,
choices, special-action costs, pile transitions, and state hashes. A replay
cannot infer variant state from card names or Oracle text.

## Invariants

1. The frozen ruleset owns one ordered module set and one schema version for
   each variant record.
2. Each supplementary object lives in the command region and in at most one
   ordered pile; one collection owns its order.
3. Dynamic variant ownership resolves to one live player before a rules query
   or departure transaction uses it.
4. Each planar context names one controller and flow; its face-up set and pile
   transitions preserve object generations.
5. Only special-action planar rolls increment the turn's escalating roll cost.
6. Commander identity belongs to designated components and survives zone,
   face, copy, meld, and merge changes under the component rules.
7. Commander tax and combat damage use component IDs, not card names or stale
   object IDs.
8. Scheme return waits for pending and stacked scheme triggers and runs before
   priority.
9. Draft picks and annotations preserve visibility and event order through
   deck registration and game setup.
10. Variant projections never serialize private pile order, hidden command
    faces, sealed choices, or RNG state.

## Delivery split

### Base model now

- Add ordered variant composition, typed module records, and lifecycle support
  for draft, pregame, and game stages.
- Add supplementary components, nested command-zone piles, dynamic owner
  bindings, command-object state, and typed game implements.
- Add component-persistent designations, printed and draft choices, Commander
  totals, planar contexts, scheme state, and variant event families.
- Extend authoritative and projected Protobuf families before importing casual
  cards.

### Deferred vertical slices

- Add Vanguard first after command-zone static and triggered abilities work.
- Add Commander designation, tax, move choices, and damage tracking as a
  sequence of small slices.
- Add Planechase after piles, source-less abilities, RNG actions, and
  multiplayer flow context work.
- Add Archenemy after shared team turns and scheme boundary work.
- Add Conspiracy Draft and Commander Draft after the draft lifecycle and
  visibility tests pass.

## Cross-chapter dependencies

- Chapter 1 owns game lifecycle, components, ownership, abilities, RNG,
  resources, outcomes, and extension records.
- Chapter 2 owns hand and life modifiers, names, mana-symbol parsing, color
  identity inputs, and printed choices.
- Chapter 3 owns nontraditional card types, command objects, face state,
  markers, and commander component arrangements.
- Chapter 4 must add ordered command-zone piles and distinguish face change,
  same-zone identity reset, zone change, and leaving the game.
- Chapter 5 owns precombat scheme actions, priority boundaries, per-turn planar
  action usage, and flow-specific turns.
- Chapter 6 owns static, triggered, activated, source-less, delayed, and
  draft-active abilities plus replacement processing.
- Chapter 7 owns state-based actions, face-down rules, meld, merge, copy,
  special actions, dice, and keyword actions.
- Chapter 8 owns teams, shared turns and resources, range exemptions, player
  departure, and Grand Melee flow contexts.

`design/game-state.md` must generalize `CardComponentState.owner` for communal
planar ownership and extend `RecordStore` ownership to draft sessions and
supplementary piles. Chapter 4's unordered `ZonePartition` cannot represent a
planar or scheme deck; the reconciled region model needs an ordered pile type.
