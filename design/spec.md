# Typed-Rules-First Rust Card Engine Architecture

Status: normative

## Purpose

This specification defines Vizier's production architecture for a deterministic,
host-authoritative collectible card game engine written in Rust. Hosted and
remote multiplayer matches are server-authoritative. An explicitly local match
may instead be authoritative only within one browser profile and is never a
trusted hosted result. Magic: The
Gathering supplies the first rules implementation and the main conformance load.
`MUST`, `MUST NOT`, `SHOULD`, and `MAY` are normative.

The engine has three obligations:

1. execute the pinned game rules and card definitions while preserving hidden
   information boundaries, multiplayer order, and replay determinism;
2. bound CPU, memory, storage, and network work without changing a legal game
   result; and
3. accept new cards, new official mechanics, formats, and custom rules without a
   second simulator or a string-dispatched rules core.

Typed-rules-first means that the content compiler resolves card and rule source
material into typed facts before a match, and the match engine preserves typed
facts through execution. It does not assign one Rust type to each card. It does
not freeze Magic's rules. It does not permit an extension to bypass event,
visibility, replay, or resource controls.

## 1. One production model

Vizier has one content pipeline and one match pipeline:

```text
rules/card/custom source
    -> validated source records
    -> typed characteristics and ability syntax
    -> linked effect and rule IR
    -> capability and coverage verification
    -> immutable content-addressed cardpack

authenticated command or policy action
    -> typed canonical command
    -> legal-action validation
    -> resumable rules transaction
    -> typed event proposals
    -> replacement and prevention processing
    -> committed events
    -> canonical state reducer
    -> state-based actions, triggers, and priority
    -> viewer-specific projections and deltas
```

- Each responsibility MUST have one production implementation. Tests, bots,
  replays, custom formats, and alternate frontends MUST use the same content
  model, command validator, rule evaluator, event reducer, and projection code.
- Official Oracle data, hand-authored fixtures, and custom-card input MUST enter
  through source adapters that produce the same canonical card model. They MUST
  NOT create official-card and custom-card execution paths.
- Live execution MUST use compiled characteristics and effect IR. It MUST NOT
  parse Oracle text, rule prose, JSON, or display strings during a match.
- The committed-event reducer MUST own authoritative state mutation. Command
  execution and replay MUST call that reducer instead of maintaining separate
  mutation code.
- A replay MAY begin at a validated snapshot and feed committed events into the
  reducer. Audit replay MAY re-execute recorded commands and choices, but it
  MUST compare its events with the committed stream rather than replace the
  production reducer.
- Client prediction, AI search, and rules debugging MAY run isolated copies of
  the production engine. They MUST NOT introduce a reduced rules model that the
  server can mistake for authoritative behavior.
- The selected match host MUST remain authoritative. In hosted and remote
  multiplayer modes that host is the server. In an explicitly local,
  device-only mode it MAY be an isolated browser worker running the same pinned
  game module. Presentation clients submit intentions and choices; they MUST
  NOT submit derived state, legal targets, random results, or resolved effects
  as facts. A local match, replay, or result MUST remain labeled untrusted and
  MUST NOT be admitted into a hosted match as authoritative state.

## 2. Typed fact continuity

Once the compiler or engine has classified, decoded, linked, or selected a
fact, downstream production code MUST receive that fact in typed form.

Rendering a typed fact to a name, rules string, JSON key, debug label, or raw
byte blob for later lookup or reconstruction is a **semantic downgrade**.
Production semantic downgrades are forbidden.

- Fixed game vocabularies MUST use enums or validated numeric tags. Examples
  include zones, card types, colors, event kinds, effect layers, duration kinds,
  cost kinds, target kinds, decision kinds, and visibility scopes.
- Open versioned vocabularies MUST use schema-bound semantic IDs. The ruleset
  loader MAY remap stable external IDs to dense process-local IDs once.
- `String`, `&str`, an interned string, and `StringId` are presentation or source
  identities. They MUST NOT stand in for a card definition, runtime object,
  ability, rule operation, zone, player, effect, target, counter, duration,
  event, or extension capability.
- The engine MUST preserve decoded numeric structure. Mana costs, variable
  values, power/toughness expressions, counters, restricted mana, payment
  provenance, and damage assignments MUST NOT become formatted strings between
  stages.
- Composite facts SHOULD use newtyped IDs, enums, tuples, and arena ranges. A
  target set, linked-ability relation, multi-face representation, or merged
  permanent MUST NOT be flattened into text and parsed again.
- Each semantic fact MUST have one owner and one canonical representation. A
  typed side index does not cure a string-based owner or a second comparison
  path.
- Diagnostics, user interfaces, source maps, and exact Oracle display MAY keep
  source text in cold sidecars keyed by semantic identity. Match execution MUST
  NOT populate presentation records that no observer requested.
- Serialization is a boundary, not a semantic model. A decoder MUST validate
  stable tags and produce typed facts before rules code sees the value.

Text remains valid at source ingestion, diagnostics, search, localization,
protocol debugging, and user-authored rule entry. Each boundary parses once or
renders once.

## 3. Semantic identity and ownership

Vizier MUST distinguish definition, physical component, runtime object, and
viewer identity.

```rust
#[repr(transparent)] struct CardDefId(u32);
#[repr(transparent)] struct FaceDefId(u32);
#[repr(transparent)] struct AbilityDefId(u32);
#[repr(transparent)] struct CardComponentId(u32);
struct ObjectId { slot: u32, generation: u32 }
#[repr(transparent)] struct PlayerId(u8);
#[repr(transparent)] struct ViewHandle(u64);
```

The exact declarations may change, but production code MUST preserve these
identity domains.

- `CardDefId` identifies canonical rules characteristics in one cardpack.
  Printing, art, language, and price identity MUST remain separate.
- Official Oracle identity and local authored identity MUST remain distinct.
  A local definition uses a namespace UUID, card UUID and positive revision,
  never a fabricated Oracle or printing UUID. Its complete tuple participates
  in content hashes. Local validation MUST NOT assert official promotion
  evidence. See [local card compilation](editor-card-authoring.md) for the
  artifact section compatibility and immutable composition contract.
- `CardComponentId` identifies a physical card or token component involved in a
  match. Multi-face, meld, and merged objects MUST retain component identity.
- `ObjectId` identifies one runtime object existence. A zone change that creates
  a new object under the game rules MUST allocate a new generation or ID.
- Independent-search exports MUST distinguish a stored information snapshot
  from a current object reference. Capturing a snapshot MUST NOT imply that its
  source departed. Snapshot handles MUST be recipient-permitted local identities;
  private component or allocation IDs MUST NOT establish a hidden successor link.
- `PlayerId`, `TeamId`, `SeatId`, and authenticated account identity MUST remain
  distinct. Player-control effects change decision authority, not account or
  object ownership.
- A `ViewHandle` belongs to one viewer projection epoch. The server MUST rotate
  it when hidden information loses trackable identity, such as through a
  shuffle.
- A match player MUST export exactly one recipient-scoped, versioned player
  view to a client for a position. Table rendering, offers, decisions, payment
  planning and bot play MUST consume that view and its one handle namespace.
  A search graph or knowledge checkpoint MAY be an internal component of the
  view, but MUST NOT be a second client-visible state export with separately
  assigned identities. Protocol acknowledgments and command results MAY be
  separate messages; they MUST NOT carry another game-state projection or an
  independently actionable decision. The host MUST validate commands against
  its private state and the view scope. The single-view protocol MUST NOT cut
  over until the recipient graph represents complete current permitted facts,
  offers and typed continuations for supported playable positions, and the
  shipped client payment paths work with private-default decklists. Missing
  current facts or actionable continuations MUST NOT trigger a legacy UI
  fallback. General bot search MAY report an unavailable capability without
  blocking legal human play; calibrated hidden-deck inference and complete
  future-rollout construction are separate from this release gate. Exact cost
  or legality claims MUST NOT depend on invented hidden assignments. See the
  [release-first cutover plan](player-view-cutover.md).
  The view importer MUST reject aliased live handles and disagreements between
  visible battlefield objects, stack spells, recipient-hand cards and public-zone
  cards and their matching graph rows. Other disclosed private zones require
  the same binding before cutover. Handle membership alone does not establish
  one identity map.
- The player view MUST reveal only recipient-permitted facts. In particular,
  planning MUST NOT require disclosure of an opponent's decklist; an explicit
  match policy MAY disclose it. A client MUST NOT infer hidden identity from
  handle allocation, ordering, timestamps or refusal details.
- The shared bot MUST use complete native decision evaluation for both private
  and disclosed lists. A pack-bound public pool MAY supply bounded, explicit
  composition proposals for private rollout. Proposals MUST satisfy retained
  recipient facts and native independent-root admission; they MUST NOT become
  disclosed lists or exact cost/legality claims. An uncalibrated proposal policy
  MUST NOT claim posterior probabilities or complete support. Missing pool,
  exhausted proposals or failed reconstruction MUST NOT select the former
  minimum-variable/first-target policy. Capability 3 identifies private rollout;
  older readers reject unknown modes and retained bundles keep their exact
  implementation. See [private bot evaluation](private-bot-evaluation.md).
- Equality of canonical definitions, abilities, zones, effects, and runtime
  objects SHOULD be constant-time on hot paths.
- One arena or table MUST own each live object category within its lifetime
  scope. A game instance MUST own its game-local entity payloads. Match-wide
  allocation metadata and indexes MAY borrow IDs; they MUST NOT own shadow
  copies of live state.
- Nested games MUST use a common runtime and rules implementation. Ordinary
  rules access MUST stay within an explicit game/flow context; typed lifecycle
  operations own permitted cross-game access. Retirement MUST release the
  game-local runtime and retain required typed history, without a field-by-field
  reset of live state. See [game-instance isolation](early-expansions/game-instance-isolation.md).
- Rust types MUST model reusable semantic kinds and operations. Vizier MUST NOT
  generate a distinct Rust type, trait implementation, virtual object, or heap
  allocation for each card.
- Code that holds an `ObjectId` across a state transition MUST tolerate stale
  generations. Raw references and bare slot numbers MUST NOT survive a call
  that can move or destroy objects.

## 4. Frozen ruleset composition and versioning

The server MUST assemble and freeze a ruleset before it creates a match. A
frozen ruleset contains:

```text
game module
+ base rules release
+ ordered extension set
+ cardpack
+ format or variant policy
+ deterministic RNG and codec versions
```

The match record MUST pin the engine build, ruleset hash, cardpack hash,
format-policy hash, extension hashes, RNG algorithm, and state/event codec
versions.

- Ruleset assembly MUST resolve extension dependencies in a stable order and
  reject missing dependencies, incompatible versions, tag conflicts, and
  dependency cycles that lack an explicit resolution rule.
- Each extension manifest MUST declare a stable external ID, content hash,
  semantic version, required host ABI, dependencies, provided capabilities,
  requested hooks, state schemas, operation schemas, and migration support.
- The loader MUST remap external definition and extension IDs to dense IDs once
  per frozen ruleset. Match execution MUST NOT perform UUID, name, or semantic
  version lookup on each effect.
- A cardpack MUST declare each rule capability and operation it requires. The
  server MUST reject the pack before match creation when the ruleset lacks one.
- A rules update MUST produce a semantic manifest diff covering added or
  removed tags, operation contracts, state schemas, ordering rules, migrations,
  and recompiled card definitions. Removed stable tags remain reserved,
  except tags the lowering reset removes before its baseline.
- A running match MUST NOT hot-reload rules, card text, native handlers, custom
  modules, or format policy. New content creates a new ruleset hash for new
  matches.
- Replay verification MUST load the exact pinned ruleset or a reviewed upcaster
  that preserves the old event contract. A current ruleset MUST NOT reinterpret
  old commands or card text silently.
- Feature flags and Rust `cfg` options that alter game semantics MUST contribute
  to the engine or ruleset version. Deployment configuration MUST NOT change a
  replayed result.

## 5. Rule extension ladder

Vizier supports four extension levels. Developers MUST choose the lowest level
that expresses the behavior.

Persistent extension state MUST use host-owned, versioned record or component
schemas with stable field tags. Native bindings MAY expose a Rust wrapper, and
sandboxed modules MAY use typed host handles. Neither path may replace the
declared record with `dyn Any`, an opaque byte map, or private mutable state that
the state hasher, snapshot codec, migration tools, and projection audit cannot
inspect.

### 5.1 Data-defined cards and abilities

Most cards MUST compile to characteristics plus typed effect IR. Data-defined
content MAY combine registered selectors, costs, events, replacements,
continuous effects, triggers, choices, durations, and control flow. It MUST NOT
define a hidden host callback or invoke arbitrary Rust code.

The compiler MUST reject ambiguous or unsupported text with a coverage reason.
It MUST NOT guess a nearby template, erase an unknown clause, or admit a card
whose executable behavior is incomplete.

### 5.2 Typed rules and format overlays

A rules overlay MAY configure declared extension points such as starting
resources, deck construction, player and team topology, enabled zones, mulligan
policy, timeout policy, result policy, or a registered variant rule.

- Overlay fields MUST use a versioned schema and stable tags.
- An overlay MUST NOT patch Rust memory, replace arbitrary functions, reorder
  Magic layers, or subscribe to an untyped “state changed” callback.
- A format policy MUST remain separate from card mechanics. Rotation, bans, and
  deck limits MUST NOT modify card definitions.

### 5.3 Trusted Rust rule extensions

New official mechanics or reusable custom mechanics MAY require native Rust.
The implementation MUST live in a reviewed crate that the server links into its
engine build.

- A native extension MUST register through a `RulesetBuilder` during startup.
  The builder MUST freeze before match execution.
- Registration MUST use typed schemas and stable operation IDs. A global mutable
  registry, linker-name discovery, inventory order, or hash-map iteration MUST
  NOT determine semantics.
- Native handlers MUST use checked host queries, event proposals, decisions,
  and reducers. They MUST NOT mutate arenas, visibility state, RNG position, or
  event logs through private access.
- A native handler SHOULD represent a mechanic or semantic operation shared by
  cards. A card-specific handler requires a documented reason and focused
  conformance tests.
- The server MUST NOT load native dynamic libraries supplied by a cardpack,
  match creator, or remote user.

### 5.4 Sandboxed custom rule modules

Deployments that accept user-authored executable rules MAY support a sandboxed
module format. Such modules MUST use a deterministic WebAssembly or equivalent
runtime with a narrow, versioned host ABI.

- The sandbox MUST deny filesystem, network, wall clock, process, thread,
  environment, host randomness, and raw database access.
- The host MUST bound module bytes, validated schema size, linear memory, table
  size, call depth, fuel, emitted events, open decisions, and output bytes.
- The module MUST read state through typed rules-authority queries constrained
  by its declared capabilities and request changes through the same event
  proposal API as built-in rules.
- The module MUST NOT receive Rust pointers, serialized authoritative state,
  private fields outside its declared capability, or a general reflection API.
- The host ABI MUST use integers and schema-bound handles for rules values. The
  validator MUST reject floating-point rules state and instructions whose
  cross-platform result the host contract does not define.
- The module MUST request game randomness through the typed match RNG API. It
  MUST NOT import ambient host randomness or retain future RNG state.
- The host MUST treat linear memory as transient call storage. A module that
  suspends MUST export its continuation through a declared typed schema; the
  host validates and stores that record, then may discard the instance. The
  module MUST NOT retain authoritative state or a borrowed host reference in
  linear memory between calls.
- The ruleset hash MUST include the module bytes, manifest, host ABI, validation
  result, and configuration.
- Public replays MUST NOT cause a privileged process to execute an untrusted
  module. Replay services must use the same sandbox and resource limits, or
  consume committed events without re-execution.

User-authored native code has no production path. A deployment that does not
ship the sandbox MAY support custom cards and formats through the first two
levels.

## 6. Typed effect IR and rule programs

The effect IR MUST be one typed, versioned in-memory model. Serialized and
textual forms are adapters around that model.

- Values, registers, blocks, operations, branches, selectors, zones, sources,
  targets, durations, and continuation slots MUST carry types.
- The IR SHOULD use a typed register or SSA-like control-flow model. It MUST NOT
  use a string-keyed property bag or an unverified operand stack as canonical
  semantics.
- The operation set MUST describe reusable rule actions: query, select, choose,
  validate, pay, move, create, copy, reveal, randomize, propose, replace,
  prevent, modify, schedule, branch, and repeat.
- An IR operation MUST NOT encode a card name, Oracle sentence, set code, or
  benchmark fixture as its matching rule.
- Each source AST form MUST have one lowering owner. Lowering MUST compose
  typed operands, instructions and ability frames and emit IR directly. It
  MUST NOT admit a card by matching a whole ability, and admission MUST NOT
  depend on the order of alternative lowerings.
- Each semantic kind MUST have one IR representation. Object selection MUST
  use one predicate representation for targets, affected sets, event
  subjects, searches, counts and costs. An operation, query or selector that
  bundles steps the compiler can order, or that fixes one predicate in its
  name, is an architecture defect.
- Predicates, value expressions, references and durations MUST be typed
  operand trees that the verifier, evaluator and projection read
  structurally.
- The compiler MUST resolve self-reference, linked abilities, named tokens,
  predefined objects, face relations, and referenced definitions to typed IDs.
- The verifier MUST check operation availability, operand types, control-flow
  integrity, dominance or initialization, suspension liveness, capability use,
  collection bounds, and serialization support before cardpack promotion.
- Each loop MUST declare whether a finite game collection, a rule-defined
  monotonic measure, a player-declared shortcut, or the game loop resolver
  governs termination. Repetition that returns to the same semantic state MUST
  enter the pinned game's mandatory or optional loop procedure. Interpreter
  fuel alone MUST NOT decide the game result.
- A program MUST expose a resumable continuation when its work can exceed one
  engine slice.
- IR code MUST query or propose. The canonical event reducer MUST perform state
  mutation.
- The interpreter MUST charge deterministic semantic work units. Wall-clock
  checks MAY protect the server, but they MUST NOT choose a game result.
- A native operation and its IR call site MUST declare complete input, output,
  side-effect, visibility, suspension, and event contracts.

The content compiler MUST track each definition through explicit states such as
`Unseen`, `InProgress`, `Complete`, and `Failed`. Recursive token, copy,
specialization, or linked-definition requests MUST share work by semantic key
and report a typed cycle when the rules do not permit recursion.

Parsing, linking, capability validation, optimization, cardpack emission,
runtime loading, and match demand are separate operations. Requesting one MUST
NOT trigger an undocumented broader step.

## 7. Events, transactions, decisions, and replay

The engine MUST separate proposed events, committed events, and projected
events.

- An `EventProposal` describes an event before replacement and prevention
  effects. It MUST carry the affected identity, source/cause, controller,
  proposed values, applicable rule context, and prior replacements.
- Replacement processing MUST recompute typed candidates after each applied
  effect. It MUST mark an effect instance consumed for that proposal according
  to the game rules.
- A committed event records the semantic change that the reducer can apply. It
  MUST contain enough provenance for triggers, last known information,
  auditing, and deterministic replay.
- A projected event contains one viewer's permitted representation. It MUST NOT
  share a serializer with authoritative events by convenience.
- A command transaction MUST stage and apply events through the canonical
  reducer. It MUST publish no partial authoritative state.
- The transaction journal MUST support rule-permitted rollback before a commit.
  The engine MUST prevent speculative actions from exposing hidden or random
  information that the rules cannot rewind.
- A rule operation that needs input MUST emit a typed `Decision` and a
  serializable `Continuation`. The continuation MUST record live typed values,
  instruction position, expected state revision, deciding player, legal choice
  schema, and visibility scope.
- Resuming a decision MUST revalidate identity, authority, state revision, and
  choice legality. A network reconnect MUST NOT duplicate the suspended action.
- All randomness MUST use the pinned deterministic RNG through a typed API.
  Each random operation MUST record its domain, draw position, and result in the
  private event stream.
- State hashes MUST use a specified canonical serialization. Rust memory
  layout, map order, pointer values, and `usize` MUST NOT enter the hash.

Native recipient cursor metadata MUST bind session, recipient, rules/content
identity and cursor schema. It MUST reject sequence gaps, stale or conflicting
records and broken previous-digest links without mutating the current cursor.
Duplicate history MUST be bounded; the initial native cursor retains one receipt.
Metadata-only cursor acceptance MUST NOT be interpreted as payload visibility,
digest or rules validation. Install a proposed cursor only with a successfully validated semantic
update. This additive native component does not change existing wire schemas.
Native observation digest profile 1 MUST use the shared canonical SHA-256 owner
and bind scope, previous position, next sequence and typed payload. It MUST NOT
hash its own digest field. Combined cursor/payload checking MUST verify the
payload on duplicate delivery and reject bad metadata before payload traversal.
This commitment is integrity evidence, not permission or source authentication.

Native zone-knowledge components MUST distinguish guaranteed membership from
known positions. Shuffle and concealed chosen reorder observations MUST remove
position constraints without removing justified membership facts, and MUST have
distinct canonical tags. The initial component admits at most 1,024 cards per
zone; larger inputs MUST reject without truncation. This is a partial recipient
component bound, not a new authoritative game limit. Scoped record application
MUST update knowledge and cursor together or neither on rejection. Source
permission, pinned-content validity and hidden-movement correlations remain
separate admission obligations.
Candidate ordered-zone checks MUST enforce exact public count, every remembered
position and all guaranteed multiplicities without reading authoritative hidden
contents or mutating knowledge. Acceptance validates this component only; it MUST
NOT imply cross-zone consistency, content validity or a probability distribution.

Source disclosure of an active game's player-library shuffle MAY expose its
public library owner to that game's participants, independently of content
inspection rights. It MUST NOT expose object order, private identity epochs,
random draws or RNG snapshots. Empty and single-card shuffles remain operations.
The native source adapter requires a validated production event and matching
active topology; it is not an arbitrary event authenticator or full batch export.
Other shuffle domains require their own explicit disclosure policy.

Recipient projection lineages MUST be revoked alongside handles on identity-epoch
rotation. An identity absent from a completed projection MUST NOT recover its
previous lineage from a private arena slot. Lineage allocation MUST remain
monotonic after revocation. Continuously observed zone changes MAY preserve
lineage; historical knowledge must be maintained separately from display links.

Internal checkpoint extraction from `MagicEngine` and `MagicState`, and encoding
of `MagicEngineRecord`, MUST exhaustively account for their source fields without
a rest pattern. Rebuilt caches, externally supplied pinned content and host
execution policy MUST be explicitly excluded rather than silently dropped. This
compile-time boundary check does not establish nested semantic completeness.
Internal combat encoding MUST exhaustively account for combat, attacker/blocker
assignments, damage-step history and damage divisions. Retained blocker history
and first-strike participation MUST NOT be inferred from current combat pairs or
current abilities. Combat MUST retain whether a creature was declared or entered
attacking even after that creature leaves combat, so empty-combat skipping does
not depend on the current attacker vector. This fact MUST survive hashing,
replay, checkpoints and recipient-root mapping; older layouts require their
pinned runtime rather than an inferred history value.
Internal pending-work encoding MUST likewise account for every in-flight action
field, stage-progress record and stored selection, and for boundary work, its
frame, observed triggers and turn start. Command origin is encoded once, as a
sibling of each enclosing record's command metadata. Only state-based,
subgame-return and evaluation boundary work MAY be persisted; restore MUST reject
the transient trigger-collection, trigger-placement and priority-grant stages.
Restore subject validation MUST name every in-flight stage explicitly; a stage in
which production suspends MUST NOT be rejected through a wildcard.
Program-evaluation and evaluation-work encoding MUST account for every
continuation, cursor, frame, request and damage-progress field. Batched damage
proposals MUST NOT be persisted inside an evaluation group. A paused damage choice
MUST carry its prevention progress, and evaluation work MUST NOT persist a
pending request.
Internal state encoding MUST likewise account for every field of the state
record and its nested topology, object, effect, knowledge, journal and
stored-outcome records, including element records encoded inside closures. Only
identity primitives with a private type marker and the RNG snapshot MAY be
encoded through accessors. A stored outcome's actor and command id MUST equal
the idempotency key under which they are encoded.
Knowledge grants are current rights, not observation memory. A region identity
rotation MUST revoke object grants on the moved objects and region-level grants
bound to the retired epoch; container grants follow their own container epoch.
A recipient MUST NOT derive remembered observations from internal grants.
A recipient checkpoint MUST reject an absent or unsupported required family
rather than drop it, and MUST NOT encode an unknown required value by omission.
Optional memory MUST carry a per-family completeness marker; a fresh export MUST
mark all memory absent, and a marker MAY rise only across a contiguous stream.
Shared combat structures MAY parameterize combat, object, historical-reference,
event and band identities, defaulting to authoritative types. Identity mapping
MUST retain all fields, vector order, blocked status, prior blocker incarnations
and damage-step history. Distinct remembered blockers MUST NOT silently collapse
under a mapping. Callers remain responsible for visibility, input bounds, shared
identity consistency and staging their binding tables on failure. Mapping MUST
NOT replay declarations, payments or damage and does not grant root admission.
Native reference-graph schema 15 adds current combat using these shared types.
Combat history references MUST resolve through already permitted graph bindings;
unbound historical references MUST reject without omission or allocation in
private-ID set order. Public declaration traversal MAY allocate local band names;
combat event anchors MUST share the existing gap-free event namespace. Export
admits at most `MAX_COMBAT_ANALYSIS_PERMANENTS` attackers, blockers, damage sources
and first-step participants, and `MAX_ENUMERATED_OBJECT_CANDIDATES` aggregate
history, blocking and damage-recipient edges. This partial component admission
does not restrict authoritative games or establish full fresh-checkpoint coverage.
Rust consumers MUST rebuild; existing wire schemas and frozen V8 are unchanged.
Combat baseline initialization MUST be restricted to fresh independently owned
engines with their dependencies already installed. It MUST install turn, priority
and combat together, validate through the shared state validator, restore all
three fields on rejection and poison failed construction. It MUST NOT overwrite
an existing combat, replay declaration/damage events or weaken live combat-history
transition validation. It consumes one unit of the existing semantic setup budget
and relies on shared state limits for combat size. Whole-root settlement remains
mandatory before the engine is returned. This native constructor is not a public
observation decoder and does not establish complete recipient root admission.
Shared turn state MAY parameterize turn, timestamp and source-reference identities
with authoritative defaults. Mapping MUST preserve every field, departed-player
status, normal-turn position, cleanup count and grant order. It MUST reject a
mapping that merges distinct skipped turns. Native reference-graph schema 16
adds this complete current-turn structure, reusing existing history and object
bindings. Aggregate queued-turn, skipped-part and extra-phase entries MUST be
bounded by `MAX_ENUMERATED_OBJECT_CANDIDATES` before export. Missing source rights
or unsupported historical/future turn bindings MUST reject, not erase facts.
A future turn MUST be referenced relatively, as player P's k-th next turn counting
every turn P takes, including extra and skipped turns, and MUST resolve to a turn
identity only when that turn begins.
This does not establish full recipient admission; Rust consumers MUST rebuild,
while authoritative wire layouts and frozen V8 remain unchanged.
Native reference-graph schema 17 adds the active game's continuous effects through
the shared effect mapper. Each field MUST pass its permission owner: object
sources, affected recipients and object operands through the reference closure,
timestamps and turns through the history namespaces, durations through the shared
duration mapper, and dependencies through exported effect handles. Every part's
operands MUST match its registered operation's shape, and every capture MUST
belong to a part or match a locked affected-object reference. Targeted grants
may retain that selector capture alongside the part's operands. Export MUST
preserve and permission-check both. Unknown operations, unexplained captures,
foreign flows, hidden recipients, missing dependencies and event-bound
durations MUST reject the export. Effect handles MUST be dense in creation
order, never arena slots.

For a spell's intrinsic target-count cost increase, the locked native record
may name its pre-cast hand object. Recipient cost provenance MUST name the
public spell occurrence when the source is exactly that spell's immediate
predecessor and pinned content declares the modifier. This does not disclose
the earlier hand incarnation or change sources for other cost entries or mana
payments. An unproven predecessor follows the normal retained-reference
disclosure check.
An independent root may use its own pre-cast card witness for that one locked
increase while constructing the public spell. It MUST NOT grant the same
self-reference exception to other cost fields or payment provenance.

A resolved ability used as a source MUST map to a retained ability row carrying
the same permitted references as a stack ability. A recipient root MUST rebuild
an activated occurrence from its activated announcement and a triggered
occurrence from its pinned trigger announcement and checked capture payload,
then retire that occurrence through the production zone reducer. At most 1,024 effects and
1,024 captures per effect are exported. Other effect families remain unadmitted.
Replacement and prevention captures MUST follow the production layout table in
`state/interception_layout.rs`; state validation MUST reject any other capture
shape for a produced predicate and class pair. Native schema 18 renames the field
to `effects` and admits replacement and prevention effects whose pair has a
layout. A pair without a layout MUST reject the export rather than disclose its
captures. Native schema 19 admits the remaining families. Query captures MUST
match a layout listed for their kind and tag, and scheduled captures one listed
for their operation, in `game/effect_capture_layout.rs`; tracked objects pass
the reference closure and the arming event uses the shared event order. A
delayed trigger's captures do not retain their scheduling tags. Object and player
captures MAY be disclosed through their ordinary permission checks. Scalar
captures MUST match an explicit public producer contract in
`game/effect_capture_layout.rs`; unexplained captures MUST reject the export.
A literal-capture grant MUST decode the pinned linear program, match every
capture in tag order, and bind one final scheduling call and its boundary.
Every retained scalar MUST be an actual integer literal. Empty and reference-only
schedules MAY use that same exact producer proof, preserving actual Capture writes
rather than unused declarations. Queries, decisions, unknown writes, nested control flow, and a
nonfinal scheduling call MUST reject that grant. Existing public target-power,
counter-cleanup and prevention-counter contracts retain their checked layouts.
Effect reconstruction MUST allocate local effect identities from the root's
arena, bind every graph identity through the caller's binder, and return records
the caller stages in one transaction. It MUST NOT evaluate, renew or replay an
effect from its cause. A root MUST reserve ordered timestamp anchors before
staging records that refer to them.
Linked scheduled trigger admission MUST check the pinned source ability's owner,
link group and scheduling program. A capture-free controller/token followup has
no captured row; its token definitions MUST come from the pinned ability with
exact parameter counts and known tokens. A linked spell followup whose source
locks one target and whose resolution takes one player retains that player.
For a cancellable schedule, the last capture MUST name the payer. The
registration retains the same payer in its trigger payload and uses that
player for a player-scoped boundary. The player who controlled the original
ability as it resolved controls the delayed trigger and determines its place
in APNAP order. Recipient roots MUST check the payer capture type, cost and
boundary against the pinned producer.
Object-bound followups keep
their object capture. A literal-bound followup MUST additionally match its
pinned source producer's capture contract and scheduled step. Other linked
shapes MUST reject admission.
Native action registrations MAY retain their historical trigger payload only
when the pinned producer establishes its exact typed shape. Recurring marked-land
cleanup MUST retain the producer's counter tag and distinct tracked public object
references. Delayed unblocked observers MUST preserve their attacker and, when
registered for one object, their separate equal watched-object slot. A capture-free
spell watcher for each blocker has no payload. Prevention-counter riders MUST
retain their public target and nonnegative prevented amount bounded by the pinned
shield. Combat payment and target-destruction followups retain one public historical
object. Same-owner link groups and the actual armed followup MUST match, and every
reference still passes the recipient closure. Unknown producers or malformed
scalar/reference slots MUST reject; reconstruction MUST NOT re-arm these effects.
Catalog-event paired followups MAY retain public object/player payloads only
when their same-owner, same-group source's pinned linear resolution records
those exact typed capture slots and registers that followup. The contract MUST
preserve capture-tag order and object/player conversion provenance at every
registration. It MUST reject scalar captures, queries, choices, unknown writes,
captures added after registration, foreign links and malformed payloads.
Declared but unwritten captures MUST NOT create a payload or disclosure grant.
Every retained reference still passes the ordinary permission-checked closure.
Ordinary trigger captures MUST follow their native observer's historical input
shape. An attached unblocked-creature observer retains exactly one public
defending player, even when its pinned resolution does not consume that player;
the attached-object trait and a bound resolution program are required. A
permanent-tapped observer retains its player and one tapped object only for an
any/attached subject whose pinned resolution takes an object parameter. A
source-only subject retains only its player. These facts MUST NOT be recomputed
from later combat, attachment, controller or object state.
Linked source combat, step and public damage-departure observations MAY retain
their ordinary native observer inputs when their same-owner, same-group pair
has a bound resolution. Source combat observations carry no captures; a step
observation carries its player or its declared damaged-and-dead object, and a
battlefield-to-graveyard damage observation carries one departed object. These
inputs precede the source resolution and MUST NOT be inferred from its program
captures. This grant MUST NOT admit synthetic followup payloads, private
departures, foreign links or unbound pairs. The ordinary reference closure
still controls disclosure.
Capture-free delayed source observers MUST prove their complete pinned native
registration factory and same-owner link. A combat observer drops its watched
object bookkeeping slot and emits no captures. A source control-loss observer
retains exactly the registered object; a paired payload may arm the group's
distinct delayed-followup role. Only the public current-object and battlefield
return producer is admitted for that payload. Actual Capture operations,
unknown writes or queries, choices, foreign links and scalar payloads reject;
unused capture declarations write nothing. Every retained object still passes
the ordinary reference closure.
Native schema 20 adds every participant's player state. Mana sources MUST map
through the reference closure, and participation and mana production events
through the shared event order. An opponent's outside-game pool MUST be
exported only as a count. Schema 73 additionally binds the recipient's own
remaining active-game outside-game definitions as a canonical multiset, with
no physical component IDs; its size MUST agree with that recipient's
player-state count. This is not the candidate set of a choice that can reach
an enclosing game's cards.
Schema 74 binds a root-game outside-card replacement choice to its active
effect and the chooser's canonical candidate-definition multiset, without
physical component IDs. The root MUST rederive that set from the production
effect and inventory before admitting the continuation. Schema 75 extends
that chooser-only multiset to subgame choices, including cards in enclosing
games. The player view MUST bind those definitions to its scoped candidate
ordinals, and the host MUST resolve an ordinal against the current production
choice. The chooser graph MUST flag a candidate set that needs enclosing-game
state. An independent root MUST reject that continuation until it can
reconstruct those facts; the multiset alone is insufficient.
An evaluated draw's outside-game choice also binds the live resolving stack
object and remaining draw count. The independent root MUST reconstruct the
draw from its pinned program, rederive the active replacement and private
candidate set, and resume the remaining draws through the evaluator. The
continuation carries recipient handles and definitions. Native component
identities and evaluator registers stay local to each engine.

Native schema 21 adds every public zone other than the battlefield
and stack, with all its cards in region order. A card the recipient cannot
fully see, or any container content, MUST reject the graph rather than drop
from the zone. Native schema 22 adds the active flow's priority state without
the window's local revision fence. Native schema 23 gives each stack spell its
card row. A graph root MUST place the stack bottom first, after retained
snapshots and ability occurrences. It MUST install retained combat as an
initial fact with the priority window, never by replaying declarations.
Combat-opponent relations MUST derive from that combat, and stored relations
MUST reject until they have a construction. A root MUST grant its recipient
exactly the current hidden rights the hypothesis carries, never remembered
cards. A sampled hypothesis MUST be drawn from a stream separate from the
game's RNG, and every deal MUST satisfy the recipient's knowledge and hold
every card its rights name. Native schema 24 marks a pending decision or
paused transaction, and a graph root MUST reject it until the decision
context has a construction. Native schema 25 adds the stored relation records
with source, creation time and duration. A root MUST install them after both
endpoints exist and MUST reject a row relation that neither derives from
combat nor has a record. Native belief search MUST build every world from the
recipient's graph and a sampled hypothesis, never from the live engine. A
pending decision MUST be reached by replaying the public actions since the
recipient's last stable graph in every world, and a dispatched answer MUST
resume the pending command. Native roots MUST be certified for reversible
planning, and a search reached through a prefix MUST treat returning to any
position the prefix passed through as a planning cycle. A root
MUST allocate an original stacked trigger's identity by queueing and placing it
as production does, never by replaying its triggering event. An explicitly copied
trigger instead allocates its unique occurrence identity in ObjectCreated; it
MUST NOT enter the pending trigger queue or repeat activation costs/history.
State, event and recipient codecs retain this copy fact. Copies preserve the
source, captures and announcement selections through checkpoint and independent
recipient-root reconstruction. Tokens MUST NOT
take a physical witness or count toward a decklist. A root MUST create each
live token at its battlefield index, and MUST capture a departed token by
creating and retiring one.
A graph root MUST place every public row from a witness card of its definition
and owner and deal the hidden zones exactly as the hypothesis orders them. It
MUST stage the turn state before any row that names a turn, and give earlier
turns identities in chronological order below the current turn's. A family it
cannot construct MUST reject the graph. In a complete sampled root, a retained
card snapshot MUST be captured from its hypothesis successor: a public card of
the same definition and owner, used for one snapshot only. The successor moves to the snapshot's
state and back to its exact place, and a capture whose characteristics differ
from the snapshot row MUST reject.
A cost-only root MAY reconstruct a disclosed departed incarnation from a
separate witness of its recorded definition and owner, then retire that witness
through the production zone reducer. It MUST NOT bind that witness to a current
card by matching definition or owner. Such a root MUST preserve the missing
physical-successor link as unavailable in its ephemeral query domain and reject
exact cost claims that require the link. It MUST exclude retired construction
witness components from cost-visible outside-game inventories and choices.
Selected captures of one incarnation
MUST share that incarnation; a constructor without this coverage MUST reject
multiple captures and captures of a present incarnation. These roots MUST stay
outside authoritative checkpoint and sampled-search APIs.
Retained information for a reconstructed source MUST be captured by a
production zone transition of a local incarnation: a stack ability created
from the occurrence's bound announcement and then retired, or a witness card
of the snapshot's definition and owner placed as the snapshot describes and
then moved on. Programs and captures MUST come from production selection.
Stored designations in the graph's supported kind/value/duration shapes MUST
retain their slot, source and timestamp and be staged after object placement;
unknown shapes or unbound historical references MUST reject. Stored relations
MUST be installed only after both endpoints exist. Any other unconstructible
fact MUST reject rather than be lost.
Zone knowledge MUST keep undisclosed withdrawals as an uncapped allowance
against remembered members, and a withdrawal MUST forget only a remembered copy
at no known position. Library adapters MUST count positions from the top,
disclose a leaving card only if the recipient can see it at its destination and
an entering card only if its retained information was visible to them.
A hand withdrawal MUST be attributed to a library only when the revealed card
is not remembered in the hand and every undisclosed hand card came from that
library; an undisclosed card of unobserved origin MUST block attribution.
A knowledge batch MUST carry one committed batch's records in event order, with
library positions computed against each library's size before the event, never
from later state. A position reveal MUST become a membership bound when a later
event in the batch touches that library. Each library withdrawal MUST be
followed directly by the same card's hand entry, and a recipient MUST pair a
hand entry only with the withdrawal immediately before it from the library the
entry names. A recipient MUST apply a batch to a copy and install it with the
new cursor only after every record applies; a rejected batch MUST change
neither. Recipient adapters MUST disclose a face-down card only to a viewer who
controls it or holds definition knowledge of it; a public region alone MUST
NOT disclose the card. A fresh knowledge export MUST contain only what current
rights show through region policy, region grants and object grants. It MUST
NOT contain an in-flight decision's transient inspection, and the knowledge a
complete stream accumulates MUST refine it. Memory MUST be marked complete only
by an export before the first committed batch, absent by any later export, and
accumulated only by a contiguous stream from the cursor head where it began.
A knowledge checkpoint MUST decode only its canonical encoding. It MUST reject
other rules or content, definitions outside the pinned pack, and any record
the cursor, zone knowledge or lineage validators reject. A reference graph
message MUST carry its codec version and graph schema, and a reader MUST
reject any other version of either and a graph pinned to another pack. Each
handle namespace MUST travel in one fixed identity shape, and decoding MUST
reject an identity no graph produces. A recipient checkpoint header MUST name
every family present with its version, in ascending order. An importer MUST
refuse an absent or unsupported required family with a typed capability error
before decoding any family, and MUST NOT drop a required family from an
accepted checkpoint. The knowledge, graph and hidden rights MUST name the same
recipient, content and participants. Rights MUST fit their zones and MUST
NOT include memory. The recipient search artifact MUST export only its own
functions, MUST refuse a private checkpoint, and MUST return the native
search's response bytes exactly for the same pack, checkpoint and request.

Production replay applies committed events. Audit replay re-executes commands,
decisions, and RNG draws under the pinned ruleset and compares the complete
event sequence and state hash after each atomic command.

## 8. Rules evaluation and extension points

Rules code MUST expose named, typed extension points. Cards and modules MUST NOT
receive a catch-all callback for every command or mutation.

The initial extension vocabulary SHOULD include:

```text
CommandKind        legal player intentions
RuleQueryKind      permissions, restrictions, costs, characteristics, targets
EventKind          proposed and committed semantic events
TriggerKind        event subscriptions and trigger conditions
ReplacementClass   ordering classes for replacement and prevention
LayerKind          continuous-effect ordering within a rules release
StateBasedKind     state-based conditions and actions
DecisionKind       typed player or controller input
ProjectionFactKind viewer-visible semantic changes
```

- Each subscription MUST declare event/query kind, relevant zones or object
  classes, source, lifetime, and a typed predicate. The engine MUST build
  candidate indexes from those declarations.
- A card ability MAY create instances of registered effects. It MUST NOT insert
  a new global phase, layer, zone, event kind, or serialization tag at runtime.
- A new fundamental kind requires a ruleset or engine capability update. The
  content compiler MUST fail closed until that capability exists.
- Magic's layer order, replacement priorities, state-based-action sequence,
  trigger timing, APNAP order, and priority machine MUST live in the Magic rules
  module. The game-neutral kernel MUST NOT pretend that other card games use
  those concepts.
- Other games MUST implement the shared deterministic contracts for commands,
  decisions, events, RNG, replay, projections, and bounded execution. They MAY
  supply different zones, turn systems, conflict resolution, and terminal
  rules.
- Multiplayer order MUST use a player or team ring that survives departures.
  Code MUST NOT encode two-player assumptions in event delivery, choices,
  combat, visibility, or terminal checks.
- Viewer projection MUST consult typed knowledge capabilities. A boolean public
  flag cannot represent searched cards, face-down exile, controlled-player
  access, delayed spectators, and shuffle-forgotten identity.

## 9. Work scheduling, caches, and live storage

Browser-local seat controllers belong to the hosted service. That local
capability does not authorize hosted state edits or rules hot reload.

- Deferred and cyclic rule work MUST use deduplicated typed worklists with
  explicit `Unseen`, `InProgress`, `Complete`, and `Failed` or invalidated
  states.
- Trigger, replacement, continuous-effect, legality, and projection candidates
  SHOULD be indexed by the smallest stable semantic keys that exclude no valid
  candidate.
- A changed fact SHOULD invalidate consumers that can observe that fact. Whole
  match invalidation requires a documented rules dependency.
- Magic state-based actions MUST use one central fixpoint process because the
  rules require repeated checks. An optimized dirty-category implementation
  MUST provide a verification mode that compares it with a complete scan.
- Derived-characteristic evaluation MUST follow the pinned layer, timestamp,
  and dependency rules. A cache key MUST include every fact that can change the
  result, directly or through an epoch tied to precise invalidation.
- A cache used to break semantic recursion or complete a rule query is
  mandatory. An acceleration cache is optional and MUST save more work than its
  lookup, invalidation, memory, and code costs on representative matches.
- Risky caches SHOULD offer a check mode that recomputes hits and compares the
  complete typed result. An incomplete key is a correctness defect.
- Live records SHOULD use dense IDs, enums, packed flags, arenas, slabs, arena
  ranges, bitsets, and small inline collections. They SHOULD avoid per-object
  strings, `Arc`, `Rc`, trait objects, node-based maps, and individual heap
  allocation unless measurement supports the exception.
- Match work MUST scale with live objects, active effects, candidate choices,
  and emitted events. A normal action MUST NOT scan the full card catalog or all
  registered extensions.
- An effect over a set MUST be proposed as one batch unless the pinned rules
  require sequential events. Per-batch work such as trigger collection,
  state-based checks and replacement selection MUST NOT be multiplied by the
  size of the set.
- A rule program MUST NOT scan a game collection inside an iteration over a
  game collection unless the outer item bounds the inner candidates. Work
  that grows faster than linearly in the candidates requires a rule that
  defines the larger domain.
- A reusable runtime path MUST carry scaling evidence: structural counters
  that grow linearly across at least three candidate-set sizes.
- Long rule-defined work MUST yield through typed continuations. Resource
  exhaustion MUST pause or quarantine the match with a reproducible trace; it
  MUST NOT skip effects, choose for a player, or invent a win, loss, or draw.
- Loop detection MUST distinguish an engine work cycle from a game-rule loop.
  Repeated state hashes or client commands alone do not prove a mandatory draw.

## 10. Rust implementation requirements

- Rules and content crates MUST deny unreviewed `unsafe`. A crate that needs
  `unsafe` for memory mapping, a VM, or a codec MUST isolate it behind a small
  validated API and run Miri or sanitizer tests where supported.
- Authoritative match state MUST use owned arenas and typed IDs. It MUST NOT use
  self-referential structures, raw pointers, leaked references, or interior
  mutability to evade transaction boundaries.
- `dyn Any`, string-keyed maps, `serde_json::Value`, untyped `Box<dyn Fn>`, and
  downcast-based extension state MUST NOT carry production rules semantics.
- A trait object MAY select one game implementation at the match-host boundary.
  Hot operations inside a match SHOULD use typed enums, dense handler tables,
  or monomorphized code where measurement supports it.
- The engine MUST NOT make each card, token, or ability a generic Rust type.
  Card-scale variation belongs in data and typed IR; Rust generics should model
  stable engine abstractions.
- Async code MUST stop at the match actor boundary. The deterministic reducer,
  rule queries, IR interpreter, and projection functions MUST NOT await, read a
  wall clock, perform I/O, or depend on a Tokio task schedule.
- User, network, content, and extension errors MUST return typed failures with
  source context. Invalid input MUST NOT panic the process.
- Arithmetic that affects rules MUST use checked operations and defined numeric
  domains. Overflow MUST produce an engine fault and trace, not wrap or
  saturate.
- Stable formats MUST assign explicit numeric tags. They MUST NOT serialize
  Rust enum discriminants, struct layout, type names, pointer width, or compiler
  metadata as a contract.
- Result-affecting iteration MUST use ordered storage or an explicit stable
  order. Randomized hash seeds and parallel task completion MUST NOT alter an
  event sequence.
- Locks MUST remain outside a live match's rule state. One actor owns and mutates
  a match; shared cardpacks and frozen rulesets use immutable shared ownership.

## 11. Cardpacks, snapshots, protocols, and compatibility

- The [Oracle lowering reset](oracle-lowering-reset.md#reset-rules) starts a
  new IR baseline. Until it closes, catalog, program, state and event hashes
  may change, IR tags are reassigned without reserving removed pre-reset
  tags, and each affected version moves once per integration batch with no
  per-step migration record. Readers MUST still reject every version they
  were not built for. Pre-reset cardpacks, checkpoints, replays and
  recipient exports MUST be rejected and regenerated; no upcaster, hash
  adapter or retained evaluator exists for them. Matches in progress stay
  on their pinned runtime. The rules below apply again from the baseline
  the reset closes on.

- Rules IR 131 verifies the bounded library walk and the linked top-exile
  play grant. Magic wire and public schema 151 and state codec 159 retain
  the observed visits and successful
  graveyard arrivals in a suspended walk. PlayerView history delivery 6
  issues the exact creature arrival against the resolving activation.
  Recipient graph semantics 233 authenticate that receipt before
  reconstructing the affected entry choice.

- Cardpack envelope 95 and catalog sections 208 and 209 encode the actual
  caster capture and the checked mana-value bound for cast triggers.
  The observer records the caster as one typed player. The mana-value test
  reads the observed spell on the stack, including its announced X.
  Recompile published and locally authored cardpacks at these versions.

- Rules IR 130 verifies a bounded conversion from a target set to distinct
  object incarnations. Destruction uses the revalidated announced targets
  in one proposal. Recompile cardpack programs at this IR version.

- Magic wire and public schema 150 carry prospective mana picks at exact
  positions among issued source picks. State codec 158 versions checkpoints
  for ordered mana payment. Recipient graph semantics 232 use the retained
  assistant window to rederive the caster's source offers and selections.

- Magic wire and public schema 149, state codec 157 and state hash profile
  123 retain ordered as-copy decisions during token entry. Recipient graph
  codec 82 and semantics 231 bind the choices to the resolving occurrence
  before applying later counter, tap and sacrifice instructions.

- Rules IR 129 verifies the action that opens a linked called coin series.
  Cardpack envelope 94 and catalog sections 207 and 208 carry counted
  activation predicates. Magic wire and public schema 148, state codec
  156, event codec 120 and
  state hash profile 122 preserve the call, the settled random outcome and
  the pending decision. Recipient graph codec 81 and semantics 230 retain
  the chooser-visible win count. PlayerView history delivery 5 authenticates
  that count against the resolving ability and source. Recompile cardpacks
  and recreate checkpoints, replays and recipient exports at these versions.

- Rules IR 128 verifies checked placement on the bottom of an owner's
  library and sampling from an ordered, bounded list of missing counter
  kinds. Recompile cardpack programs at this IR version.

- Rules IR 127 verifies named card creation and bounded uncalled coin
  series. Cardpack envelope 93 and catalog sections 206 and 207 retain
  the verified named definition. Magic wire and public schema 147, state
  codec 155, event codec 119 and state hash profile 121 preserve each
  settled flip and the pending replacement. Recipient graph codec 80
  and semantics 229 preserve virtual card identity and pending coin
  choices. PlayerView history delivery 4 authenticates the settled
  flips used to rebuild a pending choice. Recompile packs and recreate
  snapshots, replays and recipient exports at these versions.

- Magic wire/public schema 146, state codec 154, event codec 118 and state
  hash profile 120 retain destruction protections and keyword counter
  placement times. The committed event stream identifies a used regeneration
  shield so its rider can observe consumption. Recipient graph codec 79
  and semantics 228 rebuild pending protections and preserve counter order
  against later ability changes. Recreate checkpoints, replays and recipient
  exports at these versions.


- Rules IR 126 verifies bounded batches of uncalled coin flips. It retains
  the ordered random outcomes and passes one heads count to the linked
  effect. Recompile cardpacks at this IR version.

- Rules IR 125 verifies private selection from an inspected library window
  and exchange of two life totals. The selection reveals and moves only the
  chosen card, then puts the remainder on the bottom in the specified order.
  The exchange calculates both adjustments from the same pair of totals and
  uses the ordinary life-change rules. Recompile cardpacks at this IR version.

- Rules IR 124 verifies simultaneous mandatory sacrifices and sampled
  directed attack requirements. Sacrifice choices are prepared in APNAP
  order and their moves are staged together. Magic wire/public schema 145
  and state codec 153 encode the prepared choices. Recipient graph codec
  78 and semantics 227 reconstruct completed roles, including the history
  of a permanent whose eligibility changed during a concession. Random
  attack requirements use the existing committed random outcome and expire
  at the end of combat. Recompile cardpacks and recreate checkpoints and
  recipient exports at these versions.

- Rules IR 123 adds untargeted counter distribution and coordinated bounded
  draws in APNAP order. Counter choices retain positive shares and apply
  them together. Bounded draws collect each count before running the
  ordinary draws and use committed draw receipts for any life gain. Magic
  wire/public schema 144 and state codec 152 retain those cursors.
  Recipient graph codec 77 and semantics 226 rebuild the division and
  public draw progress from the pinned action and the resolving object.
  Recompile cardpacks and recreate checkpoints and recipient exports at
  these versions.

- Rules IR 122 adds bounded source-attributed damage and successive
  add-or-remove choices for the existing counter kinds on one target.
  Replacement-aware land mana queries use the same typed eligibility
  operands for your lands, your basic lands and opponents' lands. Magic
  wire/public schema 143 and state codec 151 retain the staged counter
  answers before the batch commits. Recipient graph codec 76 and semantics
  225 rebuild the affected target, chooser, ordered counter kinds and next
  offer. Recompile cardpacks and recreate checkpoints and recipient exports
  at these versions.

- Rules IR 121 adds a command-zone emblem action. The creator ability
  authorizes a derived emblem template. Each marker retains its own owner
  and identity. Artifact envelope 92 and the official and local catalog
  sections 205 and 206 encode the creator edge and counted untap costs.
  Magic wire/public schema 142, state codec 150, event codec 117 and state
  hash profile 119 carry the emblem template identity. Recipient graph
  codec 75 and semantics 224 preserve each marker's independent identity
  and owner. Recompile cardpacks and recreate checkpoints, replays and
  recipient exports at these versions.

- Rules IR 120 adds a public library-pile action with a bounded revealed
  window, one partition and a choice between two labeled piles. The
  unchosen cards use the ordinary graveyard-ordering and movement path.
  Magic wire/public schema 141 and state codec 149 retain the staged
  resolution. Recipient graph codec 74 and semantics 223 bind the window
  to the library owner and reconstruct each choice under the current
  chooser. Recompile cardpacks and recreate checkpoints and recipient
  exports at these versions.

- Rules IR 119 adds a condition that reads whether the retained battlefield
  incarnation had any counters. Intervening conditions use the same
  retained object at trigger placement and resolution. Recompile cardpacks
  against that IR.

- Rules IR 118 adds an entry predicate for inclusive counts of permanents
  controlled by the incoming object's prospective controller. It reads
  current card types and supertypes at the entry boundary and can exclude
  the incoming incarnation. A counter-copy action reads one departed
  incarnation's retained counter bag and places the same quantities on one
  validated live permanent in kind order. Recompile cardpacks against that IR.

- Rules IR 117 adds an entry predicate for a minimum number of
  participating opponents and a keep outcome for a declined inspected-card
  offer. Recompile cardpacks against that IR.

- Rules IR 116 adds private inspected-card placement and typed counter
  transfer. Recompile cardpacks against that IR. A private placement
  retains one inspected candidate and an optional first-offer decline
  marker. The counter-kind domain comes from the bound donor's inventory.

- Magic wire/public schema 140 adds the typed untap-symbol rules-text token.
  State codec 148 retains the current evaluated counter-payment request.
  Recipient graph codec 73 and semantics 222 derive its target, payer and
  fixed tax from the pinned resolving program and the chooser-visible
  modal position. Root reconstruction dry-runs completed occurrences
  without collecting another payment or committing their effects again.
  Recreate checkpoints and recipient exports at these versions.

- Cardpack envelope 91 uses official catalog section 204 and local catalog
  section 205 to encode the untap cost flag. The ordinary activation cost
  uses creature readiness and the existing untap replacement planner.
  Recompile cardpacks at these versions.

- Magic wire/public schema 139 adds a typed counter-kind ID to scalar
  requests, selections and candidate graphs. State codec 147 binds the
  selected donor incarnation and typed answer in the evaluating program.
  Recipient graph semantics 221 rederive the legal counter kinds from the
  pinned program, its announced targets and the donor's public counter bag.
  Only the decision authority receives the choice through the existing
  scalar-choice envelope. The recipient binds the donor from the announced
  targets. Reject predecessor schemas and keep older games on their
  pinned engine tuples.

- Recipient graph semantics 169 reconstruct a committed counter-payment prefix
  before its source-count guarded library inspection. Replaying the typed
  prefix MUST NOT offer payment or counter a spell again. Only a target
  legality bit proven unused by every suffix operation MAY be ignored;
  registers, requests, frames, captures and remaining work MUST still agree.
  Reject graph semantics 168 and preserve older pinned engine tuples.

- Optional public stack `split_face_index` identifies physical half 0 or 1 from
  the spell representation. It is absent for face-down spells and abilities.
  It changes neither checkpoints nor recipient-graph semantics. Older clients
  ignore the additive field; older hosts retain the single-face text fallback.
  Host API 1.8.6 exposes it without raising the required minor version.


- Exact-position local challenge observation uses its own optional schema/ABI 1
  without changing checkpoint or retained puzzle schemas. An objective MUST bind
  the exact root, player and enclosing root-flow deadline; expiry precedes a
  terminal win and concessions cannot earn completion. Observation MUST NOT
  change the position or claim journal ancestry. The local attempt owner MUST
  bind immutable challenge/runtime/content identity and verify writer, branch
  and durable journal lineage before issuing a receipt. See
  [exact-position challenges](editor-challenges.md).

- Recipient graph semantics 137 retain interleaved group and discard-placement
  progress only through the shared validating native planners. Prior placements
  MAY disclose their selected cards and topdeck order only to their decision
  authority. A revealed foreign hand MUST NOT disclose its buffered answer.
  Foreign placement answers MUST remain root-only hand-slot hypotheses, or
  explicit seeded proposals in a domain separate from group guesses and match
  RNG. Reconstruction MUST consume every supplied permitted fact and private
  guess at the exact native stage and reject unused or malformed progress.
  Rebuilding a prefix MUST NOT stage its buffered moves. Reject graph 136,
  publish matching certified bundles and preserve exact older runtime tuples.
  Codec 5 adds group field 14 and placement field 10; native/public layouts keep
  their versions.

- Recipient graph semantics 136 admit a scalar decision inside an independent
  public-player loop only when its pinned verified IR proves that completed
  iterations cannot feed future values. The current participant and frozen
  public turn order MUST agree with production reconstruction. Roots MUST NOT
  replay earlier ante moves, life changes or private library reads. Export MUST
  compare the retained and reconstructed continuation except proven dead
  loop-local outputs and historical work accounting; all live values, requests,
  captures, invalidity and frame bindings MUST agree. Only the current library
  hypothesis MAY supply its current top object. Before omitting historical work
  accounting, export MUST prove that the retained budget covers every remaining
  answer using the interpreter's prices. The finite verified program supplies
  the root's work bound. Reject graph 135 semantics, publish
  matching certified bundles and preserve exact older runtime tuples. Codec 5
  adds PendingValueChoice field 9; native and public layouts retain versions.

- Recipient graph semantics 135 and codec 5 represent a proven unused ordinary
  zone-trigger object slot without a historical identity. Export MUST validate
  the native capture, and independent roots MUST revalidate the pinned verified
  source-only program and its absence of capture-consuming staging, queries or
  native extensions. Core actions MUST have an explicit capture-independence
  proof; this boundary currently admits only ordinary destruction. Actions such
  as Madness read their resolving context and MUST retain their exact capture.
  Only then MAY roots supply the local source as an irrelevant typed witness.
  Used captures MUST retain their visibility and binding requirements.
  Reject graph 134 semantics and codec 4; publish matching engine, client and
  recipient-search bundles and preserve exact older runtime tuples. Native
  checkpoint, event, hash and public MTG layouts retain their versions.

- Recipient graph semantics 134 admit life-protected destruction payments only
  with the production program's exact cost, regeneration and frozen public set.
  The native payer and APNAP eligibility MUST match the current offer. Atomic
  pauses MUST retain exact departed incarnations before state and cursor commit;
  following offers MUST account for life paid in the same boundary. Complete
  roots MUST preserve committed destruction and the current stage, rejecting
  malformed markers and unrelated private successor claims. Privacy fixtures
  MUST use explicit payments and separate source-order search coverage. Reject
  graph 133 semantics and publish matching engine, client and recipient-search
  bundles. Preserve exact older tuples; codec 4 and native/public layouts keep
  their versions.

- Recipient graph semantics 133 admit each-player damage/payment sequences only
  with the native planner's exact payer and index. A first prompt MAY precede the
  resolving marker when its subject is the current top stack object. After random
  exile commits, only the chooser's surviving inspected top window is visible.
  Complete roots MUST bind permitted order against their sampled library and
  validate the native current domain/order without repeating RNG or exile.
  Cost-only roots MUST retain ordered-inspection refusal. Unknown positions and
  uninspected identities MUST remain hidden; malformed payer indices, membership,
  owners and order MUST reject. Reject graph 132 semantics and publish matching
  engine, client and recipient-search bundles. Retain exact older runtime tuples;
  codec 4 and native/public layouts keep their versions.

- Recipient graph semantics 132 derive staged multiplayer history from the
  pinned native production plans. Only public and the decision authority's own
  hand answers may be bound into recipient facts. A revealed foreign hand MUST
  NOT reveal its buffered selection or optional count before commit. Concealed
  prefixes MUST come from explicit root-only hand-slot hypotheses or a separate
  deterministic proposal seed, never host-private history. The root MUST validate
  count, membership, owner, distinctness, prior stage and exact current choice,
  reject unused overrides, and re-export the same graph. Submitted selection order
  MUST survive independent object allocation and native checkpoint restoration.
  Reject graph 131 semantics, preserve exact older runtime tuples and publish
  matching engine, client and recipient-search bundles. Codec 4 and native/public
  layouts retain their versions. Already answered discard-placement compositions
  remain an explicit admission gap until their intermediate continuations pass.

- Recipient graph semantics 131 admit Prepared only with the production rule,
  slot-zero permanent designation and its exact frozen source incarnation.
  A live nonphased prepared permanent MUST have one linked exile spell copy;
  the copy MUST retain the frozen Prepare profile, spell face and original
  controller as owner. Casting permission follows the current source controller.
  Virtual spell copies MUST NOT consume or invent physical inventory cards.
  Recipient and payment roots MUST construct their representation and select
  their spell program from the pinned face, retaining the public link without
  consulting host state. Missing, duplicate or forged links and profiles MUST
  reject. Phased-out sources retain their designation without a live copy.
  Reject graph 130 semantics, preserve exact older pins and publish matching
  bundles; codec 4 and native/public layouts retain their versions.

- Recipient graph semantics 130 preserve static current-top library visibility
  without a permanent position grant. Only the eligible controller's current
  top may use the native look permission; source control, phasing and top
  changes MUST take effect immediately in both recipient and payment roots.
  A cast-only permission MUST NOT disclose a printed face. ReferenceGraph
  field 57 carries the current static top-look scope separately from durable
  knowledge. Pinned program admission and concrete roots revalidate its live
  source, controller and phasing. Field 56 binds only that current-top
  occurrence and its issued front/back
  cast capabilities. Missing, foreign, duplicate, definition-bearing or
  unoffered aliases MUST reject. Complete roots MUST bind the explicit hidden
  hypothesis and revalidate its native casting offer. Facts-only cost roots
  MUST preserve uncertainty for a blind source until its host announcement
  produces chooser-visible payment facts. The exact current top of an open
  casting continuation is visible only to its decision authority; cancellation
  MUST withdraw that transient position without a durable grant. Cost planning
  MAY advance the exact announced top into the stack while preserving physical
  components, all remaining known positions and unknown cardinality; unrelated
  library movement MUST remain unavailable. An unoffered scripted source MUST reject as
  an illegal action without private alias lookup or recipient dispatch bypass.
  Codec 4 and native/public versions stay fixed; reject graph 129 semantics
  and publish matching bundles while preserving exact older runtime pins.

- Recipient graph semantics 129 admit Disguise and Manifest opaque profiles.
  Disguise assignments MUST carry the printed mechanic; Manifest MAY conceal
  any physical card. Only the fixed ability granted by the public Disguise
  face-down profile may export without a printed source identity. Other
  face-down source abilities MUST reject. Special-action offers MUST share
  production eligibility and payment predicates, including Manifest's mana
  cost and a printed Morph alternative.
  A face-down Foretell exile row MUST carry its public creation time in the
  graph-local ordered timestamp namespace. Export MUST NOT reveal the printed
  face or native timestamp to another recipient. Both complete and payment
  roots MUST preserve its order against the current turn start; missing,
  unbound, unrelated or non-exile timing MUST reject. Later-turn casts MUST
  validate the same production Foretell permission as initial announcement.
  ObjectRow adds optional foretold_at field 14 under codec 4. Reject graph 128
  semantics; publish matching bundles and preserve exact older runtime pins.

- Recipient graph semantics 128 admit Cascade's exact recorded public exile
  prefix and matching original spell capture while that typed trigger resolves.
  Both recipients MUST retain the same pending public selection; only the
  production decision authority may answer. Foreign waiting admission MUST
  verify the pinned Cascade producer, and independent roots MUST reject changed
  candidates, captures, malformed prefixes, private inspection or decision
  authority.
  A retired original spell's physical successor remains a root-only hypothesis.
  Unearth's empty-capture delayed exile MUST derive from its exact linked
  graveyard activation and end-step payload. Other empty-capture triggers MUST
  retain their existing schema requirements. Codec 4 and native/public layouts
  remain unchanged; publish matching bundles and preserve exact older pins.

- Recipient graph semantics 127 admit a printed Madness source capture only
  when a public typed discard trigger witnesses the exact retained hand
  snapshot. The capture MUST remain an isolated departed incarnation; export
  MUST NOT assert its physical successor or disclose unrelated hand cards.
  Printed Raid self reductions MUST use the existing intrinsic spell-cost
  binding and preserve the frozen positive adjustment. External, additional
  and payment sources MUST retain their existing disclosure requirements.
  An instructed cast MUST retain its transaction player separately from its
  decision player. Reconstruct the payer from the exact current production
  instruction; a foreign payer or missing instruction MUST reject.
  Codec 4 and native/public layouts remain unchanged; earlier graph semantics
  MUST reject and retain exact older runtime pins.

- Recipient graph semantics 126 admit a public completed nonland return before
  an evaluated library-window decision. Export MUST recover the complete saved
  evaluation from the exact departed public battlefield incarnation, its
  effective owner and the pinned typed program. Independent roots MUST recover
  the same request and retained ordering answers without staging the return or
  any replacement again. Admission MUST reject private or missing snapshots,
  land targets, different target restrictions, non-hand destinations, relocation
  riders and unsupported branches or queries. No VM state or successor identity
  is exported. Codec 4 and native/public layouts remain unchanged; earlier
  graph semantics MUST reject and retain their exact runtime pins.

- Recipient graph semantics 125 name the current public connive occurrence in
  the pinned program's ordered target sequence. Export MUST dry-rederive the
  complete retained evaluation using only permitted public target operations.
  Independent roots MUST recover the same discard or optional phase-out request
  without applying earlier draws, discards or counters again. The marker MUST
  be bounded; it MUST NOT contain VM registers, interpreter frames or hidden
  hand identities. A phased permanent's next-turn phase-in designation MUST
  carry only its known player, slot zero, permanent duration and production
  phasing-rule source. Roots MUST retain its existing last-available capture.
  The graph codec retains version 4 and adds origin 4 plus
  field 10 in the object-choice message. Earlier schemas MUST reject; keep old
  matches on their exact pinned runtime. Public/wire MTG 51 and native
  checkpoint, event and hash layouts remain unchanged.

- Recipient graph semantics 105 admit evaluated ordered hand-to-library
  groups through their existing bound subject and choice fields. Export MUST
  rederive the entire retained evaluation with the pinned production interpreter.
  A fresh root MUST recover only the matching library-top request and validate
  the exact chooser, source, hand candidate domain, count and ordering through
  the production cursor validator. Previously committed draws MUST NOT execute
  again. Inspected-library grants and prior choice histories MUST NOT be inferred
  for this family. Codec 4 and public/wire MTG 50 retain their layouts. Readers
  MUST reject predecessor graph semantics and preserve exact older runtime pins.

- Recipient graph semantics 104 distinguish evaluated discard choices from
  direct and evaluated source choices. Export MUST rederive the complete
  retained evaluator state through the pinned production interpreter. A fresh
  root MUST recover the discard instruction and validate the chooser, exact
  hand candidates and ordered selected prefix through the production cursor
  validator. Already committed draws and scalar mutations MUST NOT run again.
  Only recipient-bound hand identities cross this boundary; another player's
  hidden hand, raw VM registers and interpreter cursor remain private. Codec 4
  carries the additional origin domain in its existing integer field. Readers
  MUST reject predecessor graph semantics and retain older matches on their
  exact runtime pins; no upcaster infers the missing continuation.

- Recipient graph schema 93 retains kicked announcements, selected split
  and modal back cast forms, and chooser-only proliferate continuations.
  Public and wire MTG schema 47 carry the typed kicker-available flag and
  public proliferate answer; prompt text MUST NOT determine permission.
  The shared recipient action vocabulary binds the offered optional kicker
  choice without spending resources, then pays the complete resulting cost.
  Older readers MUST reject these boundaries. Retain older matches on their
  exact pinned runtime and client; no upcaster infers omitted declarations.

- State codec 57, event codec 38 and hash profile 38 retain typed library
  placement evidence in zone transitions, including retained execution prefixes.
  A trusted rule producer MAY declare a public top/bottom insertion edge and
  public or chooser-only order. The reducer MUST validate the destination,
  chooser and insertion-time edge. Indexes alone MUST NOT grant disclosure.
  An unannotated or mixed group MUST conceal positions. For a concealed chosen
  order, recipient history MUST insert blind slots at the public edge and add
  disclosed inventory without attaching definitions to those slots. Simultaneous
  departures MUST allocate public snapshot anchors in recipient-handle order,
  not private request order. Preserve the profile-37 known-answer vector and
  retain older matches on their pinned engines; no upcaster can infer the
  missing permission. Public gameplay, PlayerView, graph and WASM ABI numbers
  remain unchanged. Complete placement-family and cross-zone provenance
  coverage still precede calibrated private posterior and complete-support
  claims. Bounded proposal evaluation follows the separate private-bot contract.

- Native graph schema 91 carries the current top-to-bottom order of cards in a
  pending top-library inspection as existing recipient handles. The list MUST
  match the chooser's inspected cards and displayed library order. It MUST NOT
  become a durable library-position grant or appear in another recipient's
  view. Unordered searches carry no such list. Raw PlayerView schema 7 and
  presented schema 10 preserve this graph fact; predecessor readers reject the
  new schemas. Older matches stay on their pinned runtime and client.

- Native graph schema 90 adds bounded historical public query observations to
  scalar continuations. Each observation MUST bind an instruction of the
  pinned linear program, its public controller parameter and an integer result.
  Only public life totals, hand sizes and controlled basic/snow land counts
  qualify; a basic-land subtype mask MUST come from a pinned constant. A
  privately derived player or subtype MUST NOT qualify through its output type.
  Export MUST include only changed query results and prove exact agreement
  with the complete retained evaluation. Reconstruction MUST use the shared
  interpreter, install each observation before dependent instructions, reject
  unordered/duplicate/unused or redundant observations, and retain the exact
  candidate-domain and prefix-flag checks. Bound observations to 128, earlier
  answers to 32, instructions to 1,024 and total semantic work to 16,384.
  Historical observations MUST accompany a committed prefix; effect-free
  exports MUST keep their existing read-only admission path.
  Covered history recovery MUST establish both the public state baseline and
  the evaluation boundary; an external snapshot without either MUST preserve
  unknown continuation. Schema-89 readers MUST reject this graph. Private
  checkpoint, network and public PlayerView schema numbers remain unchanged.

- Native graph schema 89 adds a committed-prefix flag to scalar continuations.
  The exporter MAY admit linear life-change, counter-change and tap-state
  proposals before a scalar choice only when production reevaluation from
  current state reproduces the complete retained evaluation. Historical
  register or capture differences MUST reject this path unless schema 90's
  permitted query observations reconstruct them. Reconstruction MUST
  use the production interpreter without recommitting the earlier proposals,
  validate the exact candidate domain and rederive the prefix flag. Prior
  answers MUST belong to the same chooser and remain bounded to 32; recovery
  permits at most 1,024 slices and 16,384 total semantic work units. Older
  graph schemas MUST reject rather than erase the committed-prefix binding.
  This does not change private checkpoints, network protocols or rules hashes.

- Native graph schema 88 adds the rule subject of each retained object-group
  answer. Export and reconstruction MUST derive it through the production
  choice plan, independently of card ownership or answering authority. The
  player-view importer MUST bind displayed prior selections to both the
  selected handles and their subject, and reject an unknown participant.
  Schema-87 readers MUST reject the new graph rather than drop this binding;
  schema-88 readers MUST reject older graphs. Private engine checkpoint and
  deployed network protocol numbers remain unchanged.

- State codec 56, event codec 37 and hash profile 37 add each game's rules
  history: the facts of its past its rules read, recorded as they happen and
  changed by `RulesHistoryChanged` (event oneof 44, instance field 15). A
  fact of the turn ends with the turn; a fact of the game is recorded once;
  a reference forgets an object that leaves unless the rules read it through
  the object's snapshot. The rules key hashes the facts as a multiset. Keep
  earlier games on their pinned runtimes: their past was read from the event
  journal, and no upcaster reconstructs it as facts.

- IR 101 gives marked-land actions typed counter tags and a single basic-land
  type bit. `vizier-rules::CounterKind` owns the vocabulary; content reexports
  it. Duration condition tag 4 means `ObjectHasCounter` and carries the object
  selector and typed counter tag. Wire oneof field 4 carries that condition.
- State codec 55, event codec 36 and hash profile 36 cover counter-bounded
  durations and marked-land captures. Markers retain their counter tag;
  recurring cleanup retains the tag before its tracked objects, including
  on the stack. Keep earlier games on their pinned runtimes and recompile
  packs. Retire fixed mire/Swamp effect operation 5 without reusing its ID.
  Use the shared conditional-duration owner to end a type change after the
  last matching counter leaves; adding another counter does not restore it.

- IR 100 registers mire as typed content-counter tag 35. Source parsing,
  rendering and artifact tags share the counter vocabulary; engine state
  retains the existing mire ID 2. Recompile new packs for the new operand.
- State codec 54, hash profile 35 and event codec 35 separate storage ID 19
  from -0/-1 counter ID 35. Preserve the other engine counter IDs. Keep older
  games on their pinned engines: the old shared ID does not reveal which
  kind produced a counter, so no lossless upcaster exists. Public wire fields
  retain their layouts.

- IR 99 adds a nonempty color-mask operand to action tag 103,
  `ReturnTargetAndOwnedAurasToOwnersHands`. Recompile cardpacks; keep IR-98
  and older games on their pinned engines. The shared action planner returns
  the target and matching owned attached Auras in one zone-change batch.
  Existing integer registers carry the mask. Public wire, committed-event
  and state-codec layouts remain unchanged.

- IR 98 adds an explicit nonnegative initial-exile count to
  `ConsultLibraryForNamedCard`. Recompile cardpacks for this action contract;
  keep IR-97 games and their saved continuations on the pinned old engine.
  Do not reinterpret a two-operand call as a new three-operand call. Existing
  integer register encoding carries the count without a state-codec change;
  public wire and committed-event layouts remain unchanged.

- A cardpack MUST use a content-addressed, versioned, length-delimited format
  with section hashes, bounds checks, stable tags, source hashes, compiler hash,
  rules capabilities, and a coverage report.
- The loader MUST validate all offsets, lengths, counts, IDs, operation tags,
  control flow, native handler references, and extension requirements before it
  exposes a definition to a match.
- Match snapshots MUST contain typed authoritative state and the full pinned
  version tuple. They MUST use a bounded decoder and a canonical state hash.
- State codec 52 and hash profile 33 retain library-return decisions in the
  shared instruction evaluator. The pending request records the player and
  return count after the draw procedure, including draw replacements. Spell
  and activated-ability consumers resume the saved cursor without repeating
  earlier effects. Keep codec-51/profile-32 games on their pinned engines;
  no whole-program choice cursor upcaster exists. Public wire schema 41 and
  event codec 34 retain their layouts.
- State codec 53 and hash profile 34 distinguish random-card life-payment
  requests from ordinary discard requests. The evaluator selects the request
  kind from the current instruction's evaluated operands and retains it through
  checkpoints; resume must not infer it from other operations in the program.
  Keep codec-52/profile-33 games on their pinned engines. No upcaster can infer
  the intended behavior of an old ambiguous discard request. Public wire
  schema 41 and event codec 34 retain their layouts.
- Event and snapshot evolution MUST use explicit schema versions, reserved tags,
  reviewed upcasters, or retained old engine binaries. A decoder MUST reject an
  unknown required field or semantic operation.
- Snapshots, events, replays, internal test execution messages, and client messages MUST
  use versioned Protobuf boundary schemas. Production paths use binary
  Protobuf; tests and diagnostics MAY use Protobuf Text Format or ProtoJSON.
  Human-authored test inputs and expectations MAY use bounded, versioned text
  grammars that lower into the same typed domain model. Decoders MUST validate
  generated messages before use. No Protobuf encoding defines the canonical
  state hash.
- Portable compliance adapter observations MUST use the bounded, versioned
  typed-fact grammar. Adapters MUST serialize facts directly from typed state;
  ProtoJSON is not an observation boundary or an internal compliance codec.
- The server MUST send viewer-specific snapshots and semantic deltas. It MUST
  NOT expose authoritative object IDs, hidden card definitions, extension
  private state, future RNG state, or raw event payloads to a player.
- Host-owned custom extension records in a snapshot MUST include the module and
  schema hash. A bounded schema decoder MUST validate them before module
  invocation.
- A representation-only change MUST preserve canonical state hashes and event
  bytes. A deliberate event contract change requires a version change,
  migration plan, and behavioral tests. During the lowering reset, behavioral
  tests and a version change are sufficient.

## 12. Execution modes, budgets, and performance

Native decision enumeration is an optional consumer of production requests.
It MUST distinguish exhaustion of a selected assignment domain from complete
legal-action coverage and MUST NOT infer forced play from that domain alone.
Its current structural limits are 1,024 returned choices and 64 named numeric
variables or mode IDs. Undivided target enumeration additionally permits at
most 64 groups, 1,024 total candidates and 64 total maximum selected positions.
Single-object enumeration permits at most 1,024 candidates. Non-target
object-group enumeration permits at most 1,024 candidates and 64 maximum
selected positions, with unique selections and the request's ordering
semantics. It shares the bounded index enumerator with target groups.
Target enumeration preserves each request group and uses only empty division vectors;
requests currently supply no allocation domain. Group and candidate bounds are
checked before candidate deduplication; all bounds precede assignment expansion.
Exceeding a structural limit returns an explicit error;
a larger assignment space returns a marked incomplete prefix. These limits
MUST NOT change engine legality or silently remove pending decisions.

Trigger-order enumeration MUST preserve distinct occurrence options even when
source and ability presentations are identical. It MUST enumerate complete
bottom-to-top permutations using the shared index enumerator, with at most 64
occurrences and 1,024 returned choices. Malformed zero/duplicate identifiers and
requests with fewer than two occurrences MUST reject; structural bounds precede
copying and expansion. A truncated prefix MUST report incomplete coverage.
Local view commands MUST bind the current authority and decision fence. Option
positions MUST NOT be treated as persistent or cross-world occurrence identity.

Native semantic trigger bindings MUST allocate recipient-local occurrence handles
from permitted ordering candidates and visible stack traversal, never private
trigger allocator order or gaps. They MUST preserve already observed occurrences
through queue-to-stack placement and retain known queued identities while another
trigger requests targets, without allocating or exposing unseen queue entries.
Retired handles MUST NOT be reused. Every initialized recipient MUST refresh on
each completed transition; forks MUST leave parent bindings unchanged. Queue
inspection and retained occurrence bindings are each limited to 1,024 entries;
existing ordering and stack limits apply before copying their domains.
Semantic order answers MUST bind a full permutation to the current authority
and local decision fence. Snapshot-only and frozen V8 adapters MUST NOT accept
these session-bound answers. These bindings do not establish cross-world identity,
capture completeness or generic executable root admission.

Native scalar-choice enumeration MUST use the production tap-state, basic-land
and text-substitution domains. Basic-land requests permit at most five distinct
nonempty offered values. Text substitutions enumerate the twenty distinct
ordered pairs in the requested five-word domain; equal words or a different
domain MUST reject. Tap/text answers MUST preserve their semantic target binding.
Cancellation MUST retain its request kind and obey the current production flag.
The existing 1,024-choice output limit and incomplete-prefix contract apply.

Native manual-payment enumeration MUST use projected source/sacrifice offers
and the production additional-cost validator for commit eligibility. Missing
eligibility MUST NOT be inferred from an empty candidate list. Candidate
inspection is limited to 1,024 combined source and sacrifice offers before
sorting or deduplication. Answers MUST carry recipient semantic object bindings,
not offer IDs or local effect IDs. Currently offered special-effect mana
sources MUST bind through graph-local effect handles; historical selected-effect
cursor paths still need their own provenance. AutoPay remains outside this native
manual domain; a complete domain is not a forced-play certificate.

Native semantic continuation MAY opt into persistent recipient projections.
It MUST retain a semantic live-object binding only while the production viewer
identity survives, MUST NOT reissue a removed handle in that recipient's branch,
and MUST NOT seed allocation from an invisible root binding. Every initialized
recipient MUST refresh after each completed production transition, including
recipients who did not act. Forks MUST preserve their parent's bindings. Current
live-action handles do not establish retained-source identity or cross-world
information equivalence. This opt-in path MUST NOT change the frozen V8 binding
contract. Native bindings MAY include explicitly projected token identities and
public stack occurrences without a printed card definition. They MUST NOT invent
a card definition or imply full-root admission; face-down battlefield binding
remains unsupported. Its reported transition work covers the shared production runner;
additional projection work requires the same eventual portable deadline and
memory acceptance gates before browser integration.

Native reconstruction of starting resources MUST require an explicit value for
every observed player. It MUST preserve starting life independently of current
life and install the latter through staged production mutations. Missing setup
facts MUST NOT become current life or a default starting total. The frozen V8
constructor retains its previous limited contract; the native extension returns
a semantic position without V8 information keys, which omit these extra facts.

The staged semantic-initialization builder MUST accept only a freshly
constructed owned engine and MUST stage through production event construction
and the canonical reducer. It MUST preserve event visibility and reject the whole construction
after any failed stage. The current builder permits at most 16,384 staged
mutations in total and 32 final boundary slices of the default 32 work units.
It MUST NOT return an engine with incomplete boundary work. These internal
limits do not establish public envelope or arbitrary-state admission coverage.

Permanent and damage identity mapping MUST reuse the production payload types.
It MUST preserve base control, tap/phasing flags, marked damage, ordered damage
source references, all three permanent timestamps, and optional damage-event/
attack-turn history. Missing references MUST propagate as errors without changing
the input; absent history MUST NOT be synthesized. Callers remain responsible
for visibility, bounds, joint order/alias preservation and full local validation.
Parameterizing these identities MUST preserve ordinary engine state and codecs.

Duration and stored-designation identity mapping MUST reuse production payload
forms, preserving every duration variant and the designation kind, slot, value,
source, timestamp and occurrence. Scope mapping MUST receive game, flow and turn
together; a flow ID alone is not globally unique. Mapping MUST NOT evaluate or
restart a lifetime, erase absent history, or silently repair missing bindings.
Event-count deadlines require preserved remaining event distance, not only
relative event order. Visibility, bounds and complete local validation remain
caller duties; these field mappers do not widen recipient admission or codecs.

Historical effect initialization MUST preserve occurrence captures and their
part ranges, recipient grouping, remaining capacities, mapped duration intervals
and relative ordering. It MUST NOT reexecute creation to infer these facts from
the current state. Locally reserved effect references MAY be installed together
through the existing checked transaction; every reference MUST validate before
the batch is released. This trusted construction path does not authorize live
private effect records as recipient inputs.

Effect identity mapping MUST reuse production `EffectState`, `EffectKind`,
continuous affected-set policies, layer parts and scheduled payloads. It MUST
preserve all six effect families, captured-value order, part capture ranges,
condition lists, dependency multiplicity/order, remaining shields/uses and
source policies. Occurrence identity MUST map with its game/optional-flow scope.
Mappings MUST NOT evaluate effects, renew lifetimes, reorder/deduplicate lists,
or infer new captures. Missing bindings MUST fail without changing the source.
Native defaults and codecs MUST retain their original concrete representation.
Callers remain responsible for permitted disclosure, traversal budgets, shared
alias/time bindings, pinned content and complete local transaction validation.
Reserved local allocation order MAY differ from retained timestamp/dependency
order; reconstruction MUST preserve both through explicit identity bindings.

Characteristic effect operand introspection MUST use the production registered
`CharacteristicEffectOperation`. It MUST report optional/shared capture slots
without changing their positions or deduplicating reader visits. Complete-slice
construction validation MUST reject missing/mistyped slots, holes and unused
extra fields while allowing same-type shared operands. This metadata MUST NOT
be treated as recipient permission, content-value validation or a replacement
for the production evaluator. Native payloads and evaluation remain unchanged.

Native semantic reference graph schema 14 MUST preserve announcement mode order,
variable values, target restriction IDs and division group/target positions.
Reconstruction MUST allocate local target occurrence IDs and use production
structural validation, rejecting duplicate division targets and invalid indexes.
It MUST NOT replay costs or infer current legality for historical targets.
Retired reference resolution MUST use production exact-incarnation information
resumption followed by recipient visibility. It MUST preserve explicit snapshot
selection and MUST NOT follow component/lineage links to a current successor.
Native graph schema 27 admits ordered non-target announcement selections for
the selecting controller, with later rule-specific public-selection paths.
Committed counted-tap activation costs MAY disclose their distinct selected
permanents to both recipients when the pinned single `TapPermanentCount` cost
matches the exact selection count. Reference closure MUST still check each
identity's disclosure. Private object costs MUST NOT gain permission from
their selected objects being visible. Export MUST preserve order, repetitions and
exact incarnations, and MUST reject other recipients for unpermitted selections.
It MUST NOT infer selection visibility from object visibility or omit
selections to admit a graph. Portable readers MUST reject schema 26 even when
its omitted selections would decode as empty; exporters and importers require
a coordinated rebuild and fresh export.
Native graph schema 108 additionally admits paid runtime-added and variable
public sacrifice selections from production locked-cost Additional groups.
Those stages count printed cost groups plus individual runtime sacrifices,
not a variable group's selected objects or the activation source disposition.
The pinned printed cardinality and recorded extra groups MUST account for
every fixed selection; a single SacrificeAnyNumber group MAY retain its bounded
distinct public selections, including any recorded runtime sacrifice suffix.
Each exact occurrence MUST still pass public snapshot/reference closure.
This grant MUST NOT admit later resolution selections or private occurrences,
rerun paid tax/control/power queries, or replay costs. Invalid group records
and predecessor graph semantics MUST reject. Paid mana sources that leave
during cost payment MUST retain their exact planned last-known incarnation,
including floating mana from an additional sacrifice. Native locked-cost
group production and checkpoint/event/hash layouts remain unchanged.
Native graph schema 109 additionally admits evaluated scry and explore groups
through their existing typed subject, positioned library rows and prior-group
fields. The current chooser MAY see only the exact pinned top-library window,
alongside previously permitted positions. Other recipients gain no temporary
scry permission. Explore's already committed public revelation and counter
MUST remain intact. Reconstruction MUST reproduce the complete pinned linear
evaluation without replaying draws, revelations, counters or other prefix
mutations. A scry reorder MAY retain exactly one first-stage selection whose
source, chooser, ordered candidates, cardinalities and distinct selected cards
match the original production choice and leave more than one card to order.
The full inspection window MUST remain bound until the reorder commits;
current candidates MUST match the remaining cards in production order.
Imports MUST validate positioned rows after restoring the proved continuation,
rejecting extra or shifted positions outside existing rights or the current
window. Unproven programs, foreign choosers and malformed history MUST reject.
Export MUST NOT turn this temporary inspection into committed knowledge or
expose raw VM registers. Recipient checkpoints MAY retain that structurally
proved current window without requiring a committed position grant, while
still rejecting conflicting remembered positions, aliases and outside-window
rows. Sampling MUST pin current displayed positions in its temporary knowledge
overlay without adding rights or mutating committed memory. The complete root
MUST still prove the pinned producer. Readers MUST reject predecessor graph semantics.
Codec 4, public/wire MTG 50 and native stored layouts remain unchanged.
Native graph schema 110 additionally carries a chooser-only state-based
legend-rule continuation, separate from a resolving spell or ability. The
complete live candidate group and command/decision players use existing
recipient handles and public participant identities. Reconstruction MUST
rederive the next production legend group from current characteristics,
including copy/name/control effects and surviving chooser authority. It MUST
reject missing, duplicate, foreign or non-battlefield candidates and foreign
choosers. A single-survivor group's presentation order is not a rules-bearing
selection order; the complete distinct candidate set MUST match the live
production group. No boundary events, departures or queued triggers are
replayed before the answer. The native state-based owner MUST apply the actual
survivor and ordinary simultaneous departures when answered. Other recipients
retain only their permitted public wait and gain no command authority or
private continuation. Portable readers MUST reject predecessor graph semantics.
Graph codec 4 adds optional field 53 without reusing existing tags or handle
layouts; public/wire MTG 50 and native stored layouts remain unchanged.
Native graph schema 111 additionally carries the proposed combat declaration
with a chooser-only attack land-sacrifice group. The declaration uses public
recipient handles without a fabricated stack object. Import MUST submit the
declaration through the production combat owner and require the exact unpaid
land group, chooser, source, bounds and candidate domain before exposing the
root. It MUST NOT commit attackers, taps or sacrifices before the answer.
Missing or extraneous declarations, private inspection rows, invented prior
answers and foreign or incomplete candidate groups MUST reject. Native cursor
validation MUST derive the attack-sacrifice group from the retained declaration
and current production cost rules. Other recipients retain their permitted
wait and gain no proposed declaration or command authority. Readers MUST reject
predecessor graph semantics. Codec 4 adds PendingObjectGroup field 13 without
reusing tags; public/wire MTG 50 and native stored layouts remain unchanged.
Native graph schema 28 additionally carries each recipient-visible hand card's
definition and projected handle in hand order. Recipient checkpoints MUST
validate that those distinct handles match the recipient's complete hand
knowledge and do not alias another live graph identity. Root reconstruction
MUST bind these handles to the corresponding hand objects, including duplicate
card definitions. Portable readers MUST reject schema 27 because it omits
these bindings.
Native graph schema 86 replaces that incidental hand order with ascending
recipient-handle order for the recipient's hand, and owner/handle order for
visible cards in other hands. These rows are sets of bound identities, not
rules-ordered zones. A hand presentation MAY be viewer-local and MUST bind
the same owner/handle-to-definition mapping without imposing its sequence on
the graph. Opening-bottom and cleanup-discard candidate sets likewise bind
distinct hand handles without treating candidate sequence as hand order;
the chosen library-bottom sequence remains ordered. Fresh roots MAY arrange
their hand internally and MUST validate unordered candidate membership and
the actual choice cardinality. Portable readers MUST reject schema 85.
Native graph schema 87 binds an in-flight decision's subject and authority
as public player identities. Checkpoint admission MUST require this binding
for a typed continuation, validate both seats and match the continuation's
decision player. An unselected public entry declaration or resolution-mode
continuation MAY remain in a nonacting recipient's graph without an actionable
UI decision or command parent. The player-view importer MUST reject a missing
authority-owned prompt, an unrelated continuation or conflicting authority.
Fresh roots MUST rederive the binding through the production authority query
after restoring the continuation; subject and authority need not be equal.
Private waits retain no source, stage or choice fence. The standalone graph
codec performs structural decoding; checkpoint and root admission enforce
these semantic obligations. Portable readers MUST reject schema 86. Public
wire schema 41, authoritative state/event codecs and reduced rollout
projections keep their contracts.
Native graph schema 29 adds a typed pending spell-resolution mode choice. It
MUST carry only recipient handles and rule choices, not the authoritative
cursor, command fence or private RNG state. Reconstruction MUST bind the spell
through the graph, create a fresh local cursor and run production cursor
validation. A pending transaction without a supported typed continuation MUST
remain unavailable to fresh-root search; it MUST NOT be silently resumed from
a guessed cursor.
Native graph schema 30 additionally carries plain entry-value continuations.
Previously selected values MUST be only recipient-permitted player, color or basic-land-type
declarations; a prepared copy or retained designation blocks this path until
its provenance is represented. Until disclosure is proven, a nonempty chosen
prefix MUST be exported only to the decision authority. Reconstruction MUST validate the local cursor
and install a local suspended transaction record before resuming choices.
Native graph schema 31 represents face-down public objects with an opaque
rule profile when the recipient cannot see their definition. It MUST NOT
carry a definition, face, physical component or hidden printing in such a
row. Schema 32 additionally requires source-free public Mask X-spend facts
on opaque Mask rows; hypotheses and roots MUST preserve that constraint without
revealing payment-source identities. Native graph schema 33 distinguishes a
spell's mode choice during casting from one during resolution. The casting
card remains in hand, so only the decision authority may receive its hand
handle and mode options; another recipient receives only a pending marker
until an opaque continuation can be represented. Root reconstruction MUST
bind the casting subject through the recipient's visible hand, allocate a
fresh local cursor and validate it before exposing any answer. Older graph
schemas MUST be rejected rather than treating omitted facts as empty.
Native graph schema 34 carries a chooser-only pending spell payment with its
announcement selections bound through recipient handles. A casting card still
resides in the chooser's hand; no opponent may receive its identity or selected
targets before announcement. The schema-34 continuation excludes prior cursor
history until that can be represented and validated. Root reconstruction
creates a fresh local payment cursor and transaction record; schema-33 readers
reject the additive continuation and
schema-34 readers reject its omission from older payloads.
Native graph schema 35 adds the chooser's selected mana abilities, in decision
order, bound to visible recipient source handles. Selection alone does not tap
or produce mana. A fresh root MUST validate each ability against the payable
source set and replay the selections into its own cursor before exposing a
payment answer. Special effect-based sources and other cursor history remain
unsupported. Schema-34 readers reject the additive history; schema-35 readers
reject older graphs rather than assuming no sources had been chosen.
Native graph schema 36 adds a chooser-visible spell variable decision with its
announced choices and exact variable bounds. A casting card remains bound to
the recipient's own hand; opponents receive no card or variable options.
Reconstruction validates the variable domain and announcement against the
fresh engine before resuming. Older schemas are rejected rather than treating
an omitted variable decision as an empty continuation.
Native graph schema 37 adds chooser-visible spell target groups after variables
or modes. Legal objects bind to current recipient handles, in the exact group
and candidate order; players remain typed player identities. The announcement
is reconstructed from the same permitted choice references. A fresh root
recomputes and validates the target groups before accepting any answer. Hidden
casting targets and cards remain opaque to other recipients. Older schemas are
rejected rather than inferring an empty target choice.
Native graph schema 38 types that target continuation's subject and also
reconstructs target groups for a resolving stack ability. The ability is bound
to a recipient-visible stack row, not to its source permanent or a private
ability allocation. Root admission recomputes trigger and resolution target
authority under the fresh engine. Schema-37 readers reject the expanded
subject domain, while schema-38 readers reject an untyped predecessor.
Native graph schema 39 types a chooser-visible payment subject as a casting
spell, resolving spell, resolving stack ability or activated ability. The
activated ability carries its source's recipient handle and ordinal; a
resolving ability binds to its visible stack row. Selected mana sources retain
their decision order, and fresh-root payment validation still rejects
unsupported special-source and cursor histories. Older schemas are rejected
rather than interpreting an omitted subject tag as a spell payment.
Resolution-payment choices MUST be validated against their production cost
owner, separately from the stack ability's already announced targets. A fixed
mana or counter-unless-paid cost MUST retain its empty cost-choice payload,
the exact production payer and the pending stack incarnation. Before a
resolution-start event that incarnation is the top stack object; after it,
the selected flow's resolving reference supplies the proof. Copying targeting
choices into the cost payload or substituting another payer or stack ability
MUST reject. Native checkpoint restoration and
recipient root restoration MUST use the same validation. A recipient cost-only
comparison of a proved mana-only resolution payment MUST stop after production
source costs and mana spending, trying printed cost alternatives in order. It
MUST NOT execute the later draw, untap, repeated selection or other resolution
effect, or infer a hidden result to rank payment. This private cost result MUST
NOT become a resumable search state or checkpoint. The issued whole payment
MUST still execute its complete production continuation on the host.
Native graph schema 40 shares that typed subject across pending modes and
payments. Modal resolving abilities bind to visible stack rows, while modal
activated abilities carry their source handle and ability ordinal only to the
decision authority. Fresh roots validate source location, mode options and
cursor authority; older graphs are rejected rather than interpreting an
untyped mode subject as a spell. A resolving modal stack ability may retain an
unselected stack announcement while its matching cursor advances from modes
through targets or payment. The cursor carries the selected modes until the
announcement completes; no resolving mode decision offers cancellation.
Native graph schema 41 shares the typed subject across target and variable
continuations as well. Activated abilities carry a recipient-visible source
handle and ability ordinal; resolving abilities bind to their visible stack
row. Only the decision authority receives candidates, bounds and announcement
history. Fresh roots validate subject location, chooser authority and the
production decision before accepting an answer. Older schemas are rejected
because their spell-only variable field and target subject cannot express
these ability choices.
Native graph schema 42 carries chooser-visible object candidates and ordered
prior selections while a spell or stack ability resolves. Each binds through
recipient handles. A fresh root revalidates the production choice context;
the exporter leaves nonchooser recipients opaque and declines unsupported
cursor histories or candidates outside the current handle map rather than
publishing an authoritative object ID. A handle in the current projection is
not by itself a root binding: the object must also have a graph row in a public
zone or the recipient's hand. In particular, a private-library search can
issue chooser handles without exportable rows, so schema 42 leaves that choice
as a pending marker. Library searches still need their own chooser-permitted
inspection rows and hidden-zone continuation.
Native graph schema 43 adds chooser-scoped inspected-library rows to an
object-choice continuation. A row binds one recipient handle to the visible
definition and library owner, never to a library position or authoritative
object ID. The fresh root matches those rows to distinct cards of the sampled
library by definition and revalidates the legal candidate set without relying
on physical object-ID order; prior selections retain their choice order.
Production library-search options sort by visible definition before an
occurrence tie-break, not by library position or physical ID alone.
Only the decision authority receives the rows. Choices in other unrepresented
private zones, or without current inspection visibility, remain pending markers.
Native graph schema 44 binds a resolving spell or stack ability's suspended
text-word choice to its recipient-visible subject and target, decision player,
and typed word domain. The fresh root recomputes the production choice before
accepting the continuation. Other recipients receive only the pending marker;
schema-43 readers reject the new continuation rather than dropping it.
Native graph schema 45 binds a resolving spell's forced mana-ability choice to
recipient-visible land handles and ordered prior selections. The fresh root
revalidates the eligible lands and mana-source plan before accepting a choice.
Only the decision authority receives this continuation; schema-44 readers
reject it rather than silently dropping it.
Native graph schema 46 binds a resolving spell or stack ability's ordinary
tap/untap choice to its recipient-visible subject and target. The fresh root
recomputes the production choice before accepting the continuation. Optional
turn-untap choices retain separate turn history and are not admitted yet;
schema-45 readers reject the new continuation.
Native graph schema 47 binds resolving multi-object choices whose source and
every candidate already have recipient-visible graph rows. It carries the
choice kind, cardinality and ordering, then revalidates the production choice
on a fresh root. An unrepresented private-zone candidate or earlier cursor
history leaves only the pending marker; schema-46 readers reject the addition.
Native graph schema 48 adds ordered prior multi-object selections for Balance
when every prior source, candidate and selected object has a public or
chooser-hand row. Fresh roots revalidate each retained answer against the
production Balance plan. An earlier opponent-private selection stays opaque;
schema-47 readers reject the added history.
Native graph schema 49 adds a complete, ready trigger queue at an ordering
decision only when every queued source and capture is recipient-permitted. It
retains queue order and bound announcement facts, never authoritative trigger
IDs or caused-by event IDs. An independent root allocates local queue IDs and
lets production open and validate the ordering cursor. Hidden or mixed-stage
queues remain opaque; schema-48 readers reject the new continuation.
Native graph schema 50 binds a turn's optional-untap choice, its ordered
recipient-visible permanent handles, and earlier public skip-turn answers.
An independent root reconstructs the replacement history with production
options and validates the suspended untap cursor. Prior private cleanup
selections and unbound objects remain opaque; schema-49 readers reject the
new continuation.
Native graph schema 51 binds a constrained untap object's visible source,
offered candidates, earlier chosen permanents and public skip-turn answers.
Fresh roots rederive the turn-replacement options and validate the constrained
untap cursor with production rules. Private cleanup history remains opaque;
schema-50 readers reject the new continuation.
When multiple live restrictions impose the same untap maximum, physical-ID
tie-breaking may select a different but equivalent source in a fresh root.
The restored source MUST still be a live equal-limit restriction, and offered
untap candidates MUST have the same membership. Their presentation order is
not a rule fact; a resumed choice uses the local production plan.
Native graph schema 52 binds a public skip-turn replacement prompt and its
ordered options to visible source handles. Earlier skip-turn answers are
reconstructed from production choices, and a fresh root validates the current
proposal. The semantic answer adapter includes the production decline option;
private cleanup history stays opaque and schema-51 readers reject the new
continuation.
Native graph schema 53 binds an opening-hand bottom choice to distinct
chooser-visible hand handles. A fresh root rederives the candidate set
and required count from its reconstructed opening-hand state before resuming;
other recipients see only the pending marker. Schema-52 readers reject it.
Native graph schema 54 binds a repeated coin-flip choice to a public spell,
controller, target and current life stake, without exporting the authoritative
random stream. The Boolean answer is available to the reduced recipient
rollout; schema-53 readers reject the new continuation.
Native graph schema 55 also binds the stack's public resolving reference,
live or last-known, independently of the pending choice. A fresh root installs
the live top-of-stack resolving marker through the reducer before it restores
the decision. For a departed object, the root marks its reconstructed stack
source as resolving before the production zone transition captures its
last-known identity. This covers one departure, not multiple captures of one
incarnation; schema-54 readers reject the new state field.
Native graph schema 56 binds the effect-mana sources already selected in a
suspended payment through creation-ordered graph-local effect handles. A
recipient root revalidates repeated selections against its own effects;
schema-55 readers reject this continuation field.
Native graph schema 57 records floating mana already chosen for a suspended
payment as ordered pool-unit indices, one per mana. Fresh roots revalidate
each selected unit against their graph-bound pool and the payment cost;
schema-56 readers reject the new continuation field.
Native graph schema 58 binds a suspended mana ability's activation and chosen
output kind through the payer-visible battlefield handle. Payment and variable
continuations preserve the exact optional triggered-mana selection, including
the difference between accepting all and accepting none. Fresh roots validate
the ability, output kind, and optional trigger set against production rules;
schema-57 readers reject the new continuation fields.
Native graph schema 59 binds the first direct spell-damage prevention-order
choice to the resolving spell, affected recipient and visible ordered options.
A fresh root reruns the production spell resolver and accepts the continuation
only when its derived option identities agree. Evaluated, mana-boundary,
combat and already-answered damage cursors are not covered by this field;
schema-58 readers reject it.
Native graph schema 60 binds the first draw-replacement choice to the drawing
player and recipient-visible option sources. Fresh roots rederive the
production options and reject mismatches; chained or evaluated draw choices
remain unsupported. Schema-59 readers reject the new field.
Native graph schema 61 extends the first damage-order continuation to combat
damage. Automatic step damage replays the production step; an explicit
assignment retains its ordered source, recipient and amount through recipient
handles and replays the original command under its commanding player. A fresh
root MUST rederive the affected recipient and ordered prevention options
before admitting an answer, including when the defender chooses during the
attacker's assignment. Earlier prevention answers, evaluated damage and
mana-boundary damage remain unsupported. Schema-60 readers reject the new
subject domain.
Native graph schema 66 carries the rules history as the recipient knows it:
the facts of the turn so far and of the game in the graph's flow. A reference
the recipient cannot see is forgotten where the fact can do without it and
the fact is omitted where it cannot. Reconstruction MUST install the facts in
the root's active flow. Portable readers MUST reject schema 65, whose empty
history would read as nothing having happened.
Native graph schema 67 binds a first draw replacement caused by the visible
top stack spell, while an ordinary turn draw carries no stack origin. Fresh
roots MUST run the production spell resolver or turn advance respectively
and compare the resulting decision and options; they MUST NOT synthesize the
cursor from option IDs. Chained answers and later draws in the same effect
remain unsupported at schema 67. Schema-66 readers reject the new origin field.
Native graph schema 68 retains bounded prior draw-replacement answers with
their explicit occurrence and recipient-bound selected source, only when the
recipient made each earlier choice. A fresh root MUST replay those answers
through the production transition and rederive every intermediate offer;
it MUST NOT equate answer count with draw occurrence. Schema-67 readers
reject the new transcript; other multi-recipient chains remain unsupported.
Native graph schema 69 also carries an earlier answer by another player when
that player paid for a public revealed-draw denial. The exporter MUST NOT
publish an earlier private decline or other unobserved choice. A fresh root
MUST rederive that player's offer and replay the bound public source as the
rederived chooser before accepting this recipient's later
draw choice. Schema-68 readers reject these expanded continuation semantics.
Native graph schema 70 carries the one card publicly revealed by an open
draw-denial offer as a recipient handle, definition, owner and depth from its
library top. It MUST NOT carry unrevealed neighboring cards. The same fact
MUST bind a nonacting recipient's presented library card and MUST pin that
position in a sampled root; an acting root MUST confirm that production's
pending reveal names its bound object. The fact MUST be absent after the offer
closes. Schema-69 readers reject this additional graph identity.
Native graph schema 71 additionally carries the distinct earlier cards
publicly revealed during the same still-open draw request. A current draw
remains revealed while its drawer chooses another replacement after a payment
offer ends. The exporter MUST derive earlier identities from actual in-flight
answers and original library depths, never infer unrevealed intervening cards.
Recipient roots MUST pin and recheck the full permitted reveal sequence.
An empty current draw MUST NOT erase earlier public reveals while its request
is still pending.
Schema-70 readers reject these additional identities.
Native graph schema 72 also binds a card visible at a currently known position
in a private library, excluding cards already bound by a temporary inspection
or open-draw reveal. Position may be known through a grant or zone visibility
policy (for example, a public top card). A publicly revealed draw that is skipped MUST commit a
knowledge grant if that card remains in the library; the grant follows ordinary
zone-exit and shuffle invalidation. A merely known library member MUST NOT
appear in positional UI order. The player-view importer and independent root
MUST bind the visible library row to the same recipient handle and known depth.
Schema-71 readers reject this additional identity.
Schema 70 MUST bind only the other-hand cards that the recipient's
presentation actually shows. It MUST NOT claim positions for concealed
neighbors, and sampled roots MUST satisfy
their definitions. A static reveal such as Zur's Weirding cannot be treated
as an ordinary hidden opponent hand.
For a revealed multi-draw request, the authoritative boundary MUST stage each
kept draw and its public observation in occurrence order. A denial's life
payment and library-to-graveyard move MUST precede the next kept draw; moving
all denied cards after all draws can select the wrong library top and fault.
An independent recipient root MUST replay that same ordering.
The authoritative game state MUST retain the unredacted rules history. A
future standalone engine checkpoint MAY use that current state as its replay
base and omit prior event batches only after recipient-memory completeness,
priority presentation, in-flight work and idempotency are represented without
the journal. It MUST NOT substitute the recipient graph or public view for
the authoritative state.
Production history recording and history reconstruction MUST share the compact
fact reducer's normalization, lifetime and departure policies. Input adapters
MUST establish primitive evidence and event-time characteristics without copying
exported fact summaries. A recipient history adapter MUST separately establish
disclosure, cross-export bindings and stream coverage before claiming exact facts.
The [history reconstruction ledger](player-view-history-reconstruction.md) tracks
those adapters and their verification; the shared reducer alone is not admission.
Native scoped history folds MUST keep evidence capabilities separate from
delivery continuity and mark missing baselines unknown per family. A new turn
MAY repair supported turn-scoped families without repairing game-scoped gaps.
Batch acceptance MUST install the summary and integrity-checked cursor together;
duplicates MUST NOT reapply facts, and rejected updates MUST change neither.
Supplied summaries MUST reconcile with covered primitive evidence rather than
replace it. The native component permits at most 1,024 records or nested inputs
per batch, 1,024 retained facts and 64 flows or participants. Its history head
does not bind a PlayerView through the existing knowledge cursor alone: source
disclosure, stream-stable identities and pending-boundary admission remain
required. This component does not change public wire schemas or admit an
external history stream.
Native history source adapters MUST capture at the production recorder's
post-consequence boundary, before installing derived history markers. They
MUST check retained scope before allocating snapshot anchors and mask
face-down definitions in recipient presentation. Live anchors MUST reuse the
single `ViewerProjection`; separate stream anchors for turns and snapshots
MUST NOT derive from native allocator values or private journal gaps. Binding
allocation and live-handle changes MUST commit together or leave both unchanged.
Trusted committed-batch capture MUST replay only the supplied contiguous batch
against its pre-batch state, capture primitives before their history markers and
check the final native revision, event chain and state hash before installing
bindings. It MUST enforce aggregate evidence bounds and reject an identity-epoch
rotation without changing the connection projection. Pending evidence MUST
describe the state exposed in the containing PlayerView. Private boundary-work
events MUST NOT supply a pending overlay while that view still exposes the
committed state.
Native connection history publishers MUST retain a journal-free pre-batch
replay state and process only the next bounded committed tail. Their initial
checkpoint and native bindings require a trusted recipient-permitted source;
construction MUST NOT infer a complete empty baseline from a current board.
The trusted native host MAY seed a fresh connection checkpoint from the
authoritative compact history without replaying the journal. This constructor
MUST use the recipient graph's disclosure domain, mask unavailable optional
references and reject missing required references. It MUST allocate chronological
stream turn anchors and enforce the compact fact bound before installation.
An explicit complete checkpoint does not assert observation of game start or
prove primitive reconstruction. Reconnect and identity-epoch rotation require
a fresh transport-owned namespace and receiver; checkpoint payloads MUST NOT
reset an existing receiver.
Source replay, bindings, fold and issued projection MUST install only after
containing-view admission, presentation encoding and output bounds succeed.
Failed publication MUST revoke action/history admission while preserving the
previous committed source and delivery. Empty captures MUST NOT advance the
recipient history cursor merely because a native command committed. Native source registries
MUST pin the active game as well as recipient/epoch: flow IDs are game-local.
Missing native tails, rollback, identity rotation and unsupported game changes
MUST refuse publication until the host establishes a fresh permitted baseline.
Resident hosts MUST retain connection owners across contiguous successful
engine advances. Explicit restore/create, a resident cache miss or loss of the
resident engine MUST invalidate those owners. A host MUST NOT reopen an expired
owner or export a plain-root replacement for its response. The bounded native
table permits 128 owners and allocates nonzero process-local tickets without
reuse. Invalidation preserves ticket and epoch high-water marks; the transport
allocates increasing nonzero epochs across owners of that host. Tickets select
private retained state and MUST NOT substitute for authenticated player identity.
The transport MUST map the response's actual issued delivery to that owner's
retained public scope and private fence, then use ordinary journal/dispatch.
Production transports MUST retain match-affine mutable WASM memory. Sharing
compiled code and pinned content across matches does not authorize sharing
their resident engine or connection table. A process restart requires fresh
transport epochs and recipient receivers.
Registry templates MUST NOT decode the creation pool. Each independent match
host loads and validates its pinned pool only before checked creation; recovery
uses the admitted checkpoint. Invalid pools MUST NOT fall back to generic
creation. Read-only report capture MUST reuse the matching resident checkpoint,
preserve live connection owners and avoid another full-catalog native heap.
The production-cardpack host probe MUST cover creation, cold recovery and both
players' reports with four idle templates, bounded to 64 MiB of linear memory
per active match plus templates. Explicit historical-executable probes retain
the previous 96 MiB ceiling. The production recipient-catalog probe MUST stay
within 64 MiB through repeated pack and pool admission. These are fixture
bounds, not exhaustive limits for all legal positions or concurrent objects
sharing an isolate. Catalog table clones MUST share unchanged rows and detach
before mutation; artifact bytes, canonical hashes and independent edit behavior
MUST remain unchanged. Recipient pool forks MUST share their private immutable
byte snapshot rather than recopying the full pool per match.
Hosts that resume saved matches MUST select the client decoder, recipient
planner and presentation catalog for the saved engine/cardpack tuple before
connecting. Client checkpoints MUST NOT cross decoder identities.

Identity-epoch changes MUST reject old bindings until the recipient stream
establishes a new permitted baseline. Unavailable mandatory evidence and
unsupported enclosing-flow disclosure MUST refuse capture rather than claim
complete empty facts. Native same-export graph rebinding MUST look up already
observed stream anchors without allocating evidence from explicit summaries.
The bridge MUST bind an explicit history head independently of knowledge,
and recovery from a fold MUST reject another sequence or digest and incomplete
compact-family coverage.
Export failure MUST leave the connection projection unchanged. A bridge MUST
have native containing-view admission before encoding. Raw PlayerView schema 6
and presented schema 9 carry canonical history version 1 with the boundary,
portable bridge and bounded evidence in the same root. Stateful readers MUST
check the transport's actual delivery; stateless readers MUST reject history
rather than infer a delivery from the payload. Presented admission MUST validate
cosmetics before installing history. Recovery mode MUST omit both graph and
client summaries, require complete compact-family evidence and rebuild the
graph before executable use. Rejected admission MUST revoke the current proof
without advancing committed history. Recipient workers MUST stage pool/prior,
template support, features and printing assignments before committing history
and installing the root. A rejected first candidate MUST NOT retain its stream
or epoch as the worker's owner. Existing owners MUST retain their committed fold
and last accepted delivery after rejection, while revoking the current proof.
A worker with a history owner MUST reject plain-root/checkpoint downgrades.
Reconnect and identity-epoch changes require a fresh owner; payload metadata
MUST NOT reset that owner. Recipient ABI 7 adds the actual-delivery history load
port. Production source capture and complete decoded-rollout parity remain
required before cutover. MTG 42, network 1.1 and graph 90 remain unchanged.
Native historical snapshot identity MUST remain distinct from exact object
incarnation identity. Different selected captures of one continuously public
incarnation MUST retain their distinct snapshot handles while sharing that
incarnation. A still-live incarnation MUST bind to its current recipient handle;
a departed one MUST use a separate traversal-local namespace bounded by the
256 historical-node limit. Neither case authorizes physical successor/lineage
linkage. Equal card definitions MUST NOT merge distinct incarnations.

Incarnation binding MUST reuse production snapshot disclosure and the visibility
policy's identity-epoch boundary. Histories in locations requiring identity
epochs remain unsupported until permitted continuity evidence exists; a raw
engine object ID MUST NOT substitute for that evidence. Missing current bindings,
foreign game records and inconsistent locations MUST reject. Native schema 13
adds the snapshot incarnation field; Rust consumers MUST rebuild. This component
does not widen frozen V8 or establish complete historical-object construction.

Native schema 14 adds live battlefield object rows through the same production
component types and mapping as retained snapshots. Each row MUST use its current
recipient handle and Present incarnation. Enumeration MUST start with the
recipient projection and require a public battlefield region, no container, a
permanent role and a face-up representation. Definition-only visibility MUST NOT
be treated as permission for private-zone object metadata. The battlefield limit
is 256 rows. Shared history/event/location namespaces and reference closure MUST
include references discovered from live rows before closure completes.
Live relation capture MUST reuse the production attachment/combat owner and
endpoint mapper. Before capture, global relation entries and active-game flows
are each limited to 1,024; combined blocker assignments and attacker entries are
limited to 1,024. Each captured relation list retains its 1,024-entry bound.
Other live fields retain their corresponding component bounds. This native
schema change requires rebuilt Rust consumers, does not change V8 or a portable
codec, and does not authorize an executable root without effects, knowledge,
remaining zones, topology and transaction construction.

A hand-to-battlefield Aura choice MUST be sent only to the choosing player's
decision authority. The independent root MUST derive the resolving instruction
from the pinned program and verify the selected hand card and legal hosts against
the reconstructed position. The zone-change event creates the attachment in
the same mutation that puts the Aura on the battlefield.

Native cost facts MUST reuse the production locked-cost and payment records with
mapped source/event types. They MUST retain locked adjustments, variables,
calculation order, payment order, quantities and mana properties without
recalculation, repayment or refund. Payment-event handles MUST preserve shared
identity and relative order without exporting private event numbers or gaps.
Unmapped ability instances, inaccessible sources and paid records without a
supported locked cost MUST reject. Each cost/payment pair is limited to 1,024
combined nested entries, including components, alternatives, adjustments,
minimums, stages, variables, payments, riders and restrictions; chosen variables
also retain their 64-entry bound. The graph permits at most 1,024 distinct payment
event anchors. Bounds MUST precede copying or invoking binding callbacks.
Native activated-announcement construction MUST pin the cardpack and retain the
announced ability definition, owner and controller independently of current
ability ordinals. Program selection and declared source/target captures MUST use
the same production metadata interpreters as live activation. Export MUST reject
unexplained captures or a program inconsistent with that declaration; at most 64
captures and declared resolution-object positions are accepted. Reconstructed
captures MUST use exact-incarnation information resumption while targets retain
their own legality. Instance/event bindings MUST be supplied explicitly by the
independent construction owner. Triggered histories and arbitrary captures are
not admitted by this activated component.

Native ordinary-trigger capture projection MUST use pinned trigger metadata to
validate retained object/player/integer input shapes before export. Every object
capture MUST enter scoped reference closure; player captures MUST name a player
in the active game. Damage totals MUST be positive and declared turn-start land
counts nonnegative. Missing active-player input MUST NOT become an empty step
capture. Linked/delayed and reflexive capture histories remain unsupported by
this component. At most 64 capture positions are accepted before copying or
binding callbacks. Program selection MUST share the live trigger enqueue owner;
unknown or inconsistent selections MUST reject. Reconstruction MUST preserve
historical values and target incarnation legality without replaying the causal
event, repaying resources or recomputing counts from the current battlefield.
Local trigger/instance/event bindings remain the independent caller's duty.

Native historical snapshot characteristics MUST retain the production
`CurrentCharacteristics` value captured for the selected permitted snapshot.
They MUST NOT be derived from current characteristics or a hidden successor.
The exporter MUST validate pinned content and an active-game controller, and
limit the combined type, ability, keyword and text-substitution entries to
1,024 before validation or copying. It MUST share production snapshot structural
validation, rejecting duplicate ability/keyword identities rather than deduping
them. It MUST preserve ordered text substitutions and their repetitions.
These fields do not authorize historical object records, effect provenance or
component lineage. Native schema 14 requires rebuilt Rust consumers; it has no
stored migration and MUST NOT change the frozen V8 codec.

Native historical permanent projection MUST use the production permanent mapper
and the existing recipient reference closure, retaining tap/phasing state, base
control, damage and optional damage-event/attack-turn history. Damage sources
are limited to 1,024 before binding. Timestamp and turn namespaces each permit
1,024 shared handles and MUST retain chronological order without raw gaps.
Public current-turn and turn-start anchors MUST participate in those bindings;
the private timestamp cursor MUST NOT be exported. Payment and damage event
anchors MUST share the same event ordering. Unknown controllers, negative damage,
future timestamps/events and zero or unsupported-flow attack turns MUST reject.
Schema 7 renames the native `payment_events` order to `event_order` and adds
historical permanent/time/turn fields. It does not widen frozen V8 admission.

Native historical relation projection MUST use production relation records and
endpoint-kind validation. It MUST preserve relation direction, order and repeated
occurrences, with at most 1,024 records per snapshot before endpoint binding.
Every record MUST touch its owning historical object; that endpoint MUST bind
the selected snapshot even if its old object is still live. Other objects MUST
use recipient-scoped exact-incarnation closure, never hidden successor linkage.
Self-loops, invalid endpoint kinds and unavailable/foreign endpoints MUST reject.
No component, region, effect or other raw allocation identity may pass this
boundary. Native schema 8 adds snapshot relations and requires rebuilt consumers;
the frozen V8 wire contract and ordinary production codecs MUST remain unchanged.

Native historical counter projection MUST retain the production `CounterBag`
and share its structural validator. Counts MUST be strictly positive; absence
MUST remain absence rather than a zero entry. At most 1,024 entries may be
validated and copied. Counter identity and exact quantities MUST be preserved
without recomputing them from characteristics or a current successor. Native
schema 9 adds snapshot counters and requires rebuilt consumers; frozen V8 and
production codecs remain unchanged. Counter initialization MUST use ordinary
counter events within the existing atomic setup boundary.

Native historical designation projection MUST preserve the production record,
its ordered container-local occurrence, kind/slot, typed value, source, creation
anchor and supported duration. It MUST bound each container to 1,024 records
before structural/content validation or mapping and reject duplicate native
occurrence IDs. Only known typed public entry/stored choices, activation markers
and last-available-information links may pass; unknown kinds/value shapes MUST
reject. Component identities are unrepresentable in the semantic value type.
Source/value references MUST use the existing permitted incarnation closure.
Duration scopes MUST match the selected active game and flow; event-count
lifetimes remain unsupported until permitted remaining-distance facts exist.
Native schema 10 adds snapshot designations; stored migrations and frozen V8
changes are not part of this native construction component.

Native historical card representation MUST reuse the production substrate,
arrangement, face and copy payloads. It MUST retain captured copiable values
separately from effective characteristics and preserve copy/token source edges
through the permitted incarnation closure. Timestamp and virtual-creation event
anchors MUST share the graph's existing order namespaces. Component handles
MUST be local to one representation; they MUST NOT correlate historical records
with current inventory or hidden successors. Physical inventory construction
requires a separate permitted binding contract.

The component MUST bound combined component and copiable collection entries to
1,024 before mapping/cloning, use shared structural/content validation, and
reject missing source bindings, invalid content, duplicate copiable abilities/
keywords, invalid arrangements, unknown owners and future anchors. Face-down
source disclosure remains unsupported. Native schema 11 replaces the snapshot's
card-only definition field with its typed representation; consumers MUST rebuild.
This native component MUST NOT change production state codecs or frozen V8.

Native historical locations MUST retain region/container identity through the
production `ObjectLocation` mapper and static region configurations. Container
identity MUST be scoped by its region. Region rules MUST preserve kind, scope,
order and visibility; the selected active flow MAY use a unit binding. Invalid
scope/kind combinations, foreign scopes and prohibited stack containers MUST
reject through shared production validators. Role/zone consistency MUST use the
same validator as ordinary object state.

Location metadata MUST contain only referenced regions/containers and MUST NOT
copy memberships, hidden ordering or private identity epochs. Export and binding
MUST bound combined referenced region/container nodes to 1,024 before expansion;
local matching MUST bound region counts and each searched container collection
to 1,024. Binding into an independently initialized topology MUST require one
exact configuration match, reject duplicate/zero handles and reject aliasing of
distinct nodes. Ambiguous configurations require additional permitted topology
bindings; matching the first arena entry is forbidden. Empty region construction
MUST share the production configuration constructor and MUST NOT be interpreted
as restored inventory or knowledge. Native schema 12 adds historical locations
and their metadata table; Rust consumers MUST rebuild. Production codecs and
frozen V8 remain unchanged. Full object timing/provenance, topology, inventory
and knowledge construction remain required for generic root admission.

Native pending-trigger construction MUST use the same pinned capture validation
as stack reconstruction. It MUST preserve explicit placement and local cause
bindings, reject already-retired IDs and reject ownership that a pending record
cannot represent. Proposed IDs are not allocations: only the production
`PendingTriggersChanged` reducer may allocate their contiguous sequence.
Initialization MUST stage that queue before ordinary boundary placement; it MUST
NOT replay historical entry/cast events to recreate triggers. Already-stacked
announcements with selected choices MUST use their stack construction path.

Full state/content validation and independent event/source binding remain
required before admission. This native contract has no portable codec or stored
migration and MUST NOT change the frozen V8 observation or wire schema.

Vizier MAY provide production, checked, audit-replay, and profiling modes. All
modes MUST produce the same committed events and state hashes for the same
version tuple, commands, choices, and RNG input.

- Production mode MAY use verified acceleration caches and compact traces.
- Checked mode SHOULD recompute risky cache hits, run full state-based-action
  scans, validate indexes, and compare incremental projections with fresh
  projections.
- Audit replay MUST compare regenerated events with the durable stream.
- Profiling mode MAY collect structural counters but MUST NOT reorder semantic
  work.

Each ruleset and custom-module host MUST define finite limits for input bytes,
decoded collections, live objects, active effects, stack depth, decision depth,
continuation bytes, interpreter fuel per slice, emitted events per command, and
projection bytes. Limits that a legal game can exceed MUST suspend work or apply
an explicit format/server admission policy. They MUST NOT truncate rule effects.

The first production performance contract uses these targets on a pinned CI
reference machine:

| Measure | Target |
|---|---:|
| Common reducer action | p95 at most 5 ms, p99 at most 20 ms |
| Ordinary legal-action or choice query | p95 at most 10 ms |
| Replay without projections | at least 10,000 events per second per core |
| Typical two-player match heap, shared packs excluded | at most 4 MiB |
| Typical four-player Commander heap, shared packs excluded | at most 12 MiB |
| Median projected command delta | at most 8 KiB |

Performance measurements MUST include phase CPU, wall time, allocations, peak
and retained bytes, live object/effect counts, worklist operations, cache cost,
state-based iterations, candidate scans, interpreter instructions, continuation
size, event bytes, projection bytes, and durable acknowledgment latency.

- Benchmarks MUST cover an ordinary two-player board, four-player Commander,
  layer dependencies, replacement chains, mass tokens/triggers, custom IR, a
  sandboxed module when enabled, and long replay.
- Comparisons MUST use immutable binaries and inputs, interleaved runs, medians,
  and the same version tuple. A single wall-time sample does not support a
  performance claim.
- Structural counters MUST corroborate timing. After a large change, developers
  MUST profile again before choosing the next optimization target.
- Optimization MUST follow semantic kinds and measured frequency. It MUST NOT
  match card names, Oracle text, set codes, deck archetypes, or benchmark labels.
- A performance optimization that changes event order, player choices,
  visibility, RNG consumption, or state hash is a correctness defect.
- Rejected cache, layout, VM, indexing, and specialization experiments SHOULD
  remain in a durable ledger with their test and measurement evidence.

## 13. Conformance and architecture review

Correctness tests MUST exercise the production compiler, evaluator, reducer,
and projection path.

- The content suite MUST ingest and classify each Oracle ID in the pinned bulk
  corpus. It MUST reject unknown layouts, operations, capabilities, and schema
  fields that can affect gameplay.
- Each admitted card MUST compile all abilities and carry a coverage status.
  `Verified` requires executable behavior plus conformance fixtures for each
  ability path.
- The rules suite MUST convert numbered-rule examples and curated hard rulings
  into state, command, choice, event-trace, and projection assertions.
- Property tests MUST cover zone/component conservation, stale ID rejection,
  attachment legality, cost payment, state-based fixpoints, replacement
  consumption, replay equivalence, and projection noninterference.
- Fuzzers MUST target source parsers, IR verification, cardpack and snapshot
  decoders, protocol codecs, command validation, continuations, event replay,
  native operation boundaries, and the custom-module host.
- Determinism tests MUST vary allocator behavior, randomized hash seeds, CPU
  target, and supported toolchain. They MUST compare canonical hashes after
  each atomic command.
- Extension tests MUST cover dependency ordering, duplicate tags, absent
  capabilities, version mismatch, state migration, fuel exhaustion, invalid
  module output, hidden-information access, and replay under the pinned module.
- Cached and incremental implementations MUST run against complete reference
  evaluators on generated small states.
- A late defect MUST receive a reduced regression at the earliest public layer
  that owns the broken fact. Tests SHOULD assert public events and behavior
  without freezing private arena layout.
- Architecture review MUST trace representative facts from source ingestion to
  cardpack, from command to committed event and state, and from state to each
  viewer. The review must account for each render, remap, cache key,
  invalidation, extension call, RNG draw, continuation, serialization, and
  visibility decision.
- Production counters in checked CI MUST report zero runtime Oracle parsing,
  zero semantic string dispatch, zero full-catalog match scans, zero unbounded
  extension calls, and zero direct authoritative-state serialization to clients.

A duplicate production model, semantic downgrade, incomplete cache key, broad
callback, unpinned extension, privileged custom module, unbounded rule program,
or replay/projection bypass is an architecture defect even when end-state tests
pass.
