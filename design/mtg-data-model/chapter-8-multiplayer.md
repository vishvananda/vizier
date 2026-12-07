# Chapter 8 Audit: Multiplayer Rules

Status: historical

## Finding

The current engine requires two players, ends the game when one player reaches
zero life, and stores one active player, priority holder, turn, stack, and
battlefield. The design sketches player and team rings, but it lacks the
variant policy, frozen range snapshots, shared-resource routing, ordered player
departure, and concurrent game flows that chapter 8 requires.

The base model should support one or more rule flows inside a game instance.
An ordinary game uses one flow. Grand Melee assigns one flow to each turn
marker, with its own turn, stack, priority, and combat state.

## Section coverage

| Rules | Current slice | Base model required now | Behavior that can wait |
|---|---|---|---|
| 800 | Constructors and Protobuf require two players. `winners` ends the match, `next_player` uses vector order, and no command removes one player while play continues. | Store seats, live-player and team rings, participation, outcomes, player LKI, mulligan policy, and an ordered departure transaction. Keep ante-owned objects, transfer planar control before departure, and preserve turn boundaries that would have begun for expired durations. | Full leave-game cleanup, multiplayer mulligans, concessions, localized draws, and all departure choice fallbacks. |
| 801 | No range-of-influence state or query exists. Target, trigger, effect, information, replacement, prevention, win, draw, and loop code sees the full two-player state. | Freeze a per-flow range snapshot as each turn begins. Route affected-player, object, target, activation, choice, trigger, effect, information, world-rule, outcome, and loop queries through that snapshot. Support controller, battle-protector, restart, and Planechase exceptions. | Limited-range execution and optimized candidate indexes. |
| 802 | The implementation has no combat. Chapter 5's proposed combat record supports several defenders. | Add an `AttackPolicy::MultiplePlayers`, per-attacker defender facts, one full attack declaration, defender-local block validation, and APNAP blocker and damage order. | Multiplayer attack, block, band, and damage solvers. |
| 803 | The state has no seat-aware attack policy. | Add attack-left and attack-right policies that inspect the adjacent seat and reject attacks across an empty seat. Include planeswalker controller and battle protector in defender resolution. | Attack-left and attack-right validation. |
| 804 | No rule grants abilities from a format option. | Let a frozen option register the intrinsic deploy ability for each creature. Resolve teammate identity from topology and control through the common control-effect system. | Deploy activation and control-change behavior. |
| 805 | Priority, turns, APNAP order, and combat belong to one player. Teams have no primary member or choice authority. | Add team turn owners, team priority, primary-player tie breaking, team-local choice order, shared trigger placement, active-team combat, and team-scoped add or skip operations. Keep player resources separate unless another policy routes them to a team. | Shared-team mulligans, opening actions, turns, priority, triggers, and combat. |
| 806 | No multiplayer variant preset exists. | Add a validated Free-for-All policy that resolves its attack, range, deploy, seating, and outcome options before setup. | Random seating and Free-for-All play. |
| 807 | The root owns one turn, stack, priority window, and combat record. | Add numbered turn markers and multiple `GameFlowState` records. Each flow owns its schedule, stack region, priority, combat, frozen range, pending extra turns, and marker-removal count. Commands and triggers name a flow; targets cannot cross stacks. | Marker spacing, concurrent turns, delayed extra turns, marker removal, and cross-flow scheduling. |
| 808 | No teams or teammate visibility exist in runtime or protocol. | Store team membership and contiguous seat blocks. Keep hands, mana, cards, and permanents player-owned while knowledge policy grants teammates hand inspection. | Team seating, starting-player selection, strategy visibility, and team combat. |
| 809 | No team roles, range profiles, deploy option, or emperor-linked outcome exists. | Add typed team roles for emperor and general, role-based range, adjacency attack policy, and an outcome dependency from team to emperor. | Three-player and expanded-team Emperor setup and play. |
| 810 | Life, mana, counters, turns, priority, and outcomes belong to players. | Add team-owned life and poison, team loss thresholds, shared turn and priority ownership, player-attributed life and damage events, simultaneous payment bounds, and team win or loss restrictions. Keep other counters and resources on players. | Two-Headed Giant setup, combat, life exchanges, poison processing, and larger-team scaling. |
| 811 | No alternating seating policy or neighbor-based teammate visibility exists. | Add an equal-team interleaving constraint, adjacent-opponent attack policy, and seat-dependent teammate knowledge grants. | Alternating Teams setup and play. |

## Frozen multiplayer policy

The format overlay must resolve defaults before match creation. Match code
should not infer options from a variant name.

```rust
struct MultiplayerPolicy {
    variant: MultiplayerVariant,
    options: MultiplayerOptions,
    topology: TopologyConstraint,
    turn_mode: TurnMode,
    attack_policy: AttackPolicy,
    resource_policy: ResourcePolicy,
    outcome_policy: OutcomePolicy,
}

enum MultiplayerVariant {
    FreeForAll,
    GrandMelee,
    TeamVsTeam,
    Emperor,
    TwoHeadedGiant,
    AlternatingTeams,
    RulesDefined(RulesTag),
}

struct MultiplayerOptions {
    range: RangePolicy,
    deploy_creatures: bool,
    shared_team_turns: bool,
}

enum AttackPolicy {
    SingleOpponent,
    MultiplePlayers,
    AdjacentLeft,
    AdjacentRight,
    AdjacentOpponent,
    EmperorAdjacentOpponent,
    SharedTeam,
    RulesDefined(RulesTag),
}

enum TurnMode {
    PlayerTurns,
    SharedTeamTurns,
    ConcurrentMarkers { spacing: GameNat },
}
```

The ruleset hashes this policy and rejects conflicting combinations. Examples
include shared team turns with nonadjacent teammates and Grand Melee without
limited range. A custom format may use the same option types without adding a
new simulator.

## Seats, players, and teams

Seat identity survives departure. Live rings skip departed players for APNAP
and turn order while the seat ring preserves left, right, and distance facts.

```rust
struct MultiplayerTopology {
    seats: OrderedRing<SeatId>,
    players: Arena<PlayerId, PlayerState>,
    live_players: OrderedRing<PlayerId>,
    teams: Arena<TeamId, TeamState>,
    live_teams: OrderedRing<TeamId>,
}

struct SeatState {
    id: SeatId,
    occupant: PlayerId,
    initial_ordinal: u16,
}

struct TeamState {
    id: TeamId,
    members: OrderedSmallSet<PlayerId>,
    primary: Option<PlayerId>,
    roles: DenseMap<PlayerId, TeamRole>,
    participation: TeamParticipation,
    resources: TeamResources,
}

enum TeamRole { Emperor, General, RulesDefined(RulesTag) }

enum PlayerParticipation {
    Playing,
    Left { outcome: WinLossDraw, reason: PlayerExitReason, at: EventSeq },
}
```

Queries derive opponent, teammate, adjacent player, nearest live player, and
team order from this state. A teammate hand grant changes knowledge, not
command authority or card ownership. `SeatId`, `PlayerId`, `TeamId`, and actor
identity remain separate.

## Range of influence

Range depends on seating at the start of a turn. The engine must not recompute
it after a departure during that turn.

```rust
struct RangeSnapshot {
    id: RangeSnapshotId,
    flow: FlowId,
    turn: TurnId,
    captured_at: EventSeq,
    players: DenseMap<PlayerId, PlayerSet>,
}

enum RangePolicy {
    Unlimited,
    SeatDistance(DenseMap<PlayerId, GameNat>),
    RoleBased(DenseMap<TeamRole, GameNat>),
}

struct InfluenceContext {
    controller: PlayerId,
    snapshot: RangeSnapshotId,
    exemption: Option<InfluenceExemption>,
}

enum InfluenceExemption { RestartGame, PlanechaseGlobal, RulesDefined(RulesTag) }
```

An object falls within range through its current controller. A battle also
falls within range through its protector. Trigger matching uses before-event
range for leaves-style events and after-event range for enters-style events.
The event schema records which snapshot and event side the evaluator used.

Range constrains rules observation, not public presentation. A player may see
a public permanent outside range while a spell they control cannot query or
affect it. The projection sends the public object and marks legal actions from
the authoritative range query.

## Player departure

Player departure needs one uninterrupted rules transaction with ordered
suboperations:

```rust
struct PlayerDepartureState {
    player: PlayerId,
    reason: PlayerExitReason,
    stage: DepartureStage,
    player_lki: PlayerLastKnownId,
    owned_objects: Vec<ObjectId>,
    controlled_objects: Vec<ObjectId>,
    controlled_stack_objects: Vec<ObjectId>,
    control_effects: Vec<EffectId>,
}

enum DepartureStage {
    TransferVariantAuthority,
    RemoveOwnedObjects,
    EndControlEffects,
    CeaseNoncardStackObjects,
    ExileRemainingControlledObjects,
    TransferPriority,
    CommitParticipation,
}
```

The engine snapshots each list before mutation and processes it in stable
object or effect order. Ante components bypass `RemoveOwnedObjects`. Ending a
control effect can expose a departed default controller and cause exile. The
transaction records each result; clients receive one projected departure
batch after commit.

`PlayerLastKnownState` stores the departed player's public resources,
designations, turn history, and private facts under their prior visibility
policy. It also records the scheduled point at which that player's next turn
would have begun. The turn driver reaches that synthetic boundary without
starting a turn, expires durations tied to it, and ends access to last-turn
action history at the rule-prescribed point.

Decision fallback uses typed origin:

```rust
enum ChoiceOrigin {
    Effect { controller: PlayerId, requires_opponent: bool },
    Rule,
    CostPayment,
}

enum DepartedChooserPolicy {
    DoNotPay,
    ControllerChoosesReplacement,
    NextPlayerInTurnOrder,
}
```

The resume path applies the policy after it sees current participation. It does
not reuse a disconnected actor as authority.

## Turns, stacks, priority, and combat

Chapter 5 should lift its single scheduled turn into a flow arena:

```rust
struct GameFlowState {
    id: FlowId,
    marker: Option<TurnMarkerId>,
    turn: TurnMachineState,
    stack: StackState,
    priority: PriorityState,
    combat: Option<CombatState>,
    range: Option<RangeSnapshotId>,
}

struct TurnMarkerState {
    id: TurnMarkerId,
    number: GameNat,
    holder: PlayerId,
    removal_count: GameNat,
    pending_extra_turns: VecDeque<TurnGrant>,
}

enum TurnOwner {
    Player(PlayerId),
    Team(TeamId),
    NoActive { scheduled_for: ParticipantRef },
}
enum PriorityHolder { Player(PlayerId), Team(TeamId) }
```

Normal and shared-team games create one flow. Grand Melee creates one per turn
marker. A stack object, command, continuation, trigger, and decision carries
`FlowId` when more than one flow exists. Target validation rejects objects on a
different stack. A trigger caused by a stack object inherits that flow; other
triggers require a typed stack-choice decision when their controller can use
several stacks.

If an active player or team leaves, the flow changes to `NoActive` and finishes
the scheduled turn. Active-participant queries return no value while priority
passes among live participants. A future turn for a departed participant skips
its turn actions but still emits the synthetic begin boundary needed by
durations and player-history expiry.

Team priority records member pass intentions and the primary player's tie-break
authority. An action by one member clears the team's pass state. Team APNAP
groups hold team order and a chosen member order. Shared-turn add and skip
operations deduplicate one instruction that names several members of the same
team.

Combat keeps one `AttackerAssignment` per creature with its declared defender
and recorded defending player. Multiple-player combat validates the combined
attack, then each defender's blocks in APNAP order. Shared-team combat validates
one combined attack and block set while preserving each creature's controller.

## Shared resources and outcomes

Resource routing belongs to the frozen policy:

```rust
struct ResourcePolicy {
    life: ResourceOwnerKind,
    poison: ResourceOwnerKind,
    other_player_counters: ResourceOwnerKind,
}

enum ResourceOwnerKind { Player, Team }

struct TeamResources {
    life: Option<GameInt>,
    counters: CounterBag,
}

struct ResourceMutation {
    subject: PlayerId,
    owner: ResourceOwnerRef,
    operation: ResourceOperation,
    before: GameInt,
    after: GameInt,
}
```

Two-Headed Giant life and poison events retain the affected player for trigger
and restriction checks, then mutate the team resource. A simultaneous payment
decision locks all member payments and rejects a total above team life. Player
queries merge player counter kinds with team counter kinds without copying
poison onto each player.

Outcome policy maps player results to team results. Emperor follows its
emperor; Two-Headed Giant propagates any member's win, loss, concession, and
win-or-loss prohibition to the team. Limited-range wins and draws remove the
affected players while the remaining game continues.

## Engine, event, and decision surface

The engine needs typed queries for topology relations, adjacency, active and
nonactive owners, range membership, attack options, resource ownership,
outcome propagation, team authority, player LKI, legal stack flow, control
assignment to a live player, and creation for a live owner. Choice queries
intersect the effect controller's range with the choosing player's range when
the rule requires both.

Committed events need these semantic families:

- topology and range: seating fixed, team formed, role assigned, range captured;
- departure: authority transferred, owned object left, control effect ended,
  object ceased, object exiled, player left, and priority transferred;
- flow: turn marker created, moved, delayed, marked for removal, or removed;
- team flow: team turn began, team priority passed, team choice order fixed;
- resources and outcomes: resource changed, player outcome recorded, team
  outcome recorded.

Decisions cover team-local order, active-player reference within a team,
replacement chooser after departure, shared life payments, defender selection,
team attacks and blocks, Grand Melee stack selection, and variant setup. Each
decision names its flow, authority, expected revision, and visibility.

## Snapshot, protocol, projection, and replay

The authoritative Protobuf must remove the two-player check and encode seats,
live rings, teams, roles, participation, player LKI, policy, range snapshots,
flow arena, turn markers, shared resources, outcome dependencies, open team
choices, and departure continuations. The canonical hash includes these facts.

Player projections expose public seating, teams, roles, current range, active
turn owners, priority owners, flow-specific stacks and combats, shared life or
poison, and departed outcomes. A viewer receives a teammate's hand only when
the frozen variant grants access. The server never grants command authority
with that view.

Commands and answers identify `FlowId` where the state has several flows.
Protocol validation binds the actor to a live player and resolves team
authority. A reconnect cannot restore authority for a player who left.

Replay records setup RNG, seat order, each range snapshot, team-local order,
marker transition, departure subevent, and choice reassignment. Production
replay applies those events. Audit replay recomputes queries against the pinned
multiplayer policy and compares the same flow and event sequence.

## Invariants

1. Each player occupies one seat and belongs to at most one team in the active
   topology.
2. Live rings contain participating players or teams in stable order; departure
   leaves seat and participation history intact.
3. Each flow owns one turn machine, stack, priority state, combat record, and
   range snapshot. Stack objects belong to one flow.
4. A range query uses the snapshot captured for its flow's current turn.
5. Player departure follows the ordered stages and publishes no partial state.
6. Teammate knowledge does not grant ownership, control, or command authority.
7. Shared-resource events retain the affected player and name the canonical
   player or team resource owner.
8. A team outcome follows the pinned outcome policy and does not erase member
   reasons or event order.
9. Attack and block declarations preserve each creature's controller and
   resolved defending player.
10. Result-affecting team, seat, flow, and departure iteration uses explicit
    order.

## Delivery split

### Base model now

- Generalize setup, snapshots, outcomes, and projections beyond two players.
- Add seats, player and team rings, participation, team roles, shared resources,
  player LKI, and typed outcome policy.
- Add resolved multiplayer options, range snapshots, attack policy, and team
  authority.
- Lift stack, turn, priority, and combat state into a flow arena that supports
  one or several flows.
- Add ordered departure state and the event families above.

### Deferred vertical slices

- Keep two-player execution as the first policy over the generalized model.
- Add Free-for-All, then team topology and Shared Team Turns.
- Add limited range and multiplayer combat after rule queries accept influence
  and defender context.
- Add Emperor, Two-Headed Giant, and Alternating Teams as policy compositions.
- Add Grand Melee after concurrent flow replay and protocol tests pass.

## Cross-chapter dependencies

- Chapter 1 owns player lifecycle, game outcomes, team identity, resources,
  APNAP choices, and actor authority.
- Chapter 3 owns battle protectors and typed intrinsic abilities such as deploy.
- Chapter 4 owns leave-game versus zone-change semantics, ante exceptions,
  exile destinations, and stack regions.
- Chapter 5 owns scheduled turns, priority boundaries, combat assignments, and
  synthetic turn-begin duration expiry.
- Chapter 6 owns control effects, triggered abilities, replacement and
  prevention, ability controller changes, and choice origin.
- Chapter 7 owns state-based actions, restarts, mandatory loops, control-player
  effects, and simultaneous life operations.
- Chapter 9 supplies Planechase authority transfer and combines casual variants
  with these multiplayer policies.

`design/game-state.md` must replace one stack and turn per game instance with a
flow arena. Chapter 5's `ScheduledTurn.active_player` must become `TurnOwner`
or provide a team-owner wrapper. Chapter 4 must define a leave-game event that
does not pretend owned objects changed zones.
