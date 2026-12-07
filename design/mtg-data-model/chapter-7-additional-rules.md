# Chapter 7 Audit: Additional Rules

Status: historical

## Finding

Chapter 7 is not a collection of card-specific exceptions. It defines the
shared action vocabulary, automatic game procedures, copy and card-layout
semantics, durable designations, decision authority, randomness, and rollback.
The current slice has almost none of that substrate. Its commands and events
name the few implemented cards and effects, its only decision selects a target,
and lethal damage is handled immediately instead of by a state-based-action
fixpoint.

The broad structures in [Game State](../game-state.md) are the right starting
point, but several need stronger contracts. In particular, the model needs a
semantic occurrence layer above reducer events, scoped decision-authority
grants, explicit copy and layout state, automatic-action progress, random
operation records, and rollback dependencies for mana abilities. These are
base-model requirements even when the first vertical slice implements only a
small set of keyword actions and abilities.

## Section coverage

| Rules | Current slice | Required model or behavior |
|---|---|---|
| 700.1-700.16 General | Events are card-specific reducer variants. There are no modes, temporary piles, general derived predicates, or sufficient turn history. | Add semantic event occurrences with matchable facets, modal-choice definitions and captured choices, non-object temporary groups, typed derived queries, and history facts for activated sources, descent, crimes, and mana expenditure. Party is a maximum matching query except when an effect explicitly asks players to choose a party. |
| 701.1-701.70 Keyword Actions | Only cast, draw, tap, damage, and a few moves exist as bespoke commands or events. | Compile keyword actions into typed core operations such as move, create, attach, damage, counter, reveal, search, randomize, choose, pay, and designate. Keep state for attachments, goad instances, regeneration shields, inspection grants, transform or convert history, exert, monstrosity, renown, suspect, harness, Ring-bearer, dungeons, Attractions, foretell, plot, and linked delayed effects. `Assemble` may remain an unsupported capability. |
| 702.1-702.195 Keyword Abilities | Card definitions select a few hard-coded effect families. No general ability instances or keyword parameters exist. | Store typed ability definitions with parameters, active zones, links, and executable programs. Compile keywords by semantic family: query modifiers, triggers, activated abilities, replacement or prevention effects, cast permissions and costs, payment methods, combat rules, copies, zone links, and designations. Preserve multiple instances, ordering, live variables, and links between paired abilities. |
| 703.1-703.4q Turn-Based Actions | `TurnChanged` performs a subset of untap and cleanup work at once. | Register ordered turn-based actions on scheduled phase or step occurrences. They have no controller, do not use the stack, and execute before state-based actions, pending triggers, and priority. Commit simultaneous actions as batches. |
| 704.1-704.8 State-Based Actions | Lethal creature damage and game loss are checked inside narrow resolution paths. | Add a central fixpoint that discovers all applicable actions from one pre-batch state, resolves required choices, commits them simultaneously, captures last known information from that pre-batch state, places triggers, and repeats. Variant modules register additional checks. Do not run it during spell or ability resolution. |
| 705.1-705.3 Flipping a Coin | No MTG random operation. | Add a typed fair binary random operation, optional call, natural result, effective result, winner, and overriding modifiers. Record the RNG draw even when an effect replaces the reported result. |
| 706.1-706.8c Rolling a Die | No die state or roll events. | Add die domains, natural and modified results, ordered reroll and numeric-modifier processing, optional decisions and costs, ignored-roll semantics, result tables, and stored roll results linked to abilities. A planar die is a symbol domain, not a numeric die. |
| 707.1-707.14 Copying Objects | No copy representation or copiable characteristic view. | Capture `CopiableValues` when the copy effect is established, apply explicit copy exceptions in timestamp order, and retain copied choices and linked-ability identity where required. Represent stack copies and card copies as virtual objects with their own zone restrictions and target-change decisions. |
| 708.1-708.12 Face-Down Spells and Permanents | No face-down state or viewer knowledge. | Store the face-down profile and method separately from the physical face, copied face-down status, and cast alternative. Derive public characteristics from that profile, grant inspection only to authorized viewers, and reveal at the rule-defined boundaries. A reveal-for-information query uses the underlying characteristics without continuous effects. |
| 709.1-709.5 Split Cards | Definitions and runtime state assume one ordinary face. | Add split layout definitions, a chosen spell half or fused profile, combined off-stack characteristics, and Room door lock designations. Unlocking a Room is a special action with its own cost and event, not a zone or face change. |
| 710.1-710.5 Flip Cards | `PermanentStatus` is only proposed in design and not implemented. | Keep a one-way flipped permanent status separate from face choice, transformation, and face-down status. Derive alternate characteristics only on the battlefield while flipped, while retaining both names for name-choice queries. |
| 711.1-711.7 Leveler Cards | No level counters or characteristic bands. | Store level bands and the uppermost power or toughness in the definition. Derive the active band from battlefield level counters and use the uppermost values below the first band and outside the battlefield. Do not conflate level counters with the Class level designation. |
| 712.1-712.21 Double-Faced Cards | The cardpack and runtime slice have no usable multi-face model. | Define transforming, modal, and meld layouts; store the current physical face and cast profile; and implement zone-dependent characteristic selection. Transform and convert keep object identity. Meld combines two components into one object and fans out into two new objects on departure. |
| 713.1-713.5 Substitute Cards | Not represented. | Treat substitute cards as input and presentation aids that identify a physical double-faced component. They never receive their own authoritative component or object identity. |
| 714.1-714.4 Saga Cards | No Sagas or lore counters. | Define ordered chapter thresholds and the final chapter. Store lore counters, Read Ahead entry choice, chapter-trigger occupancy, and the intrinsic entry replacement and precombat turn action. The state-based action must wait for the final chapter ability to leave the stack. |
| 715.1-715.5 Adventurer Cards | No alternative spell profiles or linked exile permission. | Define the Adventure alternative spell characteristics and name. Record the chosen cast profile, replace the resolving move with linked exile, and grant the appropriate player permission to cast the same component's new object as the non-Adventure spell. |
| 716.1-716.4 Class Cards | No Class level. | Store a persistent Class level designation, treating its absence as level 1, its current-level static abilities, and bar activations that require the exact preceding level. The designation persists if the permanent loses the Class subtype and is not copiable. |
| 717.1-717.6a Attraction Cards | No supplementary decks, Attraction state, or visit rolls. | Add an Attraction definition with printed lit numbers, supplementary deck and face-up junkyard pile in the command region, opening transitions, visit-roll results, and the replacement that returns an Astrotorium-backed card to command. Printing variation that changes lit numbers is semantic definition data. |
| 718.1-718.5 Prototype Cards | No alternative permanent-spell characteristic profile. | Store a prototype cast profile containing its mana cost, color, power, and toughness. It persists from spell to resulting permanent and participates in copiable values; all unspecified characteristics come from the ordinary definition. |
| 719.1-719.3 Case Cards | No solved designation. | Store `Solved` as a permanent designation, evaluate the solve condition through the end-step trigger, and gate solved abilities without rewriting the definition. |
| 720.1-720.5 Omen Cards | No Omen layout. | Define the alternative Omen instant or sorcery profile and name, plus its resolution replacement that shuffles the component into its owner's library. Copies retain the chosen spell profile. |
| 721.1-721.4 Station Cards | No Station bands or charge-counter action. | Define threshold bands keyed by charge counters and a station special action whose payment records the tapped creature and its power. Derive abilities and power or toughness only on the battlefield; the station ability remains available below every threshold. |
| 722.1-722.5 Preparation Cards | No prepare action or persistent virtual card copy. | Define the prepare spell profile and name but never use it as the card's own characteristics. Store the prepared designation and a linked virtual copy in exile. That copy is an explicit exception to ordinary copy cessation, survives phasing as specified, and ceases to exist when the permanent becomes unprepared. |
| 723.1-723.9 Controlling Another Player | Commands bind the acting player directly to their authenticated actor. The design's `DecisionAuthority` has no duration or restrictions. | Add scoped, timestamped authority grants. The latest applicable grant supplies in-game decisions and visibility but does not change the active player or object controllers, expose outside-game information, authorize concession, or transfer resource ownership. Skipped turns do not consume a next-turn grant. |
| 724.1-724.2g Ending Turns and Phases | No atomic end-turn or end-combat procedure. | Add resumable engine procedures that discard old pending triggers, exile the whole stack including the resolving object, run state-based actions without priority or trigger placement, remove combatants, expire durations, and jump the schedule. Ending a turn targets cleanup and may cause repeated cleanup; ending combat targets the following phase. |
| 725.1-725.5 The Monarch | No game designation or source-less abilities. | Store an optional monarch player on the game instance and register the two inherent source-less triggers. Transfer it atomically and select a successor from the player ring when the monarch leaves. |
| 726.1-726.5 The Initiative | No initiative or dungeon progress. | Store an optional initiative holder, three source-less triggers, and player-ring departure handling. Taking the initiative while already holding it still emits the taking occurrence and ventures into Undercity. |
| 727.1-727.7 Restarting the Game | No restart model. | Allocate a successor game instance, carry every involved physical component except explicit exemptions, preserve ownership and format designations, select the restarting effect's controller as starting player, and resume that effect before the first untap. Restarting a subgame replaces only that subgame. |
| 728.1-728.1a Rad Counters | Player counters exist only in the proposed design. | Use a typed player counter and a source-less precombat-main trigger. Its event must mark life loss as radiation and retain the exact cards milled as one operation. |
| 729.1-729.6 Subgames | The proposed design has an instance tree; the implementation has one flat game. | Give every subgame its own zones, effects, turn state, counters, and RNG-scoped operations while retaining match-owned physical components. Suspend the parent continuation, route only stated cross-game moves and triggers, then restore all subgame cards and resume the parent resolution. Support nesting. |
| 730.1-730.3e Merging with Permanents | The proposed component substrate can hold several components, but no merge transitions exist. | Keep an ordered component arrangement in one permanent object, derive characteristics primarily from the top component, and preserve object identity when another object merges into it. On departure, create one new object per component with coordinated ordering, tracking, and replacement treatment. |
| 731.1-731.2c Day and Night | No game designation or previous-turn spell history. | Store `None`, `Day`, or `Night` on the game instance. The untap turn action consults the previous active player or team's spell counts and commits one designation change that drives all daybound or nightbound transformations. |
| 732.1-732.6 Taking Shortcuts | Commands express one action or pass at a time. | Add typed shortcut proposals, acceptance or shortening in turn order, counted deterministic loops, loop-state fingerprints, and a must-diverge obligation. Mandatory loops produce a draw; optional unrelated actions cannot be forced. Tournament overrides belong to a policy module. |
| 733.1-733.2 Handling Illegal Actions | Commands are validated, but nested mana actions, exact reversal, and irreversible library operations are not modeled. | Execute each player action in a private transaction with undo data, staged events, RNG checkpoint, knowledge barriers, and a dependency graph for mana abilities. Reverse the illegal action and eligible mana abilities without emitting triggers or effects; retain priority and reject rollback across the library operations named by the rule. |

## Semantic actions, occurrences, and abilities

Reducer events describe authoritative state changes. Trigger and replacement
matching also needs a semantic view of what happened. Rule 700.1 means one
committed batch may expose both a group occurrence and member occurrences. A
block by two creatures, for example, supplies one `BecameBlocked` facet and two
`BlockedBy` facets without inventing three unrelated state transitions.

```rust
struct SemanticOccurrence {
    id: OccurrenceId,
    cause: CauseRef,
    committed_batch: EventBatchId,
    parent: Option<OccurrenceId>,
    facets: SmallVec<EventFacet>,
}

struct EventFacet {
    kind: EventFacetKind,
    subjects: SmallVec<RulesSubject>,
    quantity: Option<GameInt>,
    payload: TypedValueSet,
}

enum EventFacetKind {
    ZoneChanged,
    DamageDealt,
    BecameBlocked,
    BlockedBy,
    Cast,
    Activated,
    Paid,
    DesignationChanged,
    RandomResult,
    RulesDefined(RulesTag),
}
```

Derived terms such as `dies`, `historic`, `modified`, `outlaw`, `worthy`, and
`full party` are typed predicates over occurrences or current
characteristics. They are not stored booleans. Facts that outlive their source
object, such as descended, a source activated this turn, committing a crime,
or crossing an expend threshold, belong to typed turn history. Devotion is a
special characteristic query evaluated at the rule-defined layer point.

Keyword actions share a host-owned operation vocabulary:

```rust
struct RuleAction {
    id: RuleActionId,
    actor: Option<PlayerId>,
    cause: CauseRef,
    kind: RuleActionKind,
    inputs: TypedValueSet,
}

enum RuleActionKind {
    Move,
    Create,
    Attach,
    Damage,
    Destroy,
    Counter,
    AddCounters,
    RemoveCounters,
    Reveal,
    Inspect,
    Search,
    Randomize,
    Pay,
    Designate,
    Transform,
    RulesDefined(RulesTag),
}
```

The fixed variants are semantic primitives with reviewed replacement, event,
visibility, and replay behavior. Compound keyword actions compile to programs
that invoke them. A ruleset may register another typed action under a stable
`RulesTag`; it may not smuggle opaque bytes into state or events.

Modal definitions and captured stack choices need mode identity and order:

```rust
struct ModalSpec {
    modes: ArenaRange<ModeDefId>,
    selection: ModeSelectionRule,
    chooser: ChooserRule,
}

struct ModeDefinition {
    id: ModeDefId,
    weight: GameInt,
    additional_cost: Option<CostSpecId>,
    targets: ArenaRange<TargetSpecId>,
    program: ProgramId,
}

struct ChosenModes {
    ordered: Vec<ModeDefId>,
    targets: DenseMap<ModeOccurrenceId, Vec<TargetRef>>,
}
```

The selection rule expresses exact, range, repeat, and weighted pawprint
limits. A repeated mode receives a distinct occurrence so it can carry a
separate target. Copies retain `ChosenModes`; changing targets never changes a
mode.

Temporary piles are transaction-local selection groups. Each group contains
object references and may be empty. It does not own objects, change their
regions, or create a rules object. A private decision or continuation preserves
the grouping and any required graveyard order until the containing effect
commits.

Keyword abilities should compile into the same small set of semantic forms
used by ordinary Oracle text:

```rust
struct AbilityDefinition {
    id: AbilityDefId,
    form: AbilityForm,
    parameters: TypedValueSet,
    active_zones: ZoneScope,
    linked_group: Option<AbilityLinkDefId>,
    program: Option<ProgramId>,
}

enum AbilityForm {
    StaticQueryModifier,
    TriggerTemplate,
    Activated { cost: CostSpecId },
    Replacement,
    Prevention,
    SpecialActionPermission,
    CastPermission,
    CombatRule,
    RulesDefined(RulesTag),
}
```

The compiler may expand flying, kicker, storm, foretell, or another keyword
into one or more ordinary ability definitions. Native rules code is warranted
for mechanics that alter fundamental queries or procedures. Multiple keyword
instances remain separate unless that keyword's rules declare them redundant.
Parameters can be expressions reevaluated against current state. Definition
order and linked-group identity must survive compilation for mechanics such as
backup and abilities that exile and later find a card.

## Stateful rule records

Most long-lived keyword facts fit four reusable stores: relationships,
permissions, designations, and history.

```rust
struct DesignationRecord {
    id: DesignationId,
    kind: DesignationKind,
    subject: RulesSubject,
    established_by: CauseRef,
    established_at: Timestamp,
    expires: Option<Duration>,
    value: TypedValueSet,
}

enum DesignationKind {
    Monarch,
    Initiative,
    RingBearer,
    Monstrous,
    Renowned,
    Suspected,
    Harnessed,
    Solved,
    Prepared,
    RoomUnlocked,
    RulesDefined(RulesTag),
}

struct PermissionGrant {
    id: PermissionId,
    grantee: PlayerId,
    subject: TrackedSubject,
    action: PermissionAction,
    restrictions: PredicateProgramId,
    duration: Duration,
    source: ObjectReference,
}
```

Common designations get stable typed variants because state-based actions,
turn actions, or projection inspect them. Mechanic-specific payloads use
registered schemas. Goad is a relation with one record per goading player and
expiry, not one boolean. Regeneration is a consumable replacement shield.
Detain and exert are duration-bound restrictions. Monstrous and harnessed
capture their rule-defined value when established. Foretell, plot, Adventure,
airbend, earthbend, and Preparation create tracked permissions or delayed
effects across object-identity changes. Reveal, look, and controlled-player
access use the knowledge store rather than public flags on objects.

The event and history schemas must retain payment provenance. Convoke, delve,
improvise, offering, casualty, bargain, collect evidence, waterbend, station,
and similar rules care which resources paid which cost occurrence. An
aggregate mana or generic `paid: true` field loses that information.

## Copies, faces, layouts, and components

The proposed `Representation` split in `design/game-state.md` should remain,
with explicit definition and runtime records:

```rust
struct CopiableValues {
    name: NameValue,
    mana_cost: ManaCostValue,
    color: ColorValue,
    type_line: TypeLine,
    rules: ArenaRange<AbilityDefId>,
    power_toughness: Option<PowerToughnessValue>,
    loyalty: Option<GameInt>,
    defense: Option<GameInt>,
    layout_profile: CopyLayoutProfile,
}

struct CopyState {
    captured: CopiableValues,
    copied_from: ObjectReference,
    exceptions: Vec<CopyException>,
    established_at: Timestamp,
}

struct CardPresentationState {
    physical_face: FaceDefId,
    cast_profile: Option<CastProfileId>,
    face_down: Option<FaceDownState>,
}

struct FaceDownState {
    profile: FaceDownProfileId,
    method: FaceDownMethod,
    established_by: CauseRef,
}
```

`CopyState` is a captured value, not a live link. It excludes status, counters,
stickers, and noncopy continuous effects, then applies only the rule-defined
exceptions. A stack copy also retains modes, targets, divisions, alternative
or additional costs, and other choices. It does not claim the copy was cast or
activated, and it does not copy a fact that mana was spent because mana is not
an object choice.

`physical_face`, `face_down`, `PermanentStatus.flipped`, and Room unlock state
are independent axes. Transform and convert change the physical face without a
zone change. Turning face up clears `face_down` on the same permanent object.
Viewer knowledge of hidden faces stays in `KnowledgeState`, keyed to the live
object or component as the rule requires.

Immutable definitions need `CardLayoutDefinition` for split, transforming,
modal double-faced, meld, Adventure, Prototype, Omen, and other alternative
profiles. Each `CastProfile` selects characteristics, costs, permissions, and
resolution disposition without cloning a fake card definition. Leveler, Saga,
Class, Room, Station, Attraction, and Case data are definition-side threshold
or graph tables interpreted from runtime counters and designations.

A merged substrate stores every ordered component, with one designated top
component. It is one permanent object. Merge preserves that object's status,
effects, controller history, and timestamp while retiring the incoming object.
Departure creates a coordinated zone-change group with one new object per
component. A replacement selected for the merged departure applies to the
group according to rule 730.3 rather than being independently rediscovered for
each component.

Preparation uses a `Virtual` card object linked to the preparing permanent and
its source component. Its virtual kind explicitly exempts it from the ordinary
copy state-based action while prepared. Substitute cards, by contrast, are
never authoritative state.

## Automatic actions and boundary work

Turn-based actions and state-based actions use one boundary driver but distinct
registries and ordering rules:

```rust
struct BoundaryWorkState {
    part: TurnPartId,
    phase: BoundaryWorkPhase,
    iteration: u32,
    pending_batch: Option<StateBasedBatch>,
}

enum BoundaryWorkPhase {
    TurnActions { next: u16 },
    StateBasedCheck,
    StateBasedDecision,
    CommitStateBasedBatch,
    PlacePendingTriggers,
}

struct StateBasedCandidate {
    kind: StateBasedActionKind,
    subjects: SmallVec<RulesSubject>,
    proposed_result: ProposedEventId,
    choice: Option<ChoiceSchema>,
}

struct StateBasedBatch {
    observed_revision: StateRevision,
    candidates: NonEmptyVec<StateBasedCandidate>,
    last_known: SmallVec<LastKnownId>,
}
```

Turn actions are registered against a scheduled phase or step and execute in
rule order. Chapter 5's schedule supplies occurrence identity for extra and
skipped parts. Attraction, Saga, day/night, combat declarations, combat
damage, hand-size discard, cleanup expiration, and mana emptying all use this
path.

The state-based registry covers base loss conditions, invalid runtime objects,
creature damage, zero stats, loyalty, legend and world rules, attachments,
counter cancellation or caps, Saga and dungeon completion, battles, Roles,
speed, and enabled variant checks. Candidate discovery sees one immutable
pre-batch state. Decisions such as the legend rule, sector assignment, or a
battle protector suspend boundary work before the batch commits. After a
simultaneous commit, triggers use last known information from that pre-batch
state. Multiple actions with the same result enter replacement processing as
one proposed result.

Ending a turn or combat is an engine procedure, not a normal action program:

```rust
enum EngineProcedure {
    EndTurn { stage: EndTurnStage },
    EndCombat { phase: PhaseId, stage: EndCombatStage },
    RestartGame { stage: RestartStage },
    EnterSubgame { child: GameInstanceId, stage: SubgameStage },
}
```

Its stages serialize the exact rule order and keep priority unavailable. The
end procedure removes unstacked triggers that predate it, exiles every stack
object including the resolving object, runs the restricted state-based check,
updates combat and durations, and moves the schedule cursor. Triggers created
during the procedure wait for the prescribed cleanup step or following phase.

## Random operations

The shared deterministic RNG needs MTG-specific operation records:

```rust
enum RandomDomain {
    Coin,
    NumericDie { sides: NonZeroU32 },
    SymbolDie { faces: ArenaRange<SymbolId> },
    UniformChoice { candidates: StableSetDigest },
    Permutation { subjects: StableSetDigest },
}

struct RandomOperation {
    id: RandomOperationId,
    domain: RandomDomain,
    rng_span: RngPositionRange,
    natural_result: RandomValue,
    effective_result: RandomValue,
    modifiers: Vec<AppliedRandomModifier>,
    ignored: bool,
    visibility: VisibilityScope,
}
```

Coin calls and winners are separate from the binary natural result. Die
handling applies rerolls before additions, subtractions, or result overrides
in the required order, opening decisions and paying costs when an applicable
modifier is optional. An ignored roll remains in the private random audit but
does not produce the semantic `Rolled` occurrence that abilities observe.
Stored results reference a typed die kind and value. Public projection reveals
only the domain and result the rules expose, never future RNG material.

## Decision authority and game-level state

The authority map in `design/game-state.md` needs grants rather than one flat
enum:

```rust
struct DecisionAuthorityGrant {
    id: AuthorityGrantId,
    controlled_player: PlayerId,
    deciding_player: PlayerId,
    scope: AuthorityScope,
    restrictions: Option<PredicateProgramId>,
    source: ObjectReference,
    established_at: Timestamp,
}

enum AuthorityScope {
    NextTakenTurn,
    Turn(TurnId),
    WhileResolving(ObjectReference),
    Duration(Duration),
}
```

The latest applicable grant overwrites earlier grants. `DecisionState.subject`
remains the player called on by the rules; `DecisionState.authority` is derived
from the grant and may name another player. Costs still use the subject's
resources. Projection gives the deciding player the controlled player's
in-game view for that scope, but not their outside-game cards. Concession and
tournament decisions bypass this mapping.

Monarch, initiative, and day/night are fields or typed singleton designation
records on `MagicGameInstanceState`, not emblems or invisible objects. Their
inherent triggers have `RulesSource`, not a fabricated `ObjectId`. The player
ring supplies departure successors. Rad counters remain ordinary typed player
counters; the source-less radiation trigger marks its life-loss provenance.

Restarting should allocate a successor `GameInstanceId` and mark the prior
instance as restarted rather than reusing all of its object and allocator
identity. Match-owned components move into the successor under the restart
rules. A restart continuation finishes the originating effect immediately
before the first untap. If the current instance is a subgame, only that branch
is replaced.

Subgames use the instance tree already proposed in `design/game-state.md`.
Each child owns its own zones, counters, effects, turn machine, and execution
state. The parent remains suspended with its resolving object and pending
triggers. Components moved from the parent library acquire child objects;
cross-instance transitions record both instances. When the child ends, its
traditional cards return to the parent library as one rules procedure, child
objects and zones retire, the parent shuffles, and the saved continuation
resumes. Nested subgames repeat this relation.

## Shortcuts and illegal-action transactions

A shortcut is a protocol negotiation over legal game choices, not a client
instruction to mutate state by an arbitrary count:

```rust
struct ShortcutProposal {
    proposer: PlayerId,
    base_revision: StateRevision,
    sequence: ShortcutSequence,
    endpoint: PriorityPoint,
}

enum ShortcutSequence {
    Choices(Vec<DeclaredChoice>),
    Repeat { body: Box<ShortcutSequence>, count: GameInt },
    Sequence(Vec<ShortcutSequence>),
}

struct LoopObligation {
    fingerprint: RulesStateFingerprint,
    player: PlayerId,
    forbidden_choice: DeclaredChoiceClass,
}
```

The server validates that every stated choice is currently legal, outcomes are
predictable, there are no conditional branches, and the endpoint grants
priority. Other players accept or shorten in turn order. A shortened endpoint
creates a must-diverge obligation. Counted execution is safe only when the
rules engine can summarize the loop while preserving history, triggers, RNG,
visibility, and resource changes; otherwise it runs through the ordinary
fuel-bounded continuation. Reaching the same rules fingerprint through
independent optional actions invokes fragmented-loop handling. A loop of only
mandatory actions commits a draw result.

Rule 733 requires nested action transactions:

```rust
struct ActionTransaction {
    id: ActionTransactionId,
    parent: Option<ActionTransactionId>,
    base_revision: StateRevision,
    undo: UndoJournal,
    staged_events: Vec<MagicEvent>,
    rng_checkpoint: RngCheckpoint,
    knowledge_barriers: Vec<KnowledgeBarrier>,
    mana_dependencies: Vec<ManaActionDependency>,
}
```

An illegal action publishes no events and produces no trigger or replacement
effects. Its own mutations are reversed. Legal mana abilities activated while
taking it are nested transactions; a player may reverse one only when no
unreversed mana ability consumed its output. Library insertion, non-stack
library removal, shuffling, and library revelation are marked irreversible by
the rule. The engine should preflight legality before such a barrier whenever
possible and must never let a speculative hidden or random result escape to a
client. After reversal, the same player retains priority and may submit any
legal action.

## Invariants

1. Reducer events change state; semantic occurrences describe every trigger or
   replacement view of the committed happening and cite its batch.
2. A mode occurrence has one stable definition, targets, and additional-cost
   record. Copying or retargeting cannot change that mode.
3. A temporary pile never owns an object or changes zone membership.
4. Current characteristics, rule predicates, and ability presence are derived;
   only their authoritative inputs and required history are stored.
5. Every long-lived permission, restriction, relationship, designation, and
   delayed effect has a source, timestamp, subject, and typed lifetime.
6. Copiable values are captured at establishment and never read through a live
   pointer to the copied object.
7. Physical face, face-down profile, flipped status, cast profile, and Room
   locks are distinct fields with distinct transition rules.
8. One state-based iteration observes one pre-batch revision and commits all
   selected results simultaneously before discovering another iteration.
9. Turn-based and state-based actions have no controller, never use the stack,
   and do not open priority inside their automatic procedure.
10. Every random result cites an RNG span and preserves both natural and
    effective values. Ignored rolls cannot trigger roll observers.
11. Decision authority changes who supplies a rules choice, not who owns
    resources, controls objects, is active, or may concede.
12. A merged permanent is one object with an ordered nonempty component set.
    Its departure retires that object and accounts for every component once.
13. Parent and child game instances never share live objects, zones, effects,
    player counters, or decision state. They may share physical components only
    through explicit cross-instance transitions.
14. An illegal-action rollback publishes no partial event, trigger, knowledge,
    or RNG result. Mana-action reversal follows recorded consumption edges.
15. A shortcut cannot introduce a choice conditional on an unresolved event or
    bypass a hidden-information, random, trigger, decision, or budget boundary.

## Engine, decisions, and events

The query surface needs current and copiable characteristics; keyword presence
and parameters; event-facet matching; party maximum matching; devotion's
special evaluation point; legality of attachment, transformation, face-up
turning, copying, and special actions; designation and permission lookup;
previous-turn facts; random modifiers; state-based candidates; predictable
shortcut outcomes; and applicable decision authority.

Required decisions include modes and per-mode targets, pile assignment and
selection, optional keyword actions, search and fail-to-find choices, ordered
rerolls and result modifiers, legend and battle choices, meld or merge order,
new copy targets, face or cast profiles, controller-of-player restrictions,
shortcut acceptance or shortening, and APNAP ordering where several players
act. Decisions must carry subject, authority, visibility, schema, revision, and
a serializable continuation.

The durable event vocabulary needs semantic occurrence records plus generic
events for action proposed, replaced, prevented, and committed; designation and
permission changes; ability activation; payment facts; counters; attachments;
face or layout transitions; copy creation; turn and state-action batches;
random operations; authority changes; engine procedures; game restart and
subgame boundaries; shortcut negotiation; rollback; and game results. Events
must name rules sources where no source object exists.

## Snapshot, replay, projection, and protocol

The authoritative Protobuf must encode ability and action tags, semantic
occurrence IDs, modal choices, designations, permissions, relationships,
history, copy values and exceptions, face and cast profiles, component
arrangements, automatic-action progress, RNG operation records, decision
authority grants, game-instance ancestry, engine procedures, shortcut state,
and open action transactions. Stable schema tags and version hashes are part
of the replay contract.

Player projections derive characteristics and legal actions from the same
pinned ruleset. They hide face-down definitions, private pile assignments,
library order, unannounced search information, private random data, outside-game
cards from a controlled player's controller, and transaction-local work. Public
handles must remain distinct for face-down spells and permanents even when
their definitions are hidden. Controlling another player temporarily augments
the deciding viewer's in-game projection; it does not copy hidden facts into a
permanent knowledge grant.

Replay records all committed choices, authority, semantic occurrences, random
draw spans and effective results, automatic-action iterations, schedule jumps,
instance creation or retirement, and irreversible rollback barriers. It must
resume in the middle of a state-based decision, optional reroll, end-turn
procedure, shortcut negotiation, restart, or nested subgame without
recomputing an earlier choice. Public event projection may redact subjects or
results while retaining the same sequence and chain commitment.

Client commands should reference stable object, ability, mode, decision,
shortcut, and game-instance IDs, never hand or battlefield indexes. Clients
submit choices and proposals, not derived legality, random results, copy
values, state-based actions, or automatic turn work.

## Staging

The base model should be locked down before expanding the card set:

1. Add generic semantic occurrences, action tags, ability definitions, modal
   choices, typed history, and rules-source identity.
2. Add relationships, permissions, designations, delayed effects, payment
   provenance, and scoped decision authority.
3. Complete component, copy, face, cast-profile, layout, and virtual-object
   representation, including merge and Preparation exceptions.
4. Implement serialized turn-action and state-based-action boundary work before
   adding combat-dependent or counter-dependent keywords.
5. Add typed deterministic random operations and private or public projection.
6. Extend transactions for nested mana actions, rollback dependencies,
   knowledge barriers, and engine procedures.
7. Add successor game instances, suspended parent continuations, and explicit
   cross-instance component transitions.
8. Extend authoritative snapshots, events, projections, and replay tests for
   every preceding identity and progress state.

Later vertical slices can implement the individual programs behind most of the
70 keyword actions and 194 named keyword-ability sections, specialty layouts,
Attraction and dungeon behavior, restart, subgames, and optimized shortcut
execution. Unsupported behavior must fail as a declared capability during
cardpack compilation or format validation. The engine must still be able to
decode, preserve, project, and reject the corresponding typed state without
falling back to a card name or Oracle-text branch.

## Cross-chapter dependencies

- Chapter 1 supplies event processing, player loss, counters, statuses,
  ownership, control, mana, and numeric rules used by actions and state-based
  checks.
- Chapter 2 supplies face and layout definitions, copiable characteristic
  fields, ability order, mana symbols, names, and component links.
- Chapter 3 supplies multi-valued card types, attachments, Dungeons, Battles,
  command-zone card types, and the permanent records queried by state-based
  actions.
- Chapter 4 supplies all zones, generational zone transitions, simultaneous
  move batches, last known information, linked exile, hidden partitions, and
  component fan-out for meld and merge.
- Chapter 5 supplies scheduled phase and step occurrences, turn history,
  combat state, cleanup repetition, mana expiration, and schedule jumps.
- Chapter 6 must define casting and activation transactions, costs and payment,
  trigger capture, replacement and prevention pipelines, continuous effects,
  linked abilities, and effect continuations consumed throughout this chapter.
- Chapter 8 determines team spell history, APNAP and turn rings, player-leave
  behavior, range of influence, and multiplayer loss checks.
- Chapter 9 owns Planechase, Archenemy, Commander, dungeon, Attraction, and
  other format registrations used by keyword actions and variant state-based
  actions.

During reconciliation, strengthen `design/game-state.md`'s flat
`DecisionAuthority`, placeholder `FaceState`, and turn progress model. Preserve
its match-owned component arena, captured `CopiableValues`, typed record store,
instance tree, private transaction state, and deterministic RNG boundary.
