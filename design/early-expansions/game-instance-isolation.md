# Game-instance runtime isolation

Status: active

Release decision: ship the tested Shahrazad path after release checks. Remaining
multiplayer continuation, variant and scoped-access work is tracked in the
[follow-up](multiplayer-continuations.md); it is not a pre-admission requirement.

Live/history storage, game-owned entities, records and indexes implemented.
Checkpoint work, evaluator queries, effect planners, trigger observers, stack
parameters and the action/choice planners below now carry explicit game/flow
ownership. Event invalidation and rollback target affected games.
Remaining rule consumers and acceptance checks stay open.

Library search, top-card ordering, ordered zone returns and controlled-hand
planning now use `RulesQuery`. Their coordinators reject foreign-flow cursors;
controlled-resolution authority uses scoped effects and stack sources. See the
[library-choice evidence](subgames.md#library-choices-and-controlled-resolution).

The departure coordinator refreshes surviving payment decisions against
reducer-staged state and reuses checkpoint validation. Scoped resolution access
also supports the current retired stack incarnation, with immutable historical
snapshots and indexed source information. See
[retired-resolution payment evidence](subgames.md#continue-payment-from-a-retired-resolving-ability)
for coverage, index costs to measure and remaining continuation work.
Life payments now use that retained subject too. Counter-quantity decisions
recompute their bounds after departure through the checkpoint validator's query.
See [resource-payment evidence](subgames.md#life-and-counter-payments-across-departure).
Stored-integer metadata and number-choice completion now use scoped resolution
access. Busy concessions remain unadmitted until revision validation; retain
the host's original request fences across deferred work. See
[admission and scope evidence](subgames.md#concession-admission-and-scoped-number-choices).
Surviving non-payment number choices reuse the decision refresh too; stored-value
effects skip vanished or phased-out incarnations. See the
[number-choice continuation evidence](subgames.md#non-payment-number-choices-across-departure)
for tested paths and the separate departed-chooser requirement.
Stored-integer choices now support replacement selection after the controller
leaves, including another departure before the answer. The cursor retains a
typed player-choice purpose and the original ability controller. See
[replacement-choice evidence](subgames.md#replace-a-departed-number-chooser)
for the bounded implementation and remaining choice kinds.

Parent: [Shahrazad and subgames](subgames.md).
Integration: [shared backend baseline](subgame-main-integration.md).

## Decision

Give each game instance ownership of its mutable runtime. Use the same runtime,
setup constructor, rule evaluator and reducer for the root game and its children.
Retirement consumes that runtime and retains a typed historical summary.

This replaces the subgame plan's global-arena filtering and field-by-field
retirement as the final isolation mechanism. Keep the existing rules contract,
typed subgame IR, Oracle renderer and acceptance matrix. Complete this ownership
change before extending the remaining subgame implementation.

## Evidence and limits

At review, `GameInstanceState` owned players, regions, flows and knowledge.
Object, relation, effect and extension-record payloads and the four derived
indexes now belong to their `GameRuntime`; match storage holds the ID directories.
Owner bindings retain their declared match lifetime. `FlowContext` provides scoped
reads; borrowed `RulesQuery` consumers can no longer reach match-wide stores.
Other engine-based rule helpers still need migration.
`subgame_retirement::clear_resources` cleared individual
fields, and `resources_are_clear` repeated the same inventory. A developer could
omit a new field from both functions without failing validation. The first storage
slice replaces both functions with a typed live/history record. The pending-work
audit below separates scoped decision frames from the shared command journal;
unrestricted rule access remains open.

Child creation already constructs fresh state. Preserve that behavior. The
ownership refactor removes teardown bookkeeping and restricts cross-game access;
it does not replace rule-required setup, card transfers or multiplayer departure
procedures. Departure during resolution remains general Magic rules work.

## Ownership contract

```text
Match coordinator
  shared definitions, physical components, ownership and journal
  game instances
    identity and parent/flow relationship
    Live(GameRuntime) or Retired(GameHistory)
```

`Live` includes running, suspended and completed-but-not-yet-retired games.
Completion must retain the runtime until the return procedure finishes.
`Retired` cannot contain a runtime or provide a gameplay context. Preserve the
distinction between a game and its flows; this change does not implement variants
with several concurrent flows or replace their scheduling policy.

| Lifetime | Contents | Access and disposal |
|---|---|---|
| Match | Pinned ruleset/cardpack, participants, physical components and current ownership, ID allocation metadata, RNG, scheduler addresses, command deduplication, event/revision cursors and durable journal | Coordinator-owned; typed queries expose the facts a rule operation needs |
| Game setup | Starting resources, participant/team topology, zone and format policies | Shared root/child constructor uses explicit setup inputs; do not inherit current life, current hand size or transient parent effects |
| Live game runtime | Player/team resources and authority, regions, flows, objects, effects, relations, game designations, knowledge, live extension records and suspended rules work | One owner per entity family within the game; retirement releases these stores together |
| Derived game state | Characteristic, effect, proposal and other game-dependent indexes/caches | Owned by the runtime or a co-owned sidecar; discard with that runtime and rebuild on restore |
| Game history | Parentage, outcomes, retirement event and identity/topology facts needed by historical references | Typed summary without live players, zones, effects, knowledge or executable work |
| Historical rule information | Immutable last-known information (LKI), provenance and schema-required tombstones | Retain required records with their origin game and visibility; historical lookup grants no live-game access |

Physical-card ownership remains match-owned, including ownership changes.
Game-scoped owner-binding policies and component-associated extension state must
declare their lifetime. A shared component ID does not make its game-local
counters, records or knowledge match-global. Reuse the existing record retention
contracts; require a typed rule policy for permitted cross-game retention.

Suspended parent programs belong to `GameRuntime.state.execution`. Keep their
typed continuations there while a child runs. `MagicEngine.in_flight` holds one
active decision record, with an explicit `FlowAddress` and a match-wide revision,
event and RNG fence. The coordinator retains this checkpoint-only record until
the decision finishes or a rules action cancels it. It is not a parent-frame stack.

`MagicEngine.boundary_work` owns one speculative command transaction, including
working match state and unpublished events. That transaction can span child
return and parent aftermath. Keep its journal, command identity, counters and
publication at match scope. Group its game-relative values in `BoundaryGameFrame`
and replace the whole frame on a game handoff. Deferred observations retain their
own flow addresses, including observations for a suspended parent.

Use this separation for new fields: decision and boundary-frame data needs a
game/flow owner; suspended programs need runtime ownership; transaction-wide
data belongs to the coordinator. Putting a second speculative match snapshot or
pending-command scheduler inside each runtime would duplicate this executor.
Keep checkpoint-only choices outside committed state hashes and event publication.

## Scoped access and identity

Use the existing flow-context work to build a restricted gameplay API. Ordinary
queries, effect evaluation, triggers, costs, decisions and projections receive
one explicit game/flow context plus narrow shared-definition/component queries.
They cannot enumerate another game's live objects or request unrestricted match
state. Mutations remain event proposals checked by the canonical reducer.

Keep raw storage private to the storage, lifecycle and serialization boundary.
Use Rust module visibility and compile-fail/API-boundary tests to enforce this;
a convention to call `active_objects()` cannot provide the guarantee. Trusted
snapshot/hash adapters may traverse all frames, but ordinary rule modules must
not use those adapters to recover unrestricted access.

Move game-local entity payloads into game-owned stores. Match-owned allocation
metadata or an ID-only location index may coordinate those stores; neither may
hold a second live payload. Preserve typed ID domains, stale-generation rejection
and deterministic allocation/iteration. Preserve existing ID encodings and order
for representation-only changes. Prove the storage/allocator mapping with a
small create/move/retire/reuse/replay test before migrating rule consumers.

Historical references keep their origin game. An explicit LKI source in a
continuation permits the required historical read, not enumeration of that
game's remaining state. Validate the minimal retired topology against those
references; do not retain an empty `GameInstanceState` for validator convenience.

## Lifecycle and cross-game operations

1. Save the creating flow's typed resolution continuation. Construct the child
   through ordinary setup with explicit format inputs and recorded randomness.
   Transfer permitted physical components through the normal zone-event path.
2. Execute the child through the common engine. Preserve parent runtime state
   while the creating flow waits; keep any other flows under their variant's
   policy. Do not restore a copied parent over rule-authorized changes.
3. On completion, use the format policy to return eligible physical cards and
   handle command-zone/nontraditional exceptions. Preserve current ownership,
   component identity, source LKI and deferred parent observations.
4. Through the reducer, replace the completed child runtime with its history
   summary. Retain the displaced runtime in the transaction's undo ownership
   until commit. Failure must restore both games, allocation/RNG state and
   cursors; successful commit releases child resources.
5. Resume the creating program's typed aftermath and place deferred parent
   triggers at the required boundary. Reuse this procedure for nested returns.

The coordinator owns a small set of typed cross-game operations: start, permitted
physical-card entry/return, historical observation and parent resumption. Ring
of Ma'ruf needs access to cards in an enclosing game; route that request through
this boundary. Apply ordinary zone-change semantics, including parent reference
rebasing and deferred departure triggers. Do not copy a physical card or allow
unrelated games as transfer endpoints.

Dropping runtime storage performs no gameplay actions. Emit and validate required
semantic events before retirement; memory destruction must not run effects,
draw randomness or publish events. The explicit return policy stays because the
rules determine which cards cross the boundary. Remove `clear_resources` and its
mirrored emptiness validator once the owning lifetime replaces them.

Use the current transaction/yield protocol for bounded work. Checkpoints must
contain the typed active cursor and suspended frames; resuming or retrying must
not repeat transfers, life loss or child retirement. Retirement must reject a
live descendant, unresolved transfer or live external reference that the return
procedure has not reconciled. Preserve required historical references instead
of demanding that all references disappear.

## Implementation sequence

All four steps remain open. Work in `codex/shahrazad-subgames`; leave the backend
worker's worktree unchanged. Coordinate shared state/query/codec changes at a
completed boundary. Preserve the uncommitted behavior fixes and tests. Focused
engine and wire tests now cover the starting-resource edits present at review.
The final combined gate remains deferred.

1. **Own runtime and history.** Inventory the fields in `MagicState`,
   `GameInstanceState` and `MagicEngine` against the table above. Add the common
   setup/runtime/history types, game-owned stores and allocator mapping. Extend
   reducers, rollback, hash traversal and codecs together. Prove root gameplay
   and the create/move/retire/reuse sequence with focused tests. A wrapper around
   the old global stores is an intermediate step, not completion.
2. **Restrict gameplay access.** Move query/effect/trigger/decision consumers to
   game contexts and scope their indexes. Include live extension records and
   game-dependent caches. Test rejected foreign IDs and historical-source reads;
   enforce the module boundary before calling this step complete.
3. **Replace lifecycle cleanup.** Route start, outside-game entry and return
   through the coordinator. Consume runtime state on retirement, preserve required
   history, and remove reset/emptiness lists. Test nested games, parent-source
   departure, rollback and restore at each transfer/resumption boundary.
4. **Finish Shahrazad and admit it.** Complete the remaining setup/return policies,
   choice/departure interruption and running-work behavior. Preserve the compiled
   aftermath and source-blind Oracle roundtrip. Add the portable foundation matrix
   and canonical ARN case, then run the combined delivery gates before admission.

### Current storage boundary

`GameInstances` stores `Live(Box<GameRuntime>)` or
`Retired(GameInstanceHistory)`. Gameplay lookup and iteration exclude retired
records. Hash and snapshot adapters can inspect both variants. Retirement
discards the completed runtime; history contains parentage, outcomes,
event cursors and the identities needed by historical references. Each historical
flow retains its last turn ordinal to validate duration references without a turn
machine. Retired games cannot provide `FlowContext`.

The reducer no longer calls a field-reset list or its mirrored emptiness check.
Retirement moves the original runtime allocation into the existing undo journal.
`UndoJournal::apply_exchange` reserves capacity and performs read-only preparation
before an infallible ownership exchange. The lifecycle reducer validates the
retirement and builds its history, then exchanges variants. A late event failure
restores the same allocation, including warm caches; commit drops it. Completion
remains distinct from retirement so the return procedure can use the completed child.

Private snapshot field 33 holds retired histories; field 4 holds live instances.
Reject retired statuses in live payloads, duplicate identities and malformed
history. Keep this within the coordinated unpublished state-42/hash-30 migration.
Starting-resource fields account for the changed root known-answer hash; the
live/history wrapper preserves live-instance hashing.

`GameRuntime` owns `GameInstanceState` and object/relation/effect payload stores. Each
family has a `GameEntityDirectory` wrapping the existing `GenerationalArena`.
Its entries contain an owning game ID and a derived payload position, never a
second payload. `GameEntityStore` packs payloads in a vector; a separate ordering
vector preserves canonical ID traversal. Removal swaps the final payload into
the freed position and updates its directory entry. No per-game vector grows to
the match's global slot count.

Physical positions are derived layout, excluded from wire encoding, canonical
hashes and logical equality. Restoring flat slots may produce a different packed
order. Validation checks every directory-to-payload mapping before accepting
state; corrupt offsets cannot pass merely because logical equality ignores them.

`FlowContext` object, relation and effect point lookups reject foreign and stale
IDs. Active-object/effect enumeration and scoped relation/effect iteration visit
only the owning stores. Attachment lookup derives the source's
game, so parent observations still read the correct store during a child game.
The three typed adapters share `game_entity_access!`; they keep separate ID domains
and concrete payload types. This is storage plumbing, not a new runtime extension
registry or second reducer.

Trusted hash/snapshot adapters traverse directory slot order and emit the existing
flat object/relation/effect layouts. Decode validates the allocator, distributes payloads to
live games and checks both sides of the directory/store mapping. Native tests
prove flat restore and hash parity across live children and retired history.
Relation/effect insert/remove undo retains one affected entry; zone-change rollback
retains the affected runtime stores and an ID-only directory copy.

Object zone changes remove the old incarnation from its game-owned store and
insert successors under their destination games. Physical components remain
match-owned; their current-incarnation links follow those events. Zone rollback
restores runtime payloads and allocator directories together. Root and child
object creation, queries and zone reducers use the same adapters. The hash-replay
benchmark's sparse-arena fixture now loads through the flat snapshot adapter.

`GameRuntime.indexes` owns the characteristic-effect, conditional-duration,
proposal-effect and static-source caches. Candidate queries select a live game
before building or reading an index. Cross-game proposals visit the games named
by their event; checked queries compare against scoped complete scans. A child
query does not populate a cold parent's indexes.

Runtime clones discard these derived indexes, and codecs and canonical hashes
omit them. Restore populates proposal/duration indexes from each live store;
characteristic/static indexes rebuild on demand. Retirement releases the child's
indexes with its runtime. Event invalidation and rollback select the affected
games as described below. Whole-match invalidation helpers remain confined to
tests and performance fixtures.

`GameRuntime.records` owns an append-only vector of extension records. A dense
match directory preserves IDs and maps them to game/position pairs. The store
uses direct lookup without per-record map nodes. `FlowContext` rejects foreign
IDs before reading their payloads and excludes tombstones from live queries.
Nested record references must stay in the record's game.

Retirement moves this vector into the historical game summary and marks its live
records as tombstones at the retirement event. Keep the existing tombstone field
payloads; this does not introduce a new field-compaction policy. The journal
retains the IDs that were live, so rollback restores their statuses and original
field allocations. Previously tombstoned records keep their removal cursors.
This inverse adds no record-field clone; the existing zone-change undo path still
uses broader state snapshots and remains a separate allocation cost.
Flat wire records and canonical record-section traversal retain global ID order;
the instance hash excludes their backing storage. Retirement now dirties the
record section as well as the instance section.

### Borrowed rules-query boundary

`RulesQuery` now captures one validated `FlowContext`. Its match-state reference
and context fields are private to the adapter module. Target predicates/offers,
text substitutions, untap and skip-turn selection use scoped methods; they cannot
extract match storage or replace the context through a struct update. Constructors
support the active flow or an explicit live flow for coordinator-owned parent
inspection. Staged queries borrow the reducer's working state without cloning
history or retargeting the scheduler.

Object, ownership, controller and characteristic reads reject foreign game IDs
before calling the shared derivation implementation. Historical reads check the
LKI record's origin game. Targeting checks both source and target scope, including
player targets whose source reference belongs to another game. Protection and
untap-restriction bridges keep raw storage inside the adapter. Trigger placement
retains allocator/event planning in its coordinator; its target queries use the
same restricted view.

The engine's public owner/characteristic queries use this scope too. Implement
`RuntimeQueries` on `RulesQuery`, not `MagicEngine`. The ability-target adapter
holds the scoped view and captured ability inputs. Spell effects, entry programs,
mana triggers and subgame aftermath pass that view to the evaluator. Trigger
conditions use the same implementation; remove the duplicate condition-query
adapter. Keep trigger-stage verification and reject foreign condition sources.

Engine-backed constructors borrow committed history behind a private field.
State-only constructors support staged and deferred trigger queries; history
queries on those views return unavailable rather than an invented zero. Filter
damage recipients by game before inspecting source characteristics. Count a
creature's death only if its battlefield origin and graveyard successor belong
to the queried game, even when two games share numeric region IDs.

Scope counter reads, activation designations and current-incarnation lookup too.
Counter queries reject foreign/stale IDs and preserve the existing phased-out
zero result. Physical lineage lookup checks the resulting incarnation's game;
token/virtual lineage lookup visits only the game's object store. Lifecycle
transfers retain explicit cross-game access. The isolation fixture uses that
boundary to move parent cards, then an explicit parent query to inspect the
suspended game without retargeting the scheduler.

Native tests cover colliding flow IDs, foreign live/LKI values, stale objects and
flows, valid parent reads, typed target/untap predicates and borrowed-state identity.
The return test rejects queries against retired history. A compiler test extracts
the production field declaration and checks it in the same module topology:
definition access compiles; direct `state`, `context` and `history` access fail
with E0616.
It substitutes unit types for engine dependencies to test visibility without a
second engine build. This test covers the field boundary, not arbitrary method
implementations or all remaining rule modules.

Runtime regressions execute verified IR against scoped counters, damage and death
history. A compiled Nether Shadow condition rejects a foreign source through the
active-child API; deferred parent observation evaluates against its captured
address. Keep both checks so ordinary isolation does not disable parent lifecycle
inspection.

Engine-based command/effect helpers outside this borrowed-query family can still
reach raw match state. Continue their context migration before closing the access
step. Keep root behavior, parent lifecycle observations and staged-state queries
in the regression set.

### Effect planning and paid permissions

Pass `RulesQuery` into read-only effect planning. Existing engine callers can
convert an immutable borrow at the call boundary; the planner receives no engine
or match-state reference. Mutable coordinators select their view before calling
the planner. Keep effect-ID allocation, transaction staging and event publication
in the existing coordinator. Expose the timestamp and transaction cursors as
values for event construction, without exposing their storage or mutation.

The migrated family includes effect constructors, counter and stored-value
mutations, damage recipients, sacrifice and ordinary target-based zone moves.
Resolution numbers, permanent-selection predicates and captured trigger-reference
queries use the same view. Extract prevention constructors and power/toughness
constructors into their own modules; retain one implementation of each operation.

Scope effect lookup and iteration, including duration checks. Check a duration's
game or source origin before invoking the canonical duration evaluator. Paid
prevention, delayed-effect cancellation and life-paid mana permissions must use
this lookup. A child command naming a parent's permission rejects without changing
state or committed batches. Explicit parent views can still plan parent events
while the child runs; they do not retarget the scheduler.

Counter, damage, sacrifice and target-based zone planners reject foreign/stale
objects before constructing their mutations or requests. Preserve phased-out
behavior: counters produce no mutation, and damage/sacrifice produce no recipient
or request. These checks do not replace canonical event validation. Factories that
copy captured IDs without reading their objects still rely on that validation;
the query adapter restricts reads, not the construction of arbitrary event values.
Trusted lifecycle operations retain their declared cross-game transfers.

Four native regressions cover rejected foreign/stale targets, phased-out objects,
the three paid-effect families and colliding parent/child duration identities.
The planner test commits independent parent and child counter, stored-value and
life changes, then compares checked execution, production execution and event
replay. Keep these tests beside the evaluator and field-privacy regressions.

Prevention resolution now receives a scoped view and an explicit slice of retained
ordering choices. The engine coordinator checks the decision's flow address and
proposal before passing those choices. Keep its checkpoint storage outside the
resolver. Validate damage sources, recipients and prior prevention identities
before protection or static matching; matching by player ID alone must not admit
a parent-game recipient. Source-characteristic traversal uses scoped live/LKI
reads, and redirected player damage carries the selected game's identity.

Resolve prevention, redirection and regeneration against the selected effect and
object stores. Scope APNAP order and the priority recipient through the adapter.
Group the prevention-construction dispatch in the prevention module to keep the
general spell resolver within the function-size limit. Ordinary destruction and
counter selection ignore foreign objects. Graveyard and stack-exit builders now
return a typed error for foreign/stale objects; validate current ownership before
constructing a graveyard request. Stack-exit requests require a spell and preserve
virtual-copy retirement. These checks leave lifecycle transfers unchanged.

For scheduled effects, `plan_boundary` returns observations and effect removals
from one explicit view. The coordinator allocates trigger IDs through the existing
enqueue function. Recurring observation uses the same game/flow filtering and
excludes phased-out captured permanents. Do not retain a clone of a parent engine
or change the active scheduler to observe the parent. At a child boundary, the
parent's observed trigger waits in its suspended queue; the child places its own
trigger through normal processing.

The resolution regressions cover independent parent/child shields and replay,
foreign damage sources and recipients, same-game LKI, scheduled observation and
trigger allocation, and scoped destruction/regeneration. The target-planner test
also exercises rejected graveyard and stack-exit requests.

The remaining audit includes engine-based action/resolution helpers and
command/decision/projection consumers. Classify coordinator reads before moving
them: deferred parent work needs its captured address, while ordinary work needs
the selected game. Do not add an unrestricted accessor to make a migrated helper
compile.

### Ordinary trigger observation

Pass a scoped query to boundary, state, damage, land-play and tap trigger
collectors. Use the same view for controller selection, intervening conditions
and condition programs. Deduplicate state triggers within that game/flow's pending
queue and stack. Exclude phased-out sources before matching.

Keep cross-game event routing in the coordinator. For zone changes and damage,
visit affected running games on the active game's ancestor chain, then invoke
each collector with its own query. Use the event's game for land plays and the
object's game for taps. A parent observation keeps the parent's address and waits
in its suspended trigger queue; a child observation follows normal child stack
placement. Neither operation retargets the scheduler.

Filter player damage by game and player before summing it. Player IDs alone do
not distinguish the two copies of a player. Damage-history marker creation must
use the source game's flow and turn, not the active child's turn. Scope marker
matching and duration checks too. Zone observers use typed departure LKI for the
origin and scoped current characteristics for arrivals, including transfers with
colliding local zone IDs. Preserve damage-assignment and recipient order during
marker allocation so changing game context does not reorder match-wide effect
identities.

Capture `FlowAddress` in the transient mana-activation observation at planning
time. Correlate nontap activations with mana events by game and player. Derive
the context for activated stack abilities from the created object's game. For a
sacrificed source, resolve its old identity through the current transaction's
zone-change event and validate that LKI through the scoped query. Do not search
match-wide history for a fallback. Triggered-mana calculation uses the same
scoped matcher and evaluator, with an explicit production-event cursor.

Keep base-mana evaluation and triggered additions in
`payment_mana_production.rs`; the payment coordinator retains cost selection and
publication. This extraction preserves the existing engine method visibility and
keeps `payment.rs` below the source-file hard limit.

These changes add no durable fields or public protocol. The coordinator still
allocates identities and publishes events. The observer modules cannot obtain
match storage from their query; lifecycle routing retains its declared access.

### Ordinary action planning

Use scoped queries for tap changes, counter requests, loss restrictions, hand
resets, discard replacement and knowledge grants. Spell-program and effective
mana-ability lookup now have one implementation on `RulesQuery`; engine methods
delegate to it. Resource changes take the selected game's player state and stamp
that game's ID on their events. Keep allocation and publication in coordinators.

Tap planning must validate the live permanent's game before consulting pending
payment mutations. Use the last planned tap state as the event's `before` value;
ignore phased-out permanents and planned zone departures. Ordinary tap effects
and mass land tapping share this builder. Do not let a pending mutation supply
authority to inspect or change a foreign object.

Life-gain replacement checks both the player and event game in the boundary
plan's four mutation segments. Discard replacement reads one game's virtual
hands and validates the destination game before offering its replacement choice.
Its coordinator retains RNG and checkpoint selections, checks the cursor address,
then passes those inputs to the scoped planner. Hand-reset helpers reject unknown
players before looking up their zones.

Knowledge grants for live objects validate object scope and viewer membership,
then allocate grant IDs from that game's knowledge. Face-down casting and entry
need to grant knowledge of a successor that the coordinator has yet to stage.
Use the distinct `moved_object_mutation` constructor: validate the transfer's
origin and destination game, then let the canonical reducer validate the grant
after object creation. The constructor does not prove that the successor exists.
A regression rejects a grant without its preceding creation and verifies complete
rollback; the same grant succeeds and replays after the zone event.

Ownership proposals check the live object and new owner through the view, then
use the canonical ownership builder behind the private adapter. Physical-owner
bindings retain their match lifetime. Typed source/provenance IDs copied into
other proposals still require reducer validation; scoped reads do not validate
arbitrary event construction.

Six native regressions exercise explicit parent and child views, stale and foreign
IDs, phased-out permanents, pending tap state, hand/discard selection, knowledge
creation and ownership, life replacement and mana changes. They include checked/
production equality and committed-event replay. No public protocol or durable
schema changes accompany these planners.

### Stack evaluation and resolution choices

`triggers_evaluation.rs` constructs stack-program parameters and runs the verified
program with one `RulesQuery`. Activated and triggered branches validate source,
controller and consumed object information against that game. Ordered object
sets retain their typed references and order; reject foreign members. Linked
trigger targets use scoped live/LKI lookup rather than searching match history.
An invalid linked reference must not fall through to the source as a substitute.

`information_reference` checks scope before calling the canonical last-available
information helper, then checks the resulting reference too. A phased-out source
can supply its frozen same-game information. This does not make it an available
target or sacrifice candidate. Keep this distinction in the regression set.

Text-effect substitutions and attached-source lookup accept the same view. The
substitution helpers that only inspect compiled definitions receive the cardpack.
The stack coordinator retains random-outcome selection, allocator cursors and
publication; the evaluation module cannot obtain those stores from its query.

Sacrifice/opponent candidates now have one implementation on `RulesQuery`, with
engine wrappers for command and projection callers. Pass the deciding player as
an explicit input; the wrapper checks the retained cursor's address before using
its decision player. Use the same opponent enumeration after a departure. Discard
choices check the stack object's game and the selected hand, while their command
coordinator retains partial choices and suspension. Invalid player IDs cannot
reach an unchecked zone lookup.

Four native regressions cover foreign/stale sources and captured information,
phased-source snapshots, discard choices and opponent-selected sacrifices. Test
explicit parent queries while the child runs, and check that a mismatched cursor
does not authorize a child choice. The fixture uses normal child trigger placement
and constructs a suspended parent stack object for query inspection; this is not
evidence that a suspended game may execute. Reducer replay checks both stores.

### Staged spell sacrifice, search and payment

Use `resolution_staged_spell_queries.rs` for staged-spell reads. Pass one
`RulesQuery` through sacrifice and search candidates, controller selection,
mana-value evaluation and verified program execution. Validate the stack object
and controller before reading captures. Object-payment choices also accept this
view and validate the payer's membership before selecting permanents.

At a resumed search, require a same-game sacrifice snapshot. At payment, require
the declared pair of a sacrifice snapshot and a live search result. Reject
foreign, missing and malformed captures. A failed amount lookup must not produce
a payment choice. Payment completion also checks the retained cursor's game/flow
address and preserves that cursor on rejection.

The sacrifice coordinator needs search candidates before it commits the new
snapshot. Keep that region query separate from resumed-stage validation. With no
eligible result, evaluate the spell's empty selection and include the sacrifice
and snapshot in the same transaction. Passing the proposed snapshot into the
program's object set would query history before creation. The reducer still
validates the proposed choice and zone events; do not add provisional history to
ordinary queries to support this branch.

Five native regressions cover child sacrifice/search/payment, checkpoint resume,
foreign and missing captures, mismatched cursor addresses, and no search result
in root and child games. Compare checked and production outcomes, idempotent
answers and committed-event replay. Preserve the suspended parent throughout.
These fixtures test ordinary resolution within an isolated game, not Shahrazad's
full lifecycle or admission. No schema or public protocol change accompanies
this slice.

### Resource payments and viewer projection

Resource-payment candidates, affordability, prompts and prepared counter counts
receive `RulesQuery`. Check the stack object, captured source and player in that
game. Per-source preparation treats a phased-out source as absent. Keep checkpoint
continuation and cost publication in the coordinator. A child counter-payment
regression uses ordinary priority passes, answers the resulting choice, restores
the checkpoint and replays the committed events with the parent unchanged.

Project card identities, permanents, stack sources, targets and attachments
through scoped lookups. Validate card identity and ownership before allocating
a viewer handle. Live and last-known sources must belong to the selected game;
retain the source's visibility and face-down checks. Trigger-order candidates use
the same source rendering path as stack abilities. Required parent departure
triggers remain parent-owned; this does not authorize the child to enumerate
parent sources. Outside-game component selection retains its explicit coordinator
path and validates the checkpoint address.

`projection_knowledge.rs` queries object/component grants and controlled-player
knowledge through the view. Use the shared scoped duration implementation and
remove the duplicate projection duration evaluator. Library visibility queries
look up a region in the selected game; retained search/reorder decisions must have
the same game/flow address. Track hidden identity epochs for the displayed game.
A hidden-zone change in the suspended parent must not rotate child viewer handles;
an epoch change in the child still must.

Three projection regressions reject parent live/LKI sources and foreign knowledge,
preserve child handles across parent changes, and verify own-game visibility,
restore and reducer replay. Two payment regressions cover distinct parent/child
counter costs, foreign source rejection, phased-out source counts and a restored
child payment. Malformed-grant query tests do not imply a legal cross-game grant.

Portable foundation coverage now exercises the compiled subgame operation,
including a controlled parent resolution. Library and controlled-play planners
use the restricted query view; finish the remaining command-access audit. Keep
the final
field-boundary audit and setup, departure and return acceptance matrix open.
These projection changes add no public fields or durable schema versions.

### Event invalidation and rollback scope

Classify event dependencies in `event_index_invalidation.rs`. Use an exhaustive
event match so a new event requires an index decision. These four caches contain
candidate identities; life totals, tapped state, zone order and knowledge do not
change those identities. Their evaluators still read current values.

Effect events invalidate their game's characteristic index and maintain proposal
and conditional-duration candidates through the existing incremental updates.
Attachment changes invalidate their game's characteristic index. Object creation,
copy and face changes invalidate that game's static-source index. Rollback must
invalidate the same dependencies even if a query rebuilt a cache between staging
the event and aborting the transaction.

Zone moves can expire effects without explicit effect-removal events. Invalidate
all four families in the transfer's games, including destinations. This keeps the
within-game policy conservative while preserving suspended or unrelated runtimes.
`ZoneChangeBatch::entity_games()` also supplies the entity undo snapshot scope. Its
exhaustive field destructuring requires review if the batch gains another field.
Validation restricts live object/effect/record references to their owning game;
the transfer lists name any relation or record owners they change.

Zone rollback snapshots complete affected runtimes, then restores them inside
their existing allocations. It retains shared component, directory and LKI
snapshots; those remain an allocation cost to measure. Physical retirement can
also append a card to the current owner's root outside-game pool. The reducer and
undo planner share `component_retirement_pool`; `outside_pool_games()` names those
additional state owners. Undo retains their `GameInstanceState` without cloning
their entity stores or dropping warm indexes. This dependency matters when a
concession yields before committing physical-card retirement.

Zone rollback no longer clones or replaces the match's entire instance collection.
Shuffle/reorder undo retains the
selected `GameInstanceState` plus RNG for shuffle, preserving entity stores and
indexes. Retirement still retains the original runtime through ownership exchange.

The regression set queries between a staged event and a late precondition failure.
It covers expired conditional/replacement effects, attachment creation/removal,
copy and face changes, entity creation and effect-kind changes. Cross-game rollback
restores both owners while a third runtime stays warm. Shuffle/reorder tests retain
warm caches and restore order, knowledge, identity epochs and RNG through the same
journal. Physical-retirement tests include changed ownership and root-pool rollback;
retain the end-to-end yielded-concession regression too. Keep production/checked
and flat-restore parity in this set.

### Checkpoint work ownership

`InFlightAction.address` identifies the active decision's game and flow. The
central constructor captures it. Fence validation checks the address against the
selected live flow before accepting the revision, event, state-hash and RNG fence.
The private resume hash uses domain `vizier-mtg-in-flight-action-v2` and includes
both game ID and generational flow ID. Rehashing a cursor for another game cannot
authorize it against the current game, even if the local flow IDs collide.

`BoundaryGameFrame` contains the flow address, turn-start observation and intended
priority holder for the current boundary step. Restore, ordinary work resumption
and subgame-return staging use one frame validator. It selects the context from
the speculative working state, whose active game may differ from committed state.
Parent handoff replaces the frame; the command journal and work counters continue.

Private Protobuf fields `InFlightAction.address = 45` and
`BoundaryWork.address = 13` preserve these owners. Decode requires both when their
containing work record exists. Keep this change in the unpublished state-42
migration and reject earlier drafts that omitted scope. Committed-state hashes,
ordinary snapshot layout and public frontend messages do not change in this slice.

Tests cover object-based and object-free child decisions, colliding parent/child
flow IDs, missing games and stale generations, including rehashed corrupt cursors.
A budget-one child return exercises both child and parent frames, retirement,
checkpoint restoration at each yield and a single final command batch in checked
and production modes. Seeded child turn-start data does not reach the parent frame.
Wire tests reject missing and changed owners and preserve normal resumed outcomes.

### Field inventory and next storage slice

Use these existing fields when moving payloads; keep one authoritative owner.

| Existing fields | Destination or retained role |
|---|---|
| `GameInstanceState.players`, `teams`, rings, `decision_authority`, `regions`, `flows`, `designations`, `knowledge`, `execution` | Live runtime; retirement now drops this payload |
| `GameRuntime.objects`, `relations`, `effects`; `MagicState.object_directory`, `relation_directory`, `effect_directory` | Implemented payload/directory split; preserve each family's existing slot/free-stack snapshot layout |
| `GameRuntime.records`, `GameInstanceHistory.record_payloads`, `MagicState.record_directory` | Implemented game-owned payloads and typed tombstone retention with stable dense IDs |
| `MagicState.owner_bindings` | Keep the declared match lifetime: physical components can retain a binding after its originating game ends; restrict access through the coordinator |
| `GameRuntime.indexes`: characteristic, duration, proposal and static-source indexes | Implemented game-owned caches, scoped queries and affected-game event/rollback invalidation; rebuild after restore |
| `MagicState.components`, `last_known`, `record_schemas` | Match physical identities, required history and shared schema definitions; preserve origin and visibility |
| `MagicState.header`, `participants`, `root_game`, `instances`, `scheduler`, revision/event/transaction/timestamp/trigger cursors, `rng`, `event_chain_hash`, `status` | Match coordinator, allocation and publication state |
| `MagicEngine.pack`, `characteristic_rules`, `initial_state`, `state`, `idempotency`, `batches`, `work_budget`, `execution_mode` | Shared definitions, committed match state/history and executor configuration |
| `MagicEngine.in_flight` | One checkpoint-only active decision with an explicit game/flow owner and match revision/event/RNG fence; suspended parent programs remain in runtime execution state |
| `MagicEngine.boundary_work` | One shared speculative command transaction; `BoundaryGameFrame` scopes the current step and typed trigger addresses preserve deferred observations across handoffs |
| `MagicEngine.rules_text_cache` | Shared pure formatting memoization: keys contain definitions and substitutions, not live entity IDs; measure its retention separately |

The relation slice proves ID allocation, cross-game zone transfer, retirement,
slot reuse, stale-ID rejection, restore and rollback against the current arena.
Effects and objects now use that contract too, with game-owned derived indexes.
Extension records now use their declared game scope. Checkpoint-only decisions
and boundary frames now validate their explicit owners. Borrowed queries enforce
their field boundary; finish the remaining rule-consumer migration before calling
the ownership migration complete. The packed layout
removes the ordered map's large lookup penalty, but mutation cost remains higher
than the flat arena.
Keep representative engine allocation/zone-change workloads in validation; the
microbenchmark below is not an engine budget waiver. Preserve root allocation
and wire/hash iteration order.

`RecordRetention::FollowObjectZoneChange` follows an object within its declared
game. A cross-game move ends that live record and preserves its origin tombstone;
it must not attach a parent-scoped record to a child object. Any future rule that
retains extension fields across games needs an explicit transfer contract. Current
ownership remains a shared physical-component fact, separate from those fields.

The storage contract declares owner bindings match-lived, including tombstones
for provenance. Retain that contract rather than moving the binding arena under
its origin game. The populated-record retirement test also checks that bindings
survive their origin game's disposal. Coordinator access and the remaining
physical-card return policies still need their acceptance checks.

### Code map

Paths below are relative to `crates/` unless prefixed with `proto/`.

| Area | Existing integration points |
|---|---|
| State ownership and setup | `vizier-magic/src/state/{topology,game_instances,game_entity_store,game_entity_directory,game_entity_access,game_objects,game_relations,game_effects,game_records,build,entity_record}.rs`; `vizier-magic/src/game/{mod,setup,opening_hands}.rs` |
| Scoped reads and caches | `vizier-magic/src/state/instance_access.rs`, state index modules; `vizier-magic/src/game/{query,query_context,query_context_runtime,query_context_references,query_context_restrictions,query_ability_targets,query_state_access,transaction_query}.rs` |
| Effect planning and permissions | `vizier-magic/src/game/{effect_creation,effect_power_toughness,prevention_creation,effect_action,life_paid_mana,source_counter,stored_integer,zone_move,sacrifice,resolution_number,resolution_permanent_selection,trigger_reference}.rs`; `query_scope_effect_tests.rs` covers the scoped planner boundary |
| Effect resolution and observation | `vizier-magic/src/game/{prevention,prevention_source_characteristics,schedule,destruction_replacement,regeneration}.rs`; `query_scope_resolution_tests.rs` covers game-owned effects and coordinator handoff |
| Ordinary trigger observation | `vizier-magic/src/game/{command_boundary,triggers_step,triggers_state,triggers_zone,triggers_observation,trigger_condition,damage_triggers,damage_history,land_play_triggers,permanent_tap_triggers,mana_activation_triggers}.rs`; `query_scope_observation_tests.rs` and `query_scope_mana_tests.rs` cover parent routing and scoped matching |
| Ordinary action planning | `vizier-magic/src/game/{trigger_tapped,resolve_core_action,triggers_core_action,query_spell_program,effective_mana,target_player_mana,hand_reset,discard_replacement,knowledge,object_owner,loss,life_replacement}.rs`; `query_scope_action_tests.rs` covers scoped proposals and canonical replay |
| Stack evaluation and resolution choices | `vizier-magic/src/game/{triggers_evaluation,triggers_targets,text_words,resolution_discard,resolution_sacrifice,object_choice}.rs`; `query_scope_stack_tests.rs` covers captured information, phasing and choice scope |
| Lifecycle and transfers | `vizier-magic/src/game/{subgame_start,subgame_return,outside_game_entry}.rs`; `vizier-magic/src/state/{event_subgame,transition_apply}.rs` |
| Atomicity and continuation | `vizier-core/src/transaction.rs` (`apply_exchange`); `vizier-magic/src/state/event_journal.rs`; `vizier-magic/src/game/{in_flight,command_boundary,command_resolution_pause}.rs` |
| Persistence and validation | State hash/validation/graph modules, including `hash_game_history.rs` and `graph_game_history.rs`; `vizier-magic-wire/src/wire/{state_game_history,topology_flow,topology_regions,checkpoint,checkpoint_validation,checkpoint_boundary,checkpoint_in_flight}.rs`; `proto/vizier/mtg/v2/{state,private}.proto` |

## Compatibility and performance

The standalone `scripts/probe-game-store.rs` imports the production generic store
and compiles with `rustc -O` against an existing core rlib; use `--help` for the
command. It measures five samples per case with 256-byte payloads, reports the
median and avoids an engine rebuild. `/usr/bin/time -lp` reports whole-probe CPU
and resources separately. The cases use 64, 512 and 4,096 live entries.

The first ordered-map prototype took about 2–7 times the flat arena's point-lookup
time. Packed inline storage reduced that to about 1.08–1.35 times in the extended
probe. Scans were comparable at 512 and 4,096 entries. Boxing did not consistently
improve reads and adds one allocation per payload, so retain inline payloads.

Mutation remains a measured cost: 10,000 remove/reinsert pairs took 2.47, 4.06 and
10.53 ms in packed storage versus 0.43, 0.46 and 0.71 ms in the flat arena. Each
pair maintains the sorted ordering vector. These are synthetic storage results,
not root-game latency or retained-memory measurements. Keep the final engine
performance and retention gates open, including mutation-heavy cases.

For the object migration, run the existing ordinary-game workload before and
after with the same debug profile, no instrumentation, three replay samples and
seven query samples. Both runs cover 120 live objects, 101 commands and 225 events.
Whole-process retired instructions change from 384.386 to 385.598 billion (+0.3%).
Peak RSS changes from 55.38 to 56.25 MB. Median transitions measure 2.256 versus
1.966 ms, and reducer-only replay 128.29 versus 111.31 ms. CPU time measures
58.57 versus 50.31 seconds. Treat the instruction count as evidence against a
large regression in this workload; host load and the debug profile prevent a
production speedup claim.

The mass-token baseline cannot start: its checked-in cardpack still contains
older source-sacrifice and optional-payment program shapes. Refresh that fixture
with the combined compiler/artifact inventory, then run the production mutation
and allocation gates. Keep this pre-existing fixture failure separate from the
object-storage comparison.

Separate representation changes from semantic changes. Preserve canonical hashes,
events, ID allocation and RNG consumption for representation-only steps. The
retired-summary contract and any changed canonical state need an explicit
hash/state migration; update the coordinated unpublished reservations after
checking the other lane's current allocations. Do not increment public frontend
protocols just because Rust storage changes.

Decode old snapshots through a reviewed migration or retain their pinned engine.
Do not reinterpret an existing codec tag as the new runtime/history union. Update
the event contract only if lifecycle event semantics change. Keep fixture
regeneration separate from proof that commands and rules outcomes still match.

Use scoped iteration so ordinary child queries do not scan suspended parents.
Measure directory/allocator overhead, root hot-path cost and peak/retained bytes.
Repeated subgames may grow the durable log and required history; they must not
retain child runtime payloads or derived caches. Account for those categories
separately. Do not introduce a general ECS, per-card destructors, another rules
engine or a second transaction framework for this change.

## Acceptance and validation cadence

Keep the full [Shahrazad acceptance matrix](subgames.md#slices-and-acceptance).
Add these isolation checks before admission:

- **Structural lifetime:** a retired instance has no runtime variant, scheduler
  work or live ID-directory entries. Test a populated game with live extension
  records and warm caches. Decode rejects retired records containing live state.
- **Access boundary:** ordinary rule code cannot obtain global storage. Foreign
  game IDs, colliding local region/flow IDs and stale generations fail scoped
  queries and event validation. Root and child paths use the same API.
- **Noninterference:** vary parent effects, counters, knowledge and turn state
  while keeping child setup, shared physical-card inputs and RNG input fixed;
  child legal actions/results stay unchanged except for declared transfers.
  Check parent state after return and prevent child-only information grants
  from leaking into parent projections.
- **Transfer and history:** exercise Ring, changed ownership, removed parent
  sources, nesting and the declared format return exceptions. Preserve physical
  component conservation and required LKI after runtime disposal.
- **Atomicity and persistence:** inject failure during transfers and retirement;
  compare complete rollback. Checkpoint setup, decisions, yields and resumption.
  Compare uninterrupted execution, command replay and committed-event replay;
  reject stale decisions and preserve idempotent retries. Check that speculative
  cursor state stays outside the committed event/state boundary.
- **Retention and speed:** run sequential and nested subgames; attribute retained
  bytes to live runtimes, allocator metadata, required history and logs. Verify
  that a child action's candidate scan excludes unrelated runtime stores.

Run affected packages and semantic neighbors during steps 1–3. Reuse immutable
test binaries; record compile and execution costs apart. On loaded macOS hosts,
use `/usr/bin/time -lp` for CPU and resource measurements alongside wall time.
Do not run another full workspace suite between individual lifecycle fixes.

After step 4, reconcile inventories and generated artifacts once. Run the full
native/portable, binary checkpoint/replay, WASM/host/browser, architecture and
production/reference performance gates from the parent plan. Keep Shahrazad
admission and deployment open until that combined evidence passes.

Keep private lifetime, allocator and scheduler checks in engine/codec tests.
Portable `.check` cases retain the existing observable-facts contract; this
refactor adds no Shahrazad-specific projection or assertion fields.
