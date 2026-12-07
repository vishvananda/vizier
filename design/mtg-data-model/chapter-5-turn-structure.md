# Chapter 5 Audit: Turn Structure

Status: historical

## Finding

The vertical slice treats two passes on an empty stack as the end of a turn.
`TurnChanged` then untaps permanents, clears mana and damage, removes stat
modifiers, resets land usage, and enables one manual draw command. Magic needs a
resumable phase and step machine. The engine must place turn-based actions,
triggers, state-based actions, priority windows, mana expiration, combat, and
cleanup at distinct boundaries.

The turn sketch in [Game State](../game-state.md#9-turn-phase-step-and-priority)
names the main facts. It needs scheduled occurrence identity and an explicit
progress state so extra or skipped parts and repeated cleanup steps replay
without inference.

## Rules coverage

| Rules | Current support | Required model or behavior |
|---|---|---|
| 500.1-500.12 General | `turn`, `active_player`, `priority_player`, and a pass count exist. Empty-stack passes advance to another turn. | Schedule five phase occurrences and their step occurrences. End a priority part only after consecutive passes with an empty stack. Record beginning and ending boundaries, duration expiry, mana emptying, extra turns or parts, skipped parts, and the rule that no event occurs between parts. |
| 501.1 Beginning phase | Missing. | Schedule untap, upkeep, and draw in order. An added beginning phase may carry only the step that an effect added. |
| 502.1-502.4 Untap step | `TurnChanged` untaps each battlefield object controlled by the new active player. | Add simultaneous phase-out and phase-in processing, day/night turn checks, a query or decision for the untap set, and simultaneous untap. Deny priority and hold triggers until upkeep. |
| 503.1-503.2 Upkeep step | Missing. | Put untap and beginning-of-upkeep triggers through the pending-trigger and APNAP process before priority. Track whether the first upkeep of the turn has ended for timing queries. |
| 504.1-504.2 Draw step | `DrawCard` lets the active priority holder draw once at an unspecified turn position. | Emit the active player's turn-based draw before priority. Remove `draw_available` and derive draw timing from the scheduled step. Draw failure and replacements use the general event pipeline. |
| 505.1-505.6b Main phase | Land play checks active player, priority, and one-land usage, but ignores phase and stack state. Spell casting has no timing query. | Represent main-phase occurrence and ordinal. Derive precombat status from the first main phase of the turn. Run registered scheme, Saga, and Attraction turn actions before priority. Gate land plays and sorcery-speed actions through typed timing and permission queries. |
| 506.1-506.7g Combat phase | Missing. | Create a `CombatState` per combat occurrence. Record attacking players or team, defending players, attackable planeswalkers and battles, combat membership, removal causes, and timing-point history. Support added or skipped combats. |
| 507.1-507.2 Beginning of combat | Missing. | Choose a defending player when the multiplayer option requires one, then open priority. Store that choice in combat state. |
| 508.1-508.8 Declare attackers | Missing. | Suspend for a complete attacker declaration, attacked entity per creature, band declarations, and optional costs. Validate restrictions and the maximum satisfiable set of requirements. Lock and pay attack costs, tap attackers, commit the declaration as one turn-based action, then capture triggers. Distinguish declared attackers from creatures put onto the battlefield attacking. |
| 509.1-509.4b Declare blockers | Missing. | Suspend for a complete many-to-many block declaration and required costs. Validate restrictions and requirements before payment. Preserve whether an attacker became blocked even after its blockers leave combat. Distinguish declared blockers, effect-created blocks, and creatures put onto the battlefield blocking for trigger matching. |
| 510.1-510.4 Combat damage | Missing. | Record typed damage assignments and validate each player's complete assignment before committing simultaneous damage proposals. Add a second damage step when first strike or double strike requires one. Preserve first-step eligibility facts for the second step. |
| 511.1-511.3 End of combat | Missing. | Open priority, expire end-of-combat durations at phase end, and remove creatures, battles, and planeswalkers from combat as the step ends. |
| 512.1 Ending phase | No distinct phase. | Schedule end and cleanup steps. |
| 513.1-513.2 End step | Missing. | Capture beginning-of-end-step triggers once as the step begins. A trigger created during the step for the next end step must target a future occurrence. |
| 514.1-514.3a Cleanup step | `TurnChanged` clears damage and all stat modifiers at the turn boundary. It does not enforce maximum hand size or permit cleanup triggers. | Query maximum hand size and request a private discard choice when needed. Remove marked damage and expire this-turn or until-end-of-turn effects as one turn-based batch. If state-based actions or pending triggers create work, run priority and then schedule another cleanup step from its beginning. Store the cleanup iteration. |

## Scheduled turn model

Kinds describe rules meaning. IDs identify one scheduled occurrence. Effects
that add, skip, or target a part must cite the occurrence or insertion point.

```rust
struct TurnMachineState {
    current: ScheduledTurn,
    cursor: TurnCursor,
    future_turns: VecDeque<ScheduledTurn>,
    history: TurnHistory,
    progress: TurnProgress,
}

struct ScheduledTurn {
    id: TurnId,
    active_player: PlayerId,
    ordinal: u64,
    grant: TurnGrant,
    phases: VecDeque<ScheduledPhase>,
}

struct ScheduledPhase {
    id: PhaseId,
    kind: PhaseKind,
    ordinal_in_turn: u32,
    main_ordinal: Option<u32>,
    origin: ScheduleOrigin,
    steps: VecDeque<ScheduledStep>,
}

struct ScheduledStep {
    id: StepId,
    kind: StepKind,
    ordinal_in_phase: u32,
    origin: ScheduleOrigin,
}

enum PhaseKind {
    Beginning,
    Main,
    Combat,
    Ending,
    RulesDefined(RulesTag),
}

enum StepKind {
    Untap,
    Upkeep,
    Draw,
    BeginningOfCombat,
    DeclareAttackers,
    DeclareBlockers,
    CombatDamage(DamageStepKind),
    EndOfCombat,
    End,
    Cleanup,
    RulesDefined(RulesTag),
}

enum ScheduleOrigin {
    BaseTurn,
    Added { source: ObjectReference, event: EventSeq },
}
```

The schedule stores the steps that will occur. An effect that adds an upkeep
after a phase inserts a beginning phase containing one upkeep step. It does not
create an ordinary beginning phase and mark two inferred steps as skipped.

`TurnGrant` records the creating event and source. The insertion operation
places multiple extra turns in last-created-first order and resolves
simultaneous grants in APNAP order. Equivalent insertion operations apply to
phases and steps. A skip consumes a named scheduled occurrence without sending
begin events or running its actions.

The machine must serialize its point within a boundary:

```rust
enum TurnProgress {
    BeginTurn,
    BeginPhase { phase: PhaseId },
    BeginStep { step: StepId },
    TurnActions { part: TurnPartId, action: u16 },
    BoundaryWork { part: TurnPartId },
    Priority { part: TurnPartId },
    EndStep { step: StepId },
    EndPhase { phase: PhaseId },
    EndTurn,
}

enum TurnPartId {
    Phase(PhaseId),
    Step(StepId),
}
```

Main phases have no step, so their priority window belongs to the `PhaseId`.
Untap and cleanup can finish without a priority window. `PriorityState` records
`Unavailable { reason }` during turn actions, rule-boundary work, and suspended
decisions.

## Boundary order and durations

The turn driver performs these operations in rule order:

1. expire effects that last until the part begins;
2. mark the occurrence begun and capture beginning triggers;
3. perform the part's turn-based actions;
4. run state-based actions and the pending-trigger placement process when the
   rules call for them;
5. open priority when the part grants it;
6. expire effects that last until the part ends, then empty expiring mana; and
7. commit the transition to the next scheduled occurrence as one uninterrupted
   boundary operation.

Typed durations cite semantic boundaries:

```rust
enum Duration {
    UntilTurnPartBegins(TurnPartId),
    UntilTurnPartEnds(TurnPartId),
    UntilEndOfCombat(PhaseId),
    UntilEndOfTurn(TurnId),
    ThisTurn(TurnId),
    WhileSource(ObjectReference),
    RuleDefined(RulesTag, TypedValueSet),
}
```

Mana units carry their own `ManaExpiry`. The end-boundary event removes only
units whose expiry matches that boundary. A rule effect may extend a unit past
the default end of a step or phase.

`TurnHistory` stores facts used by timing and trigger queries, including phase
and step occurrences begun or skipped, the first upkeep completed, main-phase
count, spells cast by each player during the prior turn, and declared attack
facts. It stores typed counters and occurrence IDs rather than prose keys.

## Combat state

The base model must distinguish current combat status from historical facts
used by triggers.

```rust
struct CombatState {
    id: CombatId,
    phase: PhaseId,
    attacking_players: OrderedSmallSet<PlayerId>,
    defending_players: OrderedSmallSet<PlayerId>,
    stage: CombatStage,
    attackers: Vec<AttackerAssignment>,
    blocks: Vec<BlockEdge>,
    damage: DamageStepState,
}

struct AttackerAssignment {
    attacker: ObjectId,
    origin: AttackOrigin,
    declared_defender: DefenderRef,
    current_defender: Option<DefenderRef>,
    defending_player: PlayerId,
    attacked_at: EventSeq,
    block_status: BlockStatus,
    band: Option<BandId>,
}

enum AttackOrigin {
    Declared,
    PutAttacking,
    EffectMadeAttacking,
}

struct BlockEdge {
    blocker: ObjectId,
    attacker: ObjectId,
    origin: BlockOrigin,
    established_at: EventSeq,
}

enum BlockStatus {
    Unblocked,
    BecameBlocked { event: EventSeq },
}

struct DamageStepState {
    kind: DamageStepKind,
    first_step_non_strikers: OrderedSmallSet<ObjectId>,
    assignments: Vec<CombatDamageAssignment>,
}

struct CombatDamageAssignment {
    source: ObjectId,
    recipients: NonEmptyVec<DamageDivision>,
}
```

`declared_defender` preserves "attacked" history. `current_defender` becomes
`None` if the attacked permanent leaves while the creature remains in combat.
The recorded `defending_player` supports rule 508.5 after removal. Block status
does not revert when the last blocker leaves.

At the first combat damage step, `first_step_non_strikers` captures the
remaining attackers and blockers that had neither first strike nor double
strike as that step began. The second step combines that set with remaining
creatures that have double strike at the second step.

Rules queries return attack and block restrictions, requirements, optional
costs, required costs, defender legality, combat membership, and damage-step
eligibility. A declaration validator finds the legal declaration that obeys
the greatest possible number of requirements without violating restrictions.
The engine locks the complete costs before it offers mana-ability windows and
payment.

The engine removes a participant from combat through one typed event that
records the applicable cause: zone change, controller or protector change,
phasing, regeneration, type change, or an explicit effect. Tapping and untapping
do not remove a declared participant.

## Decisions and events

The turn driver may suspend on these decision kinds:

- `ChooseUntapSet` when an effect leaves a choice;
- `ChooseDefendingPlayer` for a multiplayer combat;
- `DeclareAttackers`, including defenders, bands, and optional attack costs;
- `DeclareBlockers`, including many-to-many edges;
- `AssignCombatDamage` for a player's complete assignment; and
- `DiscardToMaximumHandSize` with private options.

Each answer carries the scheduled part ID and expected state revision. The
resume path regenerates restrictions, requirements, costs, and legal objects.
Illegal declarations roll back before hidden information or payments escape.

The committed event vocabulary needs turn, phase, and step begin/end events;
schedule insertion and skip events; turn-based action batches; mana expiration;
attack and block declarations; combat-status changes; damage assignments and
dealt-damage batches; removal from combat; and cleanup repetition. Trigger
matching reads these semantic events. Snapshot diffs cannot establish whether
a creature attacked, became blocked, or entered attacking.

## Snapshot, replay, projection, and protocol

The authoritative Protobuf must encode the scheduled current and future turns,
remaining phases and steps, occurrence IDs, cursor, progress, history, priority
state, cleanup iteration, combat state, pending declarations, locked costs, and
continuations. The canonical hash includes this state and its allocators.

Committed events record each insertion order, skipped occurrence, boundary,
declaration, assignment, simultaneous action result, and cleanup repetition.
Replay applies those events through the same reducer and does not reconstruct a
turn schedule from the current rules release.

Player snapshots expose active player, current phase and step, public combat
assignments, priority holder, and the viewer's pending decision. They omit
private discard options, private payment information, and hidden trigger facts.
Protocol commands express intentions or decision answers; a client cannot set a
phase, advance a step, or submit a derived damage result.

The decoder validates schedule order and ownership, unique occurrence IDs,
cursor membership, progress/priority agreement, legal cleanup iteration,
combat references, attacker and blocker uniqueness, block-edge consistency,
damage totals, and continuation authority.

## Staging

### Base model now

- Add occurrence IDs, the scheduled turn representation, cursor, progress,
  typed phase and step kinds, turn history, and duration boundary references.
- Add priority-unavailable reasons, mana expiry, cleanup iteration, and the
  lifecycle event vocabulary.
- Add the complete combat relations, declaration provenance, blocked history,
  damage-step eligibility, and decision schemas.
- Replace `draw_available` and the monolithic `TurnChanged` reducer with the
  turn driver. Move draw, untap, damage removal, duration expiry, mana emptying,
  and land-use reset to their rule-defined boundaries.
- Extend authoritative and player Protobuf schemas before new card mechanics
  depend on turn position.

### Behavior that can wait

- Phasing and day/night processing during untap.
- Scheme, Saga, and Attraction precombat actions.
- Effects that add or skip turns, phases, and steps, after their schedule
  operations have conformance tests.
- Attack and block requirement solvers, bands, attack taxes, first strike,
  double strike, battles, planeswalkers, and multiplayer combat.
- Cleanup triggers and repeated cleanup execution after the base cleanup path
  works.

These mechanics must use the base occurrence, combat, event, and continuation
types when their behavior arrives.

## Cross-chapter dependencies

- Chapter 1 owns player and team rings, priority, turn ownership, counters, and
  player participation.
- Chapters 2 and 3 supply current card types, power, combat eligibility,
  planeswalkers, battles, and restrictions tied to characteristics.
- Chapter 4 owns the stack region, zone changes, hidden discard projection, and
  object identity during combat removal.
- Chapter 6 owns trigger placement, static timing permissions, continuous
  durations, mana abilities, replacement processing, and cost payment.
- Chapter 7 owns state-based actions, damage, phasing, day/night, illegal-action
  rollback, and loop handling.
- Chapters 8 and 9 define APNAP and team order, defending-player selection,
  player departure, shared turns, variant combat options, and scheme actions.
