# MTG Storage and Rust Patterns

Status: normative

## Decision

Vizier uses an explicit entity model built from typed arenas. It does not use a
general entity-component system. One match actor owns the authoritative state,
and each entity family has one arena or table within its lifetime scope. Each
game runtime owns its game-local payloads and derived caches. Match storage owns
physical components, shared allocation metadata and required typed history.
Follow [game-instance isolation](../early-expansions/game-instance-isolation.md)
for the pending migration from flat stores to runtime ownership.
Plain Rust structs and enums hold the state. Traits define algorithms and host
boundaries; trait objects never enter authoritative state, snapshots, events,
or continuations.

The design favors standard-library collections and project-owned arena types.
The team may add a dependency after measurements show that it improves a named
limit without changing allocation order, iteration order, or serialization.

## Storage layers

| Layer | Owner | Representation | Persistence and hashing |
|---|---|---|---|
| Frozen ruleset and cardpack | Process ruleset registry | Immutable dense tables behind shared ownership | Durable cardpack; match hash contains content hashes |
| Authoritative match state | One match actor | Owned structs, enums, typed arenas, ordered collections | Private snapshot; all semantic fields enter the canonical hash |
| Transaction state | Command executor | Private working state, proposals, undo journal, and invalidation set | Checkpointed only when suspended; unpublished work does not enter event history |
| Derived indexes and caches | Owning game runtime/sidecar; shared definition caches at match/ruleset scope | Maps, candidate lists, and cached query results keyed by typed IDs | Rebuilt after decode; excluded from snapshots and canonical hashes; game-local caches retire with their runtime |
| Committed event history | Append-only event store | Ordered semantic event batches | Durable Protobuf records plus event-chain hashes |
| Viewer projection state | Connection or projection actor | Handle map, knowledge epoch, acknowledgements, and delta baseline | Connection checkpoint only; excluded from rules hashes |
| Durable match records | Storage adapter | Versioned private snapshots, events, and metadata in Protobuf | Decoder validates into domain types before use |

The match actor may hold an `Arc` to a frozen ruleset and cardpack. The pointer
has no semantic value. `MatchHeader` pins the content hashes and versions, and
domain code refers to definitions through dense typed IDs.

## Entity storage

### Arena kinds

`vizier-core` owns two arena implementations:

```rust
struct DenseId<K> {
    index: u32,
    marker: PhantomData<fn() -> K>,
}

struct EntityId<K> {
    slot: u32,
    generation: u32,
    marker: PhantomData<fn() -> K>,
}

struct DenseArena<K, T> {
    values: Vec<T>,
    marker: PhantomData<fn() -> K>,
}

struct GenerationalArena<K, T> {
    slots: Vec<Slot<T>>,
    free: Vec<u32>,
    marker: PhantomData<fn() -> K>,
}

struct Slot<T> {
    generation: u32,
    value: Option<T>,
}
```

A dense arena appends values and never reuses an ID. A generational arena
reuses the last slot in its recorded free stack and increments the generation
before returning a new ID. Removal rejects a stale generation, clears the
value, and pushes the slot once. Generation overflow produces a typed engine
fault; it does not wrap.

Snapshots encode slot order, generations, vacant slots, and the free stack.
The canonical hash covers the same allocator state because future allocation
can affect events. A decoder rejects duplicate free slots, occupied free slots,
invalid generations, and IDs whose embedded slot disagrees with storage.

| Entity family | ID form | Store | Lifetime and removal |
|---|---|---|---|
| Card, face, ability, cost, selector, and program definitions | Dense `u32` newtypes | Frozen dense tables | Ruleset lifetime; no removal |
| Semantic registry entries | Dense `u32` newtypes | Frozen dense tables | Ruleset lifetime; no removal |
| Participants, seats, and teams | Dense checked newtypes | Dense maps indexed by seat or player | Match lifetime; departure changes status instead of reusing identity |
| Physical card components | `CardComponentId(u32)` | `DenseArena` | Match lifetime; identities are never removed or reused |
| Dynamic owner bindings | `OwnerBindingId(u32)` | `DenseArena` | Match lifetime; retired bindings remain tombstoned for provenance |
| Game instances | `GameInstanceId(u32)` | `DenseArena` of live-runtime or retired-history variants | Match identity lifetime; retirement consumes runtime and retains required history |
| Regions | `RegionId(u32)` | Per-instance `DenseArena` | Game-instance lifetime; stable zone identity |
| Last-known records | `LastKnownId(u32)` | `DenseArena` | Append-only while a snapshot or event can refer to the record |
| Runtime objects | Slot and generation | `GenerationalArena` | One rules existence; zone changes invalidate the old ID |
| Game flows | Slot and generation | `GenerationalArena` | One runnable or suspended flow; retirement invalidates the ID |
| Region containers | Slot and generation | `GenerationalArena` | One pile or group; removal invalidates the ID |
| Effects | Slot and generation | `GenerationalArena` | Effect duration; expiry invalidates the ID |
| Relations | Slot and generation | `GenerationalArena` | Relation duration; removal invalidates the ID |
| Extension records | `RecordId(u32)` plus schema ID | Dense match ID directory and game-owned payload vector | Declared game scope bounds owner/zone-following lifetime; retired games retain typed tombstones |

Each domain declares an uninhabited key type and aliases the matching generic
ID. `ObjectId = EntityId<ObjectKey>` cannot enter an effect arena even though
`EffectId` has the same fields. The arena creates IDs; decoders may construct a
raw ID only for validated lookup. A caller must copy an ID across mutation
boundaries and handle a `StaleId` result when the mutation may retire that
entity.

### Entity composition

`ObjectState` stores common identity, component lineage, location, ownership
inputs, face or copy profile, counters, statuses, designations, and one tagged
`ObjectRole`. The role enum holds card, permanent, spell, stack ability, token,
spell-copy, or emblem state. The model adds a reusable role variant when rules
give that role distinct invariants. It does not add one Rust type per card.

Effects and relations use their own arenas because they have identity,
lifetimes, and indexes independent from objects. An effect contributes to a
query; a relation records an edge. Neither store duplicates a derived current
controller or current characteristic.

The model does not attach arbitrary components to an entity. Optional core
facts use typed `Option<T>` fields or role variants. Registered mechanics use
schema-backed extension records under the restrictions below.

## Concrete data patterns

| Pattern | Use |
|---|---|
| Struct | Records with fields that coexist, including players, objects, effects, relations, events, and provenance |
| Tagged enum | Mutually exclusive roles, states, event payloads, decision shapes, duration kinds, and closed rules grammar |
| Typed state machine | Match, game-instance, flow, turn, priority, combat, transaction, decision, and continuation stages |
| Dense table | Frozen definitions and registries addressed by validated local IDs |
| Typed bag | Sparse counters, designations, and mana lots keyed by semantic IDs; zero entries are removed |
| Ordered vector or deque | Libraries, hands, graveyards, stack order, turn order, trigger queues, and worklists whose order affects rules |
| Ordered map | Sparse authoritative records that require canonical key order and have no dense identity domain |
| Bit set | Closed or frozen dense sets such as colors, types, capabilities, and zone masks |
| Schema-backed record | Registered extension state with frozen field types, visibility, hashing, and migration rules |

Rule-significant vectors define their direction in the field type or invariant.
For example, a library records whether index zero or the last index is the top.
Code does not infer orientation from call sites. Every object stores a reverse
`ObjectLocation`, and region validation checks that exactly one loose list or
container contains it.

Open typed bags use semantic IDs from the frozen ruleset registry. They encode
entries in local ID order. Closed sets use enums and explicit serialization
tags. Authoritative maps never depend on randomized hash iteration.

## Trait boundaries

| Boundary | Pattern | Ownership and dispatch |
|---|---|---|
| Arena identity | Generic `DenseId<K>` and `EntityId<K>` values | `vizier-core` owns the representation; domain crates declare zero-sized key types without implementing a trait |
| Event mutation | Existing `Reducer<S, E>` trait | A stateless Magic reducer uses generic dispatch; state stores no reducer |
| Canonical hashing | `CanonicalEncode` trait | Domain records feed a versioned hasher in field order; no reflection or memory-layout hashing |
| Domain validation | `ValidateDomain` trait | Decoders and checked mode call pure validators; validation caches stay outside state |
| Game host selection | `GameModule` trait | A service may hold `Arc<dyn GameModule>` before dispatching to a match actor; snapshots store the pinned module ID and version |
| Rules queries | Typed query structs and static evaluator methods | Magic owns query semantics; hot-path state stores query inputs and handler IDs |
| Projection | Typed projector functions | The match supplies read-only state and viewer knowledge; connection state owns handles |
| Protobuf codecs | Adapter modules with explicit conversions | Generated messages stay in `vizier-protocol`; domain crates validate each conversion |
| Native mechanic registration | `MechanicRegistration` trait at ruleset build time | The frozen registry stores stable handler IDs and immutable dispatch entries, never trait objects in match state |

The engine uses traits for stable algorithm contracts with more than one game or
storage implementation. Magic-specific operations stay ordinary functions or
methods until another implementation needs the same contract. Codec traits do
not leak generated Protobuf types into the domain.

Registered native handlers receive checked query and event-proposal interfaces.
The frozen ruleset maps a stable semantic handler ID to an immutable dispatch
entry. Match records, programs, effects, and snapshots store the handler ID.
They do not store a function pointer, vtable pointer, closure, `dyn Any`, or
native address.

## Extensibility

The frozen ruleset owns one `SemanticRegistry<K>` for each open vocabulary:
card types, supertypes, subtypes, keyword abilities, keyword actions, counter
kinds, designations, owner-binding policies, rules tags, extension schemas, and
native operation handlers. Each registry entry contains a stable external ID,
dense local ID, schema version, required capability, and content hash. Ruleset
construction sorts extension manifests, rejects conflicts, and freezes the
dense mapping.

Core fields cover identity, topology, location, ownership, control inputs,
characteristic inputs, counters, status, turn flow, events, execution, RNG,
knowledge, and allocation. A mechanic uses an extension record only when its
state does not fit a core semantic kind.

```rust
struct ExtensionRecord {
    id: RecordId,
    schema: StateSchemaId,
    owner: RecordOwner,
    fields: Box<[RecordValue]>,
    status: RecordStatus,
}

enum RecordValue {
    Bool(bool),
    Integer(CheckedNumber),
    SemanticId(SemanticValue),
    Entity(EntityReference),
    List(Vec<RecordValue>),
}
```

The schema fixes each field's tag, value type, bounds, visibility, hash status,
default, and migration rule. The loader converts field tags to dense positions.
Records cannot contain strings as semantic keys, JSON, opaque bytes, native
pointers, or facts that duplicate core state. The ruleset rejects a schema that
requests unbounded recursion or collections.

An extension record's game bounds its live lifetime. Zone-following retention
does not carry fields into another game. The reducer preserves origin tombstones
when an object crosses that boundary and when a game retires. Historical lookup
does not grant a live-game context. Keep the existing flat record codec and
record hash section independent of the owning runtime's storage layout.

## Mutation and invalidation

The production mutation path is:

```text
validated command or resumed decision
    -> typed event proposals
    -> replacement and prevention processing
    -> ordered committed event batch
    -> canonical Magic reducer
    -> authoritative state and ChangeSet
    -> state-based actions, triggers, and priority work
    -> commit event history and viewer projections
```

Command validation and rules programs read state through typed queries. They
cannot edit arenas. A transaction applies committed events to private working
state through the reducer and records undo data. Failure rolls back the private
state. Commit publishes the new state, revision, event cursor, state hash, and
event-chain hash as one actor operation.

A `ChangeSet` lists semantic categories and entity IDs changed by the reducer.
Derived indexes and caches consume that set after each event or batch. The
change set carries no authoritative facts and does not enter snapshots or
hashes. Checked mode rebuilds indexes and compares them with the incremental
versions.

Simultaneous rules actions use one proposal batch and one pre-batch observation
state. Each committed zone transition records old and new object identities,
component identity, old location, new location, LKI, retained relations,
source, cause, parent event, and transaction. Replay applies that committed
batch through the same reducer.

## Serialization and visibility

Rust domain records own semantics. Protobuf owns transport and durable framing.
The repository maintains separate message families for:

- private authoritative snapshots and suspended transaction checkpoints;
- committed events and replay batches;
- projected snapshots and projected events; and
- commands and decisions that carry viewer-scoped handles.

Private snapshots encode authoritative fields, arena allocator state, registry
and content hashes, RNG state, event cursor, event-chain hash, and codec
versions. They omit shared definition bodies and derived indexes. Decode order
is bytes to bounded Protobuf message, domain conversion, structural validation,
cross-reference validation, and hash verification.

The canonical state hash uses a project-owned field traversal with explicit
tags and numeric encodings. It does not hash Protobuf bytes. A format-only
Protobuf change leaves the canonical hash unchanged. An authoritative field
addition changes the canonical hash profile or supplies a defined default in
the existing profile.

The event store appends committed batches only after the actor accepts the new
state. Events carry enough provenance and LKI for replay and triggers. A replay
may start from a validated private snapshot, then applies committed events
through the Magic reducer.

Projection code reads authoritative state and `KnowledgeState` and writes new
viewer DTOs. It never serializes an authoritative record as a shortcut. A
connection-owned handle table maps `ViewHandle` values to entity IDs within one
viewer epoch. A shuffle or other loss of trackable hidden identity rotates the
epoch and invalidates affected mappings.

No trait object, cache, borrowed pointer, function address, display string, or
connection handle enters an authoritative snapshot.

## Crate ownership

| Crate | Ownership |
|---|---|
| `vizier-core` | Dense and generational arenas, typed arena IDs, checked scalars, match-neutral IDs, canonical encoding, RNG, transactions, and reducer contract |
| `vizier-rules` | Typed effect IR, query and selector model, verifier, capability contracts, and game-neutral registered-operation interfaces |
| `vizier-content-magic` | Source normalization, Oracle compilation, immutable card and face definitions, definition links, costs, ability records, and cardpack construction |
| `vizier-magic` | Magic registries, match state, objects and roles, zones, effects, relations, turn flows, rules queries, reducer, projection, validation, and domain-to-wire adapters |
| `vizier-protocol` | Protobuf generation, bounded framing, version negotiation, and generated wire types |
| Future service crate | Match actors, event and snapshot stores, connection sessions, authentication, and routing |

`vizier-content-magic` may depend on `vizier-rules` for verified programs. It does not
depend on `vizier-magic`. `vizier-magic` consumes the frozen content model and binds
its semantic IDs to Magic registries. `vizier-protocol` does not become a domain
dependency of `vizier-core` or `vizier-content-magic`.

## Base-model assignment

| State family | Canonical owner | In-memory representation | Behavior pattern | Serialized form | Derived indexes |
|---|---|---|---|---|---|
| Pinned configuration | Match actor / `vizier-core` | `MatchHeader` with typed hashes and versions | Immutable after creation | Private snapshot header and match metadata | Ruleset and cardpack lookup by content hash |
| Participants and topology | Match actor / `vizier-magic` | Dense players, seats, teams, and ordered rings | Typed status transitions | Private snapshot; projected public participant facts | Active seats, decision authority, next-player links |
| Frozen definitions | Ruleset registry / `vizier-content-magic` | Immutable dense tables and arena ranges | Compiler and verifier produce once | Cardpack; snapshot stores its hash | Oracle key and related-definition lookup |
| Semantic registries | Frozen ruleset / `vizier-magic` | Immutable dense tables with stable external IDs | Ordered registration and capability validation | Ruleset manifest and cardpack requirements | External-to-local ID map |
| Components and owner bindings | Match actor / `vizier-magic` | Dense component and owner-binding arenas plus typed `ComponentOwner` | Setup registers components; reducer binds and updates ownership | Private snapshot and relevant events | Components by origin, effective owner, and object lineage |
| Runtime objects and roles | Game runtime / `vizier-magic` | Game-owned generational storage, common record, tagged role enum; shared ID allocation metadata | Reducer owns create, transition, and retire | Private snapshot, object events, projected DTOs | Objects by region, controller, role, type, and ability |
| Game instances | Match actor / `vizier-magic` | Dense arena with live runtime or retired history, parent and status | Game-instance state machine | Private snapshot and lifecycle events | Children and runnable flows by instance |
| Flows and scheduler | Flows in game runtime; scheduler addresses at match scope / `vizier-magic` | Generational flow arena plus ordered runnable queue | Flow and scheduler state machines | Private snapshot and flow events | Runnable membership and instance ownership |
| Regions and containers | Game instance / `vizier-magic` | Dense regions, generational containers, ordered object vectors | Zone-transition reducer | Private snapshot and zone events | Reverse object location and visibility groups |
| Characteristic inputs | Objects and effects / `vizier-magic` | Definition IDs, profiles, typed bags, and effect references | Complete reference evaluator | Inputs in private snapshot; values in projections | Effect candidates by layer and affected kind |
| Counters, statuses, designations | Owning entity / `vizier-magic` | Typed bags, flags, and registered IDs | Semantic reducer events | Private snapshot and semantic events | Entities by kind when queries need them |
| Effects | Game runtime / `vizier-magic` | Game-owned generational storage with tagged effect payload and duration | Query contributions and expiry events | Private snapshot and effect events | Candidates by query, event, layer, source, and target |
| Relations | Game runtime / `vizier-magic` | Game-owned generational edge storage with typed endpoints | Reducer creates and removes edges | Private snapshot and relation events | Relation IDs by each endpoint and kind |
| LKI and provenance | Match actor / `vizier-magic` | Dense immutable LKI records and typed source/cause records | Transition builder captures; reducer validates | Private snapshot when reachable and committed events | LKI by transition or object lineage |
| Turn, priority, combat, triggers, and state-based work | Game flow / `vizier-magic` | Tagged state machines, ordered queues, and optional combat record | Magic procedure engine | Private snapshot and semantic events | Trigger and state-based candidates |
| Decisions and continuations | Game instance / `vizier-magic` | Typed decision records and resumable execution frames | Validate, suspend, revalidate, and resume | Private checkpoint; projected decision schema | Open decision by player and parent command |
| Transactions and RNG | Match actor / `vizier-core` | Undo journal, deterministic RNG, and allocator state | Generic transaction with Magic reducer | RNG and suspended journal in private checkpoint; random events in history | None |
| Mana, costs, and payments | Player, spell, or ability / `vizier-magic` | Mana lots, typed cost expressions, locked costs, and payment records | Cost solver proposes semantic spend events | Private snapshot, stack role, and committed events | Spendable mana candidates by restriction |
| Knowledge | Game instance / `vizier-magic` | Typed knowledge grants, epochs, and visibility policies | Projection queries and knowledge events | Private snapshot; filtered projection facts | Known objects and definitions by viewer |
| Extension records | Owning game runtime for live game records; typed history for required tombstones / `vizier-magic` | Dense records validated against frozen schemas and retention policy | Registered typed access and reducer events; explicit cross-game retention policy | Private snapshot and schema-specific projected fields | Records by owner and schema |
| Event history | Event store / service boundary | Ordered committed batches outside live state | Append after reducer commit; replay through reducer | Durable committed-event Protobuf | Sequence and transaction lookup |
| Allocation and canonical hash state | Match actor / `vizier-core` | Arena generations, free stacks, counters, revision, and hash cursors | Checked allocation and explicit traversal | Private snapshot | None |
| Viewer handles and delivery | Connection actor / protocol boundary | Per-viewer handle map, epochs, acknowledgements, and delta baseline | Projection and resume adapter | Projected snapshot, delta, and connection checkpoint | Authoritative ID to current handle |

## Rejected options

| Option | Decision | Reason |
|---|---|---|
| General ECS | Reject | Magic entities have a small set of stable roles, while snapshots require explicit field ownership, deterministic iteration, and cross-record validation. Sparse component composition would add query and serialization machinery without removing rules-specific systems. |
| Trait-object entities | Reject | Vtables and private implementor state cannot provide stable schemas, canonical hashing, bounded decoding, or portable replay. Per-entity allocation also conflicts with the live-state layout target. |
| Tagged roles in typed arenas | Select | A common object record plus a closed role enum preserves identity and shared invariants while giving each role typed fields. Registered mechanics remain data and handler IDs. |
| Schema-backed records for all state | Reject | Core rules need compile-time field types and direct invariant checks. Using schemas for all facts would weaken Rust exhaustiveness and make hot queries indirect. |
| Schema-backed records for extension state | Select with limits | Frozen schemas support new variant state while keeping field tags, bounds, visibility, hashing, and migrations visible to the host. |
| One map keyed by a universal entity ID | Reject | Universal IDs permit category mistakes and force runtime tagging for common access. Distinct IDs and stores keep invalid references out of APIs. |
| Trait per card or ability | Reject | Card-scale behavior belongs in definitions and verified effect IR. Native handlers represent registered mechanics shared across definitions. |

## Locked invariants

1. One store owns each authoritative entity. Indexes hold IDs and can be
   discarded.
2. Authoritative state contains no trait objects, raw pointers, callbacks,
   borrowed data, JSON values, or semantic strings.
3. The reducer owns mutation. Rules evaluation proposes events and reads typed
   queries.
4. Arena allocation state participates in snapshots and canonical hashing.
5. Rule-significant collections define and preserve a canonical order.
6. Frozen registries assign stable semantics before match creation. Matches
   store dense local IDs and the pinned ruleset hash.
7. Protobuf, projections, caches, and event storage remain boundary models.
   None becomes a second authoritative domain model.
8. Extension records cannot duplicate a core fact or bypass reducer,
   visibility, resource, replay, or migration controls.
