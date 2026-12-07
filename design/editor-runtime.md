# Browser-local editor runtime

Status: active

The cross-repository plan lives in `vizier-editor/design/editor-plan.md`.
This document owns the native position-editing contracts behind the hosted
service's Editor runtime. [Custom-card compilation](editor-card-authoring.md)
is separate.

## Browser runtime

Seat controllers, local storage and export, draft recovery, the public Editor
API package, selected local cardpacks, draft recipes and the local worker's
action acceptance and connections belong to the hosted service's browser
runtime. This page keeps the native position-editing contracts they use.

## Position editing (prototype contract)

`local-position-v1` requires explicit `authoring: true`, isolated PlayerView
storage, and an engine built with the `authoring` feature. The ordinary engine
omits `vizier_game_editor`; the ordinary worker does not load the separate
editor chunk. This MTG payload is provisional, not a universal mutable state
schema.

The editor reads the authoritative checkpoint at a paused command boundary.
Inspect reports capabilities and a source state hash. Begin checks that hash
and issues a private lease. Apply uses request identities and expected draft
revisions; duplicate identical requests return the same result. A failed batch
leaves the draft untouched. The initial game-owned operations are life (including
nonpositive totals), card movement, ordered-zone reordering and tapped state.
API 1.1 adds optional projection capabilities `add-card-v1` and
`remove-card-v1`. Consumers MUST hide these actions when the capability is
absent on an older pinned runtime. Add accepts a definition in the match's
immutable pack, an owner, destination and optional ordered position. It creates
new physical/component and object identities through the engine's trusted
setup constructor and real object reducer. Private-zone ownership must agree;
only permanent card types can be placed on the battlefield. This constructor
does not cast spells or invent enter triggers. Normal state-based consequences
(such as an unattached Aura going to the graveyard) occur when playing the fork.
Remove uses normal retirement, retaining historical physical identity while
omitting the component from the outside-game pool. It is not exile, death or
an invented wish/sideboard card. Add/remove share atomic batches, deterministic
history rebuilding and source preservation with other edits.
Unsafe boundaries, unsupported objects and unknown request fields are refused.
Draft projections contain private authoritative IDs and MUST NOT reach bots.

API 1.2 adds `begin-target` and optional capability `table-targets-v1`.
The caller supplies the exact recipient scope (including delivery) and a typed
card handle, player or zone. The local authoring host resolves that handle
through the live human connection's retained projection before inspecting the
checkpoint. A fresh projection, a bot connection, an expired owner or any
changed scope MUST NOT substitute for that mapping. The resolved source hash
must still equal the inspected checkpoint before saving the draft lease.
Only the dedicated authoring port returns the private physical selection;
normal table hooks report recipient handles and cannot mutate a game.
Native enforcement lives in `editor_target_tests.rs`; worker tests cover
resolution-before-inspection and refusal without a durable draft.

API 1.3 includes the canonical `cardpack_hash` in the private projection so
bulk catalog mappings can be checked against the engine, independently of the
artifact file digest. It also adds optional `shuffle-zone-v1`: an ordered-region shuffle with an
explicit 32-byte seed recorded in the draft history and fork provenance.
It uses the shared deterministic RNG in an independent authoring domain and
the real region reorder reducer, including identity/knowledge invalidation.
It does not advance the match RNG or manufacture a normal-play shuffle trigger.
Unordered regions are refused; an empty ordered region is a no-op. Existing
physical instances and all their properties survive. Older runtimes hide the
shuffle choice. Bulk collection edits compose existing add/remove/reorder
commands and optional shuffle into one atomic draft batch.

API 1.4 adds optional `validate-draft-v1`. A validation request names the
current lease and draft revision, reconstructs its exact typed edits, and runs
the same trusted setup normalization used when forking. It returns a private
projection and creates no match or saved receipt. Repeated validation does not
advance draft history, change the source, or consume its random stream. Stale
leases/revisions and unsupported normalization boundaries are refused. A
validation is a preview, not permission to fork a later revision; fork still
revalidates its own exact draft.

Trusted setup settles its constructed baseline in checked execution mode and
restores the caller's execution mode before returning. Ordinary production
transactions may skip state-based checks for cursor-only changes because
their starting state is already settled. Setup cannot use that assumption:
its physical and life edits were staged in previous transactions. The full
initial check is required for validation and forks in production and search
as well as in checked tests; it does not change subsequent gameplay's mode.

Private projections include match outcomes, player participation and physical
component identities. Consumers can distinguish a real rules zone change
(which replaces an object incarnation) from deletion of the physical card.
These fields are optional for older pinned runtimes. No such private data is
added to the ordinary recipient table or bot projections.

API 1.5 adds `construct-turn-v1` and `preview-edits-v1`. The latter lets a
read-only validation append a proposed batch to the exact current draft without
persisting it, advancing its revision or consuming undo history. The combined
batch retains the 256-operation bound. Older validation-only runtimes MUST
refuse proposed edits rather than checking the unchanged draft by mistake.

The turn constructor uses game-owned priority boundaries. Draw and combat
declaration/damage boundaries represent the position after that turn-based
action, with an explicitly empty combat. Beginning of combat can continue into
ordinary attack declaration. Untap and Cleanup have no ordinary priority
boundary and are not constructor options. No skipped untaps, draws, day/night
turn-start actions, casts or step-entry triggers are played on the user's behalf.

`retain_current` keeps the turn identity, active player, usage, compact history
and marked damage; changing the active player requires `new_turn`. `new_turn`
closes the previous turn's end-of-combat/end-of-turn durations, clears marked
damage, starts a new normal turn for the selected player and resets each
player's turn usage. The shared compact-history owner removes turn-scoped
facts and records the completed old turn. Game-scoped history, physical card
identity, tap state, future turn/phase grants and skips remain intact. Both
policies use the existing mana/duration expiry owners; never-expiring mana
survives. The selected player receives a fresh priority window.

Constructing a turn refuses a nonempty stack, pending triggers, combat with
participants, live delayed/scheduled effects, or expiring team designations
without a typed mutation owner. These cases require a later explicit disposition
or richer context constructor, not dropped references. Empty combat is editable.
Atomic draft staging and exact fork/replay boundaries are unchanged. Private
preview projections additionally report the game-owned boundary vocabulary,
priority, mana, turn usage, damage, status counts and effect incarnation IDs.
They remain separate from fair recipient/bot projections.

### Object and player properties

Editor API 1.6 adds `object-properties-v1` and `player-counters-v1`. Counter
choices come from the content `CounterKind` vocabulary; content tags are mapped
through the native counter identity owner, never interpreted as raw engine
counter IDs. Counts and marked damage are nonnegative decimal strings at the
wire boundary, preserving the full signed-64-bit game domain without JavaScript
rounding. Unknown stored counter identities are displayed read-only. Unknown
submitted tags, malformed values and unavailable object properties are refused.

Counter and damage edits stage typed facts without simulating damage or counter
placement events. Clearing marked damage clears its deathtouch sources; other
damage edits preserve those sources. Normal state-based rules run on review or
fork, so lethal damage, opposing counters and poison can change the position or
end the game. Source state and draft history remain untouched by review.

Ownership changes use physical component mutations. A library, hand or
graveyard card moves to the top of the new owner's corresponding zone through
the normal zone reducer, preserving the component while replacing the object
incarnation and resetting zone-specific state. Shared-zone cards stay in place.
Merged/copy/token ownership construction remains unsupported. Ownership and
control are separate: changing ownership does not change battlefield control.

Control editing creates a native permanent control-layer effect for the exact
battlefield incarnation. It is sourced to the setup rule, not a fabricated
spell or player, and uses the existing effect constructor and timestamp owner.
Later effects can supersede it and leaving the battlefield retires its affected
incarnation normally. The original base controller is retained. Atomic batches,
fork restoration, capability gating and private/fair projection separation are
unchanged. General effect management remains separate coverage.

### Attachment construction

Editor API 1.7 adds `attachments-v1`. Each private card projection reports its
current object/player endpoint and native legal candidates. A null candidate
list means inspect-only; an empty list still permits detaching. Candidates use
existing-relationship legality, including enchant restrictions and protection,
not spell targeting. Shroud therefore does not prevent constructing an attached
Aura. Current support covers unphased Auras with a native enchant predicate and
Equipment backed by a native Equip definition. Other attachment kinds remain
inspect-only until their typed validators are available.

Attach, detach and retarget stage native relation facts without casting or
inventing attach triggers. Sources and targets are exact object incarnations;
self-attachment, missing objects, unsupported endpoints and ambiguous outgoing
relations are refused. Applying rechecks legality against the staged position.
Atomic batch rollback, undo/redo and checkpoint restoration retain exact
relationships. Ordinary review/fork normalization can move an unattached Aura
to its owner's graveyard, while detached Equipment remains on the battlefield.

The Aura state-based owner and editor share the same relationship predicate.
Equipment state-based cleanup also checks protection, so gaining protection
after attachment removes an incompatible Equipment relationship. This uses the
existing protection owner and also applies during normal play. Private endpoint
IDs and candidate lists never enter recipient tables or bot inputs.

Fork creates a new match identity, retains content/rules pins and rules history,
resets transport/command identity, and runs normal boundary validation. The
original branch is not modified. Creating the durable fork checks source writer
generation, paused state and exact checkpoint in the same IndexedDB transaction.
Cancel discards only the private draft; neither operation resumes autoplay.

Schema 3 adds field 15 `editor-v1`, requires controller field 14, and marks an
edited replay root. Its opaque creation request is versioned editor provenance
(source match/hash and typed edits), not a fabricated ordinary deck-create
request. Its response is the private editor projection. The portable replay
retains the exact validated root plus subsequent normal engine commands.
Only authoring sessions may import/resume these roots; they carry no puzzle
objective, hosted legality, inventory policy or completion receipt.

## Private draft table display

Editor API 1.8 adds optional `draft-display-v1`. The read-only `display` command
names the current draft lease and revision. The worker reconstructs that exact
edit list under the original checkpoint/content pins and requests a private
snapshot. It returns the ordinary MTG presentation snapshot plus an explicit
snapshot-handle-to-editor-object map. These handles belong only to that display;
they are not retained recipient handles or permission to submit game actions.
Neither the snapshot nor its bindings enter undo history, receipts or saved
scenario roots. Unsupported engines and stale leases/revisions refuse the call.

The production projection supplies card presentation, derived characteristics,
attachments and counters. The private authoring projection additionally shows
each player's own hand to the editor. It leaves the ordinary library backs and
never changes visibility in the source game or bot input. The game boundary
removes actions and pending decision authority. Client-core's optional authoring
renderer is stateless, rejects actionable snapshots, and calls the existing
snapshot-to-render-model converter without constructing or modifying a client
session. Snapshot bytes are bounded at 2 MiB before decoding. The runtime exposes
this renderer only in an explicit authoring session and only if its pinned client
WASM provides the optional export. Older pinned runtimes remain usable without
this capability.

The editor UI must bind display requests to the current lease/revision, discard
late results, and use the returned object map for draft interactions. Normal play
continues to use retained PlayerView scope/handles. A rendered draft must not
acquire gameplay authority or silently mutate the original match.

### Authoring before opening hands

Editor API 1.9 adds a separate stateless `vizier_game_editor_setup` ABI and
`pre-opening-setup-v1` projection capability. Its input is a bounded immutable
construction recipe: match identity, random seed, exact canonical rules pack,
and two bottom-to-top libraries plus sideboards. Empty libraries are valid.
The native `PositionSetup` owns this private boundary; it does not auto-keep
empty hands, create a puzzle, or deal cards and remove them afterward.

A setup has no executable checkpoint or player/bot connection. Inspect,
preview, display and validation reconstruct the recipe and typed edit list;
only explicit finalization returns a normal independent game root. Callers
persist the recipe/history and scope mutations by a lease and revision, rather
than storing this private construction as an already running match. The native
input is at most 64 KiB, contains at most 4096 initial cards and 256 edits, and
rejects unknown fields. All non-inspect operations bind the source state hash.
Ordinary checkpoint/state/event formats and hosted creation remain unchanged.

The continuation is required for validation and fork:

- `opening_hands` chooses the first player and whether to shuffle. It requires
  empty authored hands and at least seven cards in each library, deals seven
  through the ordinary opening-hand owner, and offers the normal mulligan
  decisions. Preserving order allows a deliberately edited library to remain
  meaningful. The chosen shuffle never consumes the still-editable source RNG.
- `position` chooses the first player and one supported priority boundary. It
  retains exactly the authored hands and other physical state, closes opening
  decisions explicitly, and starts turn one without inventing skipped draws,
  untaps, casts, enters, or a completed previous turn. Normal rules consequences
  are shown by validation and applied when finalizing.

Turn edits during undealt construction are refused; turn selection belongs to
that explicit continuation. Incomplete setups remain editable after validation
refusal. Repeated preview/finalization is deterministic under the same pins and
identity, and a fork cannot reuse the source identity. Both continuations must
restore from an ordinary checkpoint and continue using ordinary rules owners.
This ABI alone does not claim the browser's workspace/worker/UI integration.

New setup forks disclose both authored inventories to recipient search, as
authored tutorial puzzles do. Hands and library order remain recipient-private.
These arbitrary positions have no constructed-format policy; a browser's
installed constructed pool must not reject their fully disclosed roots or
apply deck-construction limits to them. Private roots still require their
bound format and pool. Retained snapshots preserve their original disclosure.
`editor_setup_tests` covers empty and populated setups, both seats, checkpoint
restore, installed-pool admission and refusal of a private unbound root.

The authoring browser runtime exposes `setupEditing: 'pre-opening-setup-v1'`
and a lazy `createSetupSession()` port. Ordinary runtime factories expose
neither. The session loads the pinned game/pack in a separate authoring worker;
it accepts `EditorSetupRequest` and returns a typed projection, display or fork
identity. Private reads create no match records. The caller owns durable recipes,
edit history and revision checks; it must save the intended fork identity before
sending the fork. Closing the session terminates its worker and rejects pending
requests. Startup and requests are bounded; timeouts require reopening from the
saved recipe, not silently retrying with a new identity.

Only a successful fork writes an `editor-v1` ordinary root in the existing
isolated local-game store, paused with both seats human-controlled. It records
the exact setup request and engine/pack digests. A duplicate identity is accepted
only for the same request, pins and root checkpoint. It preserves any play that
has advanced from that root. Concurrent creation and a lost acknowledgement are
resolved by rereading the committed record; conflicts never replace it. Editor
workspace persistence and the continuation UI are separate consumer work.

## Outside-game sideboard editing

Editor API 1.12 adds optional projection capability `sideboard-v1` and a private
`sideboards` list. Each player pool contains physical component IDs and pack-local
definition IDs. These IDs are neither runtime objects nor recipient handles; a
sideboard is not modeled as a new MTG zone. Older pinned runtimes omit the
capability and consumers must hide sideboard editing for those positions.

The `sideboard` edit supplies a player and at most 500 entries: `keep` names an
existing component in that player's current outside-game pool; `add` names a
definition in the pinned pack. Omitted components leave the pool but retain their
inactive identity/history. Kept components retain their complete state and pool
order. Newly allocated components are appended and use the normal outside-game
component owner. The operation does not create runtime objects or simulate a
zone change, draw, cast, or trigger.

Duplicate, foreign, absent and currently live components are refused. Unknown
definitions, players, fields and entry variants are refused. New allocations
respect the existing live-arena capacity, and every added/removed membership
consumes the existing semantic setup budget. Mutations occur only on a private
construction root, poison failed construction, receive whole-root validation,
and share atomic batch rollback and deterministic history rebuilding with other
edits. A running source is never changed. Checkpoint/state/event formats and
ordinary gameplay/recipient interfaces remain unchanged.

## Existing stack order and retirement

Editor API 1.13 adds optional `stack-edit-v1`. Its private `stack` rows follow
native bottom-to-top order and carry exact object incarnations, controller,
game-owned entry kind and the presentation definition/source definition when
available. Presentation reuses the production stack projection; it does not
invent card identities for abilities. Older pinned runtimes omit this capability.

`reorder_stack` requires an exact permutation of the current entries. It changes
only region order and its identity epoch, preserving each entry's complete
program, choices, targets, cost/payment and source/last-known payload. No-op order
changes leave the state unchanged. `remove_stack` retires a real spell or ability
without resolving, countering or moving it to a fictional graveyard/exile. Its
physical card components retain inactive history but leave the outside-game pool.
Ability retirement uses the same native zone-change/reference owner. Remaining
targets keep their exact incarnations and normal rules decide their legality
when the entry resolves.

Both operations require an editable priority window with no resolving object.
Successful changes retain the priority holder, clear earlier passes and begin a
new response round. They share the existing private setup budget, full-root
admission, atomic batch rollback, undo recipe and fork/checkpoint contracts.
They do not rewrite source matches or emit gameplay cast/resolution triggers.
State/checkpoint/event formats and normal gameplay APIs are unchanged.

This capability edits existing payloads only. Creating fresh spell, activated and
triggered entries still requires separate game-owned constructors
for modes, X, targets, payment records, source information and trigger context.
No UI may turn a numeric card/program ID into an executable stack payload.

## Spell-copy construction

Editor API 1.14 adds optional `copy-stack-spell-v1` and `copy_stack_spell` with
an exact source object incarnation and controller. The source must be a live
spell on the active stack and the controller must exist. Construction uses the
production spell-copy owner and inherits all choices, including modes, X,
targets and divisions. It creates a virtual copy on top with no physical card
component or cost payment; it does not count as casting a spell. Existing
choices are retained even when their targets have departed: normal resolution
checks those targets. Copying a copy is supported, and retiring its source
preserves native last-known references.

This operation uses the same editable-boundary, arena budget, atomic batch,
priority reset, independent root and checkpoint validation as stack edits.
Fresh card spells, activated/triggered abilities and changing a copy's choices
are separate constructor capabilities; this capability does not advertise them.

## Fresh physical spells: native constructor

The native `PositionEdit::ConstructSpell` accepts an `EditorSpell` recipe,
not a serialized stack payload. It declares a normal default-face spell's
owner/controller, cast origin, modes, X, target groups/divisions and one
printed mana-cost option. The engine chooses the compiled program. Target
membership, cardinality, repetition, modes, variables and divisions use the
ordinary announcement validators; an entry cannot target itself.

`EditorPaidMana` declares historical color, amount and snow status. The same
capacity allocator used by normal mana payment checks that this declaration
exactly pays the chosen printed cost, without unused or missing mana. Payment
rows use generic mana rule 106 and the root event marker; they do not claim a
producing permanent, mana rider or spending permission. This is an authored
history assumption, not evidence that casting was legal on the current board.
It does not apply current cost modifiers, spend a live pool, increment cast
counts or dispatch cast triggers. Those histories need explicit constructors.

The physical card is created through trusted setup and the existing stack
priority reset. Pinned-content admission still runs before accepting the
atomic draft. Rejecting any recipe rolls back the complete batch, including
preceding edits. Forks and portable checkpoints retain ordinary spell state,
so normal resolution and replay consume the same representation.

This first native form refuses lands, absent mana costs, non-normal layouts,
bestow/mutate faces, mandatory additional costs, target-count cost increases
and restricted variable-cost contexts. Explicit `{0}` is supported. Optional
alternative/additional costs remain unselected. Other cast methods, actual
mana-source/rider history, activated/triggered entries and ability copies need
their own typed constructors. API 1.14 does not advertise this native form.
The browser wizard remains a consumer implementation requirement.


## Fresh spell discovery and private API 1.15

`construct-stack-spell-v1` adds `construct_stack_spell` to ordinary draft edit
batches. Its recipe preserves integer amounts as decimal strings and permits
only definition/player/origin identities, modes, X, target groups/divisions,
printed-cost option and declared mana. Unknown fields, including executable
programs and invented mana sources, are refused. The recipe creates a physical
spell through the native constructor above, with ordinary atomic undo/fork
semantics. Existing API versions and pinned runtimes remain compatible.

The read-only `spell_choices` command reconstructs the exact draft edit prefix
and queries native `PositionDraft::discover_spell`. The browser port exposes
`spell-choices`, bound to the current lease and revision, without adding a
receipt, history entry or durable state. Queries return either a precise
unavailable reason or game-owned mode IDs, X bounds, printed mana alternatives,
legal target groups and a division contract. Missing modes/X are explicit;
dependent targets are absent until those choices are valid. Provisional query
objects are removed from target offers and never leave the query clone.

Readiness is the result of applying the exact proposed recipe to an isolated
draft through the real atomic edit validator. It is not a second implementation
of casting legality. Authored historical payment is not bounded by today's
mana pool. X, cost amounts and division totals retain native integer precision.
The divided-target contract is shared with ordinary announcement validation.

Undealt setup projections omit this capability until a constructor can bind the
entry to the selected authored start boundary. They must not insert a fresh
stack into opening-hand decisions. Native tests cover query purity, stale
revisions, unavailable forms, mode/X dependencies, target changes and division
validation. Wire tests cover prefix edits, exact decimal integers, malformed
fields and fork/checkpoint restoration; the WASM display probe additionally
constructs a targeted X spell through the actual authoring ABI.

## Controlled source-card actions (native foundation)

Abilities are selected from a real source card and executed through ordinary
rules, rather than assembled from manually declared historical costs. Native
`PositionDraft::begin_action` creates a private normalized candidate without
changing the draft or original match. The consumer must review normalization
before starting. The session accepts one card action and its ordinary pending
choices. It rejects passes, unrelated actions during a choice, controller-policy
commands, and any further action after completion. A committed receipt with
pending trigger choices is not completion. Mana abilities can complete with no
stack entry; a terminal result must remain inspectable.

`accept_action` adopts the candidate as one draft revision only if the revision
and exact source record still match. Dropping the candidate cancels all action
changes, including costs and RNG. Rejected input does not mutate the candidate.
The accepted command transcript is available for deterministic persistence;
normal engine reducers own payment, source departure, triggers and event history.
No new browser capability is advertised by this native foundation.

The worker integration must add a versioned history step for a played action,
using native stored commands and replay verification rather than saved recipient
handles or an unchecked replacement checkpoint. Undo/redo and scenario files
must retain both setup-edit batches and complete action steps. Partial sessions
need a persisted pre-action draft and crash-safe cancellation/recovery. A lease
and revision fence binds the candidate to the draft; normal play remains paused
throughout. Reuse the table's normal decisions over the isolated session, with
bots and auto-pass disabled, then return to Edit before the next priority pass.
This requires an explicit authoring session, not toggling pause on the original
match while its editor lease remains open. Wire codecs, persistence, table UI,
capability publication and browser acceptance remain to be implemented.

### Recorded actions in native draft batches

`EditorRecordedAction` binds a native command transcript to canonical hashes of
its pre-normalization draft and completed result. `PositionAction::record`
refuses unstarted, pending and cancelled sessions. `PositionEdit::PlayAction`
reconstructs an isolated action at its exact edit prefix, replays only permitted
commands, checks completion and the result hash, and then continues the same
atomic batch. This allows ordinary setup edits before and after the action.
Any failure, including a later edit failure, leaves the original draft unchanged.

The batch's 256-edit limit remains. At most 256 recorded commands may occur
across the entire batch, with checked aggregate counting. Resuming setup after
action replay preserves the accumulated 16,384-unit trusted setup budget and
charges emitted action events; replay cannot reset that budget. An undealt
`PositionSetup` refuses recorded actions until a continuation has been selected.

This is the native history primitive. The browser API must serialize it through
native stored-command codecs, retain its exact immutable source/content pins,
and expose an optional capability only with matching persistence and session
integration. Stored recipient handles and unchecked candidate checkpoints are
not action records. The current API 1.15 browser bundle does not advertise this
new operation.

### Optional triggered mana in persisted actions

Source-card actions reuse the private stored-command codec. That codec must
retain explicit optional mana-trigger selections rather than panic or silently
fall back to default choices. Private command tag 33 carries the mana activation
and a required selection wrapper; an empty list means the player declined every
optional trigger. In-flight field 56 retains the wrapper through payment of the
mana ability's own cost. Absence preserves default behavior. Choices without a
pending mana activation are invalid. Restore admission binds the activation and
its selections to the original stored command.

This changes the checkpoint codec to 67 and the paired MTG wire/public schema
to 55. Existing games remain on their immutable runtime; preceding versions are
refused without an implicit upcaster. All existing protobuf field numbers remain
unchanged. This shared persistence repair does not itself publish the Editor
action capability or change the staged browser bundle.

### Action edit wire envelope

Private authoring requests accept `play_action` with a schema-1 record containing
source/result hashes and an array of native dispatch byte arrays. The existing
dispatch codec owns command identity, player, actor, revision and all choice
values. No 64-bit command metadata crosses JSON as a number, and no recipient
view handle becomes a stored command identity. Unknown record fields, versions,
malformed native commands and invalid replay reject the entire edit batch.

`EditorActionRecord::from_action` only accepts a completed isolated action.
`edit_bytes` produces one ordinary history edit. Both encoding and decoding
bound the record to 256 commands and 64 KiB of command bytes; encoding also
checks the expanded JSON size. The containing authoring request retains its
existing 64 KiB limit, and native replay retains the aggregate command and setup
work limits across the full edit prefix. An action can be interleaved with setup
edits and reconstructed from the original source for undo/redo or export.

This envelope is available only in the native authoring boundary so far. The
consumer capability remains unpublished until the worker session, atomic saved
history acceptance and table interaction are implemented together. Existing
runtime pins cannot accept this new edit kind and must reject its import rather
than silently dropping it.

### Native interactive action session

`GameKernel::start_editor_action_bytes` rebuilds the exact typed edit prefix,
validates its source hash, normalizes it and prepares one private source-card
action. A schema-1 start request supplies the physical object and either
`activate` or `play`. The selected source must survive normalization. The caller
shows the normalized projection before submitting gameplay input.

`EditorActionSession` owns a `PositionAction`, a read-only game-kernel projection
of that candidate and the ordinary `PlayerViewHost`. It uses normal browser
handshake, receipt framing, history-bearing views and `prepare_browser_input`;
no handles are reconstructed from a fresh traversal. Reconnect requires a new
epoch. The first command must use the selected source and action kind. Later
commands must be that action's pending decisions; completion/cancellation
closes input before any subsequent pass. The source kernel remains unchanged.

Before starting, `source_bytes` returns the selected physical card's handle and
permitted offer IDs from that connection's already-issued view, with its exact
scope. This lets the table open its normal ability chooser without asking the
user to find the card again or confusing identical copies. It never generates a
fresh projection or infers identity from a name. Unissued/stale views and cards
without the requested kind of legal action are refused.

The normal synchronous engine driver now exposes its tracked receipt as well as
the outcome. It drains ordinary yielded work exactly as `MagicEngine::submit`
already did. The action session retains that receipt, including when another
authenticated actor answers a pending choice, so the client retires the correct
original command. Rules execution remains in `PositionAction`; the candidate
kernel supplies the existing view/knowledge machinery.

The worker must keep the pre-action draft durable, bind the session to its lease
and revision, and attach no bots or automatic passes. Temporary dispatch
checkpoints must never replace the durable draft. Completion yields the verified
`play_action` edit for one atomic history save; dropping the session discards it.
Publication failure requires reconnect or cancellation, as for normal retained
views. Durable browser ownership, save receipts/retries, source-card menu selection
and consumer publication remain required before advertising this capability.

### Authoring action ABI

The authoring build has an optional version-1 `editor_action` export group. It
owns one candidate per WASM instance, separate from the ordinary resident and
its view owners. Start restores the supplied immutable checkpoint and exact
edit prefix; a busy slot refuses replacement. Nonzero 64-bit action IDs never
repeat within the instance. Closing the exact ID discards the candidate, while
stale IDs cannot close a later action. Failed construction does not occupy the
slot. Releasing the worker releases the slot as well.

The group exposes status, private projection, completed edit record and normal
PlayerView connection/publication/input operations. Status values are ready,
pending, complete and cancelled; complete/cancelled sessions accept no further
game commands. Each operation clears ordinary result buffers. Temporary
dispatch bytes go only into the private output buffer, never the normal
checkpoint or committed-batch buffers. A completed record is still only a
candidate for the worker's atomic history save.

`GameCoreHost.editorActions()` supplies the synchronous platform-neutral
adapter. It detects the complete export group and exact version, retains IDs,
actors, epochs and delivery cursors as `bigint`, bounds input and output, and
does not change ordinary resident bookkeeping. Public frames use the existing
normal client/kernel transport. The host must authenticate routes, fence the
draft lease/revision and save completion durably before accepting it. Those
worker and table integrations are still required; API 1.15 does not advertise
source-card actions, and this bridge does not change its runtime pin.

The hosted service's real game/client WASM check, `check-editor-display-wasm.mjs`, exercises
activation, cancellation after a cost, cross-actor reconnect/target selection,
completion without passing priority, recorded-edit replay and the original
resident view remaining valid. Direct ABI assertions verify empty gameplay
result buffers and unchanged resident generation. Native slot/session tests
cover stale ownership and bounded replacement; adapter tests cover optional
export detection, signed-WASM/unsigned-64-bit IDs and input refusal.

## Ability-copy construction

Editor API 1.17 adds `copy-stack-ability-v1` and `copy_stack_ability`, accepting
an existing stack ability and a participating controller. It clones the typed
announcement, source (including last-known references), captures, choices and
cost/payment facts. No costs are paid again. A new object and ability instance
are allocated. A copied triggered ability also gets a fresh trigger occurrence
identity through ObjectCreated, without adding a pending trigger or replaying
the triggering event. The explicit is_copy fact prevents copied activation
costs from being counted again in turn history and mana-activation observers.

The native operation uses the existing atomic edit draft and priority reopening.
Copies of copies and removing the original in the same edit are supported.
Spell copies keep their separate API; physical cards and inherent abilities are
not accepted as ordinary stack-ability copy sources. Targets and captures are
retained rather than reselected. Reflexive payloads retain their native kind;
recipient support still follows the existing explicit export admission checks.

State/event codecs, state hash profile and recipient graph semantics are bumped
together. Old scenarios stay on their exact runtime pin; no implicit migration.
Recipient roots reconstruct copied triggers directly, never through the pending
queue. The trigger allocator is journaled with object creation so a rejected
operation and reversible search both restore it.

Validation: five native ability-copy tests pass (ordinary and triggered copies,
real entry captures, both recipient roots, departed sources, selected tap costs,
checkpoint replay, identity/hash separation and rollback). The broad MTG run
passed 1,996 tests with one existing ignored test; its one new fixture failure
was corrected and the complete five-test copy group rerun successfully. All 456
wire tests and all 26 editor API tests pass. Workspace all-target Clippy with
authoring enabled passes. The card-scale architecture check passes with the
pre-existing stale middle-tier census deferred; publication must refresh it.
Browser acceptance of the new operation still requires a matching game, client
and recipient-search WASM bundle; old pinned bundles must remain installed.

## Stack announcement inspection

Editor API 1.18 adds optional `stack-details-v1` and read-only `stack[].details`
for spells and ordinary/reflexive stack abilities. The private authoring
projection takes choices from the native payload, not the visible card text:
selected modes, variable values, elected kicker/buyback/evoke options, target
groups and their per-target divisions, copy status, and live versus last-known
ability source. Rules text comes from the production stack presentation.
Unavailable complete text remains explicitly marked incomplete. Inherent entries
have no details payload; absence on old pins is not an empty announcement.

Target groups retain their occurrence identity and ordered exact endpoints,
including teams. A departed object keeps its original incarnation and is marked
absent; presentation must not substitute another object of the same definition.
Presence is not a target-legality claim. All native wide integers (including
occurrence IDs and division amounts) use decimal strings. The UI must not parse
them through JavaScript Number. This is inspection, not a new command or a
serialized engine-state format; current state/event/recipient codecs are unchanged.

Native API checks cover real constructed modal and variable spells, values above
JavaScript's exact integer range, target departure, real sacrificed-source
activation, copies, exact source preservation and checkpoint restoration.

## Stack target editing

The additive Editor API 1.19 operation `stack-targets` discovers replacements
for an existing announced spell or ordinary stack ability. The atomic
`retarget_stack` edit retains each target occurrence and slot, division amounts,
mode and variable choices, controller, costs, payment, source and event captures.
New endpoints use production target legality. An old illegal endpoint can remain
only in its original slot. This setup operation does not pay costs or trigger
ward or other targeting events. Changed choices reopen priority; unchanged
choices are a no-op. Counts cannot change through this operation.

The worker fences discovery and application to the draft lease and revision.
Discovery replays the same durable edit prefix and never writes history.
Occurrence IDs cross the authoring API as decimal strings. Unsupported inherent
entries, team endpoints and repeated restriction shapes refuse explicitly.
No engine state/event/graph serialization changes are needed for this operation.

Recipient restoration also needs root-only hypotheses for retired physical
sources and targets: editor removal may leave a snapshot without any current
successor. Such a hypothesis allocates a historical construction witness,
restores its recorded references, then retires it and removes its component from
the outside-game pool. The snapshot still constrains the definition and owner;
it cannot also name a visible or hidden successor. The sampler first matches
current candidates, using a known retired witness only for unmatched snapshots.
Unknown opaque historical identities still refuse rather than inventing a face.
These hypotheses are not serialized state or exported recipient facts.

Native validation passes: the full MTG suite has 2,002 passing tests and one
existing ignored listing; the final focused editor run passes all 80 tests and
the sampler refusal test. They cover real activated/triggered copies, source
removal, divided damage with a removed target, exact graph restoration for both
players, unchanged announcements and refused stale/illegal edits. Workspace
all-target Clippy with authoring also passes. Evidence is in
`/tmp/editor-retarget-mtg-full.log`, `/tmp/editor-retarget-editor-final.log`,
`/tmp/editor-retarget-sampler-final.log` and `/tmp/editor-retarget-clippy-final.log`.
Browser acceptance passes against the matching package
`da7344c90e6954d56c407ec073c50902bd28a563ed66943ab03ee354fcb88060`.
It rebuilds authoring game and bounded recipient-search WASM plus the host,
retaining compatible client/compiler/frontend pins. All 831 artifact hashes
and sizes were verified. Editor `ac71a05` vendors the immutable 1.19 publication
from `7acf9e98ac`. Both local current pointers select the verified package.

The real-browser checks cover native/3D spell and copied-activation retargeting,
unchanged original targets, exact identity/X preservation, cancellation,
keyboard and emulated touch, phone layouts, undo/redo, reload and scenario
export/import. Paired bot runtime and active-bot inspection fencing also pass.
Evidence: `/tmp/editor-retarget-spell-browser3.log` and
`/tmp/editor-retarget-action-browser.log`. Broader parameter/count/division
editing and resolution previews remain separate open work.

All 29 editor API tests and 16 worker tests pass; web type checking and the
runtime host build pass. The card-scale architecture check passes with the
existing generated census refresh deferred to publication. No card support or
serialized format is changed by this work.
