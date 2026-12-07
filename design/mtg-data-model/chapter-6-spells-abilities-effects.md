# Chapter 6 Audit: Spells, Abilities, and Effects

Status: historical

## Result

Vizier has sound boundary designs for typed rule queries, effect IR, event
proposals, transactions, continuations, and an effect arena. The current Magic
runtime does not use those boundaries. It reduces compiled cards to five
ability families and resolves them through `DefinitionKind`, `SpellEffect`, and
`StackKind` branches. It has no IR interpreter, replacement pipeline, static
effect evaluator, layer system, or general trigger collector.

The base model must make casting, activation, trigger placement, resolution,
continuous evaluation, and event replacement resumable typed procedures. A
vertical slice may implement few operations, but snapshots and events cannot
discard the choices, identities, timestamps, observations, and provenance that
the complete procedures require.

## Section coverage

| Rules | Current slice | Base model required now | Behavior that can wait |
|---|---|---|---|
| 600 | The runtime has separate casting and hard-coded resolution functions. | Define one rules-execution state and typed program contracts for the chapter's spell, ability, and effect procedures. | Broad card coverage. |
| 601 | `CastSpell` accepts a hand index, checks fixed timing and mana, asks for at most one target, then creates a `StackObject`. It does not move the spell to the stack before choices or preserve a transaction across the target decision. | Model each ordered casting stage, speculative characteristic views, modes, casting methods, alternative and additional costs, variables, targets, divisions, legality lock, mana window, cost lock, ordered payment, rollback, third-party choices, and cast completion. | Splice, face-down methods, and each named alternative-cost mechanic. |
| 602 | `ActivateManaAbility` selects a source and ability ordinal, but nonmana activated abilities have no general command or stack path. | Reuse the casting procedure for activated abilities. Give each acquired ability an instance identity, source, controller rule, activation instructions, usage key, reveal rule, locked cost, and stack object when applicable. | Each keyword activation and unusual activation restriction. |
| 603 | Resolution scans the battlefield for one creature-entry life trigger and pushes a card-specific `StackKind`. | Compile event and state subscriptions. Capture source, controller, event occurrence, LKI, and linked values when an ability triggers. Queue triggers until the priority boundary, then perform the two APNAP placement passes, modal and target choices, and intervening-if checks. | Every trigger pattern and trigger-multiplication mechanic. |
| 604 | The runtime has no static abilities. The design names continuous-effect contributions. | Register active-zone static contributors, characteristic-defining abilities, attachment-dependent contributions, stack and cast permissions, and source lifetimes. Static effects query live state and never use LKI. | Full static ability catalog. |
| 605 | Tapping a land adds one aggregate mana unit and resolves through a command handler. | Classify activated and triggered mana abilities from typed definitions. Run their activation or trigger procedure inside the current transaction without a stack object or priority, with a reentry guard and immediate triggered-mana chaining. | “Could produce” queries and unusual mana abilities. |
| 606 | No planeswalker or loyalty state exists in runtime. | Mark loyalty ability definitions, represent signed counter costs, combine loyalty cost changes, check available counters, and track one loyalty activation per permanent per turn across control changes. | Effects that change loyalty timing or activation count. |
| 607 | `CaptureKind::LinkedAbility` has no link schema or runtime values. | Compile link groups and slots. Store link values under an object, component, creator relation, or granted-ability instance. Preserve only the links that each rule carries across zones or between creator and created objects. | Each named linked mechanic after the common slot model works. |
| 608 | `resolve_spell` switches on three spell effects and one trigger. It does not recheck targets, suspend for resolution choices, use LKI, or distinguish simultaneous actions. | Add a resolution frame with target-legality masks, instruction progress, captured values, APNAP choice groups, simultaneous action groups, nested casts, LKI query time, and role-specific final disposition. | Aura, mutate, bestow, and each unusual permanent-spell outcome. |
| 609 | Effects exist as direct event construction or scalar mutation. | Let verified programs query, choose, and propose typed events. Compile default zone scope, partial-impossibility behavior, scoped “as though” query overrides, explicit tie handling, and damage-source references. | Rare “as though” combinations and card-specific tie rules. |
| 610 | `StatsModified` approximates one until-end-of-turn effect with object fields. | Represent one-shot operations as event proposals. Add typed delayed returns for “until” zone moves and phasing, plus dormant next-spell modifiers that attach when casting starts. | Each one-shot operation beyond the first slices. |
| 611 | No live continuous-effect instance or static contribution reaches runtime. | Store source, controller, duration, timestamp, captured values, affected-set policy, and layer parts. Distinguish locked sets from dynamic selectors and evaluate each multi-part effect against the set its rule fixes. | Full duration and selector vocabulary. |
| 612 | Oracle text stays a string and executable behavior lives in unrelated enums or IR. | Compile semantic text tokens and typed rewrite operations for color words, subtype words, names, rules text, text-box exchange, full text, and splice. Apply rewrites to executable definitions without runtime text parsing. | The few card-specific full-text operations after the typed rewrite model exists. |
| 613 | The reducer accumulates `power_modifier` and `toughness_modifier` on objects and resets them on turn change. | Implement the exact layer and sublayer order, timestamps, characteristic-defining priority, dynamic dependency ordering, multi-layer affected-set retention, player effects, and game-rule effects. Derived characteristics remain a query result. | Optimized dependency indexes and caches after a complete reference evaluator passes. |
| 614 | Commands emit committed event kinds without an event-proposal rewrite stage. | Add replacement instances, self-replacement priority, skip and enter replacements, event-lineage consumption, can't-event gates, entry previews, nested proposals, and complete application traces. | Regeneration, redirection, and each replacement pattern after the pipeline works. |
| 615 | `vizier-rules` contains a verified damage-prevention example, but the Magic runtime never executes it. | Add prevention instances with amount, next-instance, per-event, dynamic-source, locked-recipient, duration, rider, and consumption state. Apply prevention to unpreventable damage without reducing shields while still running riders. | Full prevention template coverage. |
| 616 | No player can choose among competing replacements or prevention effects. | Recompute candidates after each rewrite and apply the required class order: self-replacement, entry control, entry copy, back-face entry, then general. Let the affected player or object's controller or owner choose, with APNAP for simultaneous choosers and parent-before-child event ordering. | Candidate indexing and acceleration after reference conformance. |

## Ability definitions and runtime identity

The cardpack should own reusable ability definitions. Runtime state should
identify a specific printed, copied, or granted instance when usage and linking
rules distinguish identical text.

```rust
struct AbilityInstanceId { slot: u32, generation: u32 }
struct LinkGroupDefId(u32);
struct LinkSlotId(u16);

enum AbilityKind { Spell, Activated, Triggered, Static }

struct AbilityDefinition {
    id: AbilityDefId,
    kind: AbilityKind,
    active_zones: ZonePredicateId,
    activation: Option<ActivationDefinition>,
    trigger: Option<TriggerDefinition>,
    static_parts: Vec<StaticContributionDef>,
    resolution: Option<ProgramId>,
    links: Vec<LinkMembership>,
    traits: AbilityTraits,
}

struct AbilityInstance {
    id: AbilityInstanceId,
    definition: AbilityDefId,
    source: ObjectReference,
    origin: AbilityOrigin,
}

enum AbilityOrigin {
    Printed,
    Copied { effect: EffectId, ordinal: u16 },
    Granted { effect: EffectId, ordinal: u16 },
    Intrinsic(RulesTag),
}
```

`ActivationDefinition` separates the activation cost, effect program, timing
predicate, activator predicate, and usage restriction. `AbilityTraits` records
mana, loyalty, characteristic-defining, uncounterable, and source-binding
semantics. Text after an activated or triggered effect that changes activation,
targeting, or countering compiles into these fields instead of the resolution
program.

The current content compiler verifies small IR programs, then `CardPack`
discards them and reconstructs behavior from `AbilityAst`. The production
cardpack must retain `AbilityDefinition`, verified `ProgramId`, captures,
capabilities, and link metadata. The Magic engine must interpret or invoke that
same representation.

## Casting and activation continuations

Casting and activation share an ordered announcement and payment machine. The
engine keeps this machine inside the private command transaction because
choices, mana activations, and rule programs can suspend it.

```rust
enum ActionFrame {
    Cast(CastFrame),
    Activate(ActivationFrame),
}

enum ProposalStage {
    PutOnStack,
    ChooseModesAndMethods,
    ChooseTargets,
    ChooseDivisions,
    CheckProposal,
    CalculateAndLockCost,
    ManaAbilityWindow,
    PayCost,
    Complete,
}

struct ActionProposal {
    stack_object: ObjectId,
    source: ObjectReference,
    controller: PlayerId,
    chooser: DecisionAuthority,
    stage: ProposalStage,
    choices: StackChoices,
    prospective: ProspectiveCharacteristics,
    legality: Option<ProposalLegalityLock>,
    cost: Option<LockedCost>,
    payment: PaymentRecord,
}
```

`ProspectiveCharacteristics` derives the characteristics created by casting
method, face, mode, variable, and cost choices. Permission queries use it for
rules 601.3 through 601.5. The engine may begin when a legal completion exists;
it checks the concrete proposal after modes, targets, and divisions. A
`ProposalLegalityLock` records that check. Later cost payment changes do not
invalidate it under rule 601.6.

`StackChoices` stores casting method, face, modes in order, alternative and
additional cost selections, X and other variables, hybrid and Phyrexian
branches, target occurrences, and divisions. A target requirement keeps the
count fixed after the proposal. Third-party choices store the choosing player
and authority separately from the spell's controller.

Cost calculation follows typed stages and freezes one `LockedCost`. Payment
uses two classes: components without randomness or library-to-public moves,
then the remaining components. A player chooses order within each class. The
engine validates a complete plan before payment, emits each payment event, and
records its source. Mana abilities run through nested `ManaAbilityFrame`
values before the first payment.

An activation creates a noncard ability object on the stack before announcement
choices, unless its definition classifies it as a mana ability. Hidden-zone
activation stages a reveal under the action's visibility policy. Usage
restrictions key on `AbilityInstanceId` and source `ObjectId`, so one acquired
instance does not consume another and a control change does not reset use.

Rollback restores the pre-proposal state, RNG, knowledge, and event cursors.
If a player has seen hidden or random information, the transaction records an
information barrier and follows rule 733 rather than treating rollback as
unobservable.

## Trigger observation and placement

The trigger system must observe semantic events instead of comparing end
states. Each committed atomic event group supplies pre-state and post-state
observations where the trigger rules require them.

```rust
enum ObservationTime { PreEvent, PostEvent }

struct TriggerDefinition {
    pattern: EventPatternId,
    observation: ObservationPolicy,
    condition: PredicateId,
    intervening_if: Option<PredicateId>,
    multiplicity: TriggerMultiplicity,
    placement: TriggerPlacementClass,
    resolution: ProgramId,
}

struct PendingTrigger {
    id: TriggerId,
    ability: AbilityInstanceId,
    source: ObjectReference,
    controller: PlayerId,
    caused_by: EventSeq,
    occurrence: EventOccurrenceRef,
    captured: TypedValueSet,
    placement: TriggerPlacementClass,
}
```

Normal triggers inspect the post-event state. Leaves-the-battlefield,
sacrifice, graveyard-leave, public-to-hand-or-library, phase-out, detach,
control-loss, countered-spell, player-loss, and planeswalk-away triggers inspect
the pre-event view named by rule 603.10. A zone transition records both object
IDs, the first destination, and LKI. That record lets a trigger find only the
successor object from the transition it observed.

Enter triggers inspect newcomer and existing abilities under the permanent's
first derived battlefield characteristics. Leave triggers inspect the whole
simultaneous pre-state, so a permanent can see peers leave with it. The trigger
collector records occurrences before token cessation and player departure
remove live state.

The pending queue holds triggers until the next priority boundary. The engine
first lets each player place triggers whose condition does not involve another
ability triggering, in APNAP order, then places the remaining triggers through
a second APNAP pass. Each player orders their group through a decision. Modal,
target, and division choices happen during placement. The engine drops an
ability that has no legal required choices.

The trigger model also needs:

- an intervening-if predicate checked at occurrence and resolution;
- period-scoped condition memory for triggers that ask whether all named events
  occurred during a period;
- per-turn occurrence state for “do this only once each turn”;
- delayed-trigger effect instances with source, controller, duration, use
  count, simultaneous-occurrence choice, expected object existence, and
  captured values;
- a state-trigger latch that rearms only after its stack object leaves; and
- a resolution-local observation log for reflexive triggers.

Visibility checks run at occurrence time. If the source object never becomes
visible to all players during the relevant occurrence, rule 603.2f produces no
trigger. Trigger multipliers create separate `PendingTrigger` identities and
cannot multiply themselves through recursive candidate evaluation.

## Static, mana, loyalty, and linked abilities

Static abilities register query or layer contributors while their source has
the ability in an active zone. The evaluator derives these contributors from
live sources; it allocates an `EffectId` only when the rules require captured
state, duration, or consumption. Characteristic-defining abilities contribute
in every zone, outside the game, and during setup. Attachment-based static
abilities read the attachment relation and never target the attached object.
Static abilities cannot fall back to LKI.

Mana classification belongs to the ability definition. The compiler checks
targets, possible mana production, loyalty status, and library movement while
allowing only self-replacement effects to influence the classification. An
activated mana ability uses the normal activation stages, resolves without a
stack object, and yields no priority window. A triggered mana ability resolves
after the mana event that triggered it. The execution state prevents one mana
ability instance from reentering before its current activation ends.

Loyalty abilities carry a typed signed counter cost. Cost evaluation combines
all loyalty counter additions or removals into one component and checks the
final negative amount against the permanent's counters. The game stores a
turn-scoped `LoyaltyActivationUsed(ObjectId)` fact; a control change preserves
it.

Linked abilities require compile-time and runtime identity:

```rust
struct LinkGroupDefinition {
    id: LinkGroupDefId,
    members: Vec<AbilityDefId>,
    slots: Vec<LinkSlotDefinition>,
    scope: LinkScopeRule,
}

struct LinkInstance {
    group: LinkGroupDefId,
    scope: LinkScope,
    values: DenseMap<LinkSlotId, LinkValue>,
}

enum LinkScope {
    Object(ObjectId),
    Component(CardComponentId),
    GrantedPair { effect: EffectId, ordinal: u16 },
    CreatorRelation { creator: ObjectReference, created: ObjectId },
    NamedPregameGroup { name: CardNameId, game: GameInstanceId },
}

enum LinkValue {
    Objects(Vec<ObjectReference>),
    Choice(TypedValue),
    PaidCost(PaymentRecord),
    Noted(TypedValueSet),
    Undefined,
}
```

Each link writer records only direct results of its linked operation. An exile
slot therefore names the new exile object, not any matching card in exile.
Copying or granting a linked pair creates a fresh `GrantedPair` scope. Copying
one member yields `Undefined`. Component scope supports pregame choices that
survive zone changes; creator relation supports token, emblem, and permanent
links across two objects. A link read preserves all captured objects. The
consuming operation decides whether the rule maps across them, chooses one, or
sums their requested values.

## Resolution state

Resolution needs a serializable frame because choices, nested casts, rule
programs, and work slicing can pause it.

```rust
struct ResolutionFrame {
    stack_object: ObjectId,
    program: ProgramId,
    instruction: InstructionId,
    registers: TypedRegisterFile,
    target_legality: DenseMap<TargetOccurrenceId, TargetStatus>,
    source: ObjectReference,
    controller: PlayerId,
    action_group: Option<AtomicActionBuilder>,
    local_observations: Vec<ResolutionObservation>,
}
```

The resolver checks an intervening-if clause first, then rechecks each target
occurrence under current characteristics and expected object existence. If all
targets for all occurrences are illegal, it removes the stack object without
executing the program. Otherwise, the IR marks which instruction inputs depend
on each target. It skips only the parts that need an illegal target or missing
information; rule-changing continuous effects cannot include illegal targets.

Programs preserve written instruction order. They create APNAP choice groups
for each multi-player action and `AtomicGroup` events for simultaneous changes.
If an action cannot happen simultaneously, a typed ordering decision records
the primary APNAP order and controller-chosen secondary order.

A resolution-time cast pushes a nested casting frame, puts the new spell above
the resolving object, suppresses priority after casting, and resumes the parent
frame. A resolving object that leaves the stack continues through its stored
frame. Information queries use current state, the expected public-zone object,
or explicit LKI according to rule 608.2h; history queries use retained event
facts.

The final disposition depends on the stack role. An instant or sorcery goes to
its owner's graveyard, an ability ceases to exist, and a permanent spell enters
under its controller. Aura, mutate, copy-permanent-spell, delayed-entry-trigger,
and entry-prohibition paths use typed resolution variants. A spell-resolution
event occurs after those steps.

## Effect state and continuous evaluation

Programs create one-shot proposals or persistent effect records. Oracle text
and presentation text never serve as effect identity.

```rust
struct EffectHeader {
    id: EffectId,
    source: ObjectReference,
    controller: Option<PlayerId>,
    created_at: Timestamp,
    duration: Duration,
    captured: TypedValueSet,
}

enum EffectState {
    Continuous(ContinuousEffect),
    Replacement(ReplacementEffect),
    Prevention(PreventionEffect),
    DelayedTrigger(DelayedTriggerEffect),
    ScheduledOneShot(ScheduledOneShot),
}

struct ContinuousEffect {
    header: EffectHeader,
    affected: AffectedSetPolicy,
    parts: Vec<LayerPart>,
}

enum AffectedSetPolicy {
    Dynamic(SelectorId),
    Locked(Vec<ObjectReference>),
    PerPart(Vec<PartAffectedSet>),
}
```

Resolution-generated characteristic and control effects lock their affected
set when they begin. Rule-changing parts use a dynamic scope. Static abilities
recompute their selector against current state. A multi-part effect records the
set for each part and carries a set into later layers once that part starts to
apply. A “for as long as” duration records whether it began; an already-ended
condition creates no effect. No stated duration maps to game end.

An effect that says an entering permanent “is,” “has,” or “doesn't have” a
characteristic applies in the same atomic transition as entry. “Becomes” and
“gains” start after entry. A static cast permission that grants a
battlefield-only ability must materialize the retained granted effect described
by rule 611.3d instead of ending when the permission source becomes inactive.

One-shot operations emit proposals and leave no `EffectState`. An “until” zone
move or phase-out creates a `ScheduledOneShot` with its trigger event, armed
time, tracked object, destination, and simultaneity group. It does not perform
the first move if the return event occurred after announcement or trigger but
before resolution. A next-spell modifier remains dormant until a matching
spell enters the stack, then locks onto that spell.

“As though” effects contribute scoped permission or payment-query overrides.
They do not change characteristics or mana provenance. An effect with a
possible tie must carry a rule or decision for that tie; the engine cannot pick
one from storage order.

## Semantic text and layers

Text changes must alter executable semantics without parsing Oracle text during
a match. The compiler should preserve a semantic text model beside ability and
characteristic definitions:

```rust
enum TextAtom {
    Color(Color),
    BasicLandType(SubtypeId),
    CreatureType(SubtypeId),
    CardName(CardNameId),
    Symbol(RulesSymbol),
    Binding(ObjectTerm),
    Literal(StringId),
}

enum TextPatch {
    ReplaceAtom { from: TextAtomClass, to: TextAtom },
    SetName(NameSetExpr),
    ExchangeRulesText(ObjectId, ObjectId),
    ReplaceFullText(ObjectReference),
    AppendSplice(AbilityDefId),
}
```

The compiler links each semantic atom to the typed IR operands and predicates
that it controls. A rewrite creates a derived ability view with the changed
operand; it never edits a display string and reparses it. Ability provenance
keeps granted abilities outside an object's own text-change scope. Token
definitions use the same semantic text model. `NameSetExpr` can reference the
pinned Oracle catalog for “all names” without copying the catalog into state.

The layer evaluator uses these exact keys:

```rust
enum Layer {
    Copiable(CopiableSublayer),
    Control,
    Text,
    Type,
    Color,
    Ability,
    PowerToughness(PowerToughnessSublayer),
    Player,
    GameRules,
}

enum CopiableSublayer { CopyAndMerge, FaceDown }
enum PowerToughnessSublayer { CharacteristicDefining, Set, Modify, Switch }

struct LayerPart {
    layer: Layer,
    operation: LayerOperation,
    reads: FactSet,
    writes: FactSet,
}
```

Layers 2 through 6 apply characteristic-defining contributions first. Each
layer or sublayer then orders contributions through the dependency procedure
and timestamp. After applying one contribution, the evaluator recomputes
dependencies among the remainder. A dependency cycle falls back to timestamp
order for that cycle.

`Timestamp` needs a total rules order and a simultaneous group. The engine
records APNAP ordering decisions when objects receive timestamps together.
Objects receive new timestamps on zone entry; attachments, face changes,
transforms, stickers, and named command-zone cards use the rule-specific reset
events. A counter bag needs one timestamp per counter kind because adding a
same-kind counter gives that timestamp to the existing counters. Static effects
use the later of source and granting-effect timestamps while retaining their
relative order.

The first implementation should scan all applicable contributions and run a
reference dependency evaluator. Later indexes may return a candidate superset.
Checked mode must compare indexed and cached results with the reference scan.

## Replacement and prevention pipeline

The proposal pipeline owns event rewriting. A handler or IR program cannot
commit an event before this process finishes.

```rust
struct ReplacementPipelineState {
    proposal: EventProposal,
    lineage: ProposalLineageId,
    consumed: OrderedSmallSet<ReplacementUse>,
    class: ReplacementClass,
    nested: Vec<EventProposalFrame>,
    trace: Vec<ReplacementApplication>,
}

struct ReplacementUse {
    effect: EffectInstanceRef,
    lineage: ProposalLineageId,
}

enum ReplacementClass {
    SelfReplacement,
    EnterControl,
    EnterCopy,
    EnterBackFace,
    General,
}
```

A rewrite keeps the proposal lineage, so one effect cannot apply again to the
same event or a modified form of that event. A replacement that creates child
events gives each child a typed parent relation. The engine resolves the parent
choice before it exposes candidates for a contained event. It recomputes
candidates and the affected chooser after each rewrite.

Child proposals retain whether an effect caused them. Token-creation and
counter-placement replacements can therefore apply to a child created by
another replacement even when the original proposal did not create tokens or
place counters.

The pipeline first offers self-replacements. It then evaluates can't-event
restrictions; a prohibited event stops unless a self-replacement changed it.
Other replacement and prevention effects cannot rescue a prohibited event.
For the remaining event, the engine offers entry-control, entry-copy,
entry-back-face, and general candidates in order. The affected player, current
controller, or owner chooses among candidates in the current class. Multiple
choosers answer in APNAP order.

An entry proposal carries a prospective permanent view. Candidate evaluation
applies prior entry replacements, the object's own would-be static effects, and
existing continuous effects. Entry choices occur before the zone transition.
A simultaneous entry payment plan checks combined affordability, excludes all
objects entering in that group from zone-change payments, and prevents one
object from paying two entry replacement costs.

```rust
struct PreventionEffect {
    header: EffectHeader,
    pattern: DamagePatternId,
    budget: PreventionBudget,
    recipients: PreventionRecipients,
    source_choice: Option<ObjectReference>,
    rider: Option<ProgramId>,
}

enum PreventionBudget {
    Amount(GameNat),
    NextInstance,
    PerApplicableEvent(GameNat),
    Unbounded,
}
```

Resolution-created “next N” shields retain an amount; next-instance shields
consume one matching occurrence. Static prevention applies its amount to each
applicable event. Effects that lock recipients store the object set when they
resolve. Dynamic source filters recheck source characteristics at damage time
and leave the shield unused when the source no longer matches.

Unpreventable damage still visits each applicable prevention effect once. The
effect prevents zero, does not consume its shield, and runs any additional
effect. Prevention results record the amount prevented, shield delta, source
assignments chosen for simultaneous damage, and rider proposals. Those records
support triggers that observe prevented damage.

## Events, queries, and decisions

The engine needs these reusable interfaces:

| Family | Events and observations | Queries and decisions |
|---|---|---|
| Stack action | spell cast, ability activated, choices locked, cost paid, stack object created | cast or activate permission, modes, methods, X, targets, divisions, cost order, payment, third-party chooser |
| Trigger | trigger occurred, pending trigger queued, stack ability created, trigger removed | event or state condition, multiplier, APNAP order, modes, targets, intervening if |
| Resolution | resolution started, atomic action committed, nested cast, resolution completed, stack object disposed | target legality, effect-time choice, APNAP action order, LKI or history query |
| Effects | effect created, consumed, expired, scheduled action fired | selector, duration, layer contribution, as-though permission, tie resolution |
| Replacement | proposal rewritten, prevented, prohibited, committed; application trace | applicable candidates, affected chooser, replacement order, entry choice, prevention allocation |
| Links | link value written, cleared, or carried | linked objects, choice, noted value, paid cost, creator relation |

`RulesExecution` owns a stack of casting, activation, resolution, replacement,
trigger-placement, and boundary frames. Each decision records frame identity,
instruction or stage, expected private transaction epoch, deciding subject and
authority, typed options, visibility, and a continuation. Resume regenerates
legal options against the private working state.

Committed event envelopes record source, cause, controller, affected
identities, semantic before and after facts, proposal lineage, replacement and
prevention trace, LKI observations, and visibility. The reducer applies those
facts without rerunning programs, layers, trigger matching, or candidate
selection.

## Snapshot, replay, and projection

The private snapshot schema needs stable messages for:

- ability definitions by cardpack ID, live ability instances, link groups, and
  link values;
- spell and stack-ability roles with complete `StackChoices`, `LockedCost`, and
  `PaymentRecord`;
- execution frame stacks for casting, activation, trigger placement,
  resolution, nested casts, replacement, and prevention decisions;
- effect, delayed-trigger, scheduled-action, timestamp, and usage state;
- pending triggers, state-trigger latches, event observations, and retained
  LKI; and
- proposal lineage, consumed replacement uses, application traces, and entry
  preview state.

Production replay applies committed events and rebuilds the same state without
executing rule programs. Audit replay re-executes commands under the pinned
cardpack, IR version, query registry, Magic rules release, and native operation
set. It compares cast choices, trigger occurrences, replacement traces, event
bytes, and hashes at each command boundary.

Player projections must show public stack characteristics, controller, modes,
targets, divisions, chosen X, and announced costs. They must hide private
payment choices, unrevealed cards, secret linked values, and private candidate
contributors. A projected decision exposes only legal visible options and
viewer handles. Replacement choices and in-flight casts may require a scoped
projection of staged public facts while the committed revision remains fixed.

The current Magic Protobuf schema cannot encode these records. It carries a
`StackKind` enum, an optional beneficiary, a target list, aggregate mana, and
one pending target decision. The complete model needs a new state and event
codec version. Old replays should keep their pinned decoder unless an upcaster
can supply each missing choice and observation from recorded evidence.

## Invariants

1. The engine uses one action-announcement procedure for spells and activated
   abilities and preserves the rule-defined stage order.
2. One stack object owns each spell or nonmana stack ability and all choices
   fixed before resolution.
3. A trigger occurrence captures source, controller, event observation, and
   required LKI at trigger time; later state cannot rewrite those facts.
4. Static effects read live state and never use LKI.
5. The engine derives current characteristics through the complete layer,
   dependency, and timestamp procedure; no mutable field duplicates the answer.
6. An effect instance, ability instance, link group, and proposal lineage use
   distinct identity domains.
7. The reducer never decides legality, target validity, effect applicability,
   layer order, or replacement order.
8. A replacement or prevention instance applies at most once to one proposal
   lineage unless its rule creates distinct child events.
9. A continuation contains each typed live value needed to resume and no raw
   reference into an arena or derived cache.
10. Projection never serializes authoritative state or a private contributor
    trace.

## Delivery split

### Base model now

- Preserve verified ability definitions and programs in the production
  cardpack, with active zones, traits, subscriptions, and link metadata.
- Add action, resolution, trigger-placement, replacement, and prevention
  continuations to authoritative state.
- Replace `StackKind` with spell and ability object roles that retain complete
  stack choices, costs, payments, source, and controller.
- Add trigger observations, effect instances, link state, exact layer keys,
  timestamps, proposal lineage, and prevention budgets.
- Version authoritative and projected Protobuf schemas for these records.

### Deferred vertical slices

- Expand the compiler and IR operation set by mechanic family after each typed
  host operation exists.
- Implement uncommon casting methods, linked patterns, text exchanges,
  continuous selectors, and replacement templates in later slices.
- Add layer, trigger, and replacement indexes after complete scans and checked
  reference evaluators pass.
- Retain unsupported capability failures for cards whose behavior has no
  executable implementation.

## Cross-chapter dependencies

- Chapter 1 supplies object and ability roles, targets, costs, mana provenance,
  damage proposals, counters, decisions, and priority boundaries.
- Chapter 2 supplies semantic text, complete characteristics, names, mana-cost
  expressions, and printed ability ownership.
- Chapter 3 supplies type-specific static effects, activation rules, intrinsic
  abilities, loyalty, Auras, Equipment, Fortifications, and permanent-spell
  outcomes.
- Chapter 4 supplies stack and zone identity, transition observations, LKI,
  visibility, entry previews, and zone-change retention.
- Chapter 5 supplies phase and step events, APNAP priority boundaries, duration
  expiry, turn usage, and cleanup.
- Chapter 7 supplies copy, face-down, mutate, state-based, illegal-action,
  shortcut, and loop procedures used by this chapter.
- Chapter 8 supplies shared-team priority, player departure, range of influence,
  and multiplayer APNAP choices.
- Chapter 9 supplies command-zone static abilities and variant casting,
  activation, and replacement rules.
- The glossary pass must reconcile cast versus play, source, effect, event,
  ability instance, affected player, controller, owner, and LKI terminology.

## High-risk corrections

1. Stop discarding verified IR at the cardpack boundary. The runtime cannot
   grow beyond its five hard-coded ability families while it ignores programs.
2. Move the spell or ability object to the stack before announcement choices
   and retain the private transaction across decisions. The current pending
   target state cannot represent legal casting order or rollback.
3. Build trigger collection from pre-state and post-state event observations
   before adding death, leave, or simultaneous-entry triggers.
4. Implement a complete reference layer evaluator before storing more direct
   characteristic modifiers.
5. Put every semantic event through replacement and prevention processing
   before the reducer. Direct event construction prevents rules 614 through
   616 from working.
