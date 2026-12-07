# Generic production state for independent search

Status: active

The [internal/recipient engine transition](recipient-engine-transition.md) is
the current phased plan. It supersedes earlier history assumptions here: fresh
recipient checkpoints must be rules-complete and usable without prior observer
memory; optional memory narrows uncertainty. Existing component progress below
remains implementation evidence, not a complete recipient engine.

The bot should use the production engine's transitions and legal choices, with
an independently replaceable evaluation function. The next implementation work
is a general visibility-safe construction boundary, not another sequence of
spell-specific simulation profiles. The existing V8 profile remains a frozen
compatibility contract while this replacement is developed.

## What is already shared and what is missing

`HypotheticalPosition` owns a real `MagicEngine`. Search submits real commands;
production validators, payment, interpreter, reducers, state-based actions,
combat and projections determine the resulting state. These owners remain the
only implementation of Magic. Material evaluation and search ordering are bot
policy and must not become substitutes for those rules.

The restriction is before search: `SimulationObservation` and its materializer
represent only part of the engine's semantic state. Exact program-shape gates
currently prevent a declared card from creating facts the importer cannot
restore. They are temporary integrity checks, not a scalable card-support API.
Adding one more accepted spell opcode does not fix missing transaction choices,
knowledge, effects or references. Removing the gates without replacing their
construction guarantees would silently evaluate a different game.

## Required boundary

Build one versioned semantic graph from the recipient's permitted facts and
public content. Its nodes and relationships cover engine concepts:

- Players, zones and object incarnations; public/remembered identity, ownership,
  control, status, counters, damage and ordered versus unordered regions.
- Current turn/combat/priority and all public choices that affect continuation.
- Stack occurrences and announcements: stable printed/granted ability identity,
  modes, variable values, target groups, selected costs and ordering.
- Effects and attachments: typed captures, source/recipient references,
  duration, occurrence multiplicity and relative order/dependencies.
- Knowledge facts and history-dependent state that changes legal play, including
  publicly remembered cards and departed objects referenced by an active effect
  or a still-pending ability.

Use production types and shared constructors for these concepts. Canonicalize
references into snapshot-local semantic handles. Reconstruct fresh local engine
identities and continuity using the same event builders, validators and reducer
as ordinary play. A generic graph is not permission to accept arbitrary private
engine records or to install unchecked effects.

Card definitions and compiled programs come from the pinned cardpack; do not
copy their rules into bot descriptors. Use public content identities to resolve
programs internally. Reuse existing cost/choice/effect interpretation rather
than recognize exact instruction sequences and reimplement their consequences.
Expose unsupported *state capabilities* with the missing fact/relationship,
while preserving fail-closed admission until each capability is reconstructible.

The visibility projection is the security boundary. The importer receives no
live checkpoint, private arena, shuffled deck order, authoritative RNG, opaque
continuation registers or hidden identity linkage. It may consume authorized
unordered decklists. The sampler supplies missing assignments consistent with
the recipient's knowledge and counts, including each hypothetical player's
memory. Unknown does not mean absent, zero, or an arbitrary default.

A pending transaction must retain its semantic choices and resume through the
production command machinery. Resolve internal continuation details from the
public announcement plus authorized choices and pinned content. If that cannot
be reconstructed, report the missing capability; do not serialize the live
private cursor or silently skip the choice. Reconstructing a hypothetical
transaction must not fabricate a historical resource refund.

## Cross-engine observations

The [Phase and Forge review](bot-state-interoperability.md) defines the proposed
source adapters, visibility and content contracts, action translation and
differential acceptance plan. Display snapshots and internal engine copies are
not interchangeable inputs. External support must use this same production
construction boundary and preserve explicit unsupported-state reporting.

## Implementation order

The [production-state coverage ledger](bot-state-coverage.md) records the
examined owners, construction seams, proposed interfaces and remaining gaps.

1. Inventory the production state, in-flight choices and projection owners.
   Map every field used by transitions to public, recipient-private, inferred
   from public content, independently sampled, or unsupported. Make this a
   coverage ledger with explicit owners and tests, not an alternative state
   definition maintained by the bot. Investigate existing scenario/checkpoint
   construction helpers for reuse; private checkpoint transport is not an
   acceptable public root format.
2. Generalize the decision adapter around the production choice schemas:
   bounded numbers/variables, modes, complete ordered/unordered target groups,
   costs and cancellation. Preserve completeness flags and work limits. Search
   branches over engine-provided choices, with explicit incomplete heuristics
   if the branch count needs limiting. Retain coupled reversible choices across
   belief worlds; independent per-world choice would introduce strategy fusion.
3. Generalize semantic object/reference and knowledge construction. Install a
   complete simultaneous state before running state-based actions, so a damaged
   pumped creature or an attached zero-toughness creature is not killed midway
   through construction. Test incarnation changes and public memory before
   broadening mechanics that move objects into hidden zones.
4. Share effect/attachment and announcement reconstruction with production
   constructors. Preserve variable choices, effect capture grouping, lifetimes,
   source departure and relative ordering. Move capability admission to these
   complete state representations; retire instruction-shape gates only when
   the generic round-trip and future-transition tests justify it.
5. Run actual unchanged monster recipes and generated starter main decks,
   fresh permitted roots at each decision, both seats and seeded shuffles.
   Extend the portable boundary, then connect the optional browser bot. Keep
   evaluation improvements and strength measurements separate from engine
   semantic coverage and latency.

Steps can be split by engine owner, with explicit typed interfaces before
parallel edits. Do not create a second simulator, independent cost planner or
copied layer evaluator to make a test pass. Follow `spec.md` and
`code-structure.md`: 800-line file target/1,500 hard limit, 80-line function
target/200 hard limit and at most seven arguments. Tests stay beside their
owning production/export/import/codec module; large public observations and
pack evidence belong in fixtures.

## Regression examples and completion criteria

Unsummon exercises a generic visible-to-hidden zone move, remembered identity,
and incarnation closure. Required cases include a returned Sorcerer with its
ability still pending and bounce/recast while an older target is on stack.
Fireball exercises generic variable cost, target groups, target-count surcharge
and stored announcement choices. It divides damage evenly through production
rules; the bot must not invent a damage-allocation choice.
Giant Growth and the paid pumps exercise generic effect capture/expiry and
source closure. These names label tests, not runtime dispatch cases.

For each supported state capability, compare freshly reconstructed production
state through permitted observations, legal choices and future transitions.
Use twins differing only in hidden allocation/order/history to test leakage.
Reject missing relationships, forged choices, wrong ordering and resource
inconsistency without touching the live engine. Include the 1 MiB envelope,
128 MiB WASM ceiling, cancellation and default deadline gates. No serialization
round-trip alone establishes equivalent game behavior.

The native `audit_decks` diagnostic and the hosted service's
`audit-adventure-simulation.mjs` expose
current definition-gate limitations using the existing production admission
checks. The audit imports the actual recipe and starter generator and records
exact input inventories; it never edits them. Report definition admission,
reconstruction, completed matches, latency and playing strength separately.
An all-green definition audit is necessary for the current profile, not proof
of a correct general importer or a strong opponent.


## Implementation progress

The [effect-state audit](bot-effect-state.md) identifies continuous-effect
constructors and remaining disclosure work across all six families. Registered
characteristic operations now expose their consumed operand slots and a shared
complete-slice shape check; this is metadata for the upcoming effect projection,
not permission to copy arbitrary effect captures.

Production effect records now have shared structural mapping for all effect
families, scopes, grouped recipients/captures, dependencies, timestamps and
scheduled references. Fresh setup can install mapped records through the same
reducer and validators. This constructor support is not recipient permission:
effect disclosure/provenance, full graph integration and root admission remain
required before consuming live effects in search.

Native reference schema 14 shares permitted object state between live public
battlefield rows and retained historical captures. Both use the same component
mapping and history/reference namespaces; live relations reuse production
attachment/combat capture. Complete effects, object provenance, private-zone
knowledge, full root construction and portable admission remain required.

Native reference schema 13 distinguishes selected historical snapshots from the
exact public object incarnation they describe. Current public aliases use the
recipient's current handle; ended public incarnations have a separate namespace.
Private/obscurable histories require continuity evidence and remain unsupported.
Physical lineage, inventory/knowledge binding and complete root construction
remain required.

Native reference schema 12 retains historical region/container locations using
shared production static configurations and scoped identity mapping. Exact
unambiguous binding into a fresh engine's topology is implemented. This metadata
contains no membership, hidden order or forgetting epochs; it does not complete
object timing/provenance, full topology, knowledge or executable root admission.

Native reference schema 11 retains historical card representations through
production types and shared mapping/validation: substrate kind and arrangement,
face, captured copy values, copy/token source references and creation anchors.
Historical component handles are record-local and do not identify current
inventory. Complete object/location/provenance construction and the unified
permitted root remain required.

Native reference schema 10 projects known historical stored-choice records with
container-local identity, typed values, source closure and supported durations.
Unknown tags, component identities, other flow scopes and event-count lifetimes
remain excluded. Complete live/historical object construction and root admission
are still unfinished.

Shared production duration and designation mappers now retain full provenance,
scoped deadlines and interval identity. Event-count deadlines need remaining
event distance beyond the current relative-order component; their public
admission remains unresolved. Stored-choice projection and full root construction
are still required.

Native reference schema 9 preserves historical counters through the production
bag/validator and tests independent counter initialization through atomic setup.
Stored designations, complete historical representation/location and the rest
of the root remain unfinished.

Native reference schema 8 retains historical relations through production types
and shared endpoint validation. Snapshot-self endpoints remain attached to the
selected historical object; other endpoints use scoped incarnation closure.
Independent historical-object construction and the rest of the generic root
remain unfinished.

Native reference schema 7 connects historical permanent records to shared
object, timestamp, turn and payment/damage event bindings. It retains tap and
combat history without private counter gaps. Complete historical object state,
independent graph construction, hidden constraints and search remain required.

Production permanent/damage records now support fallible identity mapping while
retaining the existing engine types as defaults. This supplies shared construction
for tap, damage and attack history without a parallel bot payload or rules logic.
Recipient projection, graph-wide time/event/turn ordering and full root validation
must still be connected before this component can widen admission.

Native reference schema 6 now exports bounded, pinned historical characteristics
using the existing production type and visibility owner. A real pumped source
returned to hand retains its old 4/4 information independently of the current
1/1 card. Complete historical object/relationship construction and the generic
root importer remain required.

Pending ordinary trigger facts now enter fresh `SemanticSetup` initialization
through the real queue reducer. The normal boundary allocates the resulting
stack object and instance; construction does not replay the historical cast or
entry event. A fresh-engine Soul Warden regression links permitted capture facts
to distinct local objects and verifies the life-gain continuation. Complete root
state and hidden/inventory constraints remain unimplemented requirements.

Native reference schema 5 now includes ordinary trigger captures: scoped object
references and typed public player/count/amount facts, with metadata-based shape
validation and shared production program selection. Local reconstruction preserves
those historical inputs and uses normal resolution. Linked/delayed and reflexive
histories remain unsupported; full root construction and search are still open.

Native semantic sessions now bind visible trigger occurrences across ordering,
stack placement and resolution. Semantic order answers use recipient-local
handles and the production order command; raw allocator gaps do not enter them.
Previously observed queued occurrences retain their bindings through intervening
target requests, while unseen entries receive none. Retirement does not reuse
handles. These are branch-local continuation identities, not cross-world
information keys or complete trigger capture/root construction.

Trigger-order permutations now share the production index enumerator and bind
through the local view command adapter. Distinct same-source/ability occurrences
are retained, full orders are bounded, and real upkeep continuations exercise
both orders. Native sessions now supply persistent recipient occurrence bindings
as described above. Capture projection and information-set coupling remain
required before generic root import and search can consume these occurrences.

The [trigger occurrence audit](bot-trigger-state.md) identifies every examined
production capture family and the queue/stack readers. Stable roots can preserve
permitted historical capture facts with fresh local identities; they do not
need to recreate the originating event journal. Yielded private boundary work
remains a separate continuation contract. The next trigger work is production
capture projection and occurrence binding, followed by staging through the
existing queue/stack constructors.

The native [reference component](bot-state-coverage.md#native-source-and-target-reference-component)
now exports stack sources and grouped selected-target closure through the
production visibility owner. Snapshot identity is distinct from live object
identity; both departed and still-live sources can have historical snapshots.
No hidden successor/component link is exported. The new component preserves
group order and repeated references independently of V8's instruction-shape
gates. It is not a complete root: full historical state, cost/capture history, effects,
knowledge and payment construction must join these bindings before admission
or search integration can expand.

Native reference schema 2 also preserves modes, variable values, restrictions
and divisions. Its choice constructor maps semantic targets, allocates local
occurrence IDs and calls the production structural validator. A paid X=0
Fireball continues to resolution after the choice roundtrip without repaying or
refunding costs. Ordered-object visibility remains open.

Native reference schema 3 preserves historical locked costs and payment records
using production types parameterized only by mapped sources and event anchors.
The shared structural validator and field mapper retain adjustments, calculation
order, chosen variables, mana properties and payment order. Relative payment-event
order and shared anchors survive without exporting private event counts. Hidden
sources, unmapped ability instances and unsupported paid-without-cost records
reject. Costs are never recalculated or charged again.

The X=2 Fireball regression constructs a fresh engine with the mapped cost and
choice component and executes real resolution, alongside hidden-allocation twins
and malformed/bounded-record tests. It uses explicit fixture-local object/event
bindings, not a complete root importer. Retired cost sources now use the production information-resumption helper and
recipient visibility, also shared by source/target closure. This preserves the
exact departed incarnation without a current-card link. A real cost-reducer
removal regression retains the paid price and resolves normally; private and
foreign snapshots reject. Generic ability/capture/knowledge construction,
private cast provenance and jointly funded histories remain open. The frozen
V8 contract and portable artifacts remain unchanged.

Native schema 4 adds activated-announcement identity and reconstruction through
production program/capture metadata. Export verifies that stored captures follow
the declared source/target dependencies; it never copies arbitrary capture
values. The local constructor pins content, uses shared mode validation, resumes
information references and preserves target incarnations. Tests cover ordinary
activation, departed sources, reducer removal, and an ante ability whose captured
target departs before resolution. Raw instance/time bindings remain local inputs;
trigger histories, granted-ability history and general root admission are still
required. Live transitions and the frozen V8 boundary remain unchanged.

Fresh stack ability assembly now has one shared owner in `game/stack_object.rs`.
Both live activation/trigger materialization and the native captured-source test
use it, keeping representation and role identity consistent. It accepts an
already-local production payload and leaves admission to the reducer. This is
the shared construction seam for future mapped announcements, not an importer
of live private payloads or a reconstruction of historical costs and captures.

The native continuation adapter also handles forced mana-ability selections.
It shares typed source mapping with manual payment, preserves the current
recipient's authority, and binds semantic answers to the production request.
The unchanged Drain Power/Island/Volcanic Island fixture pays the printed spell
cost and exercises all eight two-land selection sequences. Assertions distinguish
the engine's staged tap preview from authoritative state, then check final taps,
blue/red pool outcomes, source exhaustion and resolution. Candidate reordering
and changed local fences preserve bounded answer prefixes; forged sources,
ordinals, mana kinds, wrong actors and wrong-stage cancellation reject.
The V8 profile and portable schema remain unchanged. General transaction
construction, shared information keys and search integration remain required.
This step passes 1,202 combined MTG/wire/game-core library tests, workspace
Clippy, architecture checks and all 49 Rust formatting roots. No WASM rebuild,
deadline-reliability claim or optional browser integration is included.

The [production-state ledger](bot-state-coverage.md) identifies examined owners
and remaining visibility/construction work. It is not a completed reader audit.
Numeric assignment and mode-subset enumerators now consume production pending
and visible requests. The local `MagicView::bounded_choice_commands` adapter
binds numeric and current single-mode answers to the existing decision fence,
includes authorized cancellation, and explicitly rejects other choice kinds.
No portable identity mapping or generic root admission is implied by this API.

Enumeration is bounded to 1,024 returned choices, 64 numeric variables or 64
mode IDs. Structural excess returns an explicit limit; a larger assignment
space returns an incomplete prefix. Numeric enumeration uses an iterative
counter without multiplying range widths, so full i64 bounds cannot overflow
or cause unbounded iteration. `complete` covers the requested assignment domain
only; it is not a proof of forced play. Current production content admits one
mode, so the command adapter rejects broader mode contracts even though the
subset enumerator can represent them. Targets/divisions and the other pending
kinds remain explicit missing adapter capabilities. Existing V8 search and wire
contracts are unchanged; these helpers are not wired into a generic bot yet.

The first adapter step passes 11 focused decision tests (seven new), the combined
1,154-test library gate, workspace Clippy, architecture and 49 formatting roots.
Production regressions compare pending versus recipient-visible requests,
submit each enumerated choice on independent engine clones, and retain the
parent state. Fireball uses the engine's affordable X bounds; entry-color
selection verifies all five stored color outcomes. The helpers do not widen V8
admission, add portable codecs or establish generic reconstruction. A read-only
medium-reasoning review found no blocking issue and reiterated that a one-choice
budget can retain only cancellation while reporting incomplete coverage.

Undivided target enumeration now consumes both production and visible groups,
preserving native group IDs and recipient-local occurrence fences. Ordered
choices enumerate permutations, unordered choices enumerate combinations, and
repetition follows each request. Distinctness applies within groups; targets
may recur across groups. The implementation bounds candidate inspection and
returns a prefix without multiplying domain cardinalities. Empty division
vectors are deliberate: production requests expose no allocation budget, and
Fireball calculates its even split during resolution. This helper does not
claim to cover arbitrary division payloads accepted by command validation.

The target step adds four exhaustive/bounds tests and extends the real Fireball
regression through each target selection into payment. All 1,158 combined
library tests, workspace Clippy, architecture and 49 formatting roots pass.

Native semantic pending answers now bind through `HypotheticalPosition`:
`pending_answers` enumerates numeric, single-mode, undivided target and existing
manual payment choices; `fork_after_answer` translates each answer using the
hypothesis's current actor projection and executes the shared production work
runner. Answers carry variable/mode/group IDs and analysis object handles, not
local decision IDs, revisions or UI occurrence fences. Target candidates are
ordered by semantic bindings before prefix enumeration. Cancellation retains
its request kind so it cannot cancel a different stage by accident. Structural
input limits are enforced before expansion or command payload copying.

The native API's `complete` covers its selected domain and cancellation only.
Payment reuses the existing manual source/commit/cancel adapter and omits
`AutoPay`; this does not establish full rules-choice coverage or forced play.
The API preserves the existing analysis binding scope: callers must establish
an information set and common root bindings before coupling answers. It does
not make descendant handles a general incarnation graph. V8 action enums,
codecs, information keys and search remain frozen; generic answers are not yet
serialized or integrated into search. The runner's existing conservative
horizon accounting is reused, without certifying new zero-cost planning paths.

Five native regressions exercise production numeric/target/payment/entry-mode
execution, recipient authority, wrong-stage and forged-value rejection, bounded
prefixes and unchanged parent engines. Independently initialized local revision
and transaction counters produce different fences for equal numeric answers;
synthetic candidate-order/occurrence perturbations separately test canonical
binding order. Current verification: 1,163 combined library tests, workspace
Clippy, architecture and formatting pass. These are native adapter tests, not
public-root round trips, portable parity or a strength result.

Atomic initialization now has a shared production owner in `semantic_setup.rs`.
It takes ownership only of a fresh engine; stages production mutations through
the existing event constructor and reducer transactions; and returns an engine
only after pinned-content validation and bounded ordinary boundary processing.
The event constructor preserves private shuffle/face events and recipient-only
memory grants. A failed stage rolls back its batch and poisons the entire
construction. Staged placement is initialization, so it does not fabricate
historical entry triggers. The final unchanged-priority event supplies the
ordinary boundary's required event anchor.

The existing materializer now stages object placement, public timing/usage and
sampled mulligan memory together before that boundary. Production regressions
cover a lethally damaged creature supported by a later static effect, an
attached zero-toughness creature with an entry-trigger Aura, ordinary lethal
state-based processing, restore validation, rollback and total-event limits.
The builder is internal and requires each stage to be structurally valid; it
does not accept arbitrary recipient records. Later effect tests establish that
preallocated cyclic effect references can share one existing stage; general
cross-family reservation remains open.
Historical effects/announcements and the remaining visibility/knowledge graph
are not yet constructed generically, and V8 admission gates remain intact.

The staged-setup candidate passes 1,167 combined library tests, Clippy,
architecture and formatting; all 24 freshly generated native fixtures and all
72 wire/WASM/TypeScript parity checks pass. Default 1,500 ms worker/session
checks are not reliably passing: the initial sweep passes 10/14 and a full
recheck passes 13/14 (spell-target worker still times out). Both retained and
candidate modules pass two interleaved worker checks for each slow scenario
(eight paired checks total), with byte-identical inputs/reports and compiled
clients. This does not establish adequate deadline margin or rule out a
regression. Diagnostic, cancellation, retained-version and ABI checks pass.
Evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-09-semantic-setup-v1`.
Deadline reliability remains an acceptance gap.

Knowledge creation now takes the production `KnowledgeMask` and `Duration`
through one internal `ObjectKnowledgeSpec`. Both existing-object grants and
planned zone-successor grants use that constructor. Live mulligans and
hypothetical bottom-card memory share its selected-position definition; neither
rewrites the generated events. Default reveal behavior and grant allocation
remain unchanged. These inputs contain newly owned local references, not a
recipient wire format or live private records.

Staged-construction regressions exercise recipient-only memory, shuffle/reveal
handle revocation, source departure and return as a new incarnation, temporary
memory expiry through normal turn commands, restore validation and rollback of
invalid masks. The existing knowledge-admission tests also use the constructor;
unsupported temporary/component/region tracking remains rejected by V8.
General semantic grant projection, source/duration remapping and sampled memory
constraints remain required before broader knowledge admission.

Verification: all 1,171 combined library tests, workspace Clippy, architecture
and 49 formatting roots pass. This constructor refactor has no new wire format
or admission capability; portable artifacts were not rebuilt. The earlier
1,500 ms deadline reliability gap remains unresolved. Native evidence is at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-09-knowledge-construction-v1`.

`HypotheticalPosition::into_semantic_position` now enables a native continuation
with persistent recipient projections. `SemanticPosition` delegates actions and
pending answers to the existing adapters and production work runner. It shares
immutable contexts on forks and refreshes every initialized recipient after
completed commands. Only bindings whose production viewer handle survives are
retained; new bindings use a monotonic recipient counter. Invisible root
bindings do not seed allocation, and physical lineage is never used to revive
expired handles. Ordinary V8 positions and codecs retain their frozen behavior.

This addresses stale live-action aliasing, not the full retained-source graph.
The opt-in continuation still uses the current typed card projection and
selected action domains. It has no generic information key, cross-world
coupling certificate or portable codec; equal sibling handles alone cannot
justify coupled choices. Projection refresh adds work beyond the production
runner's reported work units, and deadline/memory acceptance remains required.
Tests cover conceal/draw incarnation changes, highest-handle removal, shuffle
rotation, invisible root labels, parent preservation, every-recipient refresh,
wrong-recipient access, zero work and numeric/target production continuations.

Verification: 1,175 combined library tests, workspace Clippy, architecture and
49 formatting roots pass. Native evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-09-semantic-identities-v1`.
Portable artifacts were not rebuilt for this unintegrated native API; no new
latency or memory acceptance is claimed.

Native pending answers now cover single-object and non-target object-group
requests. Group answers retain the production choice kind and ordered/unique
selection semantics; both forms bind candidate objects through the recipient
context and preserve authorized cancellation. Canonical candidate ordering
precedes bounded prefix selection. The shared index enumerator now serves both
target groups and non-target selections, with 1,024 candidate and 64 selected
position limits for groups (single choices have the same candidate bound).
Structural errors precede expansion; a truncated domain remains incomplete.

Production regressions execute every offered mulligan bottom choice and both
branches of a sacrifice followed by a library search and permanent entry.
That continuation exposed a shared projection gap: staged library searches
issued option handles without projecting their eligible card definitions.
`project_zones` now asks the existing staged-search query under the same
recipient/active-game checks and verifies that candidates belong to the library
being projected. Opponent and noneligible library identities remain hidden.
No private cursor fields or ungranted candidate identities enter the bot adapter.

Exhaustive small-domain tests compare selections with the production validator,
including ordered choices, uniqueness, impossible/empty domains and prefixes.
Native tests cover wrong kinds, forged handles, parent preservation and candidate
order/local-fence perturbations. Synthetic cancellation checks establish adapter
binding only; real mandatory sacrifice/search requests remain non-cancelable.
These are continuation tests on independently initialized production engines,
not generic public-root reconstruction, information-set coupling or portable
codec coverage. Historical announcement/effect/knowledge construction remains
required, as do full-deck duels and the outstanding performance gates.

Verification: all 1,180 combined library tests, workspace Clippy, architecture
and 49 formatting roots pass. Evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-09-object-decisions-v1`.
Portable artifacts were not rebuilt for these unintegrated native adapters;
the 1,500 ms deadline reliability gap remains unresolved.

Native construction now distinguishes starting life from current life.
`simulation_starting_life(viewer)` projects only public immutable player fields
in the active game. `materialize_with_starting_life` requires exactly one value
per observed player, uses the existing production topology constructor for
starting-resource validation, and stages current-life changes with the other
initialization facts before boundary processing. No current/default life value
fills a missing native setup fact. The original V8 materializer retains its
limited bootstrap behavior and unchanged observation/codec contract.

The new entry point returns `SemanticPosition`, which exposes no V8 information
key that could omit these additional public facts. Tests preserve asymmetric
starting totals across both recipients and different card allocations, reject
missing/duplicate/foreign/invalid setup facts, retain the source engine, and
compare a subsequent real combat life change. This covers one setup resource;
it does not supply general seat/team/format topology, subgame root admission,
other initial resources or a versioned transport for the generic graph.

Native payment answers now include sacrifice selections, ordered canonically
by recipient semantic bindings with ordinary mana sources. The production
additional-cost validator supplies commit eligibility; no bot cost planner or
empty-candidate inference is used. Source and sacrifice inspection is bounded
to 1,024 combined offers before allocation/sorting, cancellation stays in bounded
prefixes, and commands rebind to the current local request. The shared visible
payment request now preserves production cancellation policy for instructed
casts. Special-effect sources remain fail-closed until semantic effect identities
exist; AutoPay and frozen V8 action/codec changes are deliberately absent.

Regressions use unchanged Atog and Sol Ring definitions, execute both sacrifice
branches, preserve resources on cancellation, and resolve the paid pump through
normal priority passes. Additional tests cover unpaid/foreign/repeated choices,
recipient authority, work limits, canonical prefixes, excessive inputs and
missing eligibility. A real Word of Command continuation checks that instructed
payment exposes the controlling recipient and rejects cancellation. These tests
do not establish general payment-root reconstruction, portable parity, coupled
search or playing strength.

Verification: 83 focused payment tests and all 1,188 combined library tests,
workspace Clippy, architecture and 49 formatting roots pass. Evidence is retained
at `/Users/vishvananda/vizier-bot-checkpoints/2026-09-09-semantic-payment-v1`.
Portable artifacts were not rebuilt for this unintegrated native adapter; the
existing deadline reliability gap remains open.

Historical effect construction now has direct regression evidence through the
existing `SemanticSetup`/`EffectCreated` path. No parallel effect builder was
needed. Tests preserve reverse installation versus timestamp ordering, distinct
per-part captures/recipients, cyclic dependencies in one transaction, consumed
shield capacity, current versus expired tap intervals and retained turn deadlines.
They exercise rollback, restore, normal priority commands and future damage.
The [reader audit](bot-state-coverage.md#effect-construction-reader-audit) narrows
the remaining implementation work: produce authorized semantic occurrence
records and map references/order, rather than replay historical creation.

These are trusted local payload tests, not a recipient root round trip. Program
ID validation alone does not authorize arbitrary operations/captures. Layer
ordering also uses effect identity to break timestamp ties, so generic imports
must preserve a permitted semantic tie order; simply allocating new IDs is not
proof of equivalence. Other effect families, source closure, root admission,
portable integration and deadline reliability remain unfinished.

Verification: all 1,195 combined library tests, workspace Clippy, architecture
and 49 formatting roots pass; the 15 focused setup tests also pass after the
lint-only test-helper cleanup. Evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-09-historical-effects-v1`.
This change adds tests and the reader audit, with no production runtime or
portable artifact change. The generic goal and deadline gap remain open.

Native scalar answers now cover tap/untap decisions, basic-land-type entry
values and both text-substitution domains. Shared pending/visible enumerators
use production vocabularies and validation; commands retain stage-specific
cancellation, current authority and tap/text semantic target bindings. Fixed
input domains are bounded before processing and canonical land-type order is
independent of projected option order. V8 action codecs and root admission
remain unchanged.

Regressions execute both tap outcomes, five basic land choices and every distinct
pair in each twenty-choice text domain. They cover cancellation, altered local
fences, target forgery, wrong domains/identical words, wrong authority, parent
preservation, prefixes and structural limits. The spell fixtures waive mana
costs to isolate choice execution; all five basic lands are included in the
catalog because production type-changing semantics use their registered mana
abilities. These are continuation tests, not unchanged-deck acceptance or
generic public-root reconstruction.

Verification: all 1,200 combined library tests, workspace Clippy, architecture
and 49 formatting roots pass. Six focused scalar tests pass after the test-helper
cleanup. Evidence is retained at
`/Users/vishvananda/vizier-bot-checkpoints/2026-09-09-scalar-decisions-v1`.
Portable artifacts were not rebuilt for these unintegrated native APIs; deadline
reliability and the full generic-state acceptance requirements remain open.

Next: resolve deadline reliability while extending knowledge/reference and
atomic state construction, complete the
reader audit, and connect semantic answers to a versioned search boundary with
information-set keys and coupled reversible planning. State/effect admission,
full-deck duels, portable parity and browser integration remain required.
