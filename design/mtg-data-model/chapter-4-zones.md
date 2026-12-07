# Chapter 4 Audit: Zones

Status: historical

## Finding

The vertical slice models five zone names and duplicates zone membership across
object fields and vectors. It cannot represent exile, command objects, zone
visibility grants, simultaneous moves, or the identity rules in 400.7. The
current `move_object` changes the generation but carries tapped state, damage,
and stat modifiers into the new existence. A zone change must reset object-local
state unless a listed rule exception retains a typed fact. The
generic `RegionState` design in [Game State](../game-state.md#5-regions-and-magic-zones)
provides the right container boundary, but the implementation still needs a
general zone-transition contract and zone-entry metadata.

## Rules coverage

| Rules | Current support | Required model or behavior |
|---|---|---|
| 400.1-400.12 General | `Zone` names library, hand, battlefield, graveyard, and stack. Moves increment an `ObjectId` generation. | Add all zones, scoped region identity, public and hidden access, ordered-zone rules, destination normalization to the owner's zone, zone admission queries, simultaneous transition batches, last known information, and rule-scoped links across new-object boundaries. Treat exile-to-exile, command-to-command, and turning a command object face down as identity changes. Keep outside-the-game cards outside the region table. |
| 401.1-401.7 Library | Each player has a top-at-end `Vec<ObjectId>` and draw events record an index. | Store a face-down ordered region, public count, private order, top-card reveal and look grants, ordered group insertion, Nth-from-top normalization, and shuffle identity epochs. Freeze top-card access changes during casting, activation, and special-action transactions. |
| 402.1-402.3 Hand | Each player has an ordered vector visible to its owner; views expose other hand sizes. | Add maximum hand size as a query-derived player fact. Preserve owner inspection and public count while treating arrangement as nonsemantic. Cleanup owns excess-card discard behavior. |
| 403.1-403.5 Battlefield | A shared vector owns permanents. Objects carry controller, tap state, damage, and stat deltas. | Admit only permanent roles, derive current controller and characteristics, and keep attachment and placement relations visible. Zone entry creates a new object after replacement processing. Rules queries default to battlefield scope unless an operation names another scope. |
| 404.1-404.3 Graveyard | Each player has a top-at-end vector and public projection of definitions. | Enforce owner destination, public inspection, stable top order, and owner ordering decisions for simultaneous entries. A format policy may relax graveyard-order preservation without changing zone identity. |
| 405.1-405.6h Stack | A shared `Vec<StackObject>` orders spells and one hard-coded trigger kind. A spell also has a card object in `Zone::Stack`; an ability does not. | Put spell and ability runtime objects in one ordered stack region. Give abilities their own object role. Store controller, source reference, captured choices, and ability definition. Add APNAP ordering decisions for simultaneous entries. Keep effects, static abilities, mana abilities, special actions, turn-based actions, state-based actions, concession, and player-leave processing off the stack. |
| 406.1-406.8 Exile | Missing. | Add a shared public region with per-object face state, viewer knowledge grants, face-down partition identity, random choice from an unknown partition, linked-exile relations, and return permissions. Exiling an exiled object creates a new object. |
| 407.1-407.4 Ante | Missing. | Reserve `ZoneKind::Ante` and a format capability. The format creates the shared public region and authorizes the narrow ownership-changing actions. Defer ante gameplay and tournament policy. |
| 408.1-408.3 Command | Missing. | Add a shared command region for emblems, designated cards, and variant objects. Model emblems as noncard runtime objects with static abilities. Zone rules can prevent protected card types from leaving. Same-zone entry and face-down changes create new objects. |

## Base structures

Keep `RegionId` as the canonical zone instance. Rules code may resolve a typed
address to that ID, but it must not reconstruct ownership from an enum payload.

```rust
enum ZoneKind {
    Library,
    Hand,
    Battlefield,
    Graveyard,
    Stack,
    Exile,
    Command,
    Ante,
}

struct ZoneAddress {
    game: GameInstanceId,
    kind: ZoneKind,
    scope: RegionScope,
}

struct RegionState {
    id: RegionId,
    address: ZoneAddress,
    order: RegionOrder,
    base_visibility: VisibilityPolicy,
    objects: Vec<ObjectId>,
    identity_epoch: u64,
}

enum RegionOrder {
    Unordered,
    TopAtEnd,
    StackTopAtEnd,
    RuleDefined(RulesTag),
}
```

`RegionState.objects` owns membership and order. `ObjectState.region` provides
a checked reverse link. Unordered regions retain codec order, but selectors
cannot use that order as a rules choice.

An object needs metadata for its current zone existence. Exile piles and
public-zone tracking cannot live in UI-only state.

```rust
struct ZoneEntryState {
    entered_at: Timestamp,
    face: ZoneFaceState,
    partition: Option<ZonePartitionId>,
    transition: ZoneTransitionId,
}

enum ZoneFaceState {
    FaceUp,
    FaceDown,
}

struct ZonePartition {
    id: ZonePartitionId,
    region: RegionId,
    reason: ZonePartitionReason,
    members: OrderedSmallSet<ObjectId>,
}

enum ZonePartitionReason {
    FaceDownExile { cause: CauseRef },
    ReturnGroup { link: TrackingLinkId },
    RuleDefined(RulesTag),
}
```

`FaceState` still owns the object's rules characteristics. `ZoneFaceState`
records whether viewers may inspect that zone existence. A face-down exiled
card has no characteristics for ordinary rules queries, even though an
authorized casting query may inspect its definition.

## Zone-transition contract

Replace card-specific movement events such as `CardDrawn`, `PermanentEntered`,
`CreatureDied`, and `SpellToGraveyard` with a reusable proposal and committed
batch. Higher-level events may cite the committed transition rather than own a
second move.

```rust
struct ZoneMoveProposal {
    subject: ObjectId,
    destination: ZoneAddress,
    placement: ZonePlacementRequest,
    cause: CauseRef,
    reason: ZoneMoveReason,
}

struct ZoneChangeBatch {
    id: ZoneChangeBatchId,
    cause: CauseRef,
    changes: NonEmptyVec<ZoneChange>,
}

struct ZoneChange {
    transition: ZoneTransitionId,
    old_object: ObjectId,
    last_known: LastKnownId,
    from: RegionId,
    from_position: RegionPosition,
    new_object: ObjectId,
    to: RegionId,
    to_position: RegionPosition,
    components: SmallVec<CardComponentId>,
    retained_links: SmallVec<TrackingLink>,
}

enum ZonePlacementRequest {
    Top,
    Bottom,
    NthFromTop(GameInt),
    RuleDefined(RulesTag),
}
```

The event carries both identities even when `from == to`. The reducer retires
`old_object`, constructs the recorded new existence from its component or
rules-created substrate plus explicit retained facts, updates component links,
inserts `new_object` at the committed position, and advances any hidden identity
epoch required by the operation. It does not copy counters, status, damage, or
continuous modifiers from the old object. One event batch records simultaneous
moves and each owner's private ordering choice.

`LastKnownState` captures the old existence before the reducer retires it.
`TrackingLink` grants only a named rule exception from 400.7. The link kinds
must cover at least:

- stack spell to resolving permanent, including paid costs and spent mana;
- an effect or cost tracking the public-zone object it moved;
- a zone-change trigger tracking the new public-zone object and old last known
  information;
- an Aura tracking its new graveyard object across a simultaneous move; and
- cast or play permission that follows the permitted card onto the stack or
  battlefield.

Stickers need a component-persistent public-zone record. Madness and future
exceptions can register typed link policies. A broad lineage query must not
make all former existences visible to rules code.

## Invariants

1. Each live object occurs in one region, and its reverse region link agrees.
2. Each game instance contains one library, hand, and graveyard region for each
   player. It contains at most one shared region of each enabled kind.
3. Library, graveyard, stack, and face-down partition order changes only through
   a committed rules event.
4. A destination for a library, hand, or graveyard resolves to the physical
   component owner's corresponding region.
5. Each completed zone transition retires the old `ObjectId`. Only a typed
   tracking link or last-known record crosses that boundary.
6. Public and hidden classify zones, not individual cards. Face state and
   knowledge grants refine what a viewer can inspect.
7. A shuffle or another identity-breaking operation rotates affected view
   handles and records the new region identity epoch.
8. Outside-the-game components have no `RegionId` and no live `ObjectId` until
   an effect brings them into the game.
9. Stack regions contain only spell and stack-ability roles. Battlefield
   regions contain only permanent roles. Command may contain card, emblem, and
   registered variant roles.

## Engine surface

Rules queries need typed operations for region resolution, zone admission,
owner-destination normalization, current position, top or bottom objects,
visibility, retained knowledge, legal inspection, and rule-scoped transition
tracking. Replacement processing lets the players named by 400.6 inspect the
moving object at the prescribed point, queries candidates from the proposed
move, and recomputes them after each replacement.

The engine needs decisions for contradictory replacement effects, relative
order of simultaneous entries into an ordered zone, and selection among hidden
exile partitions. A library or graveyard owner may make a private ordering
choice without revealing the result.

The committed vocabulary needs `ZoneChanged`, `ZoneChangePrevented`,
`ZoneOrderChanged`, `ZoneShuffled`, `KnowledgeGranted`, `KnowledgeExpired`, and
`ObjectCeasedToExist`. Trigger matching consumes committed semantic moves, not
diffs between snapshots. A transition event exposes old last-known facts and
the new object reference under the trigger's access policy.

## Snapshot, replay, projection, and protocol

The authoritative Protobuf must encode region records, all `ZoneKind` values,
object roles, zone-entry metadata, transition IDs, component links, retained
tracking links, knowledge grants, last-known records, and allocator state. It
must stop encoding library, hand, graveyard, battlefield, and stack as separate
root fields.

Private replay events record actual order, definitions, random results, and
both object identities. Player projections expose public zone contents,
permitted hidden facts, and public counts. They use `ViewHandle` in place of
`ObjectId`, rotate handles after identity loss, and redact private ordering.
Projected zone-change events must distinguish a known object, an anonymous
card, and an unknown member of a partition.

The decoder validates region scope, role admission, unique membership,
component conservation, positions, partition membership, knowledge targets,
transition links, and generation allocation. Canonical hashing includes each
authoritative fact and excludes view handles.

## Staging

### Base model now

- Add the complete zone vocabulary, region arena, component/object split, role
  model, zone-entry metadata, last-known arena, and typed tracking links.
- Add the general zone proposal and committed batch, including simultaneous
  moves, same-zone identity changes, positions, and replacement provenance.
- Add knowledge grants, hidden identity epochs, stack-ability objects, and
  snapshot/projection schemas that preserve these facts.
- Convert the current draw, play, cast, resolve, counter, and die paths to the
  general transition reducer before adding more card behavior.

### Behavior that can wait

- Ante actions and ownership transfer.
- Variant command-zone setup for Planechase, Vanguard, Archenemy, Commander,
  and Conspiracy.
- Face-down exile casting, linked-exile effects, stickers, madness, meld, and
  merged-permanent transition policies.
- Tournament policy that permits graveyard reordering.

The base schemas reserve typed extension points for these behaviors. Deferred
mechanics must not require another object identity or zone representation.

## Cross-chapter dependencies

- Chapter 1 owns object kinds, ownership, control, tokens, emblems, visibility,
  and outside-the-game components.
- Chapters 2 and 3 supply characteristics and card-type admission rules.
- Chapter 5 owns stack timing, turn boundaries, cleanup discard, and mana-pool
  emptying.
- Chapter 6 owns replacement processing, trigger capture, static abilities,
  linked abilities, effect tracking, and last known information queries.
- Chapter 7 owns face-down semantics, state-based actions, phasing, illegal
  action rollback, and zone-change keyword actions.
- Chapters 8 and 9 define multiplayer APNAP choices, player departure, command
  objects, and variant zone setup.
