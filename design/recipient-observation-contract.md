# Recipient observation boundary

Status: active

Phase 2 construction design for [the engine transition](recipient-engine-transition.md).
This specifies the next implementation boundary. It does not declare the current
UI view or semantic reference graph a complete observation or checkpoint.

## Source findings that determine the boundary

Paths below are relative to `crates/vizier-magic/src/`.

- `game/command.rs::boundary_event` marks region shuffle, reorder and random
  selection private, grants recipient-scoped, and most other events public.
  These are whole internal-event labels, not per-field export permission.
- `state/event.rs::RegionShuffleEvent` includes exact before/after object order,
  both RNG snapshots, random draws and private identity epochs. An observed
  shuffle needs a knowledge update without any of those private values.
- `RegionReorderEvent` includes exact before/after order and affected object IDs.
  It is not interchangeable with a uniform shuffle: a player-selected order has
  a different information effect and may be known to the choosing player.
- `RegionRandomSelectionEvent` includes candidate identities, selected identities
  and RNG history. Random selection alone does not change the zone's order or
  necessarily disclose which card was selected; subsequent effects can reveal it.
- `state/transition.rs::ZoneTransition` contains the prior object, source position,
  complete LKI and successors with physical component lineage. Forwarding this
  structure would expose identities and correlations the recipient may not know.
- `state/event.rs::apply_region_shuffle` removes object grants for shuffled
  members. Reorder removes grants for its affected set. Those changes control
  current engine disclosure; they do not express all remembered membership or
  probabilistic knowledge a recipient can retain.
- `game/projection.rs::project_with` constructs a view from the current state and
  updates a connection identity map. It does not record every intermediate reveal
  or provide a replayable recipient event log.

Therefore neither filtering `CommittedBatch.events` by visibility nor comparing
only pre/post UI views is sufficient. Both may erase an observation needed for
memory. Neither may be used as a shortcut to a complete stream.

## Envelope and identity ownership

Each stream is bound to a source session, recipient, observation schema and the
pinned rules/content manifest. Scope identifies the selected match and game/flow
through recipient-local handles. Source-local object/game/flow/effect identities
remain in the exporter. Hypothesis sessions are distinct from live sessions.

Use a contiguous recipient-local sequence and a previous-recipient-record digest.
The record digest must bind scope, previous position, next sequence and the
canonical permitted payload, excluding its own digest field. Do not include private event-chain hashes,
RNG, raw event numbers or gaps in private allocation. A batch records its base
recipient cursor and next cursor; records inside it have stable local ordinals.
No-op private-only work must not produce a count of hidden operations. Publicly
observable decisions and outcomes still require records even if the board is
unchanged. Source command capability tokens stay in the action bridge, not the
policy-visible state.

Reference handles are names in a recipient stream, not assertion of physical
identity. Revoke correlations explicitly when they cease to be justified. A
historical reference can remain valid for an old source without identifying a
current hidden successor. Import references through the existing shared semantic
closure, extended to persistent stream lifetime; do not create a second object
model for observation transport.

A reconnect may request contiguous records after a checkpoint cursor. A gap is
not silently skipped. It can instead accept a fresh rules-complete checkpoint
with explicitly weaker optional memory and a new stream session. Duplicate last
records must match their digest; old duplicate history may require resync once
outside the bounded duplicate window. Never retain an unbounded in-memory dedup
set merely because the durable observation log is complete.

## Payload families

Use production semantic types and typed reference mapping below the envelope.
This table defines required families, not an implemented wire enum. Each family
needs source-side visibility, reducer and codec tests before admission.

| Family | Required information | Excluded or unresolved information |
|---|---|---|
| Scope/topology | Participants, teams, game/flow relationships and decision authority | Private scheduler/allocator identifiers; unobservable topology must be represented consistently rather than guessed |
| Object facts | Permitted definition/face, location, status and semantic relationships | Hidden faces/definitions represented as unknown constraints; no deck slot or component lineage shortcut |
| Zone inventory | Public counts, permitted membership/order, observable moves and identity discontinuities | Exact hidden order and unauthorized old-to-new identity mapping |
| Rule state | Player resources, usage, combat history, effects, retained references and duration/order anchors | Unknown rule-bearing operands remain constrained; omission is not an empty field |
| Announcement/decision | Semantic action occurrence, modes, targets, paid choices and resumable context | Private interpreter registers/cursors and source capability tokens |
| Knowledge | Current entitlement changes, observed identities/positions and changes to tracking constraints | Probability estimates and opponent strategy belong to the bot, not the server |
| Outcome | Permitted random outcome, terminal state and observable consequences | RNG state, sampling seed and undisclosed choices |

Required facts use explicit known/unknown/constrained semantics. Optional memory
has a separate completeness marker. No serde/default mechanism may turn absent
required rules history into a plausible value. During migration unsupported
families produce explicit admission failures; they must not disappear from an
otherwise accepted batch.

## Hidden-zone knowledge operations

Separate these operations even if they share a native mutation:

1. **Observe identity or position:** add only what the recipient learned, scoped
   to the observed occurrence and any permitted identity continuity.
2. **Observe movement:** update counts and known relationships. Movement of an
   undisclosed card must not identify which remembered member moved. Keep the
   appropriate alternatives rather than choose the real hidden card.
3. **Randomize order:** discard positional correlations over the observed domain,
   preserving justified multiset membership information. A shuffle of known
   cards does not make the player forget which cards constitute the deck.
4. **Concealed chosen reorder:** lose unauthorized positional associations without
   asserting uniform randomness. Preserve the chooser's permitted knowledge.
5. **Observe a selected result:** constrain the possibilities only when selection
   or its consequences become visible. Do not expose a random selection's private
   candidate set merely because its result later becomes public.
6. **Change current inspection rights:** recompute currently accessible facts.
   Losing inspection does not necessarily erase earlier observations; separate
   the right from the recipient's retained memory.

The source determines whether the operation/domain is observable. A private
internal shuffle is not automatically public merely because its event kind is
recognized. If exact affected membership is hidden, describe permitted scope
and constraints; do not export raw `affected` IDs. Tests must distinguish a
fully known shuffled multiset from known positions and partially known membership.

## Recording without slowing authoritative execution

Keep semantic observation encoding, optional memory accumulation, serialization
and durable bot logs outside the core command/reducer hot path. The exporter is
an opt-in consumer with persistent bounded identity state; clients that do not
request the new stream incur no new observation assembly or full-state clone.

However, post-commit state alone cannot recover transient observations. Audit
whether committed events retain sufficient before/after context to resolve
visibility at the occurrence. Reuse retained LKI and event facts where possible.
Where information is missing, add the smallest typed observation evidence at
its existing production owner. Do not copy a full engine per event or retain
private candidate lists in a public log. Measure any added hot-path evidence
capture under the spec's CPU/allocation/heap and replay gates.

Process event batches incrementally with backpressure. Resume from a validated
cursor; do not rescan the entire journal on every projection or search node.
Keep source event occurrence order for knowledge updates even when the final
rules state becomes observable atomically. Rules accumulation may stage a batch
before settlement; knowledge must still preserve permitted transient reveals.
Rejected or cancelled work may require a permitted observation when information
was actually disclosed; a stream of committed mutations alone cannot be assumed
to capture all such interactions. Audit these paths before declaring completeness.

## Implementation order and discriminating tests

1. Introduce native stream identity/cursor, supported-family admission and atomic
   validation using typed semantic payload owners. Define numeric byte/count
   limits with spec enforcement before freezing the wire envelope; reuse existing
   production limits where applicable. Keep limits visible in capability reports.
2. Build the knowledge accumulator and operations above with explicit exact
   constraints, then integrate source event disclosure for zone/knowledge paths.
   Keep probability priors separately replaceable. No authoritative hidden state
   may enter through a convenient sampler fallback.
3. Join complete rule-state owners (history, effects and pending work) to this
   same stream, with fresh checkpoint and replay equivalence. Partial projection
   tests do not permit acceptance as a complete recipient engine.
4. Add bounded codec/host delivery only after the native contract is exercised;
   then connect branch simulation and the external adapters in the parent plan.

Required paired tests include:

- Same permitted initial state and actions with different hidden permutations:
  equal recipient records/digests and independent simulation seeds.
- Reveal followed by concealment within one command: memory survives even when
  initial/final views match. Unauthorized recipients do not receive the reveal.
- Revealed library membership followed by shuffle: membership constraints survive,
  positional/physical tracking does not. Repeat for a chosen private reorder to
  ensure it is not treated as uniform chance.
- Hidden draw from partially known membership: maintain alternatives instead of
  using the actual drawn identity; later revelation conditions them consistently.
- A grant expires while an ability still references an old source: preserve the
  rules reference without granting inspection of its hidden successor.
- Duplicate, missing, reordered, wrong-recipient and mixed-session records: reject
  atomically; no partial memory update. A fresh weaker checkpoint resynchronizes.
- Paused, rejected and cancelled decisions that disclose information: retain the
  authorized observation and never manufacture a resource refund.
- Full-history replay versus incremental updates, checkpoint plus tail, and fresh
  checkpoint refinement. Compare semantic state/constraints, not just rendered
  views or material evaluation scores.

The next implementation must close these requirements through the shared
production owners; this document is not an alternate rules engine or a claim
that a generic event serializer is sufficient.

## Native cursor implementation

`vizier-magic::recipient` now provides schema-1 native stream scope, header,
position, cursor record and immutable cursor checking. Scope binds recipient,
session and rules/content identities. The cursor retains one receipt and rejects
mixed scopes, gaps, stale deliveries, conflicting duplicates, broken digest
links and overflow. Metadata restore validates receipt/head consistency. A
checkpoint without a duplicate receipt can still accept its next record.

`check` produces a proposed successor, never mutating the existing cursor. The
future recipient reducer must validate payload permissions, canonical digest and
semantic changes before installing it. The metadata record has no heap-owned
collections and checking performs no allocations. There is no new live-engine
call site, serializer or complete rules-state admission in this component.

Tests cover incremental versus restored cursors, duplicate delivery, every scope
field, malformed receipts, digest conflicts, sequence overflow and fresh
checkpoint continuation without optional duplicate history. The public native
API does not imply that observation payloads or the recipient engine are done.

Cursor validation: 1,295 library tests passed (1,012 MTG including three cursor
tests, 249 wire, 34 core). Workspace Clippy, architecture and format gates all
exited 0. The first lint run prompted removing redundant receipt metadata and a
checked test conversion; the final representation passed the rerun. Evidence:
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-recipient-cursor-v1`.

## Canonical record binding

`ObservationHeader::for_payload` now builds a domain-separated digest through
`vizier-core::CanonicalHasher`; `ObservationCursor::check_payload` verifies it
before returning either a proposed successor or a duplicate result. The low-level
`check` remains metadata-only. Invalid metadata rejects before payload traversal.

Profile 1 hashes the length-prefixed domain `vizier-recipient-observation-v1`,
schema u32, length-prefixed session bytes, canonical recipient ID (u32), rules/content
hashes, previous sequence/digest, next sequence and canonical typed payload, in
that order. It excludes the next digest itself. Payload owners must provide
semantic family/variant tags and enforce bounds before traversal. The helper does
not authorize private state simply because it implements `CanonicalEncode`.
No authoritative record serializer is shared and no live engine call site is added.

Tests use an independently calculated SHA-256 answer, vary every envelope field
and payload value, reject tampered duplicate bodies, preserve restored duplicate
behavior and prove that rejected metadata does not traverse a payload. Source
permission, typed observation-family coverage, canonical decoding and complete
recipient semantic updates remain separate unfinished owners.

Digest validation: 1,298 library tests passed (1,015 MTG, 249 wire, 34 core),
including the independent known answer and duplicate-body checks. Workspace
Clippy, architecture and formatting passed. The independent fixture initially
used u64 for PlayerId; inspecting the shared u32 encoder corrected the fixture,
with no production digest change. Final logs and the independent generator are
retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-recipient-digest-v1`.

## First typed knowledge component

`recipient::knowledge` now represents public zone count, guaranteed minimum
multiplicity by the existing `CardDefId`, and exact known positions. Records
reuse `SemanticLocation` for scoped region/container identity. Shape validation
rejects contradictions, invalid positions and records above 1,024 cards per zone.
This is partial native admission, not a restriction on authoritative gameplay.
The enclosing root must still validate location scope, definitions against the
pinned pack and recipient entitlement.

Observed positions refine guaranteed multiplicity without counting an already
known card twice. Randomization and concealed chosen reorder both remove exact
positions while retaining membership constraints; distinct canonical tags retain
their different meanings for a later probability model. These are lower-bound
constraints, not a full posterior or complete observation-memory representation.

`apply_record` binds the semantic location into the canonical payload, checks its
cursor/digest, and commits the fact and cursor together. Duplicate records do not
apply the fact again. Invalid scope or contradictory facts change neither state
nor cursor. Fresh count-only state remains a valid weaker starting component.

Library movement, partial reorders and withdrawal attribution are now covered
([library movement](#library-movement-knowledge)). The component still has no
wire codec, cross-zone identity links or branch sampling. It must not stand in
for a rules-complete checkpoint. No new observer work runs in the live command
path.
`permits_order` checks independently proposed contents against count, positions
and minimum multiplicities. It rejects count/position mismatches before temporary
allocation, allocates only a bounded copy of remembered multiplicities, and stops
once every minimum is satisfied. Count-only knowledge needs no allocation.
Candidate checks cost O(n log k + p), with n cards, k remembered definitions and
p known positions; temporary storage is O(k). Exhaustive small-zone candidates
test constraints before and after shuffle. This is a consistency predicate, not
a sampler, cross-zone validator or evidence of complete bot performance.
Membership refinement is a bounded linear scan; restore validates bounded maps,
and there is no clone of the whole game per observation. Future aggregate root
budgets and representative performance gates remain required.

Knowledge component validation: 1,301 library tests passed (1,018 MTG, 249 wire,
34 core), including membership/position refinement, shuffle, restore, bounds and
scoped atomic cursor integration. Workspace Clippy, architecture and formatting
exited 0. Logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-zone-knowledge-v1`.

Candidate consistency validation: all five knowledge tests and 1,303 library
tests passed (1,020 MTG, 249 wire, 34 core). Workspace Clippy, architecture and
formatting passed. Logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-zone-candidate-v1`.

## First production source adapter

`MagicEngine::recipient_library_shuffle` projects a validated production shuffle
using the active game's public topology. A participant may observe another
participant shuffling their library even when the contents are hidden. This is
an explicit operation disclosure policy; it does not reinterpret the private
event payload's visibility label as permission to export its fields.

The result contains only the library's public player owner. Its `bind` method
asks the source's recipient-location registry for that owner's library and
creates the existing `RandomizeOrder` knowledge payload. Missing bindings and
container locations do not produce a payload. No object identities, before/after
order, random draws, RNG snapshots or identity epochs cross this boundary.
Zero/one-card shuffles remain observable even without draws or a changed order.

This adapter must run at the matching active-game boundary with an authentic
validated engine event. It rejects another game, a nonparticipant or an
unsupported domain. It does not authenticate arbitrary caller-supplied events,
reconstruct old topology from the final state, project other shuffle domains,
refresh inspection rights or provide a complete batch stream. Its callers must
retain these distinctions. There are no new live command call sites or journal
rescans. Source work is bounded by player-map lookup and direct region lookup;
the adapter does not traverse, clone or hash the hidden event arrays.

Source adapter validation: three focused tests and 1,306 library tests passed
(1,023 MTG, 249 wire, 34 core). Tests compare production shuffles with different
hidden permutations and RNG, both recipients' payload digests, zero/one-card
operations, invalid recipients/game/domain and missing/invalid location bindings.
Workspace Clippy, architecture and formatting passed. Logs are retained under
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-10-source-shuffle-v1`.

## Library movement knowledge

The zone component gains four changes. `Withdraw` removes the card at a
position. A disclosed or positioned card names itself; otherwise it may have
been any remembered member. `Insert` adds a card at a position, remembered
there when disclosed. `ForgetRange` drops positions in part of the zone for a
random or concealed chosen reorder of that part. `AttributeWithdrawn` records
that one earlier undisclosed withdrawal was a given card.

Undisclosed withdrawals are kept as a `withdrawn` count: the zone holds every
remembered member except at most that many. The count is never capped at the
remembered total. Capping merges withdrawals, and a later attribution could
then spend another withdrawal's allowance and exclude the true zone. A
withdrawn card of a definition only forgets a remembered copy that sits at no
known position, because positioned copies are still present. These are the
correlated alternatives for a hidden draw: the drawn card stays one of the
library's possible members until something attributes it, and attribution
conditions the library consistently.

Soundness is checked by simulation: 200 seeded runs of 40 random operations each
apply every change to a true zone and require it to remain permitted. The sweep found both
flaws above before they shipped, and a one-off run of 20,000 seeds passed after
the fixes. Targeted tests cover hidden draws kept as alternatives until
attributed, known tops needing no disclosure, positions shifting with
insertions, partial forgetting, and a fully remembered zone rejecting an
unremembered withdrawal without changing.

`MagicEngine::recipient_library_moves` redacts a production zone-change batch
after it commits, counting library positions from the top. Each withdrawal uses
its index before the event, shifted past earlier withdrawals from the same
library. Insertions follow in transition order at the index each card took
among the cards present then, so the final order is reproduced. The library's
size before the event comes from undoing the event's net change. A leaving card
is disclosed if the recipient can see it at its destination; an entering card
if its retained information was visible to them when it moved.
`recipient_library_reorder` turns a partial library reorder into
`ForgetRange` for every participant; the chooser's new positions arrive as
separate reveals.

Adapter tests draw real cards, mill, put a card on top from hand and reorder
the top two. The drawer sees the drawn card and the opponent does not, and
hidden-library twins give the opponent identical records. Driving the
opponent's knowledge through each real event keeps the true library permitted.

`recipient_library_reveals` turns object-knowledge grants to this recipient into
library positions, or membership lower bounds when a grant does not cover
position. After a real partial reorder, the chooser's grants rebuild the top
three positions exactly; the opponent receives only the forgotten range.

## Hidden hand lineage

Hands use unordered `Enter` and `Leave` changes on the same zone component, with
the same uncapped allowance for undisclosed departures.
`recipient_hand_moves` redacts batches for player hands. A leaving card is
disclosed if its retained information or its destination is visible to the
recipient; an entering card if it is visible in hand. A card entering from a
library carries that library's owner.

`HiddenLineage` records where a hand's undisclosed cards came from, with `None`
for cards of unobserved origin. `apply_unordered` applies a hand change and
returns a `WithdrawalAttribution` only when two things hold. The revealed card
must be one the hand does not remember, so it was one of the undisclosed cards.
And every undisclosed card must have come from one library, so it does not
matter which one left. Any unknown origin blocks attribution. A consumer that
knows the library position of a drawn card treats the hand entry as disclosed
instead.

A seeded sweep (300 runs of 30 operations, and a one-off 30,000 seeds) mixes
hidden draws, disclosed and unknown-origin entries, and revealed and hidden
departures. Every attribution is applied, and the true library stays permitted
throughout. An adapter test draws a card the opponent cannot see and casts it.
The reveal attributes the library withdrawal, and the library again requires
the card it could not rule out before.

## Committed batch stream

`MagicEngine::recipient_knowledge_batch` redacts one committed batch into a
`KnowledgeBatch`: this recipient's library and hand records in event order. It
walks the batch backwards from the committed state to recover each library's
size before every event, so no position reads later state. Shuffles become
`RandomizeOrder`, partial reorders `ForgetRange`, grants reveals, and draws and
zone changes library and hand moves. A position reveal becomes a membership
bound when a later event in the batch touches that library, because the card's
final position is not its position when revealed.

Within a zone change, each library withdrawal is followed directly by the same
card's hand entry, then come library insertions and the remaining hand moves. A
recipient pairs a hand entry only with the withdrawal immediately before it,
from the library the entry names. A draw from a known position enters the hand
disclosed. An unpaired undisclosed entry keeps its origin library for
attribution. A first draft queued resolved identities per library, so a
disclosed mill left its identity for the next draw to take. Adjacency rules
that out.

`RecipientKnowledge` holds every player's library and hand knowledge with the
stream cursor. `apply_batch` checks the header and payload digest against the
cursor, applies the records to a copy, and installs the copy and the new cursor
together. A duplicate returns false. A gap, digest mismatch, unknown player or
contradictory record changes neither the knowledge nor the cursor.

Stream tests deliver every batch of real games to both players. After each
batch, every true library stays permitted, hand counts are exact and a
duplicate delivery changes nothing. For hidden-library twins the opponent's
records are identical and the chooser's differ. Unit tests pair a draw after a
milled known top with its own card, keep unpaired entries undisclosed, and roll
back a batch whose last record contradicts the knowledge. Library tests pass
(1,079 MTG, 272 wire, 34 core), along with workspace Clippy, architecture and
formatting.

## Face-down identities

Libraries and hands are the only regions whose policy hides cards. Every other
zone is public, so its contents need no accumulated knowledge. Face-down
objects are different: the object is public and its card is not. The one
production source is the face-down cast profile, which casts from a hand onto
the stack and then the battlefield.

Before this fix the adapters tested disclosure by region alone. A card cast
face down from a hand therefore left the hand disclosed to the opponent,
because the stack is public. The adapters now share the projection's rule. A
card at its current location is disclosed only if the recipient can see the
location, and the card is face up or face down but controlled or known by
them. Retained information discloses a face-down card only to whoever
controlled it, because grants at capture are not retained. A real face-down
cast now discloses Phantom Monster to its caster and nothing to the opponent.

Hands remain sound without further work: a face-down departure is an
undisclosed leave, covered by the hand's allowance. When the card is later
revealed, the recipient could attribute that allowance, and through the
hand's lineage a library withdrawal. That needs a hidden-card record carrying
the departure's origin, and it only tightens knowledge. It stays optional
memory.

## Fresh knowledge export

`MagicEngine::recipient_knowledge_export` builds a recipient's knowledge of
every library and hand from the current state, at a cursor the caller names.
Each zone gets its count and the cards the recipient sees or holds a grant
for; a library also gets the positions it holds a position grant for. A hand's
unremembered cards are of unobserved origin, so they block attribution. This
is a conservative information state: an earlier observation survives only
while a current right still shows it.

Current rights exclude an in-flight decision's transient inspection. While a
player orders the top of their library, they see those cards, but nothing has
disclosed them to memory yet; the decision itself carries them. The shared
visibility owner now separates `retained_region_objects` (region policy, region
grants and object grants) from the in-flight exceptions of
`visible_region_objects`. The export uses only the retained part, and the
same face-down rule as the adapters. `MagicEngine::recipient_checkpoint`
pairs this export with the reference graph and `recipient_hidden_rights`,
the same retained rights without memory, as one fresh
[recipient checkpoint](recipient-checkpoint-envelopes.md#envelope-codec).

Stream fixtures now start each recipient from an export at sequence zero, so a
player knows their opening hand. After every command, both recipients' exports
admit the true libraries and hands, a player's export holds exactly their own
hand, and the accumulated knowledge refines the export. It holds every
position and at least every remembered copy. After a real selection, the
chooser's export keeps the three granted positions and the opponent's holds
none. Hidden-library twins give the opponent identical exports. Both
recipients can also reconnect from exports mid-game and apply later batches.
The [knowledge checkpoint](recipient-checkpoint-envelopes.md#knowledge-checkpoint)
serializes this state with its memory marker.

