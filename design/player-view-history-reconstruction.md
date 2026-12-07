# Reconstruct player-view facts from history

Status: active

Production work follows the [release-first cutover scope](player-view-cutover.md).
Live permitted fact reconstruction, pending/delivery continuity and compact
resume remain release gates. Complete future-rollout and exhaustive external
history coverage follow cutover. Dated evidence below retains the former
combined search/release gate; use C1-C6 to classify remaining work.

This tracks the [history parity gate](player-view-unification.md#history-parity-gate).
The engine continues to read compact state facts during search. A consumer
reconstructs them once at bootstrap or recovery, then folds child deltas.

## Shared rules-history reducer

`state/history_observation.rs` defines typed primitive observations over
caller-bound reference, turn and flow types. The production recorder in
`game/turn_history.rs` captures event-time evidence and calls
`RulesHistory::observe`. The reducer derives draw ordinals, records turn and
game facts, expires turns and applies the existing departure policy.
`RulesHistory::record`, `at_turn` and `follow_departure` share one generic
implementation across authoritative and recipient-bound references.

The reducer covers the six existing `RulesHistory` fact families. It does
not establish recipient visibility, stream continuity or completeness. A
caller must not interpret a partial fold as an exact summary. In particular,
a midturn draw stream cannot derive absolute draw ordinals from an empty
baseline. A typed observation is evidence only after its input adapter checks
the applicable permissions and event semantics.

The native adapter captures damage source types at the staging boundary,
after prevention and the event's staged consequences. Recomputing types from
the final committed board can lose a departed source or see a later modifier.
A recipient stream must capture these inputs at that boundary, before
redacting and binding them. It must not build evidence by diffing fact summaries.

### Fact-family ledger

| Family | Primitive establishing evidence | Lifetime and reference policy |
| --- | --- | --- |
| `Damage` | Positive applied damage, recipient, source's event-time permanent types and permitted source identity | Turn; forget a departed source, retain a damaged object's permitted snapshot |
| `DamagedThisGame` | Same damage occurrence, with a permanent source | Game. Deduplicate source/recipient pairs, retain a departed source's permitted snapshot, and drop the pair when the recipient incarnation departs. |
| `Died` | Creature's battlefield-to-owner-graveyard transition and permitted snapshot | Turn; retain the snapshot without joining it to a physical successor |
| `Drew` | Completed draws in occurrence order, player and permitted hand identity | Turn; count redacted draws too, forget a card when its hand incarnation departs |
| `TappedForAbility` | Activated ability's committed tapped-cost objects and source | Turn; forget the tapped permanent on departure, retain the source's permitted snapshot |
| `TurnEnded` | Actual transition to a distinct turn and the ending player | Game; replace that player's prior completed turn in the same flow |

Activation markers are a separate family. Their evidence must identify the
committed activation, source incarnation and ability definition. Count mana
activations too: those can resolve without creating a stack object. Share
marker occurrence and expiration policies with `game/activation.rs`; do not
recover counts by scanning only created stack abilities.

Delayed-effect provenance needs its own family entries as that coverage lands.
Retained sources and captures must preserve the rules' information-resumption
policy and recipient disclosure. Current board data cannot replace a captured
historical value.

### External input capabilities

For each family above, an inbound adapter must establish that its protocol
supplies the listed primitive evidence. A life-total delta alone does not
establish damage, a board disappearance alone does not establish a death,
and a new stack ability alone does not establish every activation. Track
those capabilities independently of whether the consumer has received a
contiguous stream. Manabrew input capability remains unaudited for these
families; no snapshot field or history-query command is assumed to fill a gap.
Missing evidence must leave the affected family unknown.

## Scoped fold and recovery

Core now provides `recipient::history::RulesHistoryFold` for the six compact
families. The producer must supply admitted primitive evidence with stable
flow, turn and snapshot bindings. Use `from_baselines` at an observed game or
turn start, or `restore` with a trusted, recipient-permitted checkpoint.

The fold tracks completeness per family. A missing baseline leaves a family
unknown. A new turn repairs supported turn-scoped families; game-scoped gaps
persist. Delivery continuity and evidence capabilities have separate checks:
receiving a stream from its start cannot repair a protocol that lacks damage
classification or death evidence. Unknown families expose no invented
facts, and a partial draw stream cannot assign absolute draw ordinals.

The fold checks scope, epoch, sequence and canonical payload integrity before
installing a batch with its cursor. It accepts a duplicate without applying it
again and rejects conflicting duplicates, gaps and malformed records without
changing the old summary. `reconcile` compares covered families as multisets
and reports a mismatch; it retains the primitive fold's result.

Native bounds allow 1,024 records or nested inputs per batch, 1,024 retained
facts in total, and 64 flows or participants. An exceeded bound rejects this
component's admission; it does not change authoritative game legality. Child
folds share the flow table and unchanged fact vectors through copy-on-write.
The consumer retains a summary and one cursor receipt, without a transcript.

`HistoryPosition` cites this component's head. Before attaching it to
PlayerView, the producer must bind that head to the accepted view and its
pending boundary. Today's knowledge cursor cannot establish this binding.
The bounded component codec carries checkpoints and primitive batches through
Protobuf. The source adapter below checks active-flow disclosure. The native
graph bridge binds its export-local namespaces, and the native admission owner
binds evidence to the containing delivery. Wire root admission remains.
Activation markers and delayed-effect provenance remain separate families.

## Cross-export bindings before the history surface

The current native graph's `semantic_history::History::new` assigns its
current turn handle `1` on each export. Its other turn and snapshot handles
also belong to that export's traversal. A consumer must not append these
tokens to a persistent history fold and treat equal tokens from two exports
as proof of equal turns or snapshots.

Before exposing history in PlayerView, bridge recipient-stream-stable
anchors to each export's namespace, or check a rebind between exports.
Scope those bindings to the match, recipient and projection epoch. Reuse the
production identity/visibility owners. Do not substitute engine allocator
IDs, private sequence gaps or physical-card lineage. A departing object
needs a permitted tombstone/snapshot binding even when the final view no
longer has its live row. A concealment or identity-epoch boundary must prevent
unauthorized linkage.

History must remain a component of the single PlayerView/update contract.
An independent actionable projection or private-journal export is not an
acceptable substitute.

## Native source adapter, 26 September 2026

`RecipientHistoryBindings` captures the six compact families from trusted
native primitives in the active flow. The caller supplies the state at the
recorder's post-consequence boundary. `capture_marker` follows the marker's
ancestry to its primitive after intervening release events have staged;
neither marker fact vector supplies evidence. Native replay caches the first
capture for a primitive before installing its markers.

The adapter reuses `ViewerProjection` live handles and the retained-region
and snapshot visibility owners. It allocates bounded stream anchors for
turns, flows and snapshots from permitted observations. A later graph export
cannot renumber these anchors. The private registry pins match, recipient,
projection epoch, rules and content; it exposes neither allocator IDs nor
physical-card lineage. Its debug output contains counts, without native keys.
Clones share unchanged maps. Capture failure leaves both bindings and the
projection unchanged.

Opponent draws retain occurrence counts without card identities. A public
face-down snapshot retains an anonymous occurrence without its definition;
a private snapshot supplies no occurrence. Damage classification requires
permission to see the source even when the compact fact forgets its identity.
Missing mandatory evidence returns `UnavailableEvidence`; the delivery owner
must retain unknown coverage or refuse admission rather than assert zero.
Enclosing-flow capture returns `UnsupportedFlow` until it has a scoped
disclosure owner. An identity-epoch rotation requires a new registry and
stream baseline; the adapter does not carry old linkage across concealment.

This API accepts trusted native event-time input. It does not authenticate an
external transcript, attach history to a pending PlayerView, or provide live
transport. The complete-graph and decoded-rollout gates remain open. Consumers
fold deltas after bootstrap; they must not replay private batches for each
search node.

The legacy history display now applies the same retained-scope and face-down
disclosure checks as other recipient presentation. The authoritative compact
history keeps its unredacted facts. The regression checks public anonymous
deaths, player-private and fully private snapshots, and checkpoint restore.

## Remaining implementation and verification

- Connect the native compact checkpoint factory to production transport epoch
  allocation and receiver replacement, adopt its match-affine resident-WASM
  connection owner and complete enclosing-flow disclosure. The native owner
  captures bounded committed tails and publishes the containing view with
  history. Real pending evidence still needs the owner of the state exposed
  at that boundary.
- Make delivery atomic with the view update. Test duplicate and conflicting
  delivery, gaps, reconnect and a first snapshot midturn. A new turn may repair
  turn-scoped coverage without repairing a game-scoped gap.
  Include choice-stage changes that commit no events and an aborted pending
  command. Pending-prefix evidence must not contaminate the committed fold or
  be counted twice when the command commits. Bind admission to the issued public
  delivery, not private event counts or boundary-work counters.
  Capture only the facts exposed by that view. The engine can retain private
  `BoundaryWork.events` against `working_state` while the UI and graph still
  read committed `engine.state`; that work cannot supply a pending overlay for
  the older state. A choice with no new visible facts needs no invented delta.
- Use the native reconciliation and checkpoint-plus-tail path at the decoded
  view boundary. Bind the supplied summary to the same permitted history
  identities without copying its facts into reconstruction.
- Add activation and delayed-effect families through their production owners.
  Audit external protocol input capabilities before claiming exact inbound play.
- Run decoded-PlayerView rollouts for both recipients with explicit summaries
  removed; compare recipient-bound multisets at committed and pending
  boundaries. Use a reconstructed result for a history-only continuation.
- Measure bootstrap cost, child delta cost, summary size and node throughput.
  Keep copy-on-write child summaries and avoid transcript walks per search node.

### Trusted committed-batch capture, 26 September 2026

Use `RecipientHistoryBindings::capture_committed_batch` with the exact pre-batch
engine, retained recipient projection and next committed native batch. The
adapter replays that batch through the canonical reducer and captures primitive
evidence before each history marker, after its release consequences. It checks
the final revision, event-chain hash and state hash before installing bindings
and projection together. Native marker payloads participate in replay validation;
their fact vectors do not supply the captured evidence.

The adapter enforces 1,024 native events and the existing aggregate record/input
bound per capture. Its scratch engine clones current state and shares pinned
content, with no journal, idempotency table or pending work. It constructs no UI
view per event. Hosts must retain a pre-batch replay state and advance it with
accepted batches; callers must not replay the match journal per delivery or node.
This host/bootstrap adapter has no node-throughput claim.

Identity rotation, unavailable disclosure, bad native cursors or hashes reject
the complete capture. In particular, a shuffle cannot install old stream anchors.
Native flow IDs belong to each game, so the adapter also rejects a change of
active game before capturing child-game primitives. Enclosing/subgame capture
needs game-scoped disclosure and baselines before a connection can admit it.
The connection still needs a permitted baseline for its new epoch. This API
accepts trusted native input; it does not authenticate an external transcript or
install an issued PlayerView. Production pending-view ownership remains open.

The existing both-recipient combat/death/draw/turn, artifact-damage/departure and
ability-tap traces now compare whole-batch records and source bindings with
their individual event-time captures before checking folded facts and graph
rebinding. Focused rejection tests cover late hash/cursor failures, event bounds
and shuffle rotation. The real two-, three- and four-player subgame-start cases
check refusal without changes to bindings or projection. A work-yield regression
checks that private working-state deaths do not appear in either issued UI view.
Full decoded bot rollout/export parity remains required.

Validation on Ralph: 2,100 library tests pass (123 game-core, 1,577 engine and
400 wire), along with strict workspace/all-target lint, structure and format
checks. This step changes no deployed protocol, graph schema, WASM ABI or SDK
publication. The slow compatibility corpus remains deferred until consolidation
finishes.

### Native connection publication, 26 September 2026

The trusted host can start `PlayerViewSession::new_with_history` with an
established recipient projection, source bindings and permitted checkpoint.
Construction checks scope and structure; publication reconciles the checkpoint
with the containing graph. Callers must establish checkpoint truth before
construction. A current board does not establish an empty complete baseline.
Reconstruction tests continue to start from empty observed baselines and fold
primitive input; checkpoint installation does not prove reconstruction parity.

`RecipientHistoryPublisher` retains compact replay state without journal,
idempotency or private pending work. It uses a binary lookup to skip old native
batches and captures the next tail through the canonical reducer, validating
each batch's hashes once. A publication permits at most 64 native batches and
1,024 aggregate records/inputs. Capture, fold and projection stage together.
The connection owner installs them after admission and presented encoding
succeed. Failure preserves the previous source, committed fold and successful
delivery while revoking the current action/history proof.

Empty native captures advance private replay state without advancing the
recipient history cursor. A choice-only frame binds the same history head to
its new actual delivery and decision scope. The publisher ignores private
boundary-work events while the view still exposes committed state. Source
registries now pin the active native game; a parent registry cannot reuse a
child's game-local flow IDs. Gaps, rollback, shuffle rotation and active-game
changes require a fresh source and permitted baseline. The connection cannot
switch from history mode to plain roots after a failure.

Tests send captured history through presented wire, real client frames and
both recipient workers, then bind and commit the payer's whole payment through
the same issued projection. Other cases check late encoding failure and retry,
choice redelivery/cancel and rejection of a false empty midgame checkpoint.
Native publisher tests cover empty commits, bounded tails, gaps/rollback,
bad hashes and shuffle refusal; the existing both-seat primitive traces compare
its receipts, bindings and folded facts with event-time reconstruction.

The trusted native host now has `from_native_checkpoint` constructors for both
the publisher and connection owner. They seed from authoritative compact facts,
share the graph's disclosure policy and allocate chronological stream anchors.
Unavailable optional identities stay absent; missing required identities reject
construction without installing projection changes. The constructor checks the
1,024-fact bound before binding facts. It starts a zero-head recipient namespace
with explicit complete compact coverage and an unknown game-start baseline.
The containing view still reconciles the checkpoint before publication.

Tests restore a midgame compact engine checkpoint with no old journal, bootstrap
both recipients through presented wire and continue a new native tail. The old
receiver rejects the replacement epoch. Existing both-seat primitive traces
also check fresh native checkpoint/graph reconciliation after each commit;
their reconstruction assertions continue to fold independent primitive input.
Disclosure and bound tests reject private or other-player-only required
snapshots and oversized fact sets without changing handles. Shuffle checks
require a fresh source and keep it journal-free. These checkpoint tests do not
establish history reconstruction.

Production epoch allocation and receiver replacement remain, along with
the authenticated route, match-affine WASM lifecycle and browser preparation-cache
delivery. Complete decoded rollout/export and performance gates also remain. Hosted/local view
mode and SDK publication remain disabled. Deployed protocol/graph/ABI numbers
stay unchanged; the slow compatibility corpus remains deferred.

Validation after compact-checkpoint construction: Ralph passes strict
workspace/all-target Clippy and 2,111 library tests (129 game-core, 1,582 engine
and 400 wire). Structure, format and diff checks pass. This native connection
step adds no WASM export or browser source change; it does not claim a new
browser or WASM validation run.

### Resident-WASM connection ownership, 26 September 2026

`PlayerViewHost` retains a bounded table of trusted native sessions outside the
resident kernel. Its optional ABI-10 extension, version 1, opens from compact
state, observes at the actual delivery, binds an explicit action through the
issued scope and closes a session. Normal resident advances preserve owners.
Explicit restore/create, cache-miss replacement and a failed operation that
discards the resident invalidate them. Tickets and allocated epochs do not
repeat within that host, including after invalidation. Authentication and
fresh epochs across process restarts remain the transport's responsibility.

Publication checks the 16 MiB encoded-output bound before installing the source,
fold or handles. A failure revokes this owner's admission and preserves its
last committed source/delivery for retry. The native regression forces output
rejection after primitive capture, checks rollback, then retries that delivery
and admits the tail. Other ownership tests cover two recipients, capacity and
exact-response binding without changing the ordinary journal/dispatch owner.

`GameCoreHost` detects the optional export group, requires explicit tickets and
deliveries, and refuses stale owners without reopening or plain-root fallback.
Its `fork()` method prepares independent mutable instances that share compiled
code and pinned content. The shared cohort registry's existing cross-match
instance cannot own live sessions. Production delivery must adopt match-affine
ownership and measure memory before cutover.
The preparation cache now passes the accepted scope's exact receipt as `bigint`.
The shared browser connection lifecycle replaces a used worker at reconnect;
view metadata cannot trigger that replacement. The authenticated route still
must deliver the native history-bearing export in its allocated frame.

The Linux parity fixture exports both recipients before and after a native land
commit. The runtime check compares presented roots, resolved dispatch/response
and recipient features with those native artifacts, including retained-history
consumers, malformed publication, resident advance, replacement, u64 delivery
and independent match memory. This fixture uses public decklists. Private-default
coverage, enclosing-flow disclosure and the full decoded-rollout matrix remain.
The extension adds no player fact or response form; the Manabrew adapter can
retain the same issued-delivery scope behind its prompt identifier. Deployed
protocol, graph and ABI numbers remain unchanged. Live view mode and SDK
publication remain disabled, and the compatibility corpus remains deferred.

Generate native vectors with the `player_view_host_fixture` example and run
`node scripts/check-player-view-host-wasm.mjs MAIN_WASM FIXTURE_DIRECTORY RECIPIENT_WASM`
on pinned Node 26. Build both modules on Linux in an owned CoW worktree; retain
the unstripped main module as build evidence. The recipient module uses the
existing dedicated feature and memory limit. This probe does not deploy or
publish either module.

Validation passes: 2,116 Linux library tests (134 game-core, 1,582 engine and
400 wire), strict workspace/all-target and main WASM-target Clippy, structure,
format and diff checks. Web typecheck and 232 unit tests pass, with 44 optional
artifact cases skipped. The fresh recipient module passes three additional
client consumer tests and the history transaction probe. Two isolated browser
contexts complete the retained fallback game with six actions in 0.368 seconds;
that probe does not exercise live PlayerView delivery.

Fresh Linux main and recipient modules pass the ownership probe and main ABI
checks. The fixture now keeps both opening hands, reaches the first main phase
and asserts that the land command commits a nonempty batch; comparing rejected
replies would not test stale fences or the committed tail. The dedicated build
retains its two pre-existing feature-specific dead-code warnings. The strict
native/all-target and main WASM-target lanes pass without suppressions. Stripping
the main module's name section leaves a 16,596,627-byte artifact and retains the
21,020,599-byte unstripped module as evidence. These checks leave the complete
graph, private-default, rollout/export and production-delivery gates open.

### Browser preparation owner, 26 September 2026

`ClientSession` checks the accepted effect's delivery against the render model's
receipt before issuing interaction admission. `PreparedInteractionCache` passes
that exact u64 to the history load port. It preserves the committed worker fold
across receipt invalidation and newer views; scope or epoch changes inside a
payload cannot reset the owner. Plain-root fixture loads without a receipt
remain explicit probes, not a fallback for refused history.

The trusted connection lifecycle replaces a used preparation owner before a
new socket receives frames. It closes the prior socket after detaching its
callbacks and terminates the prior worker. The first connection can reuse its
unused worker. Replacement cancels pending calls and startup; generation checks
discard old replies/faults and prevent queued requests from reaching the new
worker. Cache work waits for successful replacement and refuses reuse on
replacement failure or an unavailable lifecycle port. Ordinary command receipt
expiry revokes proposals without discarding history.

The artifact-backed cache test uses native roots before and after a real land
commit. It compares recipient features, checks old-bootstrap refusal after
invalidation, and admits that bootstrap after explicit owner replacement.
Its display-header fixture supplies cache scope only. It does not seed history
facts or certify UI rendering, private-default search, complete rollout parity
or authenticated production delivery. No Rust, protocol, ABI or pinned SDK
changes belong to this step; it adds no Manabrew fact or prompt/response form.
Live view mode remains disabled.

Validation passes on the final browser source: web typecheck and 244 unit and
artifact-backed tests, with 41 optional full-game/fixture cases skipped. The
focused native-root cache test compares both committed boundaries with the
existing Linux recipient module. Worker tests cover startup/request races and
old replies/faults; cache tests cover failed or unavailable replacement, exact
receipts, queued-root expiry and mismatch revocation. Two Chrome contexts
complete the retained fallback game with six actions in 0.876 seconds. Structure,
format and diff checks pass. No new Rust build or native library test run belongs
to this browser-only step; the prior Linux ownership/ABI evidence remains separate.

### Enclosing-frame publication, 26 September 2026

The native owner now validates the enclosing server frame before committing the
captured source, admitted fold, handles or delivery. `PlayerViewHost::publish_frame`
returns the existing private `BrowserDelivery` wrapper containing one
`PlayerViewPayload`. Its revision, projected event and epoch come from that
same retained view. It adds no second projection or legacy decision export.
The earlier 16 MiB native root check did not establish this transport bound.
Before cutover, measure the largest admitted inventories, boards and history
tails against the 1 MiB envelope budget. Oversized supported positions need a
bounded transport design; refusal cannot count as complete live coverage.

The publication callback runs before the history guard commits. It encodes and
validates the public envelope, checks its 1 MiB limit and the private output
bound, and requires a representable next sequence. Failure revokes admission
and preserves the successful source/delivery for retry. A valid root at the
frame's exact byte budget can overflow once enclosed; the native regression
checks this case after a real land commit and retries the same delivery with
the captured tail intact. Invalid routes and sequence exhaustion also refuse
installation. Private-composition twins retain identical frames and routing
metadata.

The optional `vizier_game_publish_player_view_frame(ticket, delivery)` export
takes the authenticated 16-byte connection ID as input. `GameCoreHost` detects
this additional port without changing the version-1 owner group or deployed
ABI/schema numbers. Older modules cannot substitute raw observation or legacy
frames for this call. The native fixture records complete delivery wrappers
for both seats; the WASM probe compares them byte for byte and passes their
exact roots to independent recipient consumers.

Encoding succeeds before the owner installs its publication. Durable enqueue,
socket receipt and acknowledgement remain separate transport work. Production
must retain a match-affine instance, authenticate its ticket-to-route binding,
persist ordered output and cursors, and close/reconnect the owner after failed
enqueue. Existing cohort deliveries use Number-based cursors; the new port keeps
u64 values in native bytes and `bigint` arguments. The production cursor boundary
must preserve values or reject unrepresentable ones before allocation. Live
view mode and SDK publication remain disabled. This step adds no fact family or
Manabrew prompt/response form; full decoded-rollout and private-default gates
remain open, with the compatibility corpus deferred.

Linux validation passes 2,120 library tests (138 game-core, 1,582 engine and
400 wire). The final four framing tests pass after strengthening the commit
and tail assertions; the opponent receives no departure of an unissued hand
handle. Strict workspace/all-target and main WASM-target Clippy pass, along
with structure, format and diff checks. Fresh Linux main and recipient modules
pass native frame/root/action/feature parity, u64 publication and the history
transaction probe. The dedicated recipient build retains its two existing
feature-specific dead-code warnings. Web typecheck and 244 unit/consumer tests
pass with those artifacts; 41 optional cases remain skipped. Two Chrome contexts
finish the retained fallback game with six actions in 0.349 seconds, which
checks legacy compatibility rather than live PlayerView delivery.

The stripped main module is 16,600,252 bytes, SHA-256
`02475738bafc688e7e4080a02d9b3700456151794f731d0590ba60fadf30f171`.
Retain the 21,028,551-byte unstripped module as symbolized build evidence.
These diagnostic artifacts do not authorize deployment or SDK publication.

### Public-input binding, 26 September 2026

The native connection owner retains the issued PlayerView by move after checked
publication. `prepare_browser_input` reads its public action offers and choices
through the retained handle table. It builds no fresh MagicView or recipient
graph. This adds one retained view per connection, not a UI/history clone per
rollout node; production still needs the match-affine memory measurement.

The trusted transport supplies the connection, actor and current epoch. Fresh
input must echo the issued delivery, match, revision and projected event. Choice
admission also checks authority, subject, prompt kind/ID/revision and parent.
Component answers use recipient ordinals, and whole-payment answers name the
issued resource offers. The port refuses server-planned AutoPay. It returns
private resolved bytes and metadata for ordinary journal/dispatch; the transport
must resolve durable identical-input retries before this fresh-input call.

The optional `vizier_game_prepare_player_view_input(ticket, actor, epoch)` takes
a trusted 16-byte connection prefix followed by a bounded public client frame.
`GameCoreHost` detects the port apart from the existing version-1 owner group.
Refused input clears ABI result metadata but leaves the issued owner available
for a valid response. This step preserves the deployed ABI/schema and leaves
hosted/local cutover and SDK publication disabled.

The public payload includes its delivery receipt, not its view epoch. Production
must preserve an issued-sequence high-water mark across reconnect and retain
ordered output. The existing cohort resume path can reuse sequences after an
unacknowledged frame; passing a fresh trusted epoch cannot repair that alias.
Test unique allocation, acknowledgement gaps, exact retries and fresh receiver
replacement with the real transport before enabling PlayerView delivery.

Native tests drive the actual client through land play, retained-hand cast,
standalone mana, whole Pay and Fireball variables/targets/cancel. They cover
wrong routes/actors/subjects, unoffered commands, wrong prompt or parent,
same-byte redelivery, uncommitted private-fence changes, bounds and exact u64
receipts. A scoped metadata test covers split subject/authority; it does not
certify a full split-authority game or every component position. The fixture
records a real client input and the native resolved dispatch, committed reply
and checkpoint for Linux WASM parity.

Linux passes 2,126 library tests (144 game-core, 1,582 engine and 400 wire),
strict workspace/all-target and main WASM-target Clippy, structure and formatting.
Fresh main and recipient modules pass public-input/dispatch/reply/checkpoint
parity, both-recipient root/action/features and transactional history probes.
The recipient-only build retains two pre-existing dead-code warnings. Web
typecheck and 244 unit/consumer tests pass with these artifacts, with 41 optional
cases skipped. Two Chrome contexts finish the retained fallback game with six
actions in 0.382 seconds; this covers legacy compatibility, not live view mode.
The slow cardpack compatibility corpus remains deferred.

Retain the diagnostic modules and vectors under
`/tmp/vizier-player-view-public-input-20260926.aZapxv` on the build client.
The stripped main module is 16,633,796 bytes (4,687,479 gzip), SHA-256
`9cc8a9413d36e4a6421e188e61e9870ee910d24fa1888505cfbca3b1f34e9468`.
Keep the 21,071,097-byte unstripped module for symbolized traces. The recipient
module is 14,579,978 bytes, SHA-256
`367c54f5439836cff3a6e34a35703ac86c2f5114b166a895736054d0e7e9af52`.
These checks do not certify dense-position memory, full decoded-rollout parity
or private-default graph coverage, and do not authorize release publication.

### Durable output and snapshot resume, 26 September 2026

The cohort Worker now offers `durableDeliveries` as a migration/test profile.
It writes encoded browser output in the same SQL transaction as the journal,
checkpoint, timeline and connection cursors. Socket sends follow commit. A send
failure closes that socket for reconnect and preserves committed output.
Production does not select this profile: its host still uses the legacy shared
instance and browser codec. Hosted/local PlayerView delivery remains gated.

`BrowserOutbox` retains at most 64 frames/4 MiB per connection and 256 frames/
16 MiB per match, with a 1 MiB frame bound. Ack pruning and oldest-byte eviction
leave the issued high-water intact. The route reader borrows payload bytes,
validates exact match/connection/sequence fields, and refuses unsafe Number
cursors. Native publication remains the complete-envelope validator. SQL
storage refuses unrepresentable u64 values; the native/client boundaries keep
their full u64 range.

Snapshot resume allocates a new Welcome, resume result and view above the stored
issued high-water, independent of the last Ack. After token authentication, the
migration profile permits a forward client-sequence gap from lost Ack/input
frames. Ordinary inputs still require their usual contiguous cursor. The host
returns the same committed bytes for an exact previous-token resume retry and
refuses a changed retry. Snapshot replacement does not claim continuity for
discarded recipient history; reconnect still requires a new receiver owner and
covered root or an unknown baseline.

The client accepts a forward Welcome gap only in pinned, reconnecting PlayerView
mode. It checks content, protocol, actor, capabilities and limits before advancing
the cursor. Other payload gaps, fresh connections and legacy sessions retain the
existing recovery behavior. View mode accepts snapshot resume or rejection.
A terminal match must resume with its terminal PlayerView in the snapshot path,
rather than a separate legacy terminal payload. The client expires old view
admission and waits for the new root. It retries pending input with its original
receipt, allowing the host to check durable idempotency before fresh admission.

`scripts/check-browser-outbox.sh` exercises the Worker methods with SQLite,
mocked native routing frames and socket sends. Its checks cover immutable bytes,
route/order/size refusal, offset IDs, Ack prune, restart and both retention bounds.
Authenticated resume checks cover a lost Ack, skipped client frames, rotated-token
retry, concurrent cursor advance and send failure. A fault on the second fanout
cursor rolls back both viewers'
output and the journal/checkpoint/timeline, for ordinary dispatch and terminal
resumable work. Ack pruning also rolls back with a failed incoming cursor update.
These method tests do not certify native protocol admission or Cloudflare
networking/hibernation.

Four client regressions cover pinned-session refusal, ordinary-gap refusal,
pending-receipt preservation and reload with exact u64 cursors. The native fixture
uses a game-core-exported payment root and advances past `2^62` for Linux WASM
decoder parity, including changed Welcome and abandoned-frame refusal.

The next slice, below, adds match-affine ownership and authenticated Worker
method routing. Run the Cloudflare transport before enabling a whole cohort.
Full graph/private-default/history parity and bot throughput gates remain open.
This change adds no fact or Manabrew prompt/response form; delivery receipts and
resume control stay adapter-local. Keep the slow cardpack compatibility corpus
for the consolidated gate.

Validation passes on the final source: 54 Linux client library tests, strict
workspace/all-target Clippy, strict client all-feature Clippy and the structure
check. The retained client transcript matches the native generator. Worker
typecheck, service import boundaries, SQL method/outbox checks and source format
checks pass. Web typecheck and 244 unit/consumer tests pass, with 41 optional
artifact cases skipped. Two browser contexts complete the retained fallback
game with six actions in 0.792 seconds; this covers legacy compatibility.
Eight WASM-package helper tests pass.

The fresh Linux client module passes the retained ABI trace and the 20-step
native view/text/reload/resume trace with the earlier verified recipient module.
Its source-provenance check passes. Retain the diagnostics under
`/tmp/vizier-player-view-snapshot-resume-20260926.QYHtPd`: the client module is
1,646,973 bytes, SHA-256
`317729bc5a178730ff627286c5049bcb611b7026343a524bf9992d446ec2f847`.
No main/recipient rebuild belongs to this transport/client change. Their prior
engine/public-input evidence remains separate. Checked SDK artifacts, package
publication and deployment stay unchanged.

### Authenticated Worker owners, 26 September 2026

`playerViewTransport` selects a whole-cohort migration/test profile. The Worker
forks the pinned executable per resident match, waits for initialization and
serializes its fetch, alarm and socket operations. Each authenticated connection
owns one native ticket and stable projection epoch. SQL allocates increasing
epochs outside publication transactions; failed opens/enqueues consume their
epoch. The shell caps owners at 32 and keeps tickets out of client payloads.
Production still selects the legacy profile.

Native transport ports frame Welcome, optional snapshot-resume control and one
history-bearing PlayerView from one publication. Ordinary input binds through
that owner, then uses the existing rules dispatcher and durable journal. Result
publication sends command receipts followed by one view, with complete native
frame/bounds validation before owner commit. Stale, unoffered input receives a
rejection and fresh view without rules dispatch. The Worker authenticates exact
durable public-body retries before a separate native route/meta check; it does
not rebind their old handles or receipt to the new view.

An immutable SQL origin binding lets the original command connection receive
completion after another connection answers its payment. Unrelated connections
receive only a view. The client refuses foreign terminal receipts. This fixture
covers two connections with the same actor; split-authority completion routing
still needs a full-game proof.

Publication/storage failure closes owners with a resumable service-restart
code. Socket send failure preserves committed bytes and the credential, then
closes that owner. Late callbacks and fanout skip replaced sockets. A lost
resume Welcome can retry its previous token with the same resume body and a
forward client sequence, provided no later client input has advanced the route.
The replacement allocates above the durable high-water with a fresh epoch.
An initial Hello retry after native-owner loss requires a fresh connection
identity; verify that lifecycle in the browser before cutover.
The [local socket gate](#local-socket-and-browser-preparation-26-september-2026)
now checks that replacement through the shared browser session.

Work admission reserves its client cursor with the persisted work. Terminal
work commits after the submitter, or all viewers, disconnect. Its journal stores
the canonical public-body key, so reconnect retries select the original resolved
request. Disconnected deferred inputs have no rules admission; the shell drops
their queued copy and the client retries or expires the original receipt.

The recovery audit exposed an ownership hazard: `replayTail` replaces the live
resident even inside checkpoint compaction. The new profile retains the exported
closed checkpoint instead, bounded to one closed anchor plus the latest pending
checkpoint. Bug-report replay uses an isolated fork. Undo, test initialization
close live owners before replacing that resident. At this increment, trusted
service dispatch also required snapshot resume. The
[service fanout increment](#trusted-service-fanout-26-september-2026) below removes
that reconnect for ordinary service commands and their completed work.

`DispatchResponse` adds optional private tag 12, `rejection_code`, so framing
preserves command-ID collision recovery and other rules rejections. Absence
retains the old generic rejection. The decoder bounds the code and requires a
rejected outcome. Main ABI 10/schema 7, recipient ABI 7, MTG 42, graph 90,
protocol 1.1 and SDK 1.7.7 remain. No new PlayerView fact or Manabrew choice form
belongs to this change.

Five native tests use real client-generated Hello/actions/payment/resume input
and preserve bounded rules-rejection codes.
Linux passes 149 game-core tests, strict workspace/all-target and main WASM-target
Clippy, structure and formatting. The fresh main module passes ABI, retained
both-recipient frame/input/action/feature and independent-host-memory probes.
Web typecheck and 244 tests pass, with 41 optional cases skipped. Two Chrome
contexts complete the fallback game with six actions in 0.380 seconds. Worker
typecheck, service boundaries, optional-port detection and legacy SQL/outbox
checks pass.

`scripts/check-player-view-worker.sh MAIN_WASM TRANSPORT_FIXTURES CLIENT_PACKAGE
RECIPIENT_WASM` bundles the real Worker with SQLite and mocked sockets. Generate
its fixture with `cargo run -p vizier-game-core --example
player_view_transport_fixture -- OUTPUT_DIRECTORY`. Both profiles use the fresh
main WASM and real client/recipient WASM: one checks land/cast/Lotus payment,
payment origin, bug-report isolation, lost output, lost rotated credential,
restart and SQL rollback; the other resolves lethal damage across a work yield,
cold restart and complete disconnection, then retries terminal/deferred input.
Neither probe proves Cloudflare networking, hibernation or full-game coverage.

The 27-view payment/reconnect trace peaks at 2,063 view bytes. On this Mac its
recipient-load median is 0.370 ms, p95 3.306 ms and cold maximum 27.436 ms. The
template uses 1,572,864 linear-memory bytes and the resident match 4,784,128, with
a 221,274-byte fixture pack. The eight-view offline-work trace peaks at 1,804
view bytes and 4,980,736 resident linear-memory bytes. These measurements exclude
compiled code and JavaScript copies and do not establish dense-state/isolate or
production-pack budgets.

Retain the module and fixtures under
`/tmp/vizier-player-view-transport-20260926.lUnkxO`. The stripped main is
16,669,650 bytes (4,698,810 gzip), SHA-256
`1af126d9bc334b587f84c03ae9cb7c873b606f09ef70d663c24d2d28b939cca6`.
The 21,129,343-byte unstripped evidence is SHA-256
`93ede841cf6b4d7e8b10ad181298fae77088a7a3356bc0fe3642839beeab6aeb`.
Client and recipient code did not change; these checks reuse their verified
snapshot-resume/public-input artifacts. SDK publication and deployment remain
disabled. Next: authenticated Cloudflare/browser delivery, complete private
coverage, local delivery, split-authority fanout and the full
history/Manabrew/performance gates.

### Local socket and browser preparation, 26 September 2026

The local `player-view-parity` Worker runs the migration profile through
workerd's SQLite Durable Object and WebSocket APIs. Node and headless Chrome
run the same socket scenario with the shared `ClientSession`, native client
decoder and recipient WASM. Chrome uses `RecipientPreparationWorker`, including
worker replacement across reconnect. Neither route selects a legacy snapshot
or decision frame.

The socket check exposed two shared-session bugs. Before the first Welcome,
the started kernel has no resume credential. Repeating `start()` cannot recover
it, so the session now drops its persisted identity/checkpoint, releases the
planner and calls `onLost`. The embed must create a new kernel and connection
identity; an authentication refusal may require a new admission capability.
Socket errors wait for close instead of discarding a valid resume credential.
Synchronous resume refusal also releases the saved session.

The whole-payment guard now permits the pending cast/activation named by the
current decision parent. That parent remains pending throughout its choice
sequence, including on another connection answering the same player's prompt.
The guard refuses extra outstanding commands, duplicate submission on the same
scope and a receipt-bearing scope without its accepted root. A fresh scope
expires the submission guard. This changes no command/payment wire form.

The installed local runtime left some peer-closed sockets in `CLOSING`, which
delayed resume until its close timeout. The Worker now reciprocates Close in
that state and maps reserved abnormal codes to a valid wire code. It leaves
already-closed sockets alone. Cloudflare documents automatic reciprocal Close
for newer compatibility dates and explicit replies for older runtimes in its
[Durable Object base API](https://developers.cloudflare.com/durable-objects/api/base/#websocketclose).
The check uses Wrangler 4.127.0; it does not certify a deployed runtime.

Run `bash scripts/check-player-view-socket.sh MAIN_WASM TRANSPORT_FIXTURES
CLIENT_PACKAGE RECIPIENT_WASM`. The script uses prebuilt artifacts, starts one
local Worker per scenario with fresh SQL persistence and stops its own processes.
Choose `VIZIER_PLAYER_VIEW_SOCKET_MODE=node|browser` for one scenario, or leave
the default `all`. `VIZIER_PLAYER_VIEW_SOCKET_PORT` selects the local port.
The local test entry serves the browser fixture and pins the same WASM as the
method check. The production cohort does not import it.

Both scenarios pass land/cast/Lotus whole Pay across two same-player connections,
prepared comparison keys, standalone mana and manual-pick previews with the
sacrificed Lotus's new graveyard handle/face, original-command completion,
lost first Welcome with a fresh identity, exact committed-command retry,
lost rotated Welcome with the previous credential, and persisted kernel reload.
They reject an unauthenticated Hello before any view and a cross-connection
input. Each accepts 20 views with a maximum enclosing frame of 2,122 bytes.
The primary client opens six sockets and replaces its identity once. These are
fixture sizes, not a throughput or production-memory budget.

Web typecheck and 250 tests pass, with 41 optional artifact cases skipped. The
retained fallback game passes in two Chrome contexts with six actions in 0.738
seconds; that check remains legacy compatibility evidence. Strict Worker
typechecking, import boundaries, optional-port detection, legacy SQL/outbox
checks and both real-WASM Worker method scenarios pass. Native source and wire
schemas did not change; this gate reuses the Linux main/client/recipient
artifacts recorded above. SDK publication, deployment and the slow card corpus
remain deferred.

Retain socket logs/results under
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-player-view-socket.OK7CJz`
and the Chrome evidence profile
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-player-view-socket-chrome-yrvqCm`.
The shared adapter and real planner now work over the local Cloudflare socket
path. Remaining gates include deployed networking/hibernation, complete private
graph coverage, local-match delivery, split-authority fanout, full games,
primitive-history reconstruction, Manabrew and performance. The probe supplies
explicit public decklists in its pinned fixture and does not prove private-default
search coverage or the production frontend's rendered UI.

### Trusted service fanout, 26 September 2026

The migration-profile Worker now publishes trusted service commands through the
same connection owners as browser commands. Active viewers retain their epoch
and receive one history-bearing PlayerView. A service completion sends receipts
to the browser connection recorded as the original command's owner. Other
connections receive a view without foreign receipts; service-created commands
have no browser origin.

The Worker commits exact output bytes and outgoing cursors with the command
journal, checkpoint and timeline in one SQL transaction, then sends the frames.
Service input and completed work preserve browser input cursors. Exact retries
return the durable result without publishing another view. Socket send failure
preserves committed output and closes the affected owner. Publication, SQL or
native continuation failure closes active owners with code 1012, so resume
rebuilds them from durable state above the issued high-water.

Service work can yield without a browser submitter. The Worker publishes no
playable intermediate root and delivers terminal results to the active owners
after committing the completed work. It can also complete without viewers and
provide the terminal state on their next resume.

`scripts/check-player-view-worker.sh` now runs seven real-WASM/SQLite profiles:
the original browser/payment and offline-work cases, service-created and
browser-origin payment completion, and service work with active viewers, SQL
publication failure or injected native continuation failure. The payment cases
also check rejected input, exact retry, one socket's send failure, SQL rollback,
and interruption after commit before send. Cold restart recovers failed work.
The method probe uses mocked sockets; native failure injection throws after a
real native continuation has advanced, leaving the durable work unchanged.

Node and Chrome pass the extended local socket scenario with a trusted service
Pass and exact retry. The three clients retain their epochs and complete their
recipient preparation batches. Each scenario accepts 23 views; the largest
enclosing frame is 2,122 bytes. The local test entry consumes the private service
result inside the Worker and returns HTTP 204, so the browser and its planner
receive only their projected socket frames. Production does not import this
test entry or expose its dispatch route.

The final method traces use a 221,274-byte fixture pack. Service-created and
browser-origin payment traces accept 27 and 30 views, with maxima of 1,917 and
2,063 view bytes. Resident linear memory reaches 4,980,736 and 5,046,272 bytes;
the template remains at 1,572,864 bytes. These measurements exclude JavaScript
copies and compiled code and do not establish a production memory budget.

Web typecheck and 250 tests pass, with 41 optional cases skipped. The retained
fallback game passes in two Chrome contexts with six actions in 0.297 seconds.
Strict Worker typecheck, legacy outbox/SQL checks, service boundaries, cohort
routing and schema 5/6/7 service-wire checks pass. Rust, wire schemas and SDK
artifacts did not change. The probe reuses the Linux main/client/recipient
artifacts recorded above; package publication, deployment and the slow card
compatibility corpus remain deferred.

Retain socket logs/results under
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-player-view-socket.949iin`
and Chrome evidence under
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-player-view-socket-chrome-tu5ySv`.
Ordinary service delivery now has method and local socket coverage. Production
admission/networking/hibernation, split-authority full games, local-match
delivery, complete private graph coverage and history/Manabrew/performance
remain gates. This change supplies delivery for trusted Pass commands; it does
not migrate the server's legacy autopass policy or prove that policy correct.

### Local IndexedDB transport, 26 September 2026

The browser-local worker has a whole-match migration profile selected at creation
with `playerViewTransport: true`. It records that selection in the match; resume
retains it even when the caller omits the option. `BrowserLocalMatch` reports
`playerViewTransport`, so the embed can select the PlayerView client decoder.
Selecting the profile for an existing legacy match requires creating a new
match. The default still uses the retained legacy transport.

Hosted and local shells now share `PlayerViewOwners`. The local shell uses one
match-affine Game WASM, retains native tickets behind trusted worker peers and
publishes one history-bearing PlayerView through each owner. Ordinary input
binds against that owner's issued view, then enters the existing rules journal.
It does not call legacy connect/dispatch, plain PlayerView export or standalone
recipient checkpoint export. The profile refuses the old host-owned payment
preview/application APIs; the client planner and whole Pay intent supply those
interactions from the accepted root.

IndexedDB version 2 adds public-input and idempotency indices to the existing
command journal. Existing version-one records retain their legacy behavior in
the new runtime; an old version-one runtime cannot open the upgraded database.
The local writer generation fences a replaced tab. The worker reserves a global
epoch before native open and commits output bytes/cursors with the checkpoint,
journal and pending-work reservation. A failed publication consumes its epoch.
Ack pruning and frame eviction preserve the issued high-water; snapshot resume
starts there rather than at the client's last Ack. The shell retains at most
256 durable routes, 64 frames per route and 4 MiB of output, with a 32-owner
native shell bound. These are storage bounds, not production performance proof.

Resume authenticates the trusted local seat and connection credential. A lost
rotated Welcome can reuse the previous credential with the same cursor body
and a forward client sequence until later input advances that route. Lost
initial Hello requires a new identity. Exact public-body retries select the
recorded private request and pass native route/meta validation; they preserve
the rules command count even when the original pending command precedes the
current journal head. Payment completion sends receipts to the original command
connection and a view to unrelated peers.

Both SQL and IndexedDB retry lookup now follow the active branch and ancestor
fork boundaries. They exclude abandoned suffixes; an old receipt cannot select
that suffix's private command. The checks cover retained parent prefixes and new
child commands without walking the complete command history. Native/client undo
and branch-reconnect behavior still needs its complete game trace.
The hosted journal adds an index on the public input body for this lookup.

Work admission reserves the incoming cursor with the persisted continuation.
Completed work can commit without its submitter or viewers and provide the
terminal state on resume. Native/publication/journal failure closes the owners
with code 1012. A socket send failure keeps committed output and closes that
peer with code 1011. An input whose transaction failed receives a stale-view
rejection on retry; it never entered the durable journal.

Seven real-WASM local tests cover stable epochs and whole Pay, older-parent
completion retries, lost output/high-water resume, lost rotated Welcome,
IndexedDB commit failure, one peer's send failure, foreign input, offline work
after cold restart and the actual `browser-local-game.ts` message path. The
recipient worker retains its history fold through deliveries in one epoch;
loading a delta into a fresh worker refuses with status 12. Fresh resume uses a
new receiver and its permitted checkpoint. The database suite also checks
version-one upgrade, transport pinning, cursor regression, branch lookup and
writer fencing.

Run the local evidence with the previously recorded Linux artifacts:

```sh
VIZIER_PLAYER_VIEW_MAIN_WASM=/path/to/main.wasm \
VIZIER_PLAYER_VIEW_TRANSPORT_FIXTURES=/path/to/transport-fixtures \
VIZIER_PLAYER_VIEW_CLIENT_PACKAGE=/path/to/client-package \
VIZIER_RECIPIENT_WASM=/path/to/recipient.wasm \
npm test --prefix web -- --run tests/browser-local-player-view.test.ts tests/browser-local-db.test.ts
```

The fixture supplies explicit public decklists and starts from an authored game
position. It does not prove fresh-game/mulligan admission or private-default
coverage. Creation offers separate `publicDecklists: true` disclosure; absence
remains private, and scenario fingerprints pin both disclosure and transport.
Local bot creation/replacement refuse this profile until their PlayerView paths
land. The current client kernel lacks a concession intent; the local host helper
now uses the private native preparation described below.
Local undo invalidates owners before replay and preserves transport cursors,
but its full reconnect/branch proof
remains. Imported games choose a new local profile and connection namespace.

The local profile remains unpublished and disabled by default. Local bot
delivery, fresh-game/pool admission and actual-browser IndexedDB/worker probes
remain before local cutover. The current record layout clones retained transport
state for durable writes; measure and replace that cost if it exceeds the final
local budgets. Complete private graph, primitive-history reconstruction,
Manabrew and production networking/performance remain full-goal gates. Rust,
wire numbers and published SDK artifacts did not change in this increment.

Web typecheck and 261 tests pass, with 41 optional cases skipped. The seven hosted
method profiles pass after the owner extraction and SQL branch filter. Node and
Chrome retain the 23-view/2,122-byte socket result; this remains hosted local
socket evidence, not an actual-browser local IndexedDB probe. The retained
fallback game completes six actions in two Chrome contexts in 0.535 seconds.
The browser runtime bundle builds, and strict Worker typecheck, host-port and
service-boundary checks pass. The runtime build creates no publication or deploy.
The latest socket evidence directories are
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-player-view-socket.RadaQY`
and
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-player-view-socket-chrome-f500uV`.

### Local trusted concession, 26 September 2026

`GameKernel::prepare_concession_dispatch` reads the current private revision
and returns a resolved concession request. It leaves rules state and recipient
owners unchanged. The optional ABI-10 export `vizier_game_prepare_concession`
requires empty input and a resident kernel. The trusted shell supplies the player,
actor and command identity; ordinary dispatch checks legality and commits the
result. `GameCoreHost` detects the port on retained modules and refuses its
absence without opening a legacy projection. Public wire/schema numbers and the
SDK package stay unchanged; the existing Manabrew concede directive remains the
external control form.

The local host uses a separate service actor namespace and commits the rules
result with each active owner's PlayerView output. Service fanout preserves
browser incoming cursors and connection epochs. A concession can commit with no
connected browser; a later resume obtains the terminal view. Failed journal
commit preserves the durable checkpoint/output and invalidates resident owners
before retry.

A concession may retire an open browser payment. The shell retrieves that
command's explicit idempotent terminal response from the engine, verifies its
unchanged checkpoint and identity, and sends the receipt to its originating
connection. Other peers receive their one PlayerView. The shell does not infer
completion from a newer revision or publish the service actor's receipt as a
browser command. Service work records carry a private marker and idempotency
key, so recovery needs no synthetic browser frame. Concession-specific yielded
work, subgame interruption and split-authority interruption remain separate
coverage gates.

The Linux core suite passes 152 tests, including three new read-only preparation,
identity and restored-revision cases. The required workspace/all-target Clippy
check passes. Eleven local real-WASM tests and nine IndexedDB tests pass;
the full web suite passes 266 tests with 41 optional cases skipped. New checks
cover pending-payment retirement, lost retirement receipts through cold resume,
offline concession, journal rollback/retry, a missing journal head and the worker
message helper. The native ABI
probe checks empty input, absent resident, identity limits, preserved issued
admission and idempotent commit. The next sections retain the full history and
production gates; this increment does not enable either transport by default.

Ralph built the current sources in the owned CoW checkout
an isolated preparation checkout, using two Cargo jobs
and four test threads. A checksum comparison found no source differences for
Cargo inputs, `crates/` and `proto/`. The retained Linux artifacts are under
`/tmp/vizier-player-view-concession-20260926.BtIkQq`: shipped `main.wasm` is
16,654,833 bytes (4,698,595 gzip), SHA-256
`658589713b478628cd063cdff1777c1031467950c7688e3c2875217e98c2a339`;
`unstripped.wasm` is 21,105,019 bytes, SHA-256
`6c8c7b23de8019967665ce90eeea64d032aa5de1cded1ac8b1235837501eb7e3`.
Client and recipient artifacts retain the hashes recorded above.

The seven hosted method profiles pass with this main module. Node and Chrome
again accept 23 views with a 2,122-byte maximum enclosing frame. Evidence is in
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-player-view-socket.d8qSpi`
and
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-player-view-socket-chrome-dH5Jh3`.
Web and strict Worker typechecks, the runtime build, host-port detection and
service boundaries pass. The retained fallback completes six actions across two
Chrome contexts in 0.457 seconds. These checks do not publish packages or deploy
services, and the slow compatibility corpus remains deferred.

## Bounded history component wire, 26 September 2026

Use `encode_recipient_history_checkpoint` and
`decode_recipient_history_checkpoint` for a trusted recipient-permitted compact
checkpoint. Use `encode_recipient_history_batch` and
`apply_recipient_history_batch` for ordered primitive deltas. The producer must
authenticate disclosure and capture event-time characteristics before calling
these ports. A restored checkpoint carries cached summaries; reconstruction
tests bootstrap from an empty game baseline and accept only primitive deltas.

Version 1 names all six compact families with fixed tags. Each checkpoint has
explicit per-family coverage, including absent baseline, missing segment and
unsupported evidence. The codec retains concealed draw slots and occurrence
order, along with exact live/snapshot roles. It shares cursor fields with the
knowledge codec and preserves the native canonical batch digest, independent
of the Protobuf encoding. Checkpoint and delta decoders reject noncanonical
Protobuf, including unknown fields and duplicate singular tags.

The wire bound is 1 MiB. Native limits remain 64 flows, 64 players and 1,024
facts or primitive records, with an additional 1,024-slot nested-record bound.
Decoders check these counts before constructing native vectors. Checkpoint
restore and batch application use `RulesHistoryFold` validation; a failed batch
leaves the cursor, coverage and summaries unchanged. Exact duplicate delivery
returns false. A gap requires a covered replacement checkpoint or an unknown
baseline.

The [Manabrew ledger](player-view-manabrew-ledger.json) now classifies each
field of the nineteen component messages. Its descriptor check catches
unclassified additions. External consumers may retain reconstructed facts
and local receipts; no new external command or history query is required.
Missing event-time evidence leaves the affected family unknown.

Containing-view admission remains open. These ports do not serialize the
native graph rebind, bind pending prefixes to a decision or issued delivery,
or commit pending evidence. The PlayerView encoder still refuses native-only
history metadata. Neither the client API nor deployed protocol numbers change.
The both-seat component traces cover primitive reconstruction and reconnect;
the full decoded-PlayerView rollout gate still needs production traces,
pending abort/commit parity and history-only continuation.

Validation: the Linux library suites pass 48 client, 22 client-protocol,
118 game-core, 1,555 engine, 390 wire and 32 protocol tests, plus the retained
client transcript. Thirteen new component regressions pass on both platforms.
The 390-test wire suite includes the expanded descriptor ledger. Checksum
comparison confirms the same eleven changed Rust/proto files and ledger on
Ralph. API 1.7.7 still matches its five publication manifest entries. This step
does not rebuild browser WASM or run browser probes; the client inputs and
runtime ABI remain unchanged. The slow card compatibility corpus stays deferred.
Strict workspace/all-target Clippy with warnings denied, workspace formatting,
structure and diff checks pass.

## Native history-head admission, 26 September 2026

The native export takes an explicit `HistoryPosition` alongside its
primitive-source registry. This head is independent of the knowledge cursor;
matching scope and epoch alone cannot admit an older or conflicting fold.
The same view's bridge retains its recipient-local sequence and permitted
payload digest, and checks both before rebinding any facts.

`RecipientHistoryRebind::from_fold` consumes `RulesHistoryFold`, checks this
head, and requires complete coverage of all six compact families. A missing
baseline or an unsupported evidence capability refuses recovery, even when
its current fact vector is empty. The lower-level trusted-summary port remains
available for already admitted evidence; it checks the head but does not
establish primitive coverage.

The native caller still owns the claim that this history head belongs to the
exported engine boundary. This check alone does not certify pending-prefix
capture or ordered wire delivery. The transport must install history and view
admission atomically under its issued delivery fence before production cutover.

The final Linux four-library suite passes: 43 client, 116 game-core, 1,555
engine and 377 wire tests, plus the retained client transcript. Three new
regressions check independent knowledge/history heads, stale or conflicting
heads, unknown baselines, unsupported capability flags and atomic rejection
of foreign history scopes. The existing both-recipient primitive traces now
recover through `from_fold` after removing explicit graph facts.

Workspace/all-target Clippy with warnings denied, formatting, structure and
diff checks pass on macOS. Checksum comparison confirms that Ralph tested the
same sixteen changed Rust files. The API 1.7.6 package still matches all five
manifest entries; its pin, protocol numbers and frontend checkout are unchanged.
The slow card compatibility corpus remains deferred.

## Native graph bridge, 26 September 2026

Call `MagicEngine::player_view_with_history` with the connection's projection,
primitive-source registry and accepted history head. It builds one PlayerView
and captures lookup-only `RecipientHistoryRebind` metadata from that same graph
traversal. The graph
export owner now lives in `semantic_reference_export.rs`.

The bridge maps already observed stream turn and snapshot anchors to this
export's local namespace. Required unobserved anchors reject the export; explicit
fact summaries cannot allocate them. Non-history graph anchors need no fabricated
stream identity. Live references retain the containing view's handles. A foreign
registry rejects before export. The builder checks the epoch again after
projection discovers hidden-region changes, so a newly discovered identity
rotation cannot install stale history bindings. Export failure leaves the
connection projection unchanged.

Use `to_stream` to reconcile an explicit graph summary against the primitive
fold. Use `from_fold` to bind a covered fold's facts after removing the graph's
explicit summary. Recovery accepts exact incarnations, without joining a
departed snapshot to a physical successor. It checks the history head,
match, recipient, rules and content scope, projection epoch and six-family
coverage before mapping facts. The source owner still needs a pending-boundary
binding to the view revision and decision.

This native metadata has no wire representation yet. The current PlayerView
encoder rejects a view carrying it, rather than dropping it during round-trip.
Pending-boundary fences, decoded-view reconstruction and history-only bot
continuations remain required. No full graph or transcript work enters the
reduced rollout path through this change.

The native tap-cost trace also exposed an announcement disclosure gap: the
other recipient could not export a stacked activation with its paid counted-tap
selection. Export now derives permission from the pinned single
`TapPermanentCount` cost and requires its exact distinct-object count. The
existing reference closure still checks each identity. Other private selections
retain their refusal path.

Validation passes on macOS and Linux: 71 engine history tests and 13 wire history
tests cover the graph bridge. The final identity-rotation regression brings the
Linux engine history count to 72. Ralph also passes the broader four-library suite:
43 client, 116 game-core, 1,551 engine and 377 wire tests. The retained client
transcript passes on macOS, along with workspace/all-target Clippy, formatting,
structure and diff checks. The slow card compatibility corpus remains deferred.

Ralph's btrfs metadata exhaustion prevented atomic source renames. Validation
used the existing CoW worktree after an in-place sync, with its Cargo target at
the player view history target validation checkout on the root
disk. This workaround leaves the shared volume's storage issue for maintenance.

The unredacted replay fixtures reconstruct history-marker payloads without
reading their recorded `before` or `after` vectors, then compare full committed
state hashes. They do not test recipient disclosure. The recipient adapter and
graph-rebind traces supply separate native evidence; decoded-wire history and
bot rollout parity remain unproven.

The combat/death/draw and artifact-source-departure traces now run the scoped
fold at each committed boundary as well. Their unredacted test adapter binds
identities from primitive evidence and uses expected summaries for assertions
after folding. It grants no recipient visibility. These checks retain the
original full-state-hash comparison without reading history-marker payloads.

## Verification, 25 September 2026

Ralph's isolated CoW worktree passed 1,503 engine library tests in 239.47
seconds and 376 wire library tests in 30.93 seconds. The final workspace
Clippy run passed with warnings denied; local formatting and diff checks
passed too. Validation used four build jobs and four test threads. The
unoptimized suite times do not measure bot node throughput.

```sh
CARGO_BUILD_JOBS=4 cargo clippy --workspace --all-targets --locked --offline -- -D warnings
CARGO_BUILD_JOBS=4 cargo test -p vizier-magic -p vizier-magic-wire --lib --locked --offline -- --test-threads=4 --quiet
```

The six reducer tests cover deduplicated game facts, event-time type
retention, departure policies, redacted multi-draw ordinals, independent flow
expiry, copy-on-write child isolation and rejection without mutation. The
two primitive replay fixtures cover combat deaths, a later draw and turn
transition, and artifact damage followed by source departure. They reproduce
the full committed state hash at each command without reading the recorded
history-marker fact vectors. Wire formats and native graph schema 87 stay
unchanged. The full card compatibility suite remains deferred until the
unification changes are complete.

## Scoped-fold verification, 26 September 2026

Ralph's isolated CoW worktree passes all 1,516 engine library tests in 115.79
seconds and all 376 wire library tests in 40.40 seconds. Validation uses two
build jobs and four test threads. The eleven scoped-fold tests cover all six
families, unknown baselines and evidence capabilities, turn repair, independent
flows, duplicate/conflicting delivery, gaps, scope and epoch fences, atomic
bound rejection, checkpoint-plus-tail recovery, copy-on-write isolation and
summary reconciliation. The canonical batch digest has an independently
encoded SHA-256 known answer.

Strict workspace/all-target Clippy passes with warnings denied. Local
formatting, WASM package source verification and diff checks pass. Checksum
comparison confirms that Ralph tested the same thirteen Rust source files
committed here. The full card compatibility suite remains deferred.

The two committed-trace fixtures also compare the scoped fold at each command
boundary. These remain unredacted native fixtures, not decoded PlayerView
rollouts. Recipient disclosure, stable cross-export bindings and pending
boundaries must be admitted before the wire and bot parity gates can pass.

## Historical evaluator queries, 26 September 2026

Schema 90 adds earlier public scalar query results to a pending scalar
continuation. We bind each result to its pinned program instruction and the
visible resolving object's controller parameter. We admit public life totals,
hand sizes and controlled basic/snow land counts; a basic-land mask must come
from a pinned constant. The exporter compares the reconstructed evaluation,
including captures and work credit, with the retained evaluation. The shared
interpreter consumes each result before its dependent instructions.

The primitive-history recovery gate also applies to these observations. An
adapter needs the public state baseline at the query and a covered evaluation
boundary. Life deltas do not identify when an arbitrary program sampled life.
Missing timing means unknown continuation. The Manabrew ledger records this
gap instead of adding an external command or treating current state as history.

The native regression removes the exported query observations and retained
evaluation, recovers life 20 and 23 from public life events at fixture-pinned
query boundaries, and resumes a fresh root whose later arithmetic reaches
life 71. This checks query recovery without copying the exported values; it
does not supply general recipient timing, cross-export bindings or decoded
PlayerView history parity. Those gates remain open.

## Native containing-view admission, 26 September 2026

`PlayerViewHistorySession` owns one recipient connection's committed fold and
current admitted view. It takes a trusted checkpoint when bootstrapping, then
bounded primitive receipts. The boundary must match the containing view's
stream scope, projection epoch, public revision/event, decision and command
parent, and the transport's actual issued delivery. Deliveries must increase;
the history cursor is a separate component head, not that delivery number.

Admission stages the committed tail on a clone. A pending receipt must extend
that staged committed head and belong to a pending graph. It applies only to a
child fold. Every replacement prefix starts from committed history, so aborts
and choice-only redelivery cannot promote an old overlay. Committing later
requires a committed receipt. Any failure revokes view admission and retains
the old committed fold and last successful delivery. Reconnect or an epoch
change starts a new owner; retained facts alone do not admit a replacement view.

`RecipientHistoryRebindRecord` carries recipient-only stream-to-graph anchors.
Restore checks the containing graph's scope, current turn, local namespaces,
nonzero anchors, injective mappings and turn chronology. Evidence cannot invent
an unknown graph anchor, and graph facts cannot allocate a stream anchor.
Admission requires the bridge's exact history position, active-flow baseline
and current turn to agree with the effective fold. Clones share forward and
inverse maps and live handles; recovery does not rebuild lookup maps or walk a
transcript.

Explicit graph facts reconcile with every covered family. Partial coverage
does not replace those supplied facts or assert that unknown families are
empty. Summary-free admission instead requires all six compact families to be
complete and the input graph's facts to be absent. It reconstructs those facts
from the fold and rebuilds the checkpoint before installation. Combining an
explicit summary with recovery mode is rejected rather than merged.

Fourteen owner tests cover pending replacement/abort/commit, duplicate tails,
summary-free recovery, all public boundary fields, failed staging, unknown
coverage, graph-head and turn disagreement, checkpoint rollback/forks, bounds,
reconnect, epoch changes and invalid portable mappings. A separate test checks
that bridge clones share their lookup maps. The owner fixtures isolate admission
transactions; they are not proof of production pending-primitive capture.

The next wire increment below carries this contract in the public root. Live
production owners still need source capture and installation. Complete
source-family coverage and reduced-rollout measurements remain part of the
cutover gate. This native increment changed no deployed protocol or SDK version.

Ralph's broader native run passes 48 client, 22 client-protocol, 118 game-core,
1,570 engine, 390 wire and 32 protocol tests, plus the retained client
transcript: 2,181 tests total. Strict workspace/all-target Clippy passes with
warnings denied. The engine suite took 209.25 seconds; this unoptimized run is
not a reduced-rollout throughput measurement. The slow card compatibility
corpus remains deferred until unification changes are complete.

## Containing history wire admission, 26 September 2026

Raw PlayerView schema 6 and presented schema 9 add one optional `history` bytes
field. Its canonical `HistoryViewDelivery` version 1 contains the view boundary,
portable graph bridge, bootstrap, committed receipts, disposable pending receipt
and summary mode. Readers reject unknown or noncanonical nested fields. The
envelope permits at most 1 MiB and 64 receipts; native admission checks aggregate
primitive slots and retained facts. Bootstrap summaries require a trusted source.

The encoder requires the native admission proof before exporting a bridge. It
borrows the graph for ordinary and explicit exports. For recovery, it clears
both the graph and client fact summaries from the wire copy. The native decoder
requires an actual delivery from the transport, validates the root and cosmetic
metadata, then stages and installs the fold through `PlayerViewHistorySession`.
A failure revokes current admission without changing the committed fold or its
last accepted delivery. The stateless decoder refuses history-bearing roots.

The presentation decoder checks the same boundary against the actual frame and
forwards the original bytes to the worker. It does not authenticate primitives
or admit an executable graph. Nine native wire tests cover both seats, recovery,
pending replacement/abort/commit, duplicate tails, corrupted bindings, delivery
and version fences, presentation failure, byte/record bounds and incomplete
coverage. A recovered draw fact survives import into an independent engine and
its next action. Two client tests cover unchanged byte delivery and foreign or
noncanonical boundaries before rendering.

Next: install the history owner in the recipient worker without advancing its
fold before pool/prior validation succeeds, then connect production primitive
capture and issued-view ownership. The draw fixture uses a test source; it does
not prove production capture, the full history parity matrix or bot throughput.
The Manabrew ledger classifies history evidence gaps and adapter-local receipts.
No new external command or lossless Manabrew history claim accompanies this wire
format. MTG/network, graph and recipient ABI versions remain unchanged.

Validation passes: Ralph's broad run has 2,192 native tests; the final affected
client/protocol/wire rerun has 503. Strict workspace/all-target Clippy, formatting,
structure, diff checks and eight WASM-package tests pass. Web typecheck and 231
unit tests pass, with 43 artifact-dependent tests skipped. Two browser contexts
complete a game with six UI actions. Fresh Linux client and recipient WASM
artifacts pass ABI and native search/payment parity checks on pinned Node 26;
the client also matches a 14-step native view/text/delivery/retry transcript.
The generated client package now includes the opt-in view and scoped-text ports.
This updates checked-in artifacts, not the published SDK or live cutover.

### Recipient action client bridge, 26 September 2026

The client kernel exposes `apply_recipient_action(delivery, bytes)`. It decodes
one canonical `vizier.analysis.v8.SimulationAction` and binds it to the typed
offers or authority-owned prompt from the accepted PlayerView. It sends the
result through the existing UI intention path, including public delivery,
parent, command nonce, sequence, receipt and persisted-retry handling. A caller
cannot supply an offer ID, private command or decklist through this port.

The client retains the accepted export's typed offers and decision alongside
the render model. It moves those fields from the decoded view instead of
decoding labels or exporting another position. It expires them with ordinary
view invalidation and leaves them out of session checkpoints. Native rollout
nodes do not assemble this binding or the UI model. Its retained bytes and
client action cost still need a dense-position measurement.

The mapper covers offered land/cast/ability/mana/priority/opening actions,
combat selections, typed choices and whole Pay. It preserves source activation
order and binds floating units, sacrifices and special sources to the current
payment offers. Search-only payment parts and `CommitPayment` cannot issue a
public command: search must supply the complete Pay. Cancellation maps to the
existing abort response when the current prompt permits it. The mapper rejects
expired deliveries, another viewer, unknown or noncanonical action fields and
ambiguous offer bindings before advancing protocol state.

The payment planner also accepts an empty announcement prefix when the root
already contains the recipient's open announcement payment. It does not replay
the cast or choose an announcement from an ordinary root. Both ordinary-root
planning and empty-prefix preview before a payment remain refusals.

This work found a client publication gap in outside-game choices. The native
PlayerView already supplies dense recipient choice ordinals, but the client
validator and renderer still required host component IDs. The decoder now
validates that scoped domain for PlayerView and retains the host domain for
legacy snapshots and separate decisions. The renderer exposes the admitted
ordinal through the existing component choice field. Search treats duplicate
definitions as rules-equivalent; the mapper uses the first permitted ordinal,
matching native semantic choice handling.

`analysis/v8/action.proto` now owns the existing action messages and their
dependent public value types. `simulation.proto` reexports them through a public
import. Fully qualified names, field tags and serialized action meaning stay
unchanged. The lightweight client generates the action file without importing
engine state, observations, hypotheses or the graph. Package provenance and a
schema-dependency test cover that boundary. The existing Boolean scalar
encoding has shared public constants; this change adds no Boolean wire kind.
MTG 42, network 1.1, graph 90, raw 6/presented 9, recipient ABI 7 and main ABI 10
retain their numbers. No new Manabrew prompt/response family accompanies the
client method; it selects the existing offered command or typed response.

Verification on Ralph's registered CoW worktree passes workspace Clippy with
warnings denied, 66 client, 24 client-protocol, 400 wire, 152 game-core and 19
focused payment tests. Web typecheck and 269 tests pass; 40 tests without their
scenario/search artifacts remain skipped. All 13 local PlayerView tests use real
main, client and recipient WASM. Two new cases submit a search answer and an
open-root whole-payment recommendation through the public client path, then
check journal admission, receipts and stale-delivery refusal. Malformed WASM
delivery strings leave the client checkpoint unchanged.

The Node and Chrome socket probes use the semantic pass answer through this
port, alongside payment quotes, lost output, exact retries, reconnect and service
fanout. They observe 22 and 23 views respectively, at most 2,122 bytes per frame.
Seven Worker-method profiles pass. The refreshed client matches the retained
20-step native decoder/session transcript; two fallback-browser contexts finish
their game with six UI actions. Recipient history admission, scoped text, premium
payment previews and legacy payment bytes still match native expectations.
Nine WASM-package tests, source provenance, structure, dependency and service
boundaries pass. These authored public-list fixtures do not prove fresh private admission
or complete history reconstruction from a game's primitive stream.

The checked-in client package is refreshed from the Linux build: 1,772,777 bytes,
391,668 gzip, SHA-256
`68ba0f175351112e192494ad6cc292cabad45143382a78f42ebabf921a7ba049`.
That is 23,920 more gzip bytes than the previous Linux client probe, not a
throughput measurement. The recipient build is 11,705,135 bytes after removing
its name section, SHA-256
`8ef90171c3c1150b8cb23f1c1d1a082280d57054596d23ee05b8ce98170a1df8`;
the 14,562,586-byte symbol-bearing evidence has SHA-256
`5948e42b844b6727cdd80b7e2c73a450f2988cb9d031b1c4a9d8a7165a026e62`.
Linux evidence is retained at
the recipient action client validation checkout and
the recipient open payment validation checkout.
The probes reuse the previously tested main artifact, rather than claiming a
new main build. No SDK release or deployment accompanies this change.

The [local bot follow-up](#local-bot-accepted-view-delivery-26-september-2026)
records integration of this port. Private-pool admission, complete full-game
choices, branch recovery and reduced-rollout performance remain cutover gates.
The production defaults and SDK publication stay unchanged.

### Local bot accepted-view delivery, 26 September 2026

The opt-in local profile routes search and policy bots through the ordinary
client kernel and native connection owner. The host supplies the public
recipient-search artifact and cardpack at worker initialization. It sends the
same public frame families to bots and humans. This profile neither constructs
the legacy host payment helper nor forwards its saved decklists to the bot.
The legacy whole-match profile retains its old implementation until cutover.

`PlayerViewBotSearch` loads each `accepted_player_view` export with its exact
delivery, in frame order. A new projection epoch requires a fresh recipient
instance and history verifier. Search uses the root's disclosure without a
decklist request. It returns one semantic answer through
`apply_recipient_action`; the worker waits for the next authoritative delivery.
Receipt or Ack processing cannot replay that answer. A recipient-owned open
prompt remains actionable while its original command awaits completion, but
an observer cannot answer it.

Policy and BotPort ABI 1 workers use the render model derived from that same
accepted export. An unselected AutoPay intention runs the open-root recipient
planner and sends one whole Pay through the semantic client port. Explicit
manual selections keep the existing public intention path. The
[selected-pick planner](#selected-pick-payment-completion-26-september-2026)
now extends accepted-root picks into one whole Pay. Unsupported roots,
missing recommendations and history refusals stop the bot; this profile has no
private dispatch or guessed-pass fallback.

Search retains the existing 3-second deadline and portable node/rules budgets.
Payment uses the smaller 128-candidate ceiling. An independent host watchdog
allows 8 seconds for accepted-view work and 20 seconds for worker startup.
The first 150 ms trial returned no recommendation under concurrent web-test
load, so this implementation does not use that trial budget. Native rollout
code remains unchanged; dense binding bytes and node-throughput comparisons
still need measurements.

The local journal captures bot hash and protocol version from the authenticated
peer. Yielded work retains that provenance through replacement and cold recovery.
The host finishes persisted native work before starting the bot and reads its
remaining policy continuation from the committed record, so a consumed
continuation cannot survive that command. Stop, replacement and fault paths
close the native bot connection owner before dropping the peer.

Verification uses the retained Linux main, client and recipient artifacts from
the preceding section. Nineteen local tests run real WASM. They cover search
answers, open-root Pay, one answer per delivery, observer refusal, journal
provenance and actual worker delivery for search and safe-pass policies. A cold
work case verifies terminal recovery before bot initialization and removal of
its consumed policy continuation. Creating a fresh planner midway through an
existing delta-stream payment still returns unsupported history evidence; a
planner that follows the connection's ordered deliveries succeeds.

Run the Chrome Worker/IndexedDB gate with:

```sh
node scripts/check-local-player-view-bot.mjs MAIN_WASM TRANSPORT_FIXTURES CLIENT_PACKAGE RECIPIENT_WASM
```

This gate starts the actual host and bot Workers from an authored public-list
checkpoint, replaces the bot, verifies that its retired route stops receiving
frames, cold-resumes fresh owners and verifies another public bot command.
Both policy profiles then finish that position through an empty-library loss,
with 20 journaled commands, 22 accepted human views and 36,211 human frame bytes.
The final Chrome run measures 1,033/823 ms from setup through the first bot
command, 272/261 ms for replacement and 910/908 ms for cold resume through the
terminal result, for search/safe-pass respectively. These small-position wall
times do not establish dense-view or rollout throughput. Chrome evidence lives
under `/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-player-view-socket-chrome-dG8GXq`,
with gate bundles under
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-local-player-view-bot-ujnMxh`.
Its scope does not establish fresh private match creation or complete graph
coverage. The next publication still requires those gates, split-authority
full games, payment-family coverage and branch reconnect. SDK versions,
deployed protocol numbers and production defaults remain unchanged.

The final web run passes 277 tests with 40 optional artifact-dependent cases
skipped. Web and strict cohort typechecks, the runtime build, dependency/service
boundaries and the WASM source-manifest check pass. All seven native-WASM Worker
method profiles pass again with the retained artifacts. Ralph's registered CoW
checkout passes workspace/all-target Clippy with warnings denied on the
unchanged Rust sources, using two Cargo jobs. No WASM rebuild, SDK release or
deployment accompanies this worker-only integration; the slow card
compatibility corpus remains deferred.

### Selected-pick payment completion, 26 September 2026

`plan_recipient_payment_with_picks` reconstructs the accepted recipient root,
binds its exact payment offers and stages the chosen parts through production
cost validation. It seeds the existing bounded payment search with those parts.
The final recommendation contains one whole Pay against the original root,
including the selected costs, sources and floating units. Search can add mana
resources; it cannot replace selected objects or guess missing additional-cost
choices. Quotes and planning share the pick normalizer and staging owner.

The independent recipient module adds optional ABI 7 capability
`vizier_recipient_plan_payment_picks(epoch, deadline_ms)`. Its input holds at
most 32 little-endian u64 root offer IDs. Its output uses the existing schema-1
payment report and whole-payment action. Repeated effect-mana picks retain their
order; ordinary sources and individual floating offers reject duplicates.
Both the browser preparation worker and the local bot can call this port.
Older modules return a capability refusal. Update consumers' reviewed export
allowlist alongside the pinned module; an older strict consumer rejects an
unrecognized export even though the ABI number stays 7.

The bot's selected AutoPay intent uses this query and binds its recommendation
through the accepted client's public action port. Empty selections retain the
existing open-root planner. The host receives the same whole Pay in either
case. This adds no network prompt/response form, PlayerView fact or persisted
format, and leaves native reduced rollout projection unchanged.

Policy migration still needs work. Safe-pass and older Adventure policies read
`auto_pay_available` or `auto_payment_sources`, which PlayerView omits. Some
policies cancel an ordinary payment or decline a cast on that basis. Counted
object costs also need complete policy choices rather than the old first-offer
heuristic. Use recipient preparation from the same accepted export to migrate
those policies before claiming full-game policy coverage.

Verification on Ralph passes 1,585 engine and 152 game-core library tests,
plus workspace/all-target Clippy with warnings denied. The selected-pick cases
retain an ordinary source, explicit floating units, repeated Channel picks,
counted sacrifices and counted taps. Incomplete counted costs, duplicate
ordinary/floating offers, foreign IDs, oversized input and stale epochs refuse.
The tests compare the host serialization before and after planning.

The Linux recipient build takes 8 minutes 2 seconds with two Cargo jobs and a
512 MiB maximum memory. The recipient-only build emits the existing dead-field
warnings in browser/protocol dispatch-artifact structs. The stripped module is
11,732,846 bytes (3,532,698 gzip), SHA-256
`d50e20f29eff48d5d946cbc833ae9963f4681229c3378d0f85aa444261760e1f`.
That adds 27,711 raw bytes and 7,725 gzip bytes over the prior module. Keep the
14,597,113-byte unstripped build, SHA-256
`b0b7cf2ec1196b3a5b817fa87dd2957496634b7c49d7048e8299d9ccace8b8d2`,
for symbolized traces under
the recipient selected payment validation checkout on Ralph.
The local module, unstripped evidence and native fixtures live under
`/tmp/vizier-recipient-selected-payment-20260926.uVmAct`.

The payment ABI probe matches native bytes for both selected-pick reports,
including the exact root epoch. Native debug queries take 11.58/11.67 ms for
Forest/Lotus; WASM takes 5.87/2.47 ms in the small fixtures. The history ABI probe
also passes. These measurements do not establish dense-board performance.

The web run passes 281 tests, including 20 local real-WASM tests, with 40
optional artifact cases skipped. The real client accepts a selected-source
whole Pay from ordered history deliveries while its parent command remains
pending. An older module returns the optional-capability refusal without
invalidating its loaded root. Typechecks, runtime build, dependency/service
boundaries and the client source-manifest check pass. The seven native-WASM
Worker profiles pass with the new recipient module and retained main/client
artifacts; no new authoritative or client WASM build accompanies this step.

Chrome Worker/IndexedDB search and safe-pass probes pass replacement, cold
resume and the authored empty-library terminal fixture. Each records 20
commands, 22 human views and 36,211 human frame bytes. First-command wall times
are 1,241/1,107 ms, replacement 342/367 ms and cold-through-terminal
1,127/1,170 ms. Bot evidence lives under
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-player-view-socket-chrome-HT4iNm`.
The Node and Chrome authenticated socket gates pass with 23 views, including
exact retry/reload and expected authentication refusals. Socket evidence lives
under `/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-player-view-socket.kbGVG2`.
Those authored public-list fixtures still leave fresh private creation,
policy play, split-authority full games and branch recovery open. SDK and
production selection remain unchanged; the slow card corpus stays deferred.

## Built-in policy preparation, 26 September 2026

The opt-in local worker now prepares Adventure v1 through v4 from its accepted
PlayerView. It retains a frozen, delivery-bound cache of offer readiness and
source counts. Delivery, viewer, revision, projection epoch and cardpack hash
must match. The worker drops the cache on replacement, including refused
admission. It does not add `auto_payment_sources` or `auto_pay_available` to the
UI model, copy a host recommendation or expose another gameplay export.

V1/v2 rank ready casts by source count, with zero-source payments permitted.
V3/v4 require readiness before their existing spell/ability tactics. The
frozen public-card hint-pack fence remains. Safe-pass and puzzle policies
skip cast preparation. Their payment prompts use the same built-in cost
policy. Custom BotPort ABI 1 inputs and choices remain unchanged; custom
selected AutoPay continues through the selected-pick planner.
Search v5 also uses the cost policy at an open payment, then resumes search
at the next accepted root. Its ordinary-root evaluator does not change.

For an open payment, the built-in cost policy chooses the first legal offered
object addition and queries the resulting prefix until the production quote
reports `additional_costs_complete`. It then completes mana planning with
those picks and binds one whole Pay through the accepted client action port.
The quote/pick walk and mana query share a three-second budget and a 32-pick
bound. A missing complete choice or recommendation faults the bot; it cannot
guess a payment or use the private host. This deterministic first-legal policy
does not optimize sacrifice value or backtrack over cost combinations.

The ordinary provisional batch still requires object costs to be chosen.
The Hand of Justice activation reports `failed` before announcement; the test
enters its target/payment prompt through public commands, then verifies the
bot's three cost picks, four tapped creatures and one additional host command.
Finish representative object-cost preparation before claiming full policy
play. Existing 32-step planner truncation and the remaining cost families
also need coverage.

The small-root WASM preparation takes 20.28 ms in an isolated test. The
counted-cost policy test takes 47.93 ms including client submission and host
delivery. Under concurrent validation those readings rise to 436.26/254.08 ms.
These fixture wall times establish neither dense-board performance nor
reduced-rollout throughput. The native reduced projection and per-node path
do not change in this step.

The runtime-artifact fixture generator accepts an existing cardpack; it has
no source-compiler dependency. Reproduce the counted-cost lane with:

```sh
cargo run --locked -p vizier-game-core --example player_view_policy_fixture -- \
  OUTPUT_DIRECTORY fixtures/cardpacks/supported-playtest.vzc
```

Set `VIZIER_PLAYER_VIEW_POLICY_FIXTURES` to that directory alongside the
existing main/client/recipient and transport fixture variables. Retain the
Linux fixture under the player view policy evidence validation checkout
and its local copy under `/tmp/vizier-player-view-policy-evidence-20260926`.
Reuse the selected-pick recipient module above and the preceding main/client
artifacts; this step rebuilds the Linux fixture, not the engine WASM.

Focused checks cover absent/failed/duplicate readiness, zero-cost spells,
scope expiry, cache invalidation, unchanged UI models, retained legacy
behavior and V4 tactical filtering. Real-WASM local checks cover preparation
and whole Pay plus actual Adventure v1/v2 Worker delivery. V3/v4 policy tests
use their frozen-pack fixtures; the live Worker probe does not claim their
full-game coverage.

Chrome Worker/IndexedDB probes pass search, safe-pass and Adventure v1/v2
replacement and cold resume. Each authored public-list profile records 20
commands, 22 human views and 36,211 human frame bytes. First-command wall times
are 1,204/887/741/733 ms; replacement takes 458/329/275/293 ms;
cold-through-terminal takes 1,285/792/771/851 ms. The bot's authored hand
does not exercise casting in this probe. Retain the evidence under
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-player-view-socket-chrome-rnj2TI`.

The seven native-WASM Worker profiles and selected-payment/history ABI parity
checks pass. Linux workspace/all-target Clippy passes with warnings denied.
The final web run passes 289 tests, including 24 real-WASM local cases, with
40 optional artifact tests skipped. Web and cohort typechecks, runtime build,
client source-manifest validation and dependency/service boundaries pass.
The Node and Chrome authenticated socket gates each pass with 23 views,
including expected authentication refusals, exact retry and reload. Retain
the gate output under
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-player-view-socket.s4exj6`.
The browser harness waits for offline work before its bare client opens a
cold-work socket; that harness lacks ClientSession's retry after an early
1013 close. Production watchdogs and admission behavior do not change.

Private-default sampling/admission, provisional cost coverage, branch recovery
and split-authority full games remain cutover gates. This step changes no
PlayerView facts, network prompt/response forms, persisted format, BotPort ABI
or deployed schema numbers. SDK publication and production selection remain
unchanged. Keep the slow card compatibility corpus for final consolidation.

## Provisional object-cost preparation, 27 September 2026

The recipient payment walk now explores production object-cost offers before
mana for an independent provisional preview. It shares the existing breadth-
first queue, ranking, hidden-zone fence and work/deadline bounds with manual
completion. Each branch stages a private cursor and commits one whole Pay in
the reconstructed engine. The planner reuses the cached reduced action context;
it does not build a full PlayerView at each node. Manual completion keeps its
strict complete-cost check and the caller's exact picks.

The built-in bot uses that provisional walk at an open payment. It no longer
commits to the first legal object before checking mana. This replaces the
26 September first-legal cost policy above. The ranking still measures the
existing resource/opportunity terms; this step does not add sacrifice-value
tactics or enumerate all announcement modes, variables and targets.

The production payment owner now excludes a selected tap-cost object from
tap mana activations. Its additional-cost plan also reads preceding permanent
mutations before constructing another tap mutation. A mana tap followed by sacrificing
that source remains legal. The comparison owner records the whole selection's
cost objects on a cloned cursor before hashing the production additional-cost
plan. A complete 32-part prefix can commit without needing a 33rd part.

Native regressions cover alternative tap choices that preserve the only mana
source, a mana tap before sacrifice, single-graveyard exile, changed object-cost
keys, provisional/actual comparison parity across handle renumbering, budget
exhaustion and refused double-tap rollback. Keep truncated failures distinct
from an exhaustive no-payment result. Linux library suites pass 1,592 engine,
152 game-core and 400 wire tests, including the Manabrew prompt/response cases.
Workspace/all-target Clippy passes with warnings denied. Formatting checks
pass across 67 Rust roots with two formatter jobs.

The web suite passes 289 tests with the fresh Linux main/recipient modules,
including 24 real-WASM local cases; 40 optional artifact cases skip. The Hand
of Justice fixture reports `ready` before announcement, then the bot commits
three object-cost choices and one mana source in one Pay. The test still
starts the activation and chooses its target through public client commands.
It does not establish a full policy game. Provisional preparation takes
21.00 ms and payment takes 27.81 ms in the full run. The isolated pair takes
17.56/25.09 ms. These fixture wall times do not establish dense-board or
reduced-rollout throughput.
The first small-root policy query takes 102.61 ms; the retained recipient
artifact takes 90.36 ms in the same isolated test. A separate 20-query
non-object-cost preview diagnostic checks byte parity with the native fixture:
old/new cold calls take 86.38/77.64 ms and warm medians take 1.21/1.04 ms.
These cold/warm diagnostics do not replace the dense-position gate.

Main ABI, recipient payment/pick parity and history/native-WASM feature/text
parity checks pass. Web/cohort typechecks, runtime build, dependency policy
(235 packages), service boundaries and the retained client source-manifest
check pass. This step changes no client build inputs, so the checks reuse
`/tmp/vizier-recipient-action-client-20260926.nuPkjY/client`.

Retain the Linux artifacts and native fixtures under
the recipient object cost validation checkout, with a local
copy under `/tmp/vizier-recipient-object-cost-20260927.m5Cnnk`. Keep the
unstripped files for symbolized traces; `build.log` records Clippy, fixture
generation and the sequential release builds (5m35s recipient, 43.55s main).
The recipient-only feature reports its two existing unused-field warnings.

- `recipient.wasm`: 11,728,639 bytes, gzip 3,533,790;
  SHA-256 `a061b9b43ff18d60409b0229b6a928b59da0fc9765e45865a4dc269a53bd3684`.
  Unstripped: 14,595,610 bytes;
  SHA-256 `67b4e7c57e51970ac7df00d1399d5a109b83cf5aa9441f8ad31b7e2754626908`.
- `main.wasm`: 16,676,288 bytes, gzip 4,705,378;
  SHA-256 `71bab31ab216195675b728a0dd13dee46b3ed1d0e05518bde81b4e4b89612d7e`.
  Unstripped: 21,137,943 bytes;
  SHA-256 `412a17fcc70cd5aaeee685edaf705f3b1e7967701d7b07dbaa143f364553b6ac`.

The seven native-WASM Worker profiles pass. The authenticated socket gate
passes in Node/Chrome with 22/23 views, exact retry/reload and expected
authentication refusals. Retain its output under
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-player-view-socket.2aCOKQ`.
Chrome bot/IndexedDB probes pass search, safe-pass and Adventure v1/v2
replacement and cold resume. Each authored public-list profile records 20
commands, 22 human views and 36,211 human frame bytes. First-command wall times
are 1,028/807/810/725 ms; replacement takes 272/245/253/226 ms and cold-through-
terminal takes 854/835/884/792 ms. Those authored hands do not exercise casting.
Retain the bot evidence under
`/var/folders/bb/1x_fxx8j047_vfw_fs16tn1r0000gp/T/vizier-player-view-socket-chrome-4kJxYb`.

This step adds no PlayerView fields, protocol numbers, prompt/response forms
or persisted formats. Complete cost-family/recipient-graph coverage, private-
default admission, split-authority full games and production cutover remain
active. Keep the slow compatibility corpus for final consolidation.

## Match-owned knowledge retention, 27 September 2026

Game-core retains one `RecipientKnowledgePublisher` at the match boundary.
It advances all recipient folds through one native replay of the committed
tail and checks event-time disclosure. The owner drops journals, idempotency
and pending commands from its scratch engine. After checking the native
final hashes, it retains the host's shared committed state sections. Repeated
dispatches without new committed events need only a cursor fence. Bot rollout
nodes do not invoke this source.

The existing PlayerView export uses these folds in its same recipient graph
and handle namespace. Current hidden rights still govern visible UI identities.
A remembered opponent hand definition supplies a knowledge constraint without
granting a live hidden-card handle. Knowledge and rules-history cursors retain
their separate scope and admission rules. Empty knowledge payloads preserve
the recipient clock rather than exposing private native command counts.

Private `GameKernelCheckpoint` field 7 stores a versioned owner envelope using
the existing recipient-knowledge codec. New matches start with complete memory.
Legacy mid-game checkpoints bootstrap current rights with absent memory;
later observations can accumulate from that point. A capture failure stores
an unavailable owner, which survives restore and refuses PlayerView export.
Legacy rules commands can still execute. Restore rejects malformed folds,
duplicate or reordered recipients and current observations that memory does
not cover. This additive private field changes no deployed gameplay protocol
number or WASM entry point. An older writer that drops the field loses memory;
the next reader treats that checkpoint as a legacy bootstrap.

Source tests cover remembered library membership after shuffle, remembered
draws with no current reveal right, a hand reveal that expires later in the
same batch, missing journal tails and hidden-library twins. Kernel probes
cover both plain and history-enabled connection profiles, epoch replacement,
private checkpoint restore and sticky unavailability. Wider controlled-player
knowledge, enclosing games and transient uncommitted inspection still need
coverage. Full physical provenance and weighted live private roots remain
cutover gates. These retention checks do not prove full-game history parity
or dense rollout throughput.

Validation passes on Linux: 2,180 library tests (1,602 engine, 178 game-core
and 400 wire), strict workspace/all-target Clippy and the workspace structure
check. Both main and recipient-only WASM targets compile. The recipient-only
check retains two existing feature-specific unused-field warnings. Formatting
passes across 67 Rust roots. Ralph's changed Rust and Protobuf source checksums
match this checkout. Evidence lives under
the match knowledge validation checkout.
These compiler checks do not establish native/WASM runtime output parity.
The slow card compatibility corpus remains deferred. This commit publishes
no SDK package or deployment and does not enable the production cutover.

## Creation-aware knowledge capture, 27 September 2026

The knowledge source now records `ObjectCreated` entries into a hand or
library. A hand entry has no library origin, so a replaced draw does not
consume a library copy or withdrawn-card allowance. Both recipients get the
count; the owner sees the definition and the opponent keeps it concealed.

`MagicEngine::capture_recipient_knowledge_batch` accepts the exact pre-batch
engine and one trusted next native batch. It captures disclosure and library
positions after each staged event, then checks the native final hashes before
returning records. The rules-history source uses the same bounded
`CommittedReplay` owner. Scratch engines share immutable state and retain no
journal, idempotency table or pending command. Capture runs at the source
boundary, outside bot rollout nodes.

The source rejects an invalid base, corrupt final hash or unsupported active-
game change. Existing stream tests now advance this source alongside both
recipient folds. New cases cover library insertion validation, creation and
movement in one batch, duplicate folding and a real Ring of Ma'rûf choice
with identical opponent records for two different selected cards.

The [match-owned retention work](#match-owned-knowledge-retention-27-september-2026)
now supplies accumulated zone knowledge; complete physical provenance remains
open. Knowledge and rules-history cursors name different
components; neither can establish the other's accepted head. This change adds
no wire fields, gameplay protocol numbers or production cutover.

Validation covers 2,170 Linux library tests: 1,597 engine, 173 game-core and
400 wire. The pre-fix Ring regression fails on its hand count; the fixed test
checks both selected outside cards and both recipients. Strict workspace/
all-target Clippy and formatting across 67 Rust roots pass. Both main and
recipient-only WASM targets compile; the latter retains its two existing
unused-field warnings. These compiler checks do not establish runtime
native/WASM output parity. The slow card compatibility corpus remains deferred.
Ralph's evidence lives under
the knowledge creation validation checkout.

### Concealed placement boundary, 27 September 2026

The [private-belief review](player-view-private-belief.md#concealed-library-movements-27-september-2026)
found that generic native movement indexes disclosed secret library choices
through remembered positions. The source now conceals those indexes and
orders records by permitted facts. Ordinary draws keep the public top
position. Creation capture validates event-time topology but exports an
unpositioned insertion. Complete history coverage still requires typed
public/chooser placement evidence and cross-zone stock correlations.

## Transactional recipient worker, 26 September 2026

The native history owner now lends a prepared admission guard. Consumers inspect
the recovered view, finish their checks and commit the candidate. Dropping it
preserves committed history and last accepted delivery while revoking the current
proof. The wire decoder validates the root and presentation before returning an
opaque candidate; consumers cannot inspect an unrecovered graph through it.

The recipient worker stages pool/deck construction, prior policy, conditioned
template support, root features and visible printing assignments. It installs
those fields only after committing the guard. A failed first candidate leaves
no owner, so its recipient/epoch cannot poison a subsequent valid root. Existing
owners reject plain-root/checkpoint downgrades and foreign scopes. Pool/prior
replacement revokes the active root but retains the cited committed fold.
Replacing the cardpack starts a fresh context; reconnect and identity rotation
require a fresh kernel.

Recipient ABI 7 adds an explicit actual-delivery load port. Browser worker
messages and the preparation cache preserve that value as `bigint`. Production
transport still needs to supply history-bearing exports. A refused history root
cannot choose a plain-root fallback. MTG 42, network 1.1,
graph 90 and raw 6/presented 9 stay unchanged.

Native owner and worker tests cover rejected first roots, warm delivery/scope
rejection, recovered facts before consumer validation, pool/prior failure,
same-delivery retry and disposable pending prefixes. The Linux fixture generator
and `scripts/check-recipient-history-wasm.mjs` compare reconstructed feature
tokens and scoped text across native and WASM admission, including consumer
rejection and retry. These synthetic draws isolate ownership. Production
primitive capture, enclosing/private-flow coverage, the complete rollout/export
parity matrix and reduced-rollout performance measurements remain required.

An existing consumer must revoke its current admission before calling the opaque
decoder on replacement bytes: that decoder does not borrow an owner. The stateful
convenience decoders and recipient worker revoke before parsing, including on
malformed-root failures.

Validation passes on the final source: 2,096 Linux library tests (1,573 engine,
400 wire and 123 game-core), plus a final 123-test kernel rerun after lint
corrections. Workspace/all-target Clippy with warnings denied, structure,
formatting and diff checks pass. Web typecheck and 239 unit/consumer tests pass;
37 optional full-game artifact cases remain skipped. Two isolated browser
contexts complete the retained game with six UI actions. Eight WASM-package
tests and client package source-provenance checks pass.

Fresh Linux recipient and main WASM artifacts pass the history transaction
probe, native search/payment parity and main ABI checks on pinned Node 26. The
client matches the retained 14-step view/text/delivery/retry transcript using the
new recipient artifact. The dedicated recipient build retains two pre-existing
feature-specific dead-code warnings; the strict native/all-target lane passes
without suppressions. Ralph's final changed-source checksums match this checkout.
The slow card compatibility corpus remains deferred. No live deployment, pinned
SDK refresh or production cutover accompanies this commit.
