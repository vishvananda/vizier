# Chapter 3 Audit: Card Types

Status: historical

## Result

The current cardpack treats type as an exclusive execution variant. Magic
objects can hold several card types, and type changes can alter casting,
resolution, attachment, combat, and state-based actions without changing the
object's definition. The engine needs a multi-valued characteristic model and
typed rule queries before it adds more cards.

Several nontraditional card types live in the command zone and still have
controllers, face state, abilities, markers, or ordered piles. The current
`ZoneCard` role and flat command-region sketch cannot represent those facts.

## Section coverage

| Rules | Current slice | Base model required now | Execution that can wait |
|---|---|---|---|
| 300 | `DefinitionKind` selects one of land, creature, or instant. Engine branches use that enum for casting and resolution. | Store all fifteen card types in `CardTypeSet`. Make action, timing, spell, permanent, and resolution behavior typed rules queries over current characteristics. Give land precedence over other castable types and require kindred to have another type. | Casting every type combination and all type-changing effects. |
| 301 | The slice has no artifacts, attachment model, Vehicles, or Fortifications. | Add artifact subtypes. Let attachments target an object or player, own one relation, and revalidate from current types. Preserve printed power and toughness while a Vehicle is not a creature. | Equip, fortify, reconfigure, crew, and artifact state-based actions. |
| 302 | Creatures have fixed integer stats, marked damage, and lethal-damage handling. The engine has no combat, regeneration, control history, or summoning-sickness query. | Add optional power and toughness expressions, permanent damage state, and `controlled_since`. Keep dormant stat effects after an object stops being a creature. | Combat, haste, regeneration, full damage processing, and creature state-based actions. |
| 303 | The slice has no enchantments or player attachments. | Add enchantment subtypes, attachment target predicates, Aura entry choices, and attachment timestamps. Support one authoritative attachment relation to an object or player. | Enchant targeting, attach-on-entry replacement, Aura legality, Sagas, Classes, and Role uniqueness. |
| 304 | The slice casts three instant effect families and sends them to a graveyard. It has no reusable instant-timing query or battlefield-entry prohibition. | Represent Instant in `CardTypeSet`; separate an instant timing-window query from actual cast legality and add `CanEnterZone`. Resolution uses the compiled spell program, then proposes a zone move. | The full instant grammar and permission effects. |
| 305 | The slice models five basic lands as definitions that produce one mana. It hard-codes one land play and conflates a land play with a special permanent-entry event. | Distinguish `PlayLand` from `PutOntoBattlefield`, keep a per-turn play count, query the current allowance, derive intrinsic mana abilities from basic land types, and retain ability provenance. | Extra land plays, effects that play lands during resolution, and land-type-changing layers. |
| 306 | Source input accepts loyalty, but the cardpack drops it. The state has no loyalty counters or activation usage. | Add printed loyalty, typed loyalty counters, permanent-local turn usage, and planeswalkers as combat defenders. | Entry replacement, loyalty abilities, damage-to-counter removal, and zero-loyalty state-based action. |
| 307 | The slice does not admit sorceries. | Represent Sorcery and shared spell subtypes. Separate a sorcery timing-window query from actual cast legality, record cast timing facts, and prohibit battlefield entry. | Sorcery programs and effects that inspect off-timing casts. |
| 308 | The source parser can read `Kindred` as text, but the cardpack rejects it. | Represent Kindred beside another card type and share creature subtype IDs with creatures. | Kindred-specific compiler coverage; casting and resolution delegate through the companion type. |
| 309 | The design has an outside-game component pool and extension records, but no dungeon graph, venture marker, or command-zone dungeon object. | Add immutable room graphs, typed marker state, one active owned dungeon record per player, and command-zone object state. | Venture decisions, room triggers, completion, and dungeon state-based actions. |
| 310 | Source input accepts defense, but the cardpack drops it. The state has no protector relation or battle defender. | Add printed defense, defense counters, a persistent protector designation, and `DefenderRef::Battle`. Keep the protector when the object loses Battle or changes copiable values. | Entry choice, battle combat, damage-to-counter removal, Siege trigger, and zero-defense state-based actions. |
| 311 | The compiler recognizes a planar layout tag but rejects non-normal layouts. State has no planar pile or planar controller. | Add command-zone ordered piles, face state, a planar-controller designation, and command-zone activated ability support. A face-up to face-down transition can create a new object without changing zones. | Planechase setup, planeswalking, planar die, and chaos triggers. |
| 312 | The model has no phenomenon semantics. | Represent Phenomenon, face state, planar controller, encounter source, and the pending-trigger gate used by its state-based action. | Encounter triggers and forced planeswalk behavior. |
| 313 | The compiler recognizes a Vanguard layout tag but rejects it. Definitions omit hand and life modifiers. | Store the two modifiers, command-zone ownership and control, and command-zone static, triggered, and activated abilities. | Vanguard setup and format rules. |
| 314 | The compiler recognizes a Scheme layout tag but rejects it. State has no scheme pile or ongoing status query. | Add scheme pile order, face state, owner and controller, the Ongoing supertype, and command-zone ability activation. Compile `this scheme` as a source binding. | Archenemy setup, set-in-motion actions, and the return-to-bottom state-based action. |
| 315 | The cardpack rejects conspiracy definitions. State lacks pregame sideboard selection and face-down command objects with owner-only access. | Add pregame component selection, command-zone face state, owner/controller data, zero-characteristic face-down derivation, and knowledge grants. | Draft procedures, hidden agenda actions, start-of-game abilities, and Conspiracy format restrictions. |

## Common type model

Chapter 2 defines `TypeLine` and family-tagged subtypes. Chapter 3 needs the
complete fixed card-type vocabulary:

```rust
#[repr(u16)]
enum CardType {
    Artifact,
    Battle,
    Conspiracy,
    Creature,
    Dungeon,
    Enchantment,
    Instant,
    Kindred,
    Land,
    Phenomenon,
    Plane,
    Planeswalker,
    Scheme,
    Sorcery,
    Vanguard,
}

struct CardTypeSet(u16);

enum ObjectActionClass {
    PlayLand,
    CastSpell { default_timing: CastingTiming },
    NotPlayable,
}

enum CastingTiming { Instant, Sorcery }

enum ResolutionDisposition {
    EnterBattlefield,
    ExecuteThenMove { destination: ZoneKind },
    RulesDefined(RulesTag),
}

struct CastTimingFacts {
    had_priority: bool,
    active_player: bool,
    phase: PhaseKind,
    stack_was_empty: bool,
}
```

The Magic rules module derives these answers from current types, zone,
permissions, and restrictions. A `Land Artifact` card yields `PlayLand`; a
`Kindred Enchantment` spell follows enchantment casting and resolution. The
engine must remove branches on `DefinitionKind` and card names.

`TimingWindowOpen` checks priority, phase, and stack occupancy. `CanCastObject`
also checks permissions, restrictions, zones, and costs. Rules 304.5 and 307.5
need the first query. `SpellState` and its cast event keep `CastTimingFacts` for
later effects that inspect when a spell was cast.

The ruleset should register type behavior under fixed `CardType` tags. It can
share one handler among Artifact, Creature, Enchantment, Planeswalker, and
Battle for ordinary permanent-spell resolution. Type combinations use reviewed
precedence rules rather than enum declaration order.

## Permanent state

The existing permanent role needs control history, usage, and designations:

```rust
struct PermanentState {
    base_controller: PlayerId,
    controlled_since: Timestamp,
    status: PermanentStatus,
    damage: DamageState,
    battlefield_timestamp: Timestamp,
    turn_usage: ObjectTurnUsage,
    designations: OrderedSmallSet<DesignationId>,
}

struct ObjectTurnUsage {
    turn: TurnId,
    loyalty_ability_activated: bool,
    rules_defined: TypedCountSet,
}

enum DefenderRef {
    Player(PlayerId),
    Planeswalker(ObjectId),
    Battle(ObjectId),
}

struct DesignationState {
    id: DesignationId,
    subject: ObjectId,
    kind: DesignationKind,
    value: DesignationValue,
    established_at: Timestamp,
}

enum DesignationKind {
    BattleProtector,
    RulesDefined(RulesTag),
}
```

The summoning-sickness query compares `controlled_since` with the start
timestamp of the current controller's latest turn. A control change updates
that timestamp. Haste supplies a permission override; it does not rewrite the
history.

The battle protector belongs to the object existence and survives changes to
type and copiable values. A zone change creates a new object and drops the
designation unless a rule creates a new one. The event stream records each
protector choice and change.

## Attachments

The attachment record in `design/game-state.md` accepts only an object target.
Auras can enchant players, so the base relation needs this form:

```rust
enum AttachTarget {
    Object(ObjectId),
    Player(PlayerId),
}

struct AttachmentState {
    attachment: ObjectId,
    target: AttachTarget,
    established_at: Timestamp,
}
```

Current characteristics and the relevant ability define the attachment kind
and legal target. The relation does not cache `Aura`, `Equipment`, or
`Fortification`, because a continuous effect can change those types and
subtypes. Derived indexes may map either endpoint to the relation.

An ability phrase such as `equipped creature` or `enchanted player` follows the
live relation even after the source loses the named subtype. Battle supplies a
type-level prohibition that makes any attachment to or by it illegal.

Aura casting records its target in `StackChoices`. An Aura entering by another
path opens an `AttachOnEntry` decision when the effect supplies no target. A
transaction must handle the legal fallback: remain in the old zone, move from
the stack to the graveyard, or decline token creation. Equipment and
Fortification use unattached entry behavior instead.

## Command-zone cards, piles, and markers

Plane, Phenomenon, Vanguard, Scheme, Conspiracy, and Dungeon objects are not
permanents. Some still have a controller and live abilities. `ZoneCard` needs a
typed live payload:

```rust
struct ZoneObjectState {
    controller: Option<PlayerId>,
    face: FaceState,
    container: Option<PileId>,
    records: OrderedSmallSet<RecordId>,
}

struct CommandRegionContents {
    loose_objects: Vec<ObjectId>,
    piles: Vec<PileState>,
}

struct PileState {
    id: PileId,
    region: RegionId,
    kind: PileKind,
    owner: Option<PlayerId>,
    objects: Vec<ObjectId>,
}

enum PileKind { PlanarDeck, SchemeDeck, RulesDefined(RulesTag) }

struct MarkerState {
    id: MarkerId,
    kind: MarkerKind,
    owner: PlayerId,
    location: MarkerLocation,
}

enum MarkerKind { Venture, RulesDefined(RulesTag) }
enum MarkerLocation { Room { dungeon: ObjectId, room: RoomDefId } }
```

Chapter 4 should make the region plus optional pile position the sole location
owner. `CommandRegionContents` owns loose order and each pile owns its member
order. `ObjectState.region` and `ZoneObjectState.container` form validated
reverse links; they do not assign another order.

Variant modules can put the following typed schemas in the host-owned record
store:

```rust
struct DungeonDefinition {
    rooms: ArenaRange<RoomDefId>,
    top: RoomDefId,
    bottom: OrderedSmallSet<RoomDefId>,
    edges: ArenaRange<RoomEdge>,
}

struct DungeonProgress {
    player: PlayerId,
    dungeon: ObjectId,
    marker: MarkerId,
}

struct PlanechaseState {
    planar_controller: PlayerId,
    planar_pile: PileId,
}

struct ArchenemyState {
    archenemy: PlayerId,
    scheme_pile: PileId,
}
```

The schema registry gives these records stable tags, field types, visibility,
and migration rules. The state hash and snapshot codec can inspect each field.

## Rules queries, transitions, and decisions

The type layer needs these queries:

- `ObjectHasType`, `ObjectHasSubtype`, and `ObjectHasSupertype` over current
  characteristics;
- `ActionClass`, `TimingWindowOpen`, `CanCastObject`, `CanPlayLand`,
  `CanEnterZone`, and `ResolutionDisposition`;
- `CanAttack`, `CanBlock`, `CanActivateTapCost`, and `DefendingPlayerFor`;
- `CanAttach`, `LegalAttachmentTargets`, and `AttachmentStillLegal`;
- `ControllerOfZoneObject`, `AbilitiesActiveInZone`, and
  `CharacteristicsVisibleTo`.

The engine needs reusable committed events rather than card-type event names:

```rust
enum TypeRelevantEvent {
    ObjectMoved(ObjectMove),
    SpellCast(SpellCastEvent),
    SpellResolved(SpellResolutionEvent),
    LandPlayed(LandPlayEvent),
    CounterChanged(CounterChangeEvent),
    DamageDealt(DamageEvent),
    AttachmentChanged(AttachmentChangeEvent),
    DesignationChanged(DesignationChangeEvent),
    FaceChanged(FaceChangeEvent),
    ObjectIdentityReset(ObjectIdentityResetEvent),
    PileChanged(PileChangeEvent),
    MarkerMoved(MarkerMoveEvent),
}
```

`ObjectMoved` carries old and new object IDs, both regions, position data,
component lineage, cause, and last-known information. This one event family can
drive enters, leaves, dies, and command-zone restrictions. The current
`LandPlayed`, `PermanentEntered`, `SpellToGraveyard`, and `CreatureDied` events
encode narrow paths and cannot support general zone triggers.

Typed decisions cover Aura attachment, a battle protector, a dungeon and room
path, a planar or scheme action, and pregame conspiracy selection. Each answer
records semantic IDs, authority, source, legal schema, and state revision.

State-based work must check lethal creature damage, illegal attachments, zero
loyalty, battle conditions, Role uniqueness, phenomenon departure, dungeon
completion, and scheme return in the pinned order. The base state needs enough
facts to suspend before a player receives priority even while those evaluators
remain unimplemented.

## Snapshot, replay, protocol, and projection

The private Protobuf schema needs `CardTypeSet`, subtype IDs, current face and
copy inputs, counters, control timestamps, object usage, attachment targets,
designations, command piles, markers, and typed variant records. Stable numeric
tags must cover all fifteen card types even before the engine executes them.

Committed events need the generic identities and before-and-after facts listed
above. Audit replay recomputes type queries under the pinned ruleset. Production
replay applies events without consulting Oracle strings or a card-specific
handler.

Player projections need visible current types, subtypes, supertypes, colors,
power, toughness, loyalty, defense, attachments, counters, defenders, command
objects, piles, and markers. Projection policy hides a face-down conspiracy's
definition and characteristics from other players while letting its controller
inspect it. A face-down conspiracy has an empty current characteristic record;
redaction alone cannot model that rule.

Face-up to face-down changes for Plane and Phenomenon allocate a new object ID
even though the command-zone location stays the same. Projection rotates the
view handle when the viewer loses trackable identity.

## Invariants

1. `CardTypeSet` can contain any rules-legal combination; no exclusive enum
   owns type behavior.
2. A land with another type uses the land-play action and cannot become a spell
   through its other type without a rule override.
3. A timing-window query ignores spell-specific permissions and restrictions;
   a cast-legality query includes them.
4. Each Kindred object has another card type and uses creature subtype IDs.
5. Current type controls whether power, toughness, attachment, combat, and
   ability rules apply. State keeps dormant effects and printed values.
6. Each attachment has one target. The attachment collection owns the relation.
7. `controlled_since` changes with control and object identity, not with a
   derived type change.
8. A battle has at most one protector, and that designation survives loss of
   Battle and copy changes within the same object existence.
9. Each command-zone object has one canonical region or pile position. Pile
   order and flat region order never compete.
10. Face-down conspiracies have no characteristics and grant inspection only to
   their controller.
11. Type-based state actions finish before the engine grants priority.

## Delivery split

### Base model now

- Add all card-type and subtype tags to definitions, cardpack serialization,
  and current-characteristic projections.
- Replace `DefinitionKind` with characteristic sets and typed rule queries.
- Add control timestamps, object turn usage, counters, attachment targets,
  designations, command-zone object payloads, piles, markers, and typed records.
- Replace narrow move events with a general object-move contract and last-known
  data.
- Reserve private, event, replay, and player-projection schema tags for these
  records.

### Deferred vertical slices

- Keep the current land, creature, and instant behavior while routing it through
  the new queries and events.
- Add Sorcery, Artifact, Enchantment, Planeswalker, and Battle behavior in
  mechanic slices.
- Add Dungeon, Planechase, Vanguard, Archenemy, and Conspiracy through their
  variant modules after the shared command-zone model works.
- Implement subtype mechanics such as Equipment, Aura, Vehicle, Saga, Class,
  Role, and Siege with the chapter 6 and 7 effect systems.

## Cross-chapter dependencies

- Chapter 1 owns objects, characteristics, ownership, control, counters,
  damage, and the permanent definition.
- Chapter 2 supplies names, color, mana cost, type lines, numeric expressions,
  and modifiers.
- Chapter 4 must reconcile region membership with command-zone piles and define
  blocked zone moves for nontraditional cards.
- Chapter 5 supplies turn-start timestamps, casting windows, combat defenders,
  priority boundaries, and state-based scheduling.
- Chapter 6 supplies casting, resolution, attachments, static abilities,
  triggers, replacements, continuous effects, and source binding.
- Chapter 7 supplies keyword mechanics, copy and face changes, counters,
  dungeon actions, Sagas, Classes, and state-based actions.
- Chapter 8 defines opponent and defending-player queries for battles and
  multiplayer control changes.
- Chapter 9 owns Planechase, Vanguard, Archenemy, Conspiracy Draft, and their
  setup records.

`design/game-state.md` needs three corrections from this chapter: attachments
must support player targets, zone-card roles must support controllers and face
state, and regions must represent ordered command-zone piles without a second
owner for object location.
