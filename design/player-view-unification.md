# One player view for rendering and planning

Status: active

Branch: `codex/hosted-autotap-projection-20260922`

## Current cutover scope, 28 September 2026

Use the [release-first cutover plan](player-view-cutover.md) for production gates
and execution order. The user approved separating correct private-default
payment preparation and complete current PlayerView facts/actions from general
bot search. Probability calibration, population mixtures and complete future
rollout coverage can follow cutover with the stated safety boundaries. Earlier
dated entries below retain their evidence and former combined gate; they do not
require finishing the private-belief program before human play ships.

The [blocker ledger](player-view-cutover.md#main-integration) now owns current status
and next actions. Freeze new card-support merges from main until cutover;
run core closure and real-frontend integration concurrently against the frozen
scope. Complete the final main true-up afterward, then move the card backend
worker to the validated unified base. Dated sections in this document are
evidence, not a serial task list or additional release scope.

## Contract

The match player exports exactly one versioned `PlayerView` for each recipient
and match position. Its scope names the match, recipient, content hash,
revision, projected event and view epoch. The frontend renders the table,
binds actions and choices, and plans payment from this view. The bot uses the
same client interface and recipient facts. The host remains authoritative: it
resolves and validates player commands against its private checkpoint. A bot may run a
private hypothesis from those facts; it must not receive a second export from
the match player.

One view must have one recipient identity map. A visible permanent has the same
recipient object identity in the UI, an action offer, a payment plan and the
search graph. The host may add presentation fields such as art and rules text
to that object. It must not create a separate UI projection with unrelated
handles. The client must not reconstruct rules state from rendered card text or
infer object identity from array order.

This is one state contract, not a wrapper around independently produced UI and
search payloads. There must be no separately actionable decision frame: the
decision and its choices belong to the view. Transport may separately send
welcome, acknowledgment, commit and error messages, but none of them may
describe an alternate game position. Local and hosted play use the same
decoder and command port. A command cites its view scope and an offer or
choice from that view; the host validates it against private state.
An in-progress decision includes its continuation parent and choice fence in
that view, so removing `DecisionRequest` does not lose command attribution or
permit a stale choice.

The view contains only facts permitted to its recipient. Hosted matches keep
the opponent's decklist private by default. A match policy may disclose both
lists; the planner cannot require that policy for ordinary play. The host
exports no private checkpoint, resolved command, RNG state or hidden card
assignment. The existing recipient checkpoint's knowledge, reference graph and
rights are the starting model. Current UI offers and decision forms must join
that model under the same identity map.

The initial view also carries match-pinned public presentation facts: each
participant's chosen display name and deck back, and the immutable art asset
catalog/version used to resolve visible printing IDs. The match-creation
service supplies and validates these facts; the match checkpoint retains them
so reconnect does not depend on a mutable account profile. A hidden card gets
only its controller's public deck back. Its exact printing/finish choice is
attached to that card's projected handle when the recipient may see the face,
including on a later reveal, and is revoked with that visibility. No initial
payload enumerates hidden opponent printings or relates a printing to a hidden
library position. The image bytes may come from a content-addressed asset
host; their selection and visibility still come only from the player view.
The art-publication hash identifies the shared public release manifest, not a
match-specific subset, deck inventory or list of chosen printings. Its value
must be independent of the cards in this match; a per-deck catalog hash would
leak information even without individual card IDs.

The create contract now accepts bounded public `ParticipantPresentation` for
each seat and a pinned art-publication hash, validates them and persists them
in the match checkpoint. Legacy creation pins explicit generic seat labels and
standard backs. Meta now pins the preferred published art-manifest hash from
its global release pointer when one exists; the browser can select and verify
that exact release rather than follow a mutable active pointer. Meta still
needs approved display names and selected deck-back entitlements from the
lobby/account, and cutover must require an available compatible art release.
These values are cosmetic and stay out of the rules hash. A missing profile
choice never falls back to an email address or a deck name inferred from
private match data.

Card and choice prose is presentation, not authority. The view should carry
typed, recipient-permitted display inputs: a visible card's pinned
definition/face, effective name, ability and keyword identities, copy/grant
provenance and text substitutions; a choice's kind, legal option identities,
parameters and source. The client formats modified Oracle text and choice
labels from those inputs and the pinned content bundle. It does not parse the
result to decide legality or payment. The current `RulesTextRenderer` in
`vizier-content-magic` is the rendering owner to share or port with parity tests;
duplicating its rules interpretation in a frontend string-rewriter would
create a second rules model. Exact printed text and dynamic generated/granted
abilities both need coverage. The rollout projection must skip prose assembly.
For unchanged cards, the client can use the immutable canonical text in its
content manifest, which is generated by `RulesTextRenderer` rather than copied
from the imported Oracle dump. For modified cards, the view supplies the effective text
recipe; a browser renderer applies it to content pinned by hash and caches the
result by recipe, not by rollout node. A hosted browser should be able to load
only the presentation content it needs, without a private rules engine or an
opponent decklist. Choice prose follows the same rule: option IDs and typed
parameters come from the view, and the client formats prompts and labels.

The engine, not the browser, decides which effects changed the current name,
abilities, keywords or text substitutions. The browser must not rewrite a raw
Oracle paragraph to infer those effects. It renders the already-resolved recipe
with the pinned presentation renderer; an unchanged card can use the canonical
manifest string directly.

The existing browser `card-manifest.json` is sufficient for an unchanged
card, but not for `render_current`: it contains final per-card strings, not
the ability, keyword and substitution inputs the shared renderer consumes.
The first cutover may use the public hash-pinned cardpack and recipient renderer.
Publish a separately cacheable presentation artifact with the required
definitions and renderer after cutover, or an equivalent generated template
representation proven against `RulesTextRenderer`. Measure the initial public
content load; hosted play must not download the private game-core runtime just
to format text. The player
view sends effective recipe IDs and substitutions, not the entire catalog or
an already assembled paragraph on every projection. For choices, the engine
still decides legal option IDs, limits, costs and source bindings; only their
human-readable prompts and labels move to the client. Audit every current
`prompt` and `label` producer before removing those legacy strings, including
dynamic mode, replacement and payment choices. Neither displayed string may
be used to identify or authorize a choice.

The eventual player-view wire contract therefore carries typed choice
presentation inputs on the same decision, offer and option identities, not a
second choice payload. Those inputs include a versioned template or content
identity and only recipient-permitted parameters such as visible source handles,
mode IDs and quantities. This applies to action offers, target groups, trigger
ordering, replacement choices and payment options as well as card-driven modes.
The frontend may cache or localize the resulting text, but a renderer failure
must never alter the legal option set or silently substitute a different action.

The [recipient-engine transition](recipient-engine-transition.md) owns the
rules-complete recipient-state work. Its internal checkpoint serialization can
remain an implementation detail of bot/search execution; it is not a second
match-player export to the client. This plan adds the shared presentation,
interaction and transport boundary to that work.

One client export does not mean a full presentation projection at every search
node. The live player-view boundary supplies typed presentation inputs once;
the client does the prose and art assembly. Hypothetical rollouts retain the reduced
`for_search`/`for_evaluation` projections and their immutable actor-context
cache. They consume the same recipient object and rule semantics, while
skipping presentation-only work. Identity translation at the root is explicit
and scoped; a rollout must not call the full player-view constructor for each
node.

## Manabrew interoperability gate

We will support external bot players through the
[Manabrew protocol](https://docs.manabrew.app/protocol/), and let Vizier bots
play through that protocol against other engines. Before the live cutover,
verify that the PlayerView's public play surface and command/control forms
can export to its `GameViewDto`, `AgentPrompt` and `PromptOutput` contracts.
Implement the production transport adapter in a later milestone. Use a test
exporter and prompt-mapping fixtures for this gate so new choices do not create
an incompatible action contract during the player-view work.

Pin the protocol schema and fixtures used by the checks. The initial review
used the documented protocol on 25 September 2026 and reference source
`witchesofthehill/manabrew` at
[`9804069eabc61a79e7b2a2c3a828eb56da9116af`](https://github.com/witchesofthehill/manabrew/tree/9804069eabc61a79e7b2a2c3a828eb56da9116af).
Record schema updates as reviewed compatibility changes. Use the specification
for visibility policy; its reference adapter's handling of opponent hands
needs a separate privacy audit.

### One view, external state and prompt messages

The adapter reads one decoded PlayerView and derives the external state and
prompt from that same scope. It does not ask the engine for a second board
projection or a separate decision authority. Manabrew's separate `state` and
`prompt` messages are an external encoding of the one view. Send the state
before its prompt and replace both when the view changes.

The adapter keeps a recipient-scoped map from external card/action IDs and
`promptId` to PlayerView handles, offers, options and the view's decision
fence. It maps a response back to one offered Vizier action through the
normal command port. It rejects stale, duplicate, wrong-seat and mismatched
prompt responses. External string IDs do not expose engine object IDs, and
array order does not authorize a response. Generate display text through the
pinned presentation renderer at this boundary; keep prose work out of
rollouts.

Create an exhaustive mapping for action selection, targeting, modes and
numbers, combat declarations and damage assignment, mulligans and hand
ordering, payment and replacement choices, and game completion. Preserve
option membership, cardinality and source bindings across that mapping.
Manabrew's interactive payment prompts may require several adapter responses
to assemble Vizier's single payment selection. Keep those selections in the
adapter until the complete payment commits; cancellation or a newer view
discards them. Do not change the engine's atomic payment contract to mirror
an external prompt sequence. Mark a choice without a standard prompt mapping
as a compatibility gap and resolve it before claiming protocol coverage.

Distinguish local dismissal from aborting an engine-owned continuation.
A client may discard an unsent action/payment proposal without an engine
command. Today's cast/activation port opens an engine continuation before
all choices arrive; abandoning that continuation requires an authoritative
abort. Atomic payment protects resource spending, but does not make that
announcement client-owned. A generic selection prompt without a cancel
response is therefore an unresolved staging/adapter mapping, not proof
that the protocol cannot represent the action. Review standard payment
cancellation or client/adapter-side precommit staging before adding a new
external command. Forced resolution choices cannot be dismissed as aborts.

Permit an external announcement flow to collect modes and targets through
prompts without a per-stage cancel response, then abort at a later standard
cancellable stage. A frontend may implement an earlier cancel by advancing
that reversible flow with legal placeholder selections and aborting before
commit. Require a guaranteed later abort and no intervening information
reveal, opponent decision or committed effect. Test zero-mana and
sacrifice-only costs; a later mana prompt is not guaranteed for them.
Do not apply this shortcut to forced choices during resolution.

Manabrew's payment actions do not include a general sacrifice resource.
Its reference adapter collects sacrifice choices through
`chooseBoardTargets` with sacrifice intent; `chooseCards` also supports
card-selection presentation. Stage those selections with mana selections
in the adapter, then submit Vizier's complete payment once. Preserve the
cost's candidate set and cardinality; using a board-choice presentation
must not turn a sacrifice cost into rules targeting. A mana ability that
sacrifices as its own cost remains a mana-ability action. Verify aborting
the combined flow leaves no sacrificed object or spent resource behind.

### External ordering and damage choices

For a Cantrip `Arrange` or a Manabrew `scry` decision, the chooser supplies
the destination and order of each inspected occurrence. The Manabrew adapter
should expose one ordered partition when the same player already knows all
the cards and legal destinations. It can bind the response to consecutive
internal choices within the same resolution. Treat library lists as
top-first in the resulting library, including the bottom group, and use
duplicate card names as an order test. An intervening reveal, priority grant,
or change of chooser needs its own external boundary.
[Manabrew scry](https://docs.manabrew.app/protocol/scry/) · [Game view](https://docs.manabrew.app/protocol/game-view/)

Manabrew trigger `reorder` puts the first item on top, to resolve first.
Cantrip `Triggers` lists placement order, so reverse it when translating to
Manabrew. Keep occurrence identities distinct when two triggers share a
source and rule text. Manabrew opening prompts carry Keep before the
put-back request. Vizier's native mulligan follows the staging in rule
103.5. An external bridge needs to preserve full-hand visibility and avoid
an irreversible native choice until the external answer authorizes it.
[Manabrew reorder](https://docs.manabrew.app/protocol/reorder/) · [Manabrew mulligan](https://docs.manabrew.app/protocol/mulligan/) · [Comprehensive Rules](https://magic.wizards.com/en/rules)

Damage interception needs an explicit contract for the pending damage
packet and eligible effects. Follow rules 615–616 and expose the visible
damage source, recipient, amount, and distinct effect options. Apply a
sole mandatory effect automatically. When an optional effect can be
declined, offer that alternative only to its rules-authorized chooser.
For competing effects, ask for one eligible effect, apply it, and
recompute legality and decision authority. The next prompt has a fresh
identity and reflects any changed amount or recipient. Record each actual
prevention with its source, recipient, effect and amount for test assertions
and rules that observe it. Manabrew's generic boolean and selection prompts
can carry the responses. A bot-facing profile still needs typed damage and
effect data so that agents can interpret the offers. PlayerView carries an
optional basis on each damage option so a chooser can distinguish an effect
created by a resolving ability from a static or counter-backed ability with
the same source.
[Comprehensive Rules](https://magic.wizards.com/en/rules) · [Manabrew protocol](https://docs.manabrew.app/protocol/)

### Field mapping and information loss

Maintain a field ledger with one classification for each public presentation
field and decision family: exact mapping, presentation transformation, or
protocol gap. Require a reviewed entry for new PlayerView fields and choice
forms. Encode the card and choice text that Manabrew expects from our typed
recipes; preserve the recipient's visibility and the meaning of the action.
Do not introduce a Vizier-only required command that an external client
cannot answer through the standard prompt/response forms.

Keep the richer recipient search graph in PlayerView. The current Manabrew
[game-view schema](https://docs.manabrew.app/protocol/game-view/) has no
activation-count or general rules-history fields, and the documented client
messages provide no history query. The ledger must name these extra search
facts and the information an export omits. Exporting the public play surface
does not prove that a Manabrew snapshot can reconstruct our rules-complete
recipient root. Dragon Whelp's activation markers and Reverse Polarity's
turn-scoped artifact-damage facts remain required in our graph.

For the future inbound bot adapter, keep observed historical facts in a
bot-owned, recipient-scoped record when the external stream supplies enough
evidence. On an incomplete stream, reconnect or a first snapshot, mark missing
facts unknown. Do not infer zero activations or zero prior artifact damage
from an absent field. Specify the bot's conservative or uncertainty-aware
mode before enabling inbound play; never present a reconstructed hypothesis
as observed state. This allowance for an external protocol does not relax
Vizier's complete-graph cutover requirement.

### Rebuild derived facts from recipient history

Require a history reconstruction path for the rules-relevant derived facts
we include in PlayerView. A consumer with a complete recipient-visible
history must recover the same facts even if the current snapshot omits
them. Cover `RulesHistory`, ability-activation markers, delayed-effect
provenance and other past-dependent state through a fact-family ledger.
Record the establishing events, lifetime and reference policy for each
family. Separate static rules and current board inputs from facts derived
from past play; the consumer still needs the pinned cardpack and rules.

Use typed recipient events and observed transitions, not display prose or
the authoritative engine's private journal. `MagicClientState.history` is
a current summary of rules facts, not a complete event stream. Add the
missing history surface and its cursor/coverage contract before claiming
that walking today's PlayerView snapshots reconstructs these facts.
Record event-time characteristics needed for derivation, such as an
artifact damage source's types before it leaves play. Life-total changes
alone cannot distinguish damage, prevention and life payments.

Build a recipient-scoped history fold with an explicit match, recipient,
projection epoch and cursor. Track coverage per fact family and lifetime.
Accept an explicit fact summary as a checkpoint; otherwise reconstruct
from a covered baseline and subsequent history. Make repeated delivery
idempotent, reject a conflicting cursor, and flag a missing segment.
Reconcile supplied summaries with the fold and report a mismatch rather
than replacing evidence. A reconnect without a sufficient baseline leaves
the affected facts unknown. A new turn may establish complete coverage
for a turn-scoped fact without repairing a game-scoped gap.

Maintain object incarnation and ability-occurrence bindings through zone
changes, reveals and concealment. A returned card is a new object under
400.7; it does not inherit the old incarnation's activation count. Retain
last-known snapshots only where the rules and recipient visibility permit
them. Reconstruction must not join hidden objects across identity loss,
reveal an opponent's draw or turn sampled hidden state into observed facts.
An authoritative history fold may retain private bindings, but its output
is a separate unredacted engine contract. PlayerView consumers use the
recipient-redacted fold.

Share fact normalization, expiration and reference policies with state
recording where possible. Keep history input adapters separate from those
policies. The parity test must reconstruct from primitive history inputs
with exported summaries removed; reading `RulesHistoryChanged.after` or
copying the next PlayerView's derived facts would make it circular.

The first implementation shares the primitive `RulesHistory` reducer with
production recording across all six existing fact families. Native replay
tests rebuild marker payloads from primitive events and compare full state
hashes. The [family ledger and remaining work](player-view-history-reconstruction.md)
also identify an admission prerequisite: turn and snapshot anchors currently
belong to each graph export, so a persistent history fold needs stable stream
bindings or a checked rebind before appending observations. This increment
does not provide a recipient history stream or satisfy the bot parity gate.

The native scoped fold now adds per-family completeness, cursor/payload
integrity, checkpoint-plus-tail recovery and summary reconciliation. Real
committed traces check it through an unredacted test adapter. The native
active-flow source adapter now checks recipient disclosure and retains stream
anchors using the production identity owners. The native same-export graph
bridge now provides lookup-only turn and snapshot rebinding. Enclosing-flow
coverage and production pending capture still precede the decoded-PlayerView
rollout gate. Native recovery now requires
the independently supplied exact history head and complete compact-family
coverage; the knowledge cursor cannot substitute for that head.

`RecipientHistoryBindings::capture_committed_batch` now replays one trusted
contiguous batch against its pre-batch engine. It captures event-time primitives
before the markers, checks the final native hashes and installs bindings with
the projection after validation. Its scratch engine retains no journal or
idempotency table. The existing both-seat native traces also compare this
adapter's records and anchors with their individual primitive captures.
The native history-enabled connection owner now retains a journal-free source
state, captures the next bounded committed tail and admits it with the issued
view after presentation encoding. A trusted native checkpoint factory now seeds
initial or reconnect owners from compact state; transport epoch allocation,
authenticated delivery and decoded rollout/export coverage still need work.
The resident-WASM owner now retains those native sessions across contiguous
advances and invalidates them on resident replacement or loss.
For pending evidence, bind the facts exposed by the containing PlayerView;
private `BoundaryWork.working_state` events cannot augment a view of committed
`engine.state`. Those private events may include consequences the recipient
has not observed.

The bounded history component codec now carries checkpoint-plus-primitive-tail
data through Protobuf and shares validation with the native fold. It preserves
concealed draw occurrences and rejects conflicting receipts without changing
the fold. The Manabrew field ledger classifies the component's evidence gaps
and adapter-local receipts. Component round-trips alone do not satisfy
decoded-rollout parity.

The native `PlayerViewHistorySession` now admits evidence and the same-export
bridge with one containing view. Its boundary checks the actual issued delivery,
stream scope, identity epoch, public revision/event and decision/parent. It
stages committed deltas before building a disposable pending fold. Replacing or
aborting a pending prefix cannot promote that prefix into committed history.
Portable mappings reject unknown or aliased anchors and reordered turns; clones
share both mapping directions. An omitted summary requires complete primitive
coverage. Explicit summaries reconcile only the covered families. Failed
admission revokes the current view without advancing the committed fold.
Raw PlayerView schema 6 and presented schema 9 now carry the bounded history
delivery, portable bridge and explicit/recovered-summary mode in the same root.
Stateful native decoders check the actual transport delivery and admit the fold
after checking the root and its presentation. Stateless decoders reject history
instead of guessing a delivery. The client checks the boundary against its
received frame and forwards the root bytes unchanged. Recovery omits both wire
summaries, rebuilds graph facts from primitives and supports an independent
engine continuation in a focused draw fixture for each seat.

The recipient worker now stages pool/prior validation, conditioned template
support, feature tokens and printing assignments before committing history and
installing the root. A dropped admission guard preserves the committed fold and
last accepted delivery and revokes the current proof. The worker creates its
first owner only after consumer validation succeeds. It refuses plain-root or
checkpoint downgrades once it has accepted history; reconnect/epoch changes
require a fresh kernel. Rollout nodes do not decode or walk history.

Recipient ABI 7 adds `vizier_recipient_load_player_view_with_history(delivery)`.
The browser worker forwards the transport's `bigint` delivery without deriving
it from root bytes. The preparation cache now forwards the accepted scope's
exact receipt. The producer still must supply history-bearing roots; a refused
history input cannot choose a plain-root fallback. MTG schema
42, network 1.1 and graph schema 90 remain unchanged; rebuild recipient artifacts
for ABI 7 and PlayerView readers for raw 6/presented 9.

Production primitive capture and issued-view ownership remain. The focused
continuation and synthetic worker fixtures do not cover the production trace
matrix or prove reduced-rollout throughput. Keep production cutover disabled
until those gates pass.

For Manabrew and other external protocols, maintain an input-capability
ledger beside the export ledger. Identify which standard messages supply
each fact's evidence. Replay supplied history or observe the live stream
when it provides that evidence. Do not assume Manabrew has a history-query
command, or that its snapshots encode every required transition. An
external stream lacking a required detail leaves that fact unknown even
if the consumer received the stream from the start. Test this distinction
before enabling inbound external bot play.

Keep the fold incremental. Cache a compact, copy-on-write summary at the
bot root, and apply only the child rollout's new history. A search node
must not walk the full match transcript, construct a presentation view or
render text. Measure delta cost, summary size and node throughput against
the current state-fact rollout baseline.

#### History parity gate

- Drive legal bot rollouts from the decoded PlayerView. For both recipients,
  remove exported derived facts from the reconstruction input, fold the
  recipient-visible history, and compare the normalized result with the
  engine's exported facts at each committed boundary and pending decision.
  Include at least one history-only continuation with explicit summaries
  absent, rather than testing reconstruction without using its result.
- Cover Dragon Whelp activations and expiration, Reverse Polarity's prior
  artifact damage after the source leaves, draws and last-draw identity,
  deaths, tapped-for-ability facts, completed turns and game-scoped damage.
  Add delayed-effect and retained-source cases as their fact families enter
  the ledger. Require an entry and a parity fixture for each new family.
- Compare facts through recipient bindings and their defined multiset
  semantics, not engine allocator IDs or transcript order. Test zone changes,
  copied abilities, simultaneous events, skipped/extra turns, subgame flow
  boundaries and state round trips.
- Test complete replay, checkpoint plus tail, reconnect, duplicate delivery,
  gaps and a first snapshot midturn. Complete inputs must match the export;
  incomplete inputs must preserve unknown coverage rather than fill zeros.
  Compare privacy twins and test artifact damage and activation counts on
  incomplete Manabrew input traces.
- Preserve the reduced-rollout performance baseline. Full-history replay
  belongs at bootstrap or recovery, not at each bot node.

### Verification before cutover

The first test-only increment pins protocol 5.11.2 in the
[boundary ledger](player-view-manabrew-ledger.json). Descriptor checks cover
the PlayerView and client-state envelopes, action fields, decision families,
mode-selection fields and public history-fact families. They require an
entry for a new field or action kind in that scope. Nested state fields still
need an audit; mapping proposals in the ledger do not prove implementation.
The selection prototype consumes a decoded PlayerView, round-trips forced
entry-color modes through standard JSON, and checks original typed commands,
response fences and hidden-deck privacy twins. It rejects an engine-owned
abort until that staging mapping exists. The nonacting entry-color fixture
now checks export/decode parity and emits no actionable external prompt.
Schema 87's shared public subject/authority binding lets that recipient retain
the reconstructible continuation without another decision frame. The ledger
also covers these control fields. Fresh-root tests cover each seat's color,
basic-land type and opponent declarations, plus a public resolution-ability
mode. See the [admission fix](player-view-open-gaps.md#nonacting-entry-value-view-admission).
Full GameViewDto export, the other prompt families and history reconstruction
remain pending. This increment does not enable a live external adapter or
complete the cutover gate.

On Ralph's native CoW worktree, the schema-87 checkpoint passed all 1,495
engine and 376 wire library tests, including five new native admission/root
checks and two new wire corruption/privacy checks. Workspace/all-target
Clippy with warnings denied, workspace formatting and diff checks passed.
The local and Ralph copies of all 21 changed files had matching SHA-256
digests before the final verification. The full compatibility run remains
deferred until the player-view changes finish.

- Type-check and parse exported JSON against the pinned Manabrew schema for
  acting and nonacting seats, hidden cards, reveals and pending decisions.
  Cover supported decision families with fixtures and fail the check when a
  new field or choice lacks a ledger entry.
- Round-trip legal PlayerView choices through the corresponding prompt and
  response into the same typed Vizier command or complete payment selection.
  Check duplicate cards, multi-target limits, cancellation and stale prompts.
  Reject responses outside the original offer set.
- Compare recipient privacy twins after export. Preserve hidden-card
  redaction, disclose no private decklist, and keep prompt `sourceCard` data
  within the same recipient visibility as the state message.
- Add first-snapshot and reconnect fixtures for Dragon Whelp and Reverse
  Polarity. Verify the ledger's historical-information omissions in standard
  Manabrew output. The later inbound-bot milestone must test unknown-state
  handling before external play; these export checks do not claim a lossless
  rules-state round trip.
- Pass the [history parity gate](#history-parity-gate) with explicit summaries
  removed from the reconstruction path. Include the external input-capability
  ledger and the incremental-rollout measurements.

## Current split and reported failure

The frontend dependency pass now has root-bound manual payment-pick quotes
through the recipient worker. The browser caches selected-prefix and
independent next-pick results, validates decision scope and keeps undo local.
The quote uses production cost planners without completing the announcement.
Both quote ports include visible zone-card faces and effective permanent
presentation, with printing inheritance fenced by recipient lineage. Focused
tests cover counted object-cost prefixes and automatic life costs. These UI
quotes request presentation outside the reduced bot rollout projection.
Live delivery, private-default roots and the remaining preview coverage
still require implementation; see the
[frontend interaction handoff](frontend-player-interactions.md).

`crates/vizier-game-core/src/browser.rs` builds `MagicViewSnapshot` with a new
`ViewerProjection` for each connection epoch. UI actions and payment suggestions
use that projection's handles. `GameKernel::recipient_checkpoint` separately
builds knowledge, a semantic reference graph and hidden rights. The graph's
`Context::semantic_seed` creates another search projection. The local payment
worker can bridge its own recipient plan through the trusted game-core host;
hosted players receive only `MagicViewSnapshot` and use the frontend's handle
comparison fallback. The protocol also sends an actionable `DecisionRequest`
beside the snapshot's decision. Neither that duplicate nor a bundled checkpoint
meets the one-export contract.

The internal `PlayerView` now gathers effective name, face, ordered ability and
keyword IDs, provenance and typed text substitutions for visible battlefield
and stack objects under those same handles. Native parity tests cover ordinary,
changed, granted and copied text and private-source suppression. These recipes
now have a versioned recipient-scoped wire contract alongside the view's
client facts, recipient checkpoint and visible decision parent. Its decoder
checks match, recipient, content, handle and recipe agreement, including exact
battlefield, stack, recipient-hand and ordered public-zone bindings. Ordinary
chooser-visible variable, mode and target options now bind to their matching
typed graph continuations: an existing handle in the wrong option list is not
enough. The presented
wire version also carries checkpoint-pinned public seats, deck backs and art
publication identity, with printing assignments checked against face-visible
handles. `GameKernel::player_view_bytes` now assembles these facts under the
same projection. Presented schema 5 also carries match-pinned main-deck and
starting-sideboard disclosure: the recipient's exact lists and the opponent's
sizes by default, or both seats' exact lists under an explicit public-list
policy. The format-policy hash
is pinned with that context, and the policy survives checkpoint restore.
Production hosts do not use this contract yet; choice prompts and
current snapshots still carry server-rendered strings. The dedicated
player-view projection now omits server-rendered battlefield, stack and
trigger-order ability text and host AutoPay suggestions; legacy snapshots
retain them. Presented schema 8 carries candidate-scoped typed trigger-order
recipes using the same text body as visible objects. The importer binds each
candidate's ordinal, ability and visible source to the graph's leading
same-controller trigger group, and requires exactly one recipe per candidate.
The isolated recipient WASM now formats those accepted object and trigger
recipes through the shared `RulesTextRenderer`, preserving token kinds and
copy/grant provenance. The [client text port](player-view-client-text.md)
requires no opponent list or hidden-card hypothesis and runs outside search.
Its current content source is the planner's public cardpack. The shared client
decoder now installs worker-rendered text in its one model under an exact
delivery fence. Lightweight presentation publication and typed choice labels
remain before cutover.
The importer also requires the one visible decision to match the graph's one
typed continuation, rather than accepting an unrelated pending family. It
binds text-word target and domain and tap/untap target and optionality; the
text-word projection no longer shows a non-chooser the actionable decision.
The importer also binds ordinary and constrained-untap object-choice candidate
order, resolving multi-object and opening-bottom group kind, limits, order and
candidates, and the selected object handles in public prior group choices.
The UI shows only current-stage public prior choices; the graph retains all
earlier choices needed for resolution. The importer therefore checks that
displayed selections occur in graph order, not that the lists have equal
length. Schema 88 binds the subject of each retained group answer as well as
its selected handles. Export and fresh-root admission rederive those subjects
through the production plan. The importer checks displayed player labels and
rejects subjects absent from the graph's participants.

The 26 September checks pass 1,531 engine, 376 wire, 116 game-core and
43 client library tests, plus the retained client transcript. Regressions
reject forged player labels and subjects in both group and discard-placement
continuations. Workspace/all-target Clippy, structure and formatting pass.
Web typecheck, 228 ordinary tests and five artifact-backed consumer tests pass;
the retained browser game completes six actions in 0.482 seconds.

Retain the Linux schema-88 recipient module and native fixtures under
`target/player-view-prior-subject-20260926`. The module has 14,130,756 bytes,
SHA-256 `f92db6f7eed83b8f32b8848f7f7bd09249772e2ef2bd736dafa8e1e3330febc4`.
Native/WASM search, payment, sacrifice metadata and seven-step client decoder
parity pass. The small search root remains 1,991 bytes, with 5,570,560 bytes
of root memory and 6,881,280 after search. These checks do not establish
dense-position throughput or complete graph coverage. Cardpack compatibility
remains deferred until the goal's changes finish.

Public spell and target facts remain in the ordinary projected state.
The recipient graph also carries chooser-visible variable, target, mode and
payment continuations for casting, activated and resolving abilities, and
chooser-visible object selections during resolution. Schema 43 binds a
chooser-owned library search's temporarily inspected cards by recipient
handle and definition without sending library positions; an independent root
matches them to sampled library cards and validates the candidate set rather
than physical object-ID order. Search options use definition-first order so
the option list does not mirror a library's physical construction order.
The player-view importer now includes these temporary handles in its one
identity map and checks their visible definitions and object-choice options.
Selected announcement references, target candidates and mana sources bind to
recipient handles. Schema 44 also binds a resolving text-word choice to its
visible target and typed domain, with fresh-root production revalidation.
Schema 45 binds a resolving spell's forced mana-ability choice to visible
land handles and ordered prior selections. Schema 46 binds ordinary resolving
tap/untap choices to a visible target, but not turn-untap history.
Schema 82 additionally carries the exact currently offered forced mana
activations, after prior selections. The player-view importer binds each
offer ID, source, ability ordinal and mana kind to that graph list, and a
fresh root checks that list against its reconstructed production decision.
Schema 83 carries a suspended payment's currently offered mana activations,
effect-mana permissions, sacrifices, eligible floating-pool units and
cancelability separately from its staged history. The importer checks their
recipient handles and offer IDs; the fresh root rederives the legal offers.
Schema 85 carries the typed unpaid cost from the same engine calculation as
the displayed payment decision. The importer compares both, and a fresh root
rederives the cost after staged selections. Textual offer labels still need
typed client-side presentation parity before cutover.
Schema 84 canonicalizes opening-bottom candidates by recipient handle. The
choice remains a set of hand cards, not an engine object-ID or hand-order
fact; fresh roots validate that set and keep their own production order.
Schema 47 binds resolving multi-object choices when all source and candidate
objects already have public or chooser-hand rows; it does not disclose other
private-zone candidates. Schema 48 adds Balance's earlier selections when
every referenced object is public or in the chooser's hand; an opponent's
private-hand history still leaves only the pending marker.
Schema 49 reconstructs trigger ordering when the complete ready queue has
recipient-visible sources and captures; trigger and event allocator IDs stay
local to each root. A hidden or mixed-stage queue still leaves only the
pending marker.
Schema 50 reconstructs optional turn-untap choices and preceding skip-turn
answers when every referenced permanent is recipient-visible. Fresh roots
rederive each replacement option and validate the untap cursor; private
cleanup-discard history still leaves only the pending marker.
Schema 51 also reconstructs the preceding constrained-untap object choice
when its source, candidates, prior choices and skip-turn answers are
recipient-visible. The fresh root validates the production untap limits before
offering those candidates.
Schema 52 reconstructs the preceding public skip-turn replacement prompt,
including ordered visible options and earlier skip answers. The recipient
answer adapter now carries both choosing a source and declining the offer;
these are rebound to each root's local option IDs before submission.
Schema 53 reconstructs an opening-hand bottom choice from distinct handles
in the chooser's visible hand. Hand order and object-ID order are not rules
facts. The view publishes candidates in recipient-handle order; the fresh
root rederives the candidate set and count from production mulligan state,
then uses its own object IDs. The opponent sees only a pending marker.
Schema 54 reconstructs Game of Chaos's public repeated coin-flip decision
without copying authoritative RNG. The stake, target, controller and visible
spell are bound in the chooser graph; Boolean answers now reach recipient
search and reduced rollouts.
Schema 55 records the active stack-resolving object as a recipient-bound
reference, shared by all pending continuations rather than synthesized by
each one. Fresh roots install a live resolving object as initial state, or
start resolution on the reconstructed source just before its production
zone transition turns it into last-known information. The latter path is
covered for a single departed spell; snapshots needing multiple captures of
one incarnation remain unsupported.
Schema 56 binds effect-mana sources retained by a suspended payment to
creation-ordered graph-local effect handles, including repeated use of one
source. Fresh roots revalidate each staged life payment against their own
effects; no production effect allocator ID crosses the recipient boundary.
Schema 57 also retains selected floating mana as unit indices into the
payer's ordered graph mana pool, with one entry per mana spent. A fresh root
revalidates each staged selection; it does not infer spending from pool order.
Schema 58 retains the paid mana ability's selected activation and optional
triggered-mana set in payment and variable-choice continuations. Its source
and trigger sources use battlefield handles; the fresh root checks the ability,
output kind and explicit trigger choices against production rules. Focused
fresh-root tests cover an any-color paid source and a variable-cost source.
The paid-Island/Snowfall fixture also checks a selected optional trigger
through native root reconstruction and payment completion, including its
restricted mana and rejection of a forged trigger source.
Schema 59 binds the first direct spell-damage prevention-order choice when
the cursor has no evaluated, mana-boundary or earlier prevention history. The
fresh root rederives the private damage proposal through the production spell
resolver, then matches the affected recipient and ordered visible options.
Evaluated, combat, mana-boundary and repeated damage choices still need their
own continuations.
Schema 60 binds the first chooser-visible draw-replacement prompt to its
drawing player and public option sources. A fresh root rederives the production
draw-replacement options before accepting the choice. Chained draw answers and
evaluated draw effects still leave only the pending marker.
Schema 67 also binds a first draw-replacement prompt caused by a visible top
stack spell. Its fresh root runs the production spell resolver and checks the
resulting choice; ordinary turn draws likewise run the production turn advance
instead of constructing a cursor from option sources. Schema 68 carries
bounded earlier answers with their explicit draw occurrence and public source,
when this recipient made every earlier choice. A fresh root replays those
answers through production before checking the current prompt, covering the
second draw in a two-draw spell. Schema 69 additionally retains another
player's earlier answer only when they paid for a public revealed-draw denial;
the drawing player can then reconstruct their later draw choice without
receiving that player's private decisions. Other multi-recipient answers and
state-changing evaluator prefixes remain coverage gaps. The production cursor
labels some spell draws `TurnBoundary`, so the exporter uses the visible top
stack spell, not that label, to bind origin.
The draw boundary now stages revealed draws in occurrence order: a denial's
life payment and library-to-graveyard move precede any later kept draw, and
each kept draw gets its own reveal observation. This removes the authoritative
and fresh-root `ZoneChange` fault for deny-then-keep, rather than moving all
denials ahead of draws and changing their event order. Other evaluated draw
prefixes remain coverage gaps.
Schema 70 binds the one library card temporarily revealed during an open
draw-denial offer, including for the nonacting drawing player. It carries that
card's recipient handle, definition, owner and current depth, but no neighboring
library row. The root sampler pins only that visible position, and the fresh
root checks that production reveals the same card. Schema 71 also keeps the
distinct cards revealed earlier in the same uncommitted multi-draw request,
and keeps the current card visible while the drawing player chooses another
replacement after the life-payment offer is declined or unavailable. It pins
only their original library depths and rechecks the production reveal
sequence. These temporary facts vanish when the request commits; the
committed reveal and draw observations then update ordinary recipient memory.
An earlier card remains in the view even if the next draw has no library card
but still has a replacement choice; there is then no current reveal.
Schema 72 commits a public reveal when the exposed draw is skipped and the
card remains in the library. Its positioned card stays visible under a
durable object-knowledge grant, and the recipient graph binds that row without
publishing hidden neighbors. Policy-visible library positions, such as a public
top card, use the same graph row without needing an individual grant. Cards
known only as library members are not
listed in positional UI order. Reveals remembered across other reconnect
gaps or after a different pending transaction still need separate
recipient-memory coverage.
Schema 70 also binds cards actually shown in another player's hand, such as
under Zur's Weirding, without exporting concealed neighbors. Sampling accounts
for those visible definitions; schema 86 canonicalizes the bound rows by owner
and handle instead of preserving their incidental display order. Own-hand rows
remain in their existing recipient-hand field.
Schema 61 extends the first damage-order continuation to combat damage. A
recipient-bound assignment preserves the attacker's ordered damage divisions;
the fresh root replays that command under the attacker even when the defender
chooses prevention order. Automatic combat-step damage has a separate subject.
The root checks the affected recipient and every prevention option against
production. Earlier prevention answers, evaluated damage and mana-boundary
damage still leave only the pending marker.
Schema 62 binds the ordinary turn-boundary hand-size discard to the chooser's
visible hand. Schema 86 canonicalizes the graph's own-hand rows and the
cleanup-discard candidates by recipient handle, and visible other-hand rows
by owner and handle; none of these sequences is a game fact. The importer
binds a viewer-local presentation order by owner, handle and definition,
and an independent root compares the candidate set while
recomputing the hand-size restriction and exact discard count. Opening-bottom
candidate membership is likewise unordered, though the chosen bottom order
remains a rule choice. The opponent sees only a pending marker.
Two 300-decision games using selected ICE, LEG and FEM cards now check both
recipients at each decision. They rebuilt 1,174 recipient roots and resumed a
cleanup choice through an independent root. The tests permit a bare pending
marker only for the nonacting recipient. These decks cover a small part of the
supported pack, so this audit cannot certify the cutover graph.

Bug report `2b14575e-3d15-42d1-a17e-3def57ec12c1` reproduces against its
pinned engine. Fresh diagnostic projections around the Disenchant cast assigned
Plains handles `[1, 3]` before the cast and `[6, 11]` at payment. Those numbers
come from replay diagnostics, not captured browser frames. Both projections
gave the selected lands the same lineage values, while the revision stayed
unchanged. The spell leaving the hand and the decision replacing action offers
changed handle allocation. Hosted dispatch also advances the view epoch, and
the frontend treats that alone as a changed plan. White Knight, Holy Strength
and Pestilence showed the same diagnostic pattern. A fix that compares numeric
handles or projection-local lineages across epochs cannot establish payment
identity.

## Migration

1. Define the recipient-scoped `PlayerView` and its versioned wire contract.
   Keep one visible-object namespace and one view epoch for game facts, offers,
   choices and payment sources. Put presentation fields on those identities.
   Do not emit a second `DecisionRequest` as a gameplay source. Complete
   recipient-graph coverage for every supported playable position is a
   prerequisite to shipping this contract, not a planner-refusal fallback.
2. Consolidate projection ownership in the engine. Build the recipient graph,
   UI facts and offer/decision bindings from one projection context. Remove
   the second `Context::semantic_seed` projection for a player-view export.
   Carry those live bindings into every reconstructed root instead of relying
   on a fresh traversal to assign the same numbers. Add visible hand-card
   bindings, including duplicates of one definition. A supported UI action
   and its semantic action must resolve to the same recipient identity before
   the host publishes the view.
3. Send this view through the ordinary authenticated match connection in
   hosted and local games. The client kernel owns version negotiation, ordered
   delivery, reconnect and stale-view rejection. New clients decode no other
   match-player state export. Retire old matches at cutover rather than keep a
   parallel legacy gameplay path.
4. Give the frontend one match-player port for payment planning in both modes.
   The [client interaction contract](frontend-player-interactions.md) supplies scoped
   preparation and receipt-bound standalone flushing; it does not enable the
   live cutover or remove the coverage and private-search gates.
   The recipient worker reads the current view and returns one complete `Pay`
   selection of offer IDs, including floating mana and any sacrifices; source
   picks stay local until confirmation. The live frontend's Full Control path
   and shared recipient planner port still need the one-export cutover. The
   host binds that proposal to the same view scope, validates it through
   the ordinary command path and journals the result. A command, reconnect or
   newer view invalidates the proposal. Keep Full Control and a manual path.
5. Make payment sampling independent of a private opponent decklist. The
   recipient view may carry a declared list only when match policy discloses it.
   Unknown hidden cards remain constrained unknowns. Ordinary budget expiry
   may return control to manual payment, but missing rule representation may
   not. Never invent a decklist or trust a sampled card as a fact.
6. Remove the frontend's hosted `auto_payment_sources` versus
   `suggested_sources` handle comparison after the common port ships. The
   client planner compares the payment it proposed at announcement with the
   one it can commit, using recipient identities and ability/mana selections.
   It asks for confirmation only when that payment changes.

### Native connection ownership, 26 September 2026

The connection must bind actions and history admission to the exact public
server delivery that carried the view. Revision, projected event and decision
scope can repeat on a reissued view. The private engine fence cannot identify
which delivery the client answered after the host has issued a replacement.

`PlayerViewSession::observe` takes the server's allocated delivery sequence
and retains it with the projection and private fence. It rejects zero or
non-increasing delivery numbers. Responses echo that sequence through optional
tag 3, `player_view_delivery`, on `ClientCommand` and `ClientDecision`; view-mode
responses require it. Legacy sessions omit it. The client derives it from the
same frame as `AcceptedPlayerView`, without another projection or private clock.

The shared client retains that receipt in a pending request's serialized payload
through retry and reload. It does not replace the original receipt with a newer
view's receipt. Restoring a view-mode pending request without its original
receipt fails rather than guessing a binding. The transport owner must handle identical accepted requests
through ordinary idempotency before treating them as new view-scoped actions.
Unsent inputs need a current accepted view. Disconnect, sequence gaps, reload
and invalidating receipts expire that admission. These fields add transport
fences; they leave deployed protocol 1.1 and engine/client schema numbers intact.

The native regression reissues byte-identical public views and rejects the old
action scope. Failed publication revokes admission without consuming a sequence
or installing handles. Client fixtures cover command and choice echoes,
disconnect/gap/receipt expiration, exact retry payloads through reload and u64
deliveries above JavaScript's exact range. The SDK scope includes the decimal
delivery so cached proposals expire on identical redelivery too. Production
transport and worker history installation remain pending; the
[containing history codec](player-view-history-reconstruction.md#containing-history-wire-admission-26-september-2026)
now admits bounded evidence with the actual delivery.

The trusted host can now retain a `PlayerViewSession` for each authenticated
connection. `observe` stages the existing player-view projection, builds both
client and recipient facts through that projection, and installs its handles
only after the complete presented view encodes. A failed export revokes command
admission and leaves the previous identity map intact. The fixture-oriented
`GameKernel::player_view_bytes` shares the same constructor but starts a fresh
namespace; transports must use the session owner rather than that helper.

`prepare_action` requires the public scope of the issued view and binds the
recipient action through its retained projection. The host still validates,
journals and dispatches the resolved command through the ordinary command
owner. A choice resumes its continuation parent's command ID. Invalid input
does not advance the issued projection or mutate the host.

The host also retains a private `PlayerViewFence`: match/content, revision and
event counters, the current in-flight decision ID/revision, and boundary-work
progress counters. Capturing and comparing this fence takes constant work;
it does not clone a checkpoint, hash hidden state or construct a projection.
Choice stages can advance without committed events, so a revision-only fence
cannot protect responses to an issued view. The public response scope includes
the choice's existing ID, revision, subject, authority and continuation parent.
Cancel-and-reannounce must not rebind an earlier answer to a new parent. The
client's view-mode scope must retain that parent from the accepted PlayerView.
These fields add no player
fact or new response form. The Manabrew adapter can bind these public fields to
its `promptId`; the private host fence never leaves the match player.

`PlayerViewSession::new_with_history` now fixes history mode for a connection.
The trusted host supplies its established projection, native bindings and
recipient-permitted checkpoint. `observe` retains a journal-free replay state,
locates the next native tail with a binary lookup and captures at most 64
committed batches within the aggregate 1,024-record/input bound. It admits the
fold and containing view before encoding, then installs the source and handles
after encoding succeeds. Empty captures keep the recipient history head intact;
choice-only redelivery still carries a new actual delivery and decision scope.
Failure revokes the current action/history proof without consuming the delivery
or changing source state. This mode has no plain-root fallback.

This native owner does not enable hosted or local view mode. The authenticated
wire route and ordered reconnect handling remain.
`PlayerViewSession::from_native_checkpoint` now starts a fresh native
owner from the authoritative compact history, including a midgame position
restored without its old journal. It shares the graph's reference disclosure
policy, masks unavailable optional references and rejects missing required
identities. It allocates chronological stream turn anchors and caps facts at
1,024. Its explicit checkpoint establishes compact-family coverage; it does not
claim observation of game start or prove primitive reconstruction. The first
issued view must reconcile that checkpoint. Reconnect or identity rotation
requires the transport to allocate a new epoch and replace the receiver through
its trusted lifecycle; an existing receiver still rejects the new namespace.
The next section records the shared client decoder. Knowledge and history
retain separate cursor heads; the containing view binds the history head
through its checked bridge and actual issued delivery.
Complete graph coverage and private-default planning remain cutover gates.
Bot rollouts still use reduced search/evaluation projections.

Ralph passes 134 kernel, 1,582 engine and 400 wire tests, strict
workspace/all-target and WASM-target Clippy. Structure and formatting pass.
Session tests cover retained handles after a land leaves the hand,
Fireball's uncommitted choice transition, foreign/stale input, failed-export
admission, a recipient-worker whole Pay through ordinary dispatch, private
composition twins, reconnect epochs and cancel-and-reannounce parent fencing.
The payment fixture uses an explicit
public-list policy; it does not certify private-default planning.

`PlayerViewHost` now owns at most 128 native connection sessions in resident
WASM. Its optional ABI-10 extension, version 1, opens a trusted checkpoint owner,
observes at the transport's actual delivery, prepares an explicit recipient
response and closes the owner. Tickets stay at the host. Opening requires a
nonzero epoch greater than that host's previous allocated epoch; rejected opens
consume neither ticket nor epoch. Close releases one owner's replay state.
Invalidation keeps high-water marks so stale selectors cannot name a replacement.

Contiguous successful resident advances preserve sessions while expiring their
old private fences. Explicit restore/create, a resident-cache miss and failed
operations that discard the resident invalidate its sessions. Malformed or
rejected observation revokes that owner's proof without changing another owner.
The native observation path checks its 16 MiB encoded-output bound before
installing source, fold or projection. The host prepares responses through
the exact issued delivery and retains the full scope; it does not reconstruct
scope from current state. Actor/command identity and explicit action bounds
precede decoding. The deployed ABI 10, schema 7 and recipient ABI 7 remain.

The current cohort registry shares `GameCoreHost` instances across matches.
Live PlayerView delivery must retain a match-affine instance instead.
`GameCoreHost.fork()` shares compiled code and pinned content but allocates
independent mutable WASM memory and connection owners. The production route
still needs to adopt that lifecycle and measure its memory cost. Authentication,
epoch allocation, fresh receiver replacement, ordered frame/outbox ownership
and actual authenticated delivery remain gates. The browser preparation cache
now forwards exact receipts and replaces used owners through its trusted
connection lifecycle. An encoded native
view does not establish successful transport delivery. Neither port enables a
per-position legacy fallback or starts a deployment/SDK publication.

The native ownership tests cover two independent recipients, exact delivery
selection, stale fences after dispatch, failed-publication retry, capacity,
ticket/epoch reuse refusal and output-bound rollback. The Linux fixture uses
ordinary creation and a public-list policy; it compares both seats' roots,
actions and features through independent recipient consumers. It does not
certify private-default planning or complete decoded-rollout parity.

The native owner now also provides checked enclosing-frame publication through
`PlayerViewHost::publish_frame`. It encodes one `PlayerViewPayload` inside the
existing private `BrowserDelivery`; revision, projected event and epoch come
from the retained root. Full public-envelope validation, the 1 MiB frame limit,
private output bound and next-sequence check precede installation of captured
history, handles and delivery. Failed framing leaves the successful source
available for same-delivery retry and revokes action admission. The optional
WASM export and `GameCoreHost.publishPlayerViewFrame` preserve the deployed
ABI/schema and detect older modules without raw-view or legacy fallback.
The [history tracker](player-view-history-reconstruction.md#enclosing-frame-publication-26-september-2026)
records the rollback, both-client/worker and native/WASM frame probes.

The Worker now has bounded durable output storage in an opt-in migration/test
profile. It enqueues encoded frames in the journal/checkpoint/cursor transaction
and sends after commit. Production must adopt this profile with authenticated
ticket-to-route ownership and match-affine native instances. Failed durable
enqueue requires owner closure and fresh reconnect. The outbox refuses cursors
outside the exact SQL/Number range; native and client ports retain full u64
values. Framed encoding alone does not enable hosted/local view mode or certify
full graph/private-default coverage.

`PlayerViewHost::prepare_browser_input` now binds the public client command and
choice forms through the issued view. The owner retains that already-built view
by move, once per connection; public binding reads its offers and prompt without
building another graph or traversing a fresh projection. Bot rollouts retain
their reduced representation and do not clone connection-owned UI/history.
The optional ABI-10 public-input port and `GameCoreHost.preparePlayerViewInput`
return private resolved dispatch bytes for the ordinary journal. Older modules
must refuse this operation. The host handles durable identical-input retries
before fresh-input admission.

Admission checks the trusted connection, actor and epoch, match identity,
revision, projected event and exact delivery receipt, plus the current private
fence. A choice must answer the current prompt kind, ID, revision and parent.
The authenticated viewer must hold choice authority; command metadata preserves
the prompt's subject, which can be another player. Component choices resolve
recipient ordinals against the retained view and current private candidate set.
Payment responses accept whole `Pay` and cancellation. The unified port refuses
engine-side `AutoPay` and retired incremental forms; the client planner selects
the resources before submitting whole `Pay`.

The transport must allocate unique delivery sequences across reconnect epochs.
Public input echoes a delivery receipt but does not carry the view epoch. The
default production cohort resumes at the client's acknowledgement plus one,
which can reuse an unacknowledged publication sequence. The migration profile
starts at the durable issued high-water instead. Ack pruning and byte eviction
preserve that cursor. The pinned PlayerView client accepts a forward Welcome gap
during reconnect, validates the unchanged session and waits for a fresh root
before admitting new actions. Pending retries retain their original receipt.
The [SQL and client checks](player-view-history-reconstruction.md#durable-output-and-snapshot-resume-26-september-2026)
cover lost Acks, exact retry and rollback. The
[authenticated Worker profile](player-view-history-reconstruction.md#authenticated-worker-owners-26-september-2026)
now retains a match-affine fork, durable epoch allocator and socket-bound native
tickets. Its Hello/resume, regular input and terminal-work paths frame receipts
and one history-bearing PlayerView through that owner, with durable enqueue
before send. Real native/client/recipient WASM checks exercise these Worker
methods with SQLite and mocked sockets, including cross-connection payment,
lost output, restart and transaction rollback. The
[trusted service fanout increment](player-view-history-reconstruction.md#trusted-service-fanout-26-september-2026)
now publishes service commands and completed work through those same owners,
preserving epochs and browser input cursors. Exact service retries do not
republish; original browser commands receive their completion receipts. Native
continuation or SQL failure requires fresh resume from durable state. Autopass
policy migration and split-authority full-game coverage remain. The
[local socket and Chrome preparation gate](player-view-history-reconstruction.md#local-socket-and-browser-preparation-26-september-2026)
now passes with the real client/recipient WASM and shared browser session. It
covers payment previews/comparison, origin completion, lost initial/rotated
Welcome, exact retry, reload, authentication refusal and service Pass fanout.
The shared payment
port permits its bound pending parent and fences duplicate submission; initial
handshake loss requires a fresh kernel/identity through `onLost`. Deployed
networking/hibernation and full graph/private-default/history parity remain
cutover gates. The
[local IndexedDB profile](player-view-history-reconstruction.md#local-indexeddb-transport-26-september-2026)
now shares the native owners and has real-WASM worker/input/recovery tests.
Local concession now uses private native preparation and durable fanout through
the same owners, including explicit receipts for an interrupted browser command.
Its bot paths, fresh-game/private admission, browser worker/storage and
branch-reconnect proof remain before local cutover. Production does not select
either migration profile. Passing a fresh epoch
cannot protect an old payload if the transport reuses its receipt.

The [recipient action bridge](player-view-history-reconstruction.md#recipient-action-client-bridge-26-september-2026)
now maps a search answer through the client kernel's accepted typed offers and
prompts. Bots must use that port with the accepted delivery, then wait for the
host's next view before binding another answer. The opt-in local profile now
uses [accepted-view bot delivery](player-view-history-reconstruction.md#local-bot-accepted-view-delivery-26-september-2026).
Its search worker reads the same client export and submits the first semantic
answer through this port. Policy workers derive their UI model from that export
and plan automatic mana payments in the recipient worker. The
[selected-pick planner](player-view-history-reconstruction.md#selected-pick-payment-completion-26-september-2026)
preserves manual costs and sources in one whole Pay. The
[built-in policy preparation](player-view-history-reconstruction.md#built-in-policy-preparation-26-september-2026)
supplies same-root affordability without host hints and chooses complete
counted costs at an open payment. The
[provisional object-cost walk](player-view-history-reconstruction.md#provisional-object-cost-preparation-27-september-2026)
now compares those costs with mana in the shared production planner.
Its Linux/browser checks pass. Remaining payment-family coverage, private
admission and complete full-game coverage remain gates.

The [history tracker](player-view-history-reconstruction.md#public-input-binding-26-september-2026)
records the real-client and native/WASM input tests. These ports preserve
deployed schema numbers and add no Manabrew prompt/response or fact family.

The web suite passes 232 tests and typecheck, with 44 optional artifact tests
skipped. Two isolated Chrome contexts complete the retained fallback game
with six actions in 0.368 seconds. That browser check covers legacy
compatibility, not live PlayerView delivery.
Five browser consumer tests also pass with the final recipient module,
including the visible-face and premium-printing quotes.

The fresh Linux recipient module passes native parity, ABI/envelope/graph
version checks and stale/private-input rejection. The small search fixture
exports a 1,991-byte view and uses 5,570,560 bytes at the root and 6,881,280
after search. Successive WASM checks quote the Forest prefix pair in
20.36–48.19 ms and the Lotus pair in 7.47–20.33 ms. The final check renders
text in 3.43 ms and prepares the offer batch in 59.82 ms. These shared-host
wall times do not establish dense-position or bot-throughput performance.
The artifact is 14,147,004 bytes, SHA-256
`d37e9a62977eeb12e24702cc469fdb845e07d8cc221b4bbb52a09c855bc4e0ef`.
Retain it and the fixtures under `target/player-view-session*-20260926`.
Cardpack compatibility remains deferred until the goal's changes finish.

### Shared client decoder, 26 September 2026

The client kernel now offers an opt-in `PlayerView` transport, capability 3,
using server payload tag 23. The payload carries the original root bytes.
The decoder validates public presentation and scope, then calls the same
`MagicClientState` render mapper as the retained legacy path. It emits
`AcceptedPlayerView` with those bytes; the browser session passes them to
`acceptPlayerView` and its recipient worker. Unknown additive wire fields
survive this path. The lightweight client protocol generates the public
PlayerView and opaque checkpoint envelope without importing engine state or
cardpack code.

The client pins transport mode across reload and rejects legacy snapshots,
separate decision requests and terminal-state payloads in view mode. It reads
the choice's parent from the view, including parents another participant
initiated. Browser scopes include that parent as decimal u64 text and the
projected event. A receipt updates command bookkeeping; the next view updates
the rendered decision. A receipt that retires the issued scope expires browser
preparation until the next view arrives. An owned request remains pending if
the resulting view arrives before its receipt.

Presentation admission checks the public envelope; the recipient worker still
owns opaque family decoding, content validation and UI/graph binding. The
staging tests do not certify complete graph coverage. Keep production hosts on
their existing whole-session contract until those gates pass. Both transport
routes still need to allocate and retain the native session, deliver the view,
and bind responses through its issued scope. History-stream delivery and
complete text publication remain. No separate recipient fetch or
position-by-position snapshot fallback belongs in this path.

Ralph passes strict workspace/all-target Clippy, structure and formatting
checks, 38 client tests plus the retained transcript, and 57 server tests
(four server tests remain ignored). The protocol's 31 reflection tests pass
after updating its stale schema-41 reconnect fixture to the current schema 42.
The native game-core integration test passes the session's same bytes through
client rendering and recipient-worker admission, including Lotus payment
sources; the surrounding 116 kernel and 376 wire tests also pass.

The web suite passes 228 tests and typecheck, with 37 optional worker tests
skipped. Two browser contexts finish the retained legacy game in 0.516 seconds.
The Linux client WASM passes the retained ABI/transcript checks and five
native-parity steps from a real 1,407-byte payment root. Its artifact under
`target/player-view-decoder-20260926/client` is 1,469,934 bytes, SHA-256
`4c75d86c86bca6b87bbfa1213fba9120f3e244e2c43a6df20499cf2918bfdb25`.
These fixtures cover decoder and worker delivery, not hosted/local cutover
or a dense-position performance gate. Keep cardpack compatibility deferred.

The rebuilt Linux recipient module also passes native payment/search parity,
ABI and stale/private-input rejection. Five consumer tests pass against this
artifact. Its SHA-256 is
`c68a2c62682a6ccdadfca7d7eaab1008132747d4e1a77c1fa5e0218c9a359dac`,
retained as `target/player-view-decoder-20260926/recipient.wasm`. The small
fixture reports a 1,991-byte root, 5,570,560 bytes of root memory and 6,881,280
after search. The shared-host run quotes the Forest pair in 16.25 ms and the
Lotus pair in 6.76 ms; these samples do not establish a performance improvement.

### Scoped client text integration, 26 September 2026

The shared client decoder now binds recipient-worker object and trigger text
to the exact accepted delivery, then updates its one Rust render model.
Preparation and formatting share one worker load; late or malformed text
cannot update a replacement view. The client derives a conservative typed
recipe key for ordered source rebinding, independent of prose availability.
Read the [ports and verification](player-view-client-text.md#decoder-integration-checks-26-september-2026).
This closes the decoder/formatter connection, not the hosted/local transport,
complete admission, lightweight presentation publication or choice-label gates.

## Bot-view v1 milestone before strength work

Freeze the bot-consumable `PlayerView` contract now, before completing the
recipient graph or live transport. `MagicView` is the existing projected client
state and remains the `PlayerView`'s client component. The bot consumes the
same decoded `PlayerView` as the UI and interaction code; do not introduce a
second exported bot observation. A bot-strength worker can use covered,
recorded positions after this handoff. Full client cutover requires complete
current graph facts/actions and reliable private-default payment preparation.
General private-deck search follows the [separate search milestone](player-view-cutover.md#main-integration).

Build the search evaluator's input from recipient-permitted facts in that
view. The current `SimulationEvaluationObservation` contains a `MagicView`
and extra rule-derived facts, while `bot_search::features::Encoder` reads it
directly. Audit each extra fact against `PlayerView.client` and its recipient
families. Add any missing fact as a typed field in the same player-view
Protobuf contract, with one canonical owner; do not duplicate existing life,
board or action facts in a bot-only payload. The bot reads view offers and
choices through their recipient handles. Internal rollouts use the reduced
search/evaluation projections and the same feature semantics, without
serializing a full presentation view at each node. Keep sampled hypotheses
separate from observed facts.

Use additive Protobuf evolution for new card mechanics: typed optional or
repeated fields for new facts, `oneof` alternatives for new choice forms, and
reserved tags for removed fields. Bump the player-view/client schema or the
relevant recipient capability when a field changes required semantics; a
decoder must reject a missing or unknown requirement instead of treating it
as an ordinary absent value. The player-view envelope and current fields keep
their meanings as capabilities grow. `RecipientCheckpoint` already names
independently versioned families;
keep its internal graph version separate from the client and bot feature
contracts. New cards using existing typed operations should add cardpack data,
not fields. A new mechanic may extend the Protobuf contract and graph without
forcing a new model feature. A change to token families, buckets or embeddings
does change the fitted feature schema and requires a new model identity.

The handoff gate needs a documented `PlayerView` field and capability contract,
one feature extractor used by the bot and training capture, and fixtures for
acting and nonacting recipients, pending choices, hidden reveals, and retained
history. Native and WASM decoding must produce the same features and action
mapping. Privacy-twin states must yield the same features; allocator order and
view-epoch changes must not change them. Pin the feature schema, cardpack and
format/pool context to corpus records and model weights; reject incompatible
artifacts. Keep dense `CardDefId` values pack-scoped and map cross-pack data by
stable content identity. Measure root bytes and construction cost, plus rollout
CPU time, allocations and memory against the reduced-projection baseline and
[node-throughput budget](bot-node-throughput.md). The bot-strength worker can
then work on the covered fixture domain. Broader search waits for its graph
constructors and private-default sampler. Live bot commands use the single-view
transport; a bounded legal-offer policy may ship under the
[cutover plan](player-view-cutover.md#c3-single-view-delivery).

### Bot-view field ownership

The bot-strength worker should read one decoded `PlayerView`. These fields are
the v1 feature and action sources:

| Input | Owner in `PlayerView` | Bot use |
|---|---|---|
| Life, turn, zones, battlefield, stack, terminal state | `client` (`MagicView`) | Public board and outcome features |
| Acting seat, offers and open choices | `client` plus `decision_parent` | Choose recipient-handle-bound actions; preserve the pending command |
| Known private cards, remembered facts and legal continuations | `recipient` checkpoint families | Build hypotheses and validate search edges |
| Settled creature size, keywords, blockers, untap behavior and other permanent classes | `evaluation`, keyed by the same battlefield handles | Build root evaluator tokens; rollouts use the reduced evaluation projection |
| Starting lists, format policy and disclosure | `deck_context` | Condition known composition; sample an undisclosed opponent without reading its true list |
| Names, deck backs, art and text recipes | `presentation`, `text_recipes` and `trigger_text_recipes` | Display only; no evaluator or legality feature |

Presented bot-consuming views must carry `evaluation`. The wire decoder
requires one row for each visible battlefield handle. Presented
schema 8 and internal schema 5 name this requirement; a decoder for an older
schema must not treat a missing report as an empty battlefield. The recipient
checkpoint's family capabilities remain separate from these view schema
numbers. Dense definition IDs belong to the pinned cardpack; a corpus or model
that spans packs needs stable content identities before remapping them.

The learner now writes corpus header `VZLC-06` and linear weights header
`vizier-linear-v2`. Both carry feature schema 2, cardpack hash, format-policy
hash and legal-pool hash. The loader compares all four before reading rows or
weights. The current self-play program runs without a format policy and treats
the whole playtest pack as its pool, so it records a zero format hash and uses
the pack hash as the pool hash. Hosted formats need their own pins. Historical
V5 corpora and V1 linear weights lack this context; the learner refuses them
until someone supplies an explicit, reviewed migration for known-compatible
files.
Feature schema 2 attributes visible permanents and stack spells in the
opponent-composition estimate to their owners. Control changes no longer move
a physical card between deck estimates, and stack abilities contribute no
card evidence. Schema 1 weights and corpora cannot load under this feature
contract.

### Bot-view fixture evidence, 24 September 2026

The played Unlimited fixture encodes a 1,008-byte recipient checkpoint and a
1,987-byte presented `PlayerView`. The search kernel derives a 152-byte root
feature payload from the decoded view. Native and WASM kernels produce the
same feature bytes and search response, and the chosen action dispatches in
the live engine. The browser wrapper reads the same tokens. Tests compare
view-root tokens with the reduced evaluator for acting and nonacting seats,
pending draw-replacement choices, public reveals and retained turn history.
A paired battlefield fixture reverses two creature allocations; internal
object IDs change while the feature multiset stays the same. View-epoch and
private-deck twins cover the other feature invariants.

Ralph ran [the root-load bench](../scripts/bench-recipient-root-load.mjs)
for 101 alternating loads of each root in one warmed WASM instance. The
timer excludes input copying. The legacy checkpoint took
0.10 ms at p50 and 0.25 ms at p95; the `PlayerView` took 0.40 and 0.68 ms.
Both roots held 5,570,560 bytes of WASM linear memory after warmup. Eleven
native debug fixture runs put view construction and encoding at a 9.3 ms
median, and view loading at 2.7 ms. The root extractor runs once per loaded
view; rollout nodes use the reduced evaluation projection.

Ralph built the uninstrumented release `search_node_bench` at the pre-view
commit `24b0e39bc6` and at `97e4e40768`. Three alternating `wide`
`node-loop` runs per version measured 384 versus 388 microseconds per node
at the median, with 31,724 versus 31,768 KiB peak RSS. Separate allocation
builds counted the same work in both versions: 18 fork, 35 transition, 494
projection and 170 key allocations. Fork, transition, projection and key
allocated 39,012, 52,268, 83,883 and 67,808 bytes in each build. The
measured node and RSS differences sit within run-to-run spread. The
bot-strength worker can use this view contract on covered positions. The
recipient kernel now prepares each format's coarse composition shape from
its pinned pack-defined pool, excluding ante-required main-deck cards in a
non-ante match. The root encoder uses that shape for an undisclosed opponent.
The fitted evaluator can use the same prepared summary during rollout and
training capture; both must pin the format and pool identity.
Without the pool artifact, a private format view still loads but yields no
bot feature bytes; callers cannot substitute the pack-wide self-play shape.
This bucket does not estimate deck prevalence or replace the unknown-deck
posterior.

### Bot self-play on the view, 25 September 2026

Native self-play (`bot_learn`) now consumes the decoded `PlayerView` end to
end: each searched decision exports the actor's view, crosses the wire
codec and searches the view's recipient checkpoint with its disclosed
lists, and no step is replayed from an earlier view. The host binds the
chosen steps with `MagicEngine::player_view_dispatch`, through the
projection that issued the view's handles; `semantic_dispatch`'s second
traversal numbered objects differently and was refused on the first land.
Roots install retained snapshots as recorded, and a root's position key
covers whether each binding is live. Over 56 full roster games two failed,
both on one graph gap: Cockatrice's block trigger on the stack captures
the creature it will destroy as a live object, which the export's
trigger-capture check rejects. See the
[learning record](bot-learned-search.md#self-play-from-the-player-view-25-september-2026).
The branch now admits that linked combat-block capture and tests a live
Cockatrice position through both recipients' fresh roots. Roots also sample
private bindings for an opponent's redacted draw facts, without exporting
those card identities. The focused cases pass on Ralph; the full-game probe
was stopped before completion, so its original 56-game result has not been
remeasured.

## Cutover blockers in today's code

Classify the coverage gaps below against [C1-C6](player-view-cutover.md#acceptance-contracts)
and record current dispositions in the [blocker ledger](player-view-cutover.md#main-integration).
Missing current facts, actionable continuations, payment behavior, privacy or
delivery still block release. General future-root execution and probability
modelling have their own post-cutover search gate.

The reference graph now reconstructs chooser-visible spell and ability mode,
variable, target and payment choices, including a casting spell while its
card remains in hand, activated abilities with a bound source and ordinal,
and resolving stack abilities. Entry declarations carry chooser-permitted
scalar history, and payments retain mana abilities the chooser has selected
so far. Resolving spell and ability object selections retain chooser-visible
candidate and prior-selection handles when those objects are already bound in
the view. Schema 43 covers chooser-owned library inspections. Schema 76
covers a Jester's Cap search of an opponent's library: the chooser sees the
candidate definitions during the decision, and an independent root matches
them to sampled cards in that library without publishing their order. The
library owner gets a pending marker. Schema 77 covers Jester's Mask's second
decision: the controller sees the searched library after the opponent moves
their hand there, then chooses three cards through a bound object group. The
other player sees no inspection rows. A reconstructed root enumerates all 120
legal groups and rejects missing or wrong-owner inspection facts. Other
hidden-zone choices and searches whose temporary visibility lacks a graph
representation still need continuations.

Schema 78 covers Transmutation's committed resolution stages. Its inspected
library choice uses the staged-spell candidate rule, not an evaluation-backed
cursor. The chooser's graph binds that choice and the later payment; fresh
recipient roots reconstruct both waits. During root setup, hidden-library
cards are bound from the sampled library prefix, not the public-card witnesses
temporarily above it. Transmutation explicitly reveals the selected card, so
the other player's view carries both that selection and the sacrificed
permanent's public snapshot, but not the payment continuation. The graph
redacts a staged selection when its rule does not reveal it. Compact
checkpoints preserve both recipients' full views across the two stages. This
fixture does not establish coverage for other staged spells or hidden-zone
selection rules. A paired test changes the inspected artifact: the opponent's
encoded views match during the private search wait and differ after the rule
reveals the selected card.

Schema 79 covers a first evaluated source choice on a resolving ability or
spell when the evaluator has only read-only operations before the choice. The
graph tags this continuation and orders public candidates by recipient handle;
the engine's object-ID order can change in a fresh root. A fresh root starts
the production evaluator from the current public state, checks the candidate
set, and resumes the chosen source. Dark Sphere and Reverse Damage tests check
the chooser's root, the opponent's pending marker and the post-choice graph,
then reject a forged candidate order. Choices after state-changing evaluator
work still need their own continuations. We use schema 80 for later scalar
choices in a side-effect-free prefix when one recipient made the earlier
choices. We export the earlier typed answers and replay them through the
production decision command during root construction, then check the
resulting candidates. We fixed the engine stage transition that faulted when
a scalar choice followed another.

Schema 89 also admits linear scalar prefixes containing earlier life-change,
counter-change or tap-state proposals when reevaluation against current state
reproduces the complete retained evaluation. The graph carries a typed prefix
flag and earlier same-chooser answers, not the host's evaluator registers,
instruction cursor or private command state. Fresh roots reconstruct through
the production interpreter, discard the proposals already represented by
current state and validate the scalar domain before installing a fresh local
cursor. They reject a forged prefix flag or prior answer. This traversal runs
at view export/root construction, outside the reduced rollout projections.

The exporter compares registers, captures, work credit, requests and cursor
state, so an earlier life-total query cannot turn its historical answer into
the player's current life. Schema 90 adds a typed public-query observation
at the pinned instruction, with the public controller parameter and integer
result. We admit life totals, hand sizes and controlled basic/snow land counts;
the basic-land subtype must come from a pinned constant. We require a public
controller parameter rather than accepting a derived player register because
its output type looks public. Export includes changed results only and checks
the complete reconstructed evaluation. The production interpreter runs one
instruction at a time during reconstruction and restores each historical
query before arithmetic or captures consume it. This adds bounded evidence
without serializing the private register table, instruction cursor or command.
Fresh roots reject duplicate, reordered, unused, mislabeled and redundant
observations. We still need recipient history with the observed public
baseline and evaluation timing to reconstruct those values from an external
stream; a current snapshot alone cannot recover that evidence.

Nested control flow, result-bearing proposals, earlier
draw/source/damage requests, randomness and earlier choices by another player
remain gaps. Recovery retains the 32-answer bound and permits at most 1,024
interpreter instructions and 16,384 total semantic work units, with at most
128 historical observations; these are admission
bounds, not limits on authoritative play.

The Manabrew ledger now covers each `PendingValueChoice` and
`ScalarQueryObservation` field. Scalar answers
retain their standard prompt/response mapping. An external snapshot lacks
earlier choice/effect progress, so the future inbound adapter needs covered
primitive history or an unknown continuation; the new flag does not add an
external command or certify full protocol coverage.

The 26 September native checks pass 1,534 engine, 376 wire, 116 game-core and
43 client library tests, plus the retained client transcript. The scalar
regressions cover a life effect before a choice, another between two choices,
and an effect after the final choice. Restore preserves life 23 or 28, then
resume applies the remaining gain once; forged prefix/answer reject.
Those schema-89 checks refused a historical life register; schema 90 now
reconstructs its permitted public value. Counter/tap prefix-specific traces
still need coverage.
Workspace/all-target Clippy, structure and formatting pass.
Web typecheck, 228 ordinary tests and five artifact-backed consumer tests pass.
The retained fallback browser probe completes six actions in 0.936 seconds;
it does not exercise live PlayerView delivery.

Retain the Linux schema-89 module and native fixtures under
`target/player-view-scalar-prefix-20260926`. The module has 14,152,824 bytes,
SHA-256 `790e9ceb0b1e5aa3455d82dcd213477d86133e71402b19488b01dc321f1b7c3f`.
Native/WASM search, payment, visible sacrifice metadata, text formatting and
seven-step client decoder parity pass. The small search view remains 1,991
bytes, with 5,570,560 bytes at its root and 6,881,280 after search. Shared-host
timing samples do not prove dense-position throughput. Complete graph coverage
and private-default/live delivery remain gates; cardpack compatibility stays
deferred until the goal's changes finish.

The schema-90 checks pass 1,539 engine, 376 wire, 116 game-core and 43 client
library tests, plus the retained client transcript. The new regressions cover
two historical life queries, downstream arithmetic, public-event recovery with
the evaluator and query summaries removed, and refusal of derived/private
operands. Wire checks reject malformed order, duplication, zero player IDs and
over-limit evidence. Workspace/all-target Clippy, structure and formatting
pass. Web typecheck, 228 ordinary tests and five artifact-backed consumer tests
pass; the retained browser probe completes six actions in 0.585 seconds.

Retain the schema-90 Linux evidence under
`target/player-view-historical-query-20260926`. The module has 14,157,572 bytes,
SHA-256 `866249af3772875e8f6e9b47495c00a31a9a5c22ab044f6b2c984f71d10dd239`.
Native/WASM search, payment, visible sacrifice metadata and seven-step client
decoder parity pass. The small view and memory sizes remain unchanged from
schema 89. Historical-query continuation regressions remain native fixtures;
a dedicated historical-query WASM trace still belongs to the complete parity
gate. These checks do not enable production delivery or close the history,
private-default and dense-position gates. Cardpack compatibility stays deferred.

The simulation knowledge export now reads retained library membership, not
the ordered table rows. This keeps known-but-unordered cards in the recipient
graph while an epoch-bound order grant may display them in order. Search also
retains priority cause and fresh-memory completeness when it drops event
batches; neither field may change merely because a rollout fork omits the
journal. Game-core's semantic tail replay now derives the priority cause and
committed-batch marker from each replayed batch; the exact checkpoint test
passes. The compact private checkpoint carries that metadata and drops the
earlier batch journal. It retains the open command's replay
tail and full deduplication outcomes. Broader pending-state
coverage and a bounded deduplication policy remain.

Schemas 44 and 45 cover resolving text-word and
forced mana-ability choices respectively; schema 46 covers ordinary resolving
tap/untap choices while the turn-untap cursor still needs its own history. A
payment now names all resources in one `Pay` answer, so ordinary play no
longer exposes an intermediate selected-source cursor. Whole-payment actions
now bind offered effect-based mana to creation-ordered graph-local effect
handles, including repeated use, without sorting effects on ordinary rollout
nodes. Recipient search and payment walks now stage those offered sources and
commit them as one payment. The graph also retains effect-based and floating
mana already staged in an ordinary suspended payment, and the paid mana
ability's output selection; other cursor paths may still lack their own
provenance. The one-export
player view now replaces a production offer's allocator `EffectId` with the
same graph-local effect handle used by `Pay`, retaining its offer ID and
rejecting a handle absent from that view's graph. The legacy `MagicView`
export has no such binding and remains outside the unified cutover.
The opponent's hidden-cast graph carries only a generic pending marker:
exporting the hidden hand card, mode options,
payment stage or announced payment choices would violate the recipient
boundary. This is a complete nonacting view of the wait, not an executable
root for that recipient. Other pending transactions may still be only marked,
including ones where this recipient has an actionable choice; those are
coverage gaps. Recipient search currently reaches some decisions by replaying
a prefix from an earlier checkpoint. Before cutover, every supported choice
offered to the recipient needs its bound continuation in the same export.
The bot checkpoint design also records unresolved teams and live snapshot
successors.

The four initial seeded recipient-root audit games found one bare-marker
position: viewer 2 was not the chooser, and the authoritative engine was at a
payment stage. The expanded supported-cardpack audit also reaches nonacting
object-group and target waits. Fresh-root construction rightly returns
`IncompleteKnowledge` for such views; those private stages must not be
exported. The player view now rejects a bare marker when it also offers this
recipient an actionable
decision. For an opponent's hidden cast, a nonacting wait cannot publish the
spell or tentative target/payment choices, nor pretend that the action has
finished. Schema 63 covers the first chooser-visible scalar spell or ability
choice when its evaluator prefix is read-only. The graph carries only the
stack handle and public candidate values; fresh-root construction rederives
the choice and rejects a changed candidate list. Recipient search now
enumerates those typed scalar values, including card names, and the action
wire carries them without a local decision ID. Value choices after
state-changing effects remain a gap when schema 90 cannot recover the retained
evaluator from current state and permitted public query observations. They need
permitted continuation facts without
the authoritative evaluation checkpoint. Schema 64 binds
Balance's chooser-visible discard placement to its selected hand cards,
Library of Leng source and prior object-group selections. A fresh root
rederives the production Balance plan and rejects altered card order or
selection history; the opponent still receives only a nonacting pending
marker. Schema 65 covers one random effect discard from the public top stack
spell when Library of Leng offers the chooser a placement choice and there
are no earlier random instructions or selections in that transaction. The
private cursor and wire schema 42 retain its typed selection and draw witness
at suspension, so resume and checkpoint restore consume the same selection
instead of previewing it again. The recipient graph carries only the selected
hand handles, replacement source and requested count, never the host's RNG
state or draws. An independent root replays the production pass to validate
the instruction and candidate set, then arranges its own event candidate order
so its independent RNG produces the observed selected cards. The ordinary
event reducer verifies that root-owned draw transcript; later randomness
remains root-owned. The player-view importer rejects a graph/visible-decision
order mismatch, while the host remains the authority for the observed random
result. The opponent still gets only the nonacting wait. Multiple random
instructions, earlier selection history and other random placement origins
remain coverage gaps, not silent fallbacks after cutover.
The seeded audit now constructs the actual player view at each sampled position,
rebuilds acting roots with that view's handle bindings, and fails on any acting
recipient left with a bare marker. Its allowed reconstruction refusal is a
nonacting recipient's private wait, regardless of decision kind. This exposed
a provisional
payment display split: a selected mana source was shown as tapped before the
payment committed, while the graph correctly held it untapped with the source
in the pending continuation. The unified view now shows committed tap and mana
state; the staged selection stays in the chooser-only continuation. The legacy
preview is retained for its authorized chooser, not the opponent.

Schema 32 now binds face-down occurrences without inventing their card identities. A
known face-down row carries a full representation only when the recipient's
projection reveals the definition; an opponent-opaque row carries a rule
profile but no definition, face ID or components. Legal Mask tests cover both
recipients at spell and permanent positions, and different hidden cards
produce identical opponent graphs and complete native player views when their
recipient-visible state agrees. The native opponent `PlayerView` binds its
displayed face-down permanent to that opaque graph handle without a text
recipe. The host export also produces identical encoded player-view bytes for
different hidden opponent deck definitions and printings under one public
art-publication hash. An independent root reconstructs opaque Mask spells and
permanents from an explicit hidden-card hypothesis and re-exports the same recipient
graph. Mask's public X-spend facts now persist on the face state, so both
spell and permanent opaque rows constrain physical hypotheses without
publishing mana-source or event identities. The exact-decklist sampler
matches opaque rows only to eligible physical cards, and root admission
rejects an ineligible assignment. This exact-list matching is not a
calibrated unknown-deck prior. A Mask damage test now covers the
opponent graph changing from opaque to known on reveal. After a Masked spell
moves to a face-up graveyard successor, we export its public last-known stack
incarnation as an opaque snapshot. We check the successor against the Mask
payment during root construction, restore the face-down capture, and re-export
the opponent graph. We also tested Twiddle targeting a Masked permanent after
that permanent moved to the graveyard. The pending target names an opaque
last-known row, and a fresh root re-exports the opponent graph. The exact-list
sampler now matches retained snapshots to distinct public successors under
their known definitions or opaque rule profiles. We have not covered other
opaque retained roles, post-reveal printing visibility, or subsequent
concealment. Face-down public exile cards also have opaque graph rows, with their
public position bound in the same player-view projection; the legacy zone UI
now shows only the count when the recipient cannot see the definition. An
independent root re-exports the same opponent graph for that exile case. These
are coverage gaps, not reasons to ship a partial client view.

An independent recipient root can now reconstruct a sideboard-bearing
position from hypothesized outside-game inventory, checking each player's
public count and re-exporting the same graph for different concealed opponent
cards. The player-view deck context now carries recipient-permitted starting
sideboard disclosure, distinct from the graph's current remaining count. The
public-list search path now supplies an inventory hypothesis to each root.
If an opponent has brought cards in from an explicitly disclosed sideboard,
it assigns any copies forced by the recipient's current card observations,
samples the other moved copies, and checks each resulting in-game composition
against the hidden-zone constraints. Rejected deals are retried at the root,
not in rollout nodes; exhausting the bounded attempts reports incomplete
knowledge. This does not infer a private-default sideboard or prove an
observation posterior. Schema 73 binds the recipient's own remaining outside-game
definitions, without physical component IDs or the opponent's inventory.
The exact-list sampler can account for its own sideboard cards brought into
the game as part of the in-game composition. Opponent-side provenance is
still ambiguous when an unobserved moved card shares its definition with a
starting-main card. Private-default search still needs a joint
main-and-sideboard composition prior.

The schema-73 inventory is the active game's remaining outside-game pool,
not necessarily the full candidate list for an outside-game component choice.
Schema 74 now covers a root-game Ring-style choice: the chooser's graph binds
the active effect and the candidate definition multiset without physical
component IDs. The independent root rederives the production candidates and
re-exports the graph; semantic pending answers are keyed by definition,
deduplicating rules-equivalent copies. V8 rollout actions now carry that
pack-pinned definition in an additive action variant. A root-game Ring
fixture enumerates and dispatches the choice; the wire round-trips its
definition without a component allocator ID. An older Rust V8 reader rejects
the unknown action arm. At the client boundary, each root-game choice
candidate carries a decision-scoped ordinal instead of its
physical `CardComponentId`;
the host resolves that ordinal only against its still-current private choice,
decision fence and candidate definitions. The player-view wire rejects a
physical component identity, while legacy `MagicView` snapshots retain their
old field for selectable clients. The staged client decoder and recipient-action
bridge now admit those ordinals, and the native session owner binds them to the
current host choice. A real hosted choice through the client remains a gate.
In a subgame, production can also offer an
enclosing game's pool and owned cards still represented as objects there.
Schema 75 exports the full candidate-definition multiset to the chooser's
graph and marks its need for enclosing-game state. It binds player-view
ordinals to the current host choice; the other recipient gets a pending
marker. The independent root rejects this continuation because it lacks the
permitted enclosing-game state needed to reproduce the production candidates.

`sample_root_hypothesis` requires exact lists for both players. The local bot
and payment worker pass those lists separately. A hosted private-list game
cannot use that API as-is. The unknown-card prior and its constraints must be
part of the recipient view's permitted model before client planning moves.
The public format source already exists: `scripts/generate-deck-catalog.py`
publishes `web/deck/play.json` with format-policy hashes, section sizes, copy
limits, restricted cards and pinned legality statuses; `vizier-frontend` loads
it for local deck validation. This is not the opponent's decklist. Meta's
`createAccountMatch` validates each saved list through `prepareMatchDeck` and
requires both seats to have the same generated policy and supported cardpack.
The generic game-core create path still accepts a caller-supplied format hash;
direct callers must not be mistaken for Meta-validated matches. We added
`GameKernel::create_with_pool` to check the policy ID, revision and hash,
both starting decks and non-ante admission before engine setup. The current
cohort Worker build loads that pool once per WASM instance and uses checked
creation. Retained cohorts and standalone local callers keep the generic
path. We publish game-core's typed `RequiresAnte` flag in the support catalog;
Meta now rejects those cards from its non-ante hosted decks. The full
verdict-parity corpus for Meta's `prepareMatchDeck` and checked creation
remains open. Eight shared cases now exercise both validators across section
size, copy limits, format legality and ante admission; special copy limits
and wider generated compositions still need parity evidence.
The generated policy hash includes the hash of the
complete pinned card-eligibility table, not just the rule structure, so a
legality or basic-land change produces a new match policy hash. The deckbuilder
and recipient-pool artifacts publish identical policy records; a regression
test checks that contract and that changing the eligibility hash changes the
policy hash.
`web/deck/recipient-pool.json` now carries the complete pinned Oracle
eligibility table, including legal cards absent from the supported cardpack,
alongside each policy and the supported dense-definition mapping. The
recipient kernel can load it once; loading verifies the cardpack, the whole
eligibility hash, each policy hash and every dense mapping, then binds a loaded
player view to a policy in that pool. The worker exposes this as an optional
load before the view. The loader now converts section, copy, card-pool and
card-limit constraints into typed facts and precomputes each format's eligible
card IDs, including a separately named supported subset for matches admitted
to this executable pack while retaining the full legal pool and its unsupported
count. It can check a proposed main-and-sideboard composition against the
same pinned constraint data, including special copy limits, while leaving
unsupported-but-legal cards in the pool. Meta and game-core now run separate
construction checks for hosted creation. We need one authoritative rule owner
and broader verdict-parity evidence before private-default search can trust
their admission as prior evidence.
Search and payment now accept a root-only recipient-hypothesis source; legacy
exact lists still use the same hidden-zone sampler, and each search world asks
the source for one complete root. The root layer now extracts separate
public physical-card counts and per-zone minimums from remembered facts and
visibility rights without double-counting overlaps. Neither a visible
physical card nor a hidden-zone card is thereby claimed to be a starting-main
card: an outside-game card can reach either. These are necessary
constraints, not an opponent list or a probability model. This is only the
sampler boundary: no unknown composition is sampled into search yet, so
private-default search still refuses the undisclosed list. A versioned, bounded population
snapshot can now be validated against that pool and identified by a canonical
digest; it records attributable template counts and unsupported-card mass,
and the kernel conditions that finite mass on the view's permitted starting
main/sideboard disclosure and necessary current-card lower bounds. A bound
may be covered by starting-main copies or by copies brought in from the
starting sideboard; the current outside-game count limits how many could
have moved. This never claims a visible card began in the main deck. The
finite support filter is neither a full-support broad prior nor a calibrated
observation-likelihood posterior. The loaded view now checks disclosed starting-
list facts against the same pinned construction policy: complete lists get
the whole-deck check, while hidden sections contribute their public sizes
and known sections must satisfy constraints they can already contradict.
This does not replace Meta's admission; the validators still need shared
ownership and parity evidence. The pool prepares its definition mapping once
instead of scanning the full legality table for each view. Publish the pool
as an immutable, on-demand match asset, not a first-visit download. Rollout
nodes must not parse the deckbuilder catalog. Hidden-zone cards introduced
during play still need provenance in the root model before these bounds can
govern all supported positions.

A separate reproducible broad generator can now fill size-only starting
sections under the same typed construction rules. Its full-format domain
retains unsupported pool-eligible cards. We select the pack-defined domain
for match proposals; game-core creation also checks scenario admission. The
finite template component has separate pack-defined and match-admitted
ticket draws. The latter excludes ante-required starting main decks in a
non-ante match but permits those cards in a starting sideboard. Its coverage
retains that excluded weight and the unsupported sample mass. The broad
generator reports the excluded pool-eligible card count, not a probability mass.
The broad generator can also propose a pack-defined composition covering the
recipient's necessary current-card counts, including a card that could only
have entered from the starting sideboard. It checks the public count of
sideboard cards that could have moved without treating an observed card as
certified starting-main provenance. This is a bounded proposal, not an
exhaustive search of legal compositions: proposal failure does not prove the
position impossible. The generated distribution is uncalibrated and has no
observation likelihood or full-support posterior, so it is not yet a
private-search source.
The broad proposal source now assigns an observed copy to either starting
section when the public outside-game count permits both. A tiny-format test
reaches each origin and requires another main-deck copy when the disclosed
sideboard copy has not moved.
Before constructing a root, we validate the proposed whole deck and map its
pool IDs to pinned cardpack definitions. We reject legal cards outside the pack,
malformed starting lists and ante-required main-deck cards in a non-ante match.
The match-aware generator can put an observed ante-required card in the starting
sideboard instead. A semantic root treats its input as current physical
inventory, so it permits that card after play brought it into a non-ante game;
match creation still rejects it in the starting main deck. A root-only candidate
source now draws and deals bounded proposals from a private player view. The
two-seed fixture reconstructs the same recipient graph. The source can also
take a match-admitted ticket from the finite population snapshot, recheck it
against the current recipient observation and build an independent root. A
fixture uses a Bears template against a private all-Forest host deck and
re-exports the same graph. We keep both proposal paths out of live search
until population weights and observation likelihood are defined.
A separate [broad probability owner](player-view-private-belief.md) now
defines a symmetric Dirichlet-multinomial model and corrects anchored
main/sideboard proposals with importance weights. Tiny exhaustive tests
check the conditional probabilities. Its finite particles report ESS,
rejection counts and mass-estimate error; they still do not supply a live
private-search source. Complete provenance,
population mixture normalizers, root integration and native/WASM full-game
evidence remain. We have not selected a production concentration or replaced
the existing typed undisclosed-deck refusal.
The owner now conditions on exact main/sideboard disclosures and collapses
two known sections to one composition. A test-only weighted source builds
fresh independent roots from the same decoded view across hidden-deck twins;
it draws one composition per world rather than retrying into allocation bias.
Complete provenance, population mixing, live integration and full-game
verification remain in the [private-belief tracker](player-view-private-belief.md).
The committed knowledge source now captures hidden-zone object creation at
event time, including a replaced draw that creates a hand card without a
library withdrawal. Game-core now publishes accumulated match-owned knowledge
across reconnect and compact restore; the
[retention tracker](player-view-history-reconstruction.md#match-owned-knowledge-retention-27-september-2026)
records its source boundary and coverage limits. Complete physical provenance
remains open in the [creation-evidence tracker](player-view-private-belief.md#creation-evidence-27-september-2026).
The hidden-zone dealer now handles retained membership with shared
undisclosed-withdrawal allowances and samples exact labelled-copy weights
given a composition and opaque assignment. Current rights and inspections
remain hard constraints. The
[allocation tracker](player-view-private-belief.md#hidden-zone-conditioning-27-september-2026)
records bounds and verification; joint opaque-allocation likelihoods and
physical provenance still block private-default search.
The weighted probability owner now accepts a pinned deterministic hard
condition before resampling roots. Its test adapter checks joint current-zone
support without retrying failed deals or changing accepted importance weights.
This does not prove complete history: concealed transfers can correlate a
library's missing copies with a hand. The
[joint-admission tracker](player-view-private-belief.md#joint-current-zone-admission-27-september-2026)
keeps those correlations and physical provenance as live-search gates.
The probability owner also pins
[cross-target arithmetic](player-view-private-belief.md#cross-target-probability-arithmetic-27-september-2026)
in belief-model version 2 after fractional-concentration vectors exposed
native/WASM rounding differences. Public protocol numbers remain unchanged.
The knowledge source now conceals private library movement indexes and chosen
order while retaining the ordinary top-draw contract. The
[placement review](player-view-private-belief.md#concealed-library-movements-27-september-2026)
records the fixed remembered-position leak. The
[typed placement slice](player-view-private-belief.md#typed-library-placement-evidence-27-september-2026)
retains ordered-return evidence and removes private request order from history
snapshot allocation. Other placement families and cross-zone stock
correlations still precede private admission.
[MTGJSON's legality
model](https://www.mtgjson.com/data-models/legalities/) also publishes per-card
format statuses; it can cross-check the pinned Scryfall-derived release during
corpus research. Do not silently mix providers or use a live legality
lookup for an existing match: changing the source or resolving a disagreement
requires a new pinned policy artifact and hash. Neither provider's card
legality field alone supplies Vizier's section sizes, copy exemptions or
custom open-format rules.

Legacy `RecipientSearchRequest` calls still supply both exact lists out of band.
The recipient search kernel can now load a presented player view instead of a
separate checkpoint; in that mode it rejects request-supplied decklists and
uses only the view's match-pinned disclosure. Public-list views can search
through this path, while a private-default view loads but returns a typed
undisclosed-deck error until the unknown-composition prior exists. Staged client
transports load the accepted export; production still uses the legacy path.
The player view carries a policy-bound
composition context derived from immutable starting physical cards; the host
never places the opponent's
definitions in its ordinary private-default view. This closes the disclosure
contract, not the sampling gap: search still needs a constrained unknown-deck
prior and cannot forward the authoritative list or substitute a made-up one.
Schema 32 carries the acting recipient's individually projected hand
handles and root reconstruction preserves them, including when two cards
have the same definition. The shared player-view export binds each displayed
cast, land and activation source to a graph identity and rejects a source
handle in the wrong zone, even if that handle exists elsewhere in the graph.
This is a binding fence, not proof that every such offer is reconstructable in
recipient search; all pending decisions also remain to be covered.

Finally, `MagicViewSnapshot`, `RecipientCheckpoint` and `DecisionRequest` now
have different codecs, allocation rules and consumers. The cutover removes
the old match-player gameplay exports together. Changing only the websocket
envelope or making the frontend compare a different pair of handles does not
pass this gate.

## Evidence required before cutover

Apply these checks to the [release-first scope](player-view-cutover.md).

- Recheck compatibility owners and migration chains against the final tuple.
  The [September 27 ledger repair](player-view-cutover.md)
  closed the recorded owner/chain drift; preserve that evidence and verify
  subsequent schema changes rather than reopening the completed repair.
- Replay the reported match with its pinned pack. White Knight, Holy Strength,
  Pestilence and Disenchant pay without a false confirmation. A real change of
  source, mana mode, life payment or sacrifice still asks for confirmation.
- Give two private match states the same recipient facts and verify identical
  exported player views. Keep a private opponent decklist out of the bytes and
  out of timing-dependent presentation fields. Test the explicit public-list
  policy separately. Hide a card, reveal it, and conceal it again; its exact
  printing must appear only while permitted, while names and deck backs remain
  pinned public facts across reconnect.
- Verify every UI handle in an action, decision or payment resolves through
  the view's identity table. Rotate the epoch on identity loss; reject an old
  offer, proposal or payment after rotation, reconnect or another command.
- Prove complete graph export/decoding and current action binding for supported
  playable positions, including pending decisions and currently refused
  mechanics. Prove executable reconstruction for the shipped payment paths.
  Missing current facts or prompts block cutover; a bot-only future-root
  constructor does not. Never produce a partial current player view.
- Complete a hosted two-player game, a local duel and a bot game through the
  same player-view decoder and command port. Assert that no second game-state
  or actionable-decision payload crosses that boundary. Compare native and
  WASM recipient planner output for the same view. Preserve manual play on
  ordinary search-budget expiry.
- Measure player-view bytes, export time, browser memory and payment latency
  against the current hosted snapshot plus local planner baseline. Do not
  double-load a private and recipient engine in the hosted browser.
- Preserve the native and WASM bot rollout baseline: projection counts, context
  cache hit rate, node throughput and memory. Compare the reduced search and
  evaluation projections before and after; the full presentation path must not
  appear in a per-node profile.
- Compare client-rendered Oracle and choice text with today's server-rendered
  output for printed, copied, granted, face-down and text-changing cards and
  every supported decision kind. Formatting changes must not change offered
  identities or command legality.
- Pass the [Manabrew interoperability gate](#manabrew-interoperability-gate):
  public-state schema validation, prompt/response action parity, the field
  ledger and recipient privacy fixtures. Keep extra search-state omissions
  explicit and document the unknown-state requirement for the later inbound
  bot milestone.
- Pass [history reconstruction parity](#history-parity-gate) for shipped live
  fact families: reproduce exported recipient facts from covered history and
  retain unknowns on incomplete external histories without full-history work
  per node. Full future-rollout/all-family external parity follows cutover.

The first implementation change is the projection/context owner and wire
contract. A frontend-only comparison change would preserve the split that
caused this report.
