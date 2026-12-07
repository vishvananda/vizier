# Checkpoint envelopes: required and optional facts

Status: active

Scope: Phase 0 envelope review for the
[transition plan](recipient-engine-transition.md), 10 September 2026

This review defines both checkpoint envelopes before any new checkpoint format
is declared. It classifies every inventoried family, names its owner and the
outstanding work, and fixes how each envelope treats versions, bounds, content
identity and absent fields. The internal envelope below describes the existing
`PrivateCheckpoint`. The recipient envelope is a contract for Phase 3. Its
[codec](#envelope-codec) carries three families: the
[knowledge checkpoint](#knowledge-checkpoint), the
[reference graph](#reference-graph) and current
[hidden rights](#hidden-rights).

## Fact classes

- **Required**: needed to continue the supported rules. The internal envelope
  needs it exactly; the recipient envelope needs its permitted value or an
  explicit unknown with constraints. An absent required fact rejects restore.
  It is never defaulted, inferred from current cards or replaced by a
  plausible value.
- **Optional memory**: remembered observations that narrow the recipient's
  uncertainty. It exists only in the recipient envelope and carries a
  completeness marker. Absent memory is a weaker but valid checkpoint.
- **Derived**: rebuilt at restore from required facts and the pinned pack. It is
  not serialized. All inputs needed to rebuild it must be present before
  execution resumes.
- **Host policy**: execution settings supplied by the host, not rules facts.
- **Excluded**: must not appear in the envelope at all.

A fact is never optional because an importer cannot represent it yet. An
importer without a required family refuses the checkpoint and reports the
missing capability.

## Internal envelope

The internal envelope restores the concrete engine exactly and is privileged. It
must never be sent to a recipient, even where nested messages are named
snapshots.

| Part | Class | Behavior |
|---|---|---|
| `MagicEngineRecord` fields: initial state, state, idempotency, journal | Required | Absent messages reject. Restore validates both states, checks pinned content and replays the journal to the saved state. |
| `in_flight`, `boundary_work` | Required when present | Absence means no pending work, which is itself a state. Restore checks pending work against stored outcomes and rejects the three transient boundary stages. |
| `work_budget` | Host policy | A legacy zero maps to the default budget, subject to boundary validation. |
| Pinned pack | Host input | Supplied by the host and checked against the header's ruleset, card-pack, format and extension hashes. |
| Characteristic rules, rules-text cache | Derived | Rebuilt from state and pack before settlement. |
| Execution mode | Host policy | Not recorded. Restore selects checked mode; continuation is compared semantically across modes. |

Every nested field under the state record is required, and every encoder names
its source fields ([state codec](recipient-checkpoint-audit.md#state-codec-guard)).
That includes hidden identities and order, RNG, allocator counters, knowledge
rights, effects, history and pending work.

**Versions.** The match header records the state codec, event codec and state
hash profile. Decode requires an exact match and rejects any other version as
unsupported. There is no upcaster. Each bump adds an entry to
`policy/version-migrations.json`, and old matches stay pinned to their retained
engine and card-pack tuple. Branch bumps are renumbered at merge, as the
[parallel development rules](recipient-engine-transition.md#parallel-card-development-and-integration)
describe.

**Content.** The header's content hashes must match the supplied pack, and every
definition reference is validated against it. A mismatch rejects with an
invalid content reference.

**Bounds.** A checkpoint is at most 16 MiB and each collection at most 1,000,000
items. Owners add tighter limits, such as 65,536 knowledge grants per viewer.
Oversized input rejects before semantic validation.

**Absent fields.** Protobuf message fields use presence: an absent required
message rejects with its field path. Proto3 scalars cannot express presence,
so each scalar decoder must reject any zero value that is not valid. New required
history must not use a serde or wire default. Old saves either migrate from
available evidence or are reported incompatible.

## Recipient envelope

The recipient envelope restores rules-complete information state for one
recipient. It carries current permitted facts, unknowns with constraints,
retained rules context and optional memory. It carries no hidden assignment, RNG
state or private identity correlation.

**Header.** Schema version, the recipient scope and a capability set. The scope
reuses the observation cursor's `StreamScope`: session, recipient, rules hash,
content hash and schema. The capability set names the families present.
An accumulated checkpoint also records its cursor position: sequence and digest.
A fresh export has no cursor and starts a new stream session.

**Negotiation.** The importer declares the schema and families it supports. A
missing required family, or a required family in an unsupported shape, rejects
the whole checkpoint with a typed capability error. It never drops the family from an
otherwise accepted checkpoint. An importer may discard an unsupported optional
memory family only by lowering that family's completeness marker. During
migration, exporters publish explicit partial capabilities and refusals.

**Content.** Rules and content hashes must equal the importer's pinned pack.
Definitions are validated against it. The bot runtime never remaps content
across versions.

**Bounds.** Numeric byte and count limits are fixed in `spec.md` before the wire
envelope is frozen, reusing production limits where they apply. The zone
knowledge component's 1,024 cards per zone is one example. Limits appear in
capability reports.

**Absent fields.** Required families use explicit known, unknown or constrained
values, so absence is never a valid encoding of "unknown". An absent required
family rejects. Absent memory is weaker, and only its completeness marker says
how much was retained.

**Memory completeness.** Each memory family is marked absent, accumulated from
a stream sequence onward, or complete from game start. A fresh export marks
every memory family absent. Replay or incremental accumulation may raise a
marker only with a contiguous stream. After a gap, the recipient restores a
complete checkpoint or restarts from a fresh one; it never keeps claiming full
memory.

## Knowledge checkpoint

`vizier.recipient.v1.KnowledgeCheckpoint` carries one recipient's library and
hand knowledge. `encode_recipient_knowledge` and `decode_recipient_knowledge`
in `vizier-magic-wire` own it, with `RECIPIENT_KNOWLEDGE_CODEC_VERSION` 1
registered as a compatibility boundary. The message holds the observation
cursor (scope, head, last receipt), each participant's library and hand zone
knowledge, the hand's undisclosed cards by origin, and the memory marker.

Decoding accepts only the canonical encoding: players, remembered cards,
positions and origins in ascending order, and each at most once. It rejects
other versions and any scope whose rules or content hash is not the
importer's pinned pack. It also rejects definitions outside that pack,
region or container zero, and a recipient missing from the players. Each
record then passes the component that owns it: the cursor, zone knowledge
and hand lineage restore validators. A lineage origin must also be some
player's library. Bounds reject before semantic work: 4 MiB of bytes, 64
players, the zone component's 1,024 cards and 65,536 undisclosed
withdrawals.

The memory marker follows the rule above. An export before the first
committed batch is complete, since nothing could have been missed. A later
export is absent. The reducer raises absent to accumulated from the cursor
head on the first batch it applies, and gaps never reach it. A checkpoint
may not claim to accumulate from beyond its own head.

A played game's knowledge round-trips to equal knowledge and identical bytes.
It includes an opponent's hidden draw, with its allowance and hand origin,
and the recipient's own hand. Rejection tests cover each rule above,
including another pack whose hash differs.
This is one family; the [envelope](#envelope-codec) carries it with the
others.

## Reference graph

`vizier.recipient.v1.ReferenceGraph` carries one recipient's native
reference graph: the stack with spell rows, the battlefield, public zones,
combat, turn, priority, the pending marker, players, stored relations,
effects, snapshots, ability snapshots, event order, history and region
topology. `encode_reference_graph` and `decode_reference_graph` in
`vizier-magic-wire` own it, with `RECIPIENT_GRAPH_CODEC_VERSION` 1 registered
as a compatibility boundary. The message also records the graph schema,
which versions the graph's meanings. A reader rejects any other codec
version or graph schema.

Schema 107 on the unified integration branch carries the payer's uncommitted
combat declaration with a pending payment. Attackers, defender and bands, or
blocker/attacker assignments use typed recipient handles. The payment subject
is `CombatDeclaration`, with no invented object handle. Only the deciding
recipient receives the declaration; other recipients see the pending marker
and the last committed combat state. Reconstruction validates the declaration
through the production command owner before restoring staged sources and
checking the exported payment offers. Paying commits that same declaration;
cancelling returns to the declaration window. Keep bounds and controller,
defender, battlefield membership and cost checks at these shared owners.

Publish matching Game, client and recipient-search artifacts because graph
readers require an exact schema. Preserve older match tuples. This changes no
Magic rules, authoritative state schema, outer PlayerView version or WASM
exports. Payment protobuf field 18 and subject tag 8 carry this continuation;
field 17 retains the existing cast-face support.

Legal target candidate lists retain the exporting world's enumeration order.
Root validation and target resumption compare candidate membership, rejecting
duplicates or missing candidates, and require identical group IDs, bounds,
ordering and repetition flags. Reconstructing players or objects in another
allocation order cannot invalidate the choice. The order of selected targets
continues to follow the group's ordering contract.

Schema 27 carries ordered non-target announcement selections, including
additional-cost objects. Export permits those selections for the selecting
controller and rejects another recipient if any are present. It preserves
order, repetitions and retained snapshot identity independently of target
groups. Schema-26 readers would discard the additive protobuf field, so both
generations must reject the other's schema. Rebuild exporters and importers
together and export fresh graphs; no upcaster can recover omitted selections.
The graph codec stays at layout 1 because existing fields and handle encodings
retain their shapes. Envelope layout and authoritative state codecs do not
change. The graph decoder checks the semantic schema before constructing rows.

Graph-specific structure has its own messages. Shared families reuse the
production `vizier.mtg.v2` messages with their encoders and decoders:
characteristics, counters, designations, permanent state, representation,
combat, turn, effects, costs, payments, mana and relation snapshots. Graph
handles travel in those messages' identity fields, one fixed shape per
namespace:

| Handle | Identity field |
|---|---|
| Live object | `ObjectId{slot: handle, generation: 1}` |
| Retained snapshot, as a relation endpoint | `ObjectId{slot: handle, generation: 2}` |
| Retained snapshot, elsewhere | `LastKnownId(handle)` |
| Ability occurrence | `AbilityInstanceId(handle)` |
| Effect | `EffectId{slot: handle, generation: 1}` |
| Representation component | `CardComponentId(handle)` |
| Timestamp, event, turn, combat, band, designation | Its own scalar |
| Active game and flow | The first game instance and flow |

Decoding maps every identity back to its handle through the same generic
reference mappers the root constructor uses. It rejects any identity no
graph produces: handle zero, another generation, another game or flow. The
graph's pack hash must equal the importer's pinned pack. An encoded graph
above 16 MiB rejects before decoding, and encoding rejects a handle too
large for a 32-bit identity field. The codec does not check cross-references
between rows; `MagicEngine::from_semantic_graph` validates those when it
builds a root.

Graphs from three random games with real cards, 1,440 across both viewers,
decode to equal graphs. They reach spells on the stack, combat, pending
decisions, effects, mana, paid costs, targets, snapshots and public zones.
Random play kept no stored relation or resolved-ability snapshot, so those
round-trip as rows added to a real graph. Rejection tests cover another
codec version, graph schema or pack, a short pack hash, oversized and
malformed bytes, a missing history, handle and region zero, an effect in
another game and an object target at another generation.

## Hidden rights

`vizier.recipient.v1.HiddenRights` carries each participant's hidden cards
the recipient currently has a right to see: library cards with a granted
position, library cards known without one, and another player's hand cards.
`RECIPIENT_RIGHTS_CODEC_VERSION` 1 is registered as a compatibility
boundary. Rights are not memory. A revoked right leaves nothing here, and a
root grants exactly these rights, never remembered cards. The knowledge
checkpoint holds memory; the two stay separate so a root cannot turn memory
into a current right.

Decoding accepts only the canonical encoding: players, positions and
definitions in ascending order, each once, with nonzero counts and
definitions in the pinned pack. It is bounded like knowledge, by 64 players
and 1,024 entries per list.

## Envelope codec

`vizier.recipient.v1.RecipientCheckpoint` is the recipient envelope.
`encode_recipient_checkpoint` and `decode_recipient_checkpoint` in
`vizier-magic-wire` own it, with `RECIPIENT_CHECKPOINT_ENVELOPE_VERSION` 1
registered as a compatibility boundary. Its header holds the envelope
version, the recipient's stream scope and a capability set: one family and
version for each family present, in ascending family order. Each family
travels in its own encoding, in header order, with its own version check and
bounds. The envelope as a whole is at most 24 MiB.

The importer passes `RecipientCapabilities`, the families and versions it
supports. Negotiation reads only the header and runs before any family
decodes. Every checkpoint requires all three families. A family the header
omits rejects with `MissingFamily`. A family the importer does not support at
the declared version rejects with `UnsupportedFamily`, as does a family whose
own encoding carries another version. A family this build does not know
rejects with `UnknownFamily`. No family is dropped from an otherwise accepted
checkpoint. There is no optional family yet, so no completeness marker is
lowered on import.

The scope must name the importer's pinned rules and content and equal the
knowledge cursor's scope. After decoding, `RecipientCheckpoint::new` in
`vizier-magic` requires the parts to agree:
- The graph's viewer is the scope's recipient.
- The graph's pack is the scope's content.
- The graph, knowledge and rights name the same participants.
- Every right fits its zone's count: positions from the top start at zero.
- The recipient holds no right to its own hand, which policy already shows.

`MagicEngine::recipient_checkpoint` produces a fresh checkpoint: the fresh
knowledge export, the graph and current rights.

A fresh checkpoint from a played game round-trips for both recipients, to
equal parts and identical bytes. The acting recipient then searches from the
decoded bytes alone, and the live game accepts the action it chose. No card
in the test decks grants a hidden right, so rights added to a real
checkpoint cover the rights codec and its fit rules. Rejection tests cover:
- an importer without a family, or with another version of one;
- an absent family, and a header entry without its payload;
- families out of order, an unknown family, and a family encoded at
  another version;
- another envelope version or pack, a scope that differs from the
  knowledge cursor's, and a missing header;
- the other recipient's graph;
- oversized and malformed bytes;
- rights out of order, and rights naming a definition outside the pack.

## Portable search

The hosted service's `RecipientSearchKernel` searches one recipient
checkpoint, independently of the V8 `SimulationKernel`. It holds a public
pack and one checkpoint, never a live match or a private checkpoint.
Loading a checkpoint negotiates it against every family this build supports
and starts a new epoch. `vizier.recipient.v1.SearchRequest`
(`RECIPIENT_SEARCH_REQUEST_VERSION` 1) names:
- the epoch it expects;
- the decklists;
- the public actions taken since the checkpoint;
- a seed, the world count and the limits;
- optionally a turn objective: a player who must win by the end of a
  turn, as a puzzle requires. Past that turn every world counts as lost
  for that player, so a later win, such as an opponent's empty-library
  draw, does not count.

Decklists, prefix actions and limits reuse the V8 messages. The reply is a
V8 `SearchResponse`, so a host reads results as it does for V8, with one
addition: the recipient search's edges are complete decisions, and each
decision travels as a plan (`DecisionSteps`) beside its first step in
the single-action fields. A host carries a decision out step by step,
each step through the ordinary dispatch; a reader of the single-action
envelope sees the first step alone. The V8 action message carries
answers to every production prompt search can reach, added as further
kinds: variables such as `X`, modes, single
objects, mana-ability selection, sacrifices paid for additional costs,
tapped state, basic land type, text words, damage interception,
replacement, trigger order and a cancellation of whichever such prompt is
open. A reader from an earlier build rejects them as an unknown kind; the
V8 kernel never produces them, since its admitted profiles reach none of
those prompts. Requests
share the V8 portable ceilings: at most eight worlds, depth eight, and
aggregate node, rules-work and table budgets. A request is at most 1 MiB and
replays at most 256 prefix actions.

When a deadline interrupts before any searched horizon completes, the native
whole-decision search may return a legal decision selected by static evaluation.
V8 `SearchResponse.static_plan` carries that complete decision separately from
`plan` and scored candidates. It is valid only with depth zero, interruption,
no searched plan, and no `no_progress` result. The PlayerView Bot explicitly
opts into this result; payment planning and ordinary readers do not. Native
commit-step tracking retains this decision exactly as it retains a searched
one. Unsupported states and invalid observations still fail; this field does
not supply an invented pass or repair a rejected root.

The hosted service compiles the kernel to a dedicated `recipient-search-only`
WASM artifact. Its ABI, deadline import, status codes and native/WASM parity
checks moved with the kernel.

## Browser host

The hosted service's browser-local game worker is the trusted host for the
recipient search kernel. Its design moved with it.

## Client payment planning

Recipient search ABI 3 adds `vizier_recipient_plan_payment(deadline_ms)`.
It accepts the existing recipient checkpoint request with one declared
hypothesis and a cast/activation continuation. Independent mutable engine forks
select mana sources, commit payment and resolve new payment triggers, stopping
before the announced spell/ability. No authoritative damage estimates or source
rankings enter the worker. Ambiguous choices and newly exposed sampled hidden
cards leave manual payment available.

`PaymentPlanResponse` schema 1 returns only source/commit actions, recipient epoch,
life after payment, separate affordable/currently offered opportunity counts,
conditional-response and truncation flags. The browser host fences a single-use
token against the unchanged live checkpoint and applies each step through normal
command validation and journaling. A stale token cannot authorize a later cast.
The host retains the announcement's original connection as well as its actor.
An optional private `BrowserDispatchRequest.continuation_connection_id` routes
the actual command receipt to that same player's original live connection.
Its client-input sequence is unchanged. This clears the original UI's pending
announcement when an internal connection finishes payment; a projection alone
cannot acknowledge that command. Old callers omit the field. New runtime
bundles publish the continuation-aware host and worker together.
Old complete runtime bundles retain their ABI-2 artifact. The existing recipient
WASM lane checks native parity and stale/private-input rejection; the Adventure
consumer lane checks automatic payment and Full Control in the packaged UI.
The hosted service's gameplay tracker holds acceptance evidence and remaining
limitations.

## Observation responsibilities

A fresh export reads internal state through the visibility policy. It must
produce every required family, including current knowledge rights such as the
recipient's hand and currently inspectable cards. It produces no memory.
Constraints, identifiers, ordering and continuation payloads must not carry
hidden values. Cards inspected only for an in-flight decision, such as the top
of a library being ordered, belong to that decision's context. Zone knowledge
takes rights from region policy, region grants and object grants
([fresh export](recipient-observation-contract.md#fresh-knowledge-export)).

The observation reducer applies permitted records to recipient state. It
maintains required families and accumulates memory. For required families,
live accumulation, replay and fresh export at the same decision must agree.
Memory may only refine the fresh state; it never removes an allowed true
assignment.

Internal knowledge grants are rights, not memory. A revoked right leaves no
trace in internal state ([knowledge rights](recipient-checkpoint-audit.md#knowledge-rights-traced-production-owners)),
so remembered observations come only from the observation stream.

## Family classification

Owners are relative to `crates/`. "Graph" is the native recipient reference
graph (schema 25), which the [reference graph](#reference-graph) message
carries.

| Family | Internal | Recipient | Owner | Outstanding work |
|---|---|---|---|---|
| Match identity and content | Required header | Required scope | `vizier-magic-wire` state header; `vizier-magic/src/recipient.rs`; envelope header | Capability reports with limits |
| Participants, teams, game and flow topology | Required | Required public facts; private scheduler and allocator IDs excluded | Topology codecs; graph | Teams and more than two players |
| Object definition, face, status and relations | Required exact | Required permitted facts; hidden faces and definitions as constrained unknowns | Object codecs; graph | Face-down cards; hidden faces as constrained unknowns |
| Zone counts, membership and order | Required exact order | Counts required; current rights required; remembered membership and positions optional | Region codec; `recipient_knowledge.rs`; `game/recipient_knowledge_export.rs`; knowledge checkpoint; public zones in graph schema 21 | Face-down cards and emblems in public zones |
| Player resources, turn usage and combat history | Required | Required | Turn and combat codecs; graph schemas 15–16 and players in 20 | Teams |
| Paid choices, stored choices and source LKI | Required | Required permitted values; hidden operands constrained | Cost, choice and LKI codecs; graph | Hidden operands as constrained unknowns |
| Effects, shields, durations and delayed work | Required | Required after a per-field disclosure policy | Effect codec; graph effects of every family | Effect construction; integer delayed-trigger captures |
| Future-turn and duration anchors | Required | Required as relative occurrences | Turn identity | Relative occurrence semantics |
| Knowledge rights | Required grants | Required current entitlements | Knowledge codec; `game/recipient_knowledge_export.rs` for libraries and hands; hidden rights family | Rights outside libraries and hands |
| Remembered observations | Not held | Optional with completeness marker | `vizier-engine/src/recipient/knowledge.rs`, `knowledge_batch.rs` reducer; knowledge checkpoint | Revealed face-down attribution |
| Pending decisions and paused work | Required exact | Required decision context; interpreter registers, cursors and capability tokens excluded | In-flight and boundary codecs | Phase 3–4 decision context |
| Journal and idempotency | Required, replayed at restore | Excluded; the cursor receipt is the recipient's duplicate window | Event codec; recipient cursor | None for the envelope |
| RNG and allocator state | Required exact | Excluded; branches seed independently | Execution codec | None |
| Display identity maps | Not held | Excluded | `vizier-engine/src/projection.rs` | Persistent observation identity |
| Characteristic rules and rules-text cache | Derived | Derived | Restore path | None |
| Execution mode and work budget | Host policy | Host policy | Host | None |

Each outstanding item belongs to a later phase or to a plan step in the
[bot handoff](bot-checkpoint.md). No recipient family is admitted until its codec, fresh
export and observation reducer agree on fixtures.
