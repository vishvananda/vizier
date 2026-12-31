use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::sync::Arc;

use vizier_core::{
    ClientCommandId, DecisionId, DenseArena, EventSeq, GenerationalArena, Hash256, MatchId,
    ObjectId, PlayerId, RngAlgorithm, RngSnapshot, Shared, StateRevision,
};

use super::turn_structure::{PhaseKind, StepKind};
use super::{
    BandId, CardComponentKey, CardComponentState, CombatId, ContinuationId, CounterBag,
    DesignationSet, EffectKey, FlowId, FlowKey, GameInstanceId, GameInt, KnowledgeGrantId,
    LastKnownKey, LastKnownState, ManaUnit, ObjectReference, OwnerBindingKey, OwnerBindingState,
    RegionContainerId, RegionId, RegionKey, RegionState, RelationKey, RuleTag, RulesSource, SeatId,
    StackChoices, TeamId, Timestamp, TransactionId, TriggerId, TurnId, TypedValue,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagicState {
    pub header: MatchHeader,
    /// The sections a search rarely or never writes sit behind shared
    /// pointers: a fork shares them and a write copies its own first.
    pub participants: Arc<ParticipantState>,
    pub root_game: GameInstanceId,
    pub instances: super::GameInstances,
    pub components: Arc<super::ComponentStore>,
    pub owner_bindings: Arc<DenseArena<OwnerBindingKey, OwnerBindingState>>,
    pub object_directory: super::GameEntityDirectory<vizier_core::ObjectKey>,
    pub effect_directory: super::GameEntityDirectory<EffectKey>,
    pub relation_directory: super::GameEntityDirectory<RelationKey>,
    pub last_known: Arc<super::LastKnownStore>,
    pub record_schemas: Arc<BTreeMap<super::RecordSchemaId, super::RecordSchema>>,
    pub record_directory: super::GameRecordDirectory,
    pub scheduler: FlowScheduler,
    pub revision: StateRevision,
    pub next_event: EventSeq,
    pub next_transaction: TransactionId,
    pub next_timestamp: Timestamp,
    pub next_trigger: TriggerId,
    pub rng: RngSnapshot,
    pub event_chain_hash: Hash256,
    pub status: MatchStatus,
    /// Which content this state has, for what is derived from it; not part
    /// of the state's identity, equality or encoding.
    pub memo_epoch: super::MemoEpoch,
}

/// Complete state payload exposed only for trusted serialization adapters.
#[doc(hidden)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagicStateRecord {
    pub header: MatchHeader,
    pub participants: ParticipantState,
    pub root_game: GameInstanceId,
    pub instances: super::GameInstances,
    pub components: DenseArena<CardComponentKey, CardComponentState>,
    pub owner_bindings: DenseArena<OwnerBindingKey, OwnerBindingState>,
    pub object_directory: super::GameEntityDirectory<vizier_core::ObjectKey>,
    pub effect_directory: super::GameEntityDirectory<EffectKey>,
    pub relation_directory: super::GameEntityDirectory<RelationKey>,
    pub last_known: DenseArena<LastKnownKey, LastKnownState>,
    pub record_schemas: BTreeMap<super::RecordSchemaId, super::RecordSchema>,
    pub record_directory: super::GameRecordDirectory,
    pub scheduler: FlowScheduler,
    pub revision: StateRevision,
    pub next_event: EventSeq,
    pub next_transaction: TransactionId,
    pub next_timestamp: Timestamp,
    pub next_trigger: TriggerId,
    pub rng: RngSnapshot,
    pub event_chain_hash: Hash256,
    pub status: MatchStatus,
}

impl MagicState {
    #[must_use]
    #[inline]
    pub const fn revision(&self) -> StateRevision {
        self.revision
    }

    /// The epoch of this state's content, for memos keyed by it.
    #[must_use]
    #[inline]
    pub fn memo_epoch_value(&self) -> u64 {
        self.memo_epoch.get()
    }

    #[must_use]
    #[inline]
    pub const fn header(&self) -> &MatchHeader {
        &self.header
    }

    #[must_use]
    #[inline]
    pub const fn next_event(&self) -> EventSeq {
        self.next_event
    }

    #[must_use]
    #[inline]
    pub const fn event_chain_hash(&self) -> Hash256 {
        self.event_chain_hash
    }

    #[must_use]
    #[inline]
    pub const fn status(&self) -> &MatchStatus {
        &self.status
    }

    #[must_use]
    /// Returns the root game from a validated state.
    ///
    /// # Panics
    ///
    /// Panics if an unchecked serialization record omitted the root instance.
    #[inline]
    pub fn root_instance(&self) -> &GameInstanceState {
        self.instances
            .get(self.root_game)
            .expect("validated state has a root instance")
    }

    #[must_use]
    #[inline]
    pub fn root_execution(&self) -> Option<&ExecutionState> {
        self.instances
            .get(self.root_game)
            .map(|instance| &instance.execution)
    }

    #[doc(hidden)]
    #[must_use]
    pub fn serialization_record(&self) -> MagicStateRecord {
        // Exhaustive on purpose: new state requires a checkpoint decision.
        let Self {
            header,
            participants,
            root_game,
            instances,
            components,
            owner_bindings,
            object_directory,
            effect_directory,
            relation_directory,
            last_known,
            record_schemas,
            record_directory,
            scheduler,
            revision,
            next_event,
            next_transaction,
            next_timestamp,
            next_trigger,
            rng,
            event_chain_hash,
            status,
            memo_epoch: _,
        } = self;
        MagicStateRecord {
            header: header.clone(),
            participants: ParticipantState::clone(participants),
            root_game: *root_game,
            instances: instances.without_indexes(),
            components: components.record(),
            owner_bindings: DenseArena::clone(owner_bindings),
            object_directory: object_directory.clone(),
            effect_directory: effect_directory.clone(),
            relation_directory: relation_directory.clone(),
            last_known: last_known.record(),
            record_schemas: BTreeMap::clone(record_schemas),
            record_directory: record_directory.clone(),
            scheduler: scheduler.clone(),
            revision: *revision,
            next_event: *next_event,
            next_transaction: *next_transaction,
            next_timestamp: *next_timestamp,
            next_trigger: *next_trigger,
            rng: *rng,
            event_chain_hash: *event_chain_hash,
            status: status.clone(),
        }
    }

    #[doc(hidden)]
    #[must_use]
    pub fn from_serialization_record(value: MagicStateRecord) -> Self {
        let state = Self {
            header: value.header,
            participants: Arc::new(value.participants),
            root_game: value.root_game,
            instances: value.instances,
            components: Arc::new(value.components.into()),
            owner_bindings: Arc::new(value.owner_bindings),
            object_directory: value.object_directory,
            effect_directory: value.effect_directory,
            relation_directory: value.relation_directory,
            last_known: Arc::new(value.last_known.into()),
            record_schemas: Arc::new(value.record_schemas),
            record_directory: value.record_directory,
            scheduler: value.scheduler,
            revision: value.revision,
            next_event: value.next_event,
            next_transaction: value.next_transaction,
            next_timestamp: value.next_timestamp,
            next_trigger: value.next_trigger,
            rng: value.rng,
            event_chain_hash: value.event_chain_hash,
            status: value.status,
            memo_epoch: super::MemoEpoch::fresh(),
        };
        state.populate_proposal_effect_index();
        state.populate_conditional_duration_effect_index();
        state
    }
}

/// Returns whether two players are opponents in the selected game's team topology.
///
/// Players on the same team are not opponents. Players without an explicit
/// shared team are opponents, matching the free-for-all topology default.
#[must_use]
#[inline]
pub fn players_are_opponents(game: &GameInstanceState, left: PlayerId, right: PlayerId) -> bool {
    if left == right {
        return false;
    }
    let team_for = |player| {
        game.teams
            .values()
            .find_map(|team| team.members.contains(&player).then_some(team.id))
    };
    match (team_for(left), team_for(right)) {
        (Some(left), Some(right)) => left != right,
        _ => true,
    }
}

/// Persisted state and checkpoint contract.
///
/// Unified history and day/night require the combined codec and hash profile.
/// Older games retain their exact runtime; no implicit upcaster is supplied.
pub const MTG_STATE_CODEC_VERSION: CodecVersion = CodecVersion(168);
pub const MTG_EVENT_CODEC_VERSION: CodecVersion = CodecVersion(125);
pub const MTG_STATE_HASH_PROFILE: u32 = 133;
pub const SEMANTIC_SETUP_RULE: super::RuleTag = super::RuleTag(104);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CodecVersion(pub u32);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MatchHeader {
    pub match_id: MatchId,
    pub root_game: GameInstanceId,
    pub engine_build: Hash256,
    pub ruleset_hash: Hash256,
    pub cardpack_hash: Hash256,
    pub format_hash: Hash256,
    pub extension_hashes: Vec<Hash256>,
    pub rng_algorithm: RngAlgorithm,
    pub state_codec_version: CodecVersion,
    pub event_codec_version: CodecVersion,
    pub state_hash_profile: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParticipantState {
    pub seats: Vec<SeatState>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameInstanceState {
    pub id: GameInstanceId,
    pub parent: Option<SuspendedParent>,
    pub status: GameInstanceStatus,
    pub day_night: super::DayNight,
    pub dungeons: Shared<BTreeMap<PlayerId, super::DungeonProgress>>,
    pub players: Shared<BTreeMap<PlayerId, PlayerState>>,
    pub teams: Shared<BTreeMap<TeamId, TeamState>>,
    pub player_ring: Shared<Vec<PlayerId>>,
    pub team_ring: Shared<Vec<TeamId>>,
    pub decision_authority: Shared<BTreeMap<PlayerId, DecisionAuthority>>,
    pub regions: Shared<DenseArena<RegionKey, RegionState>>,
    pub flows: Shared<GenerationalArena<FlowKey, GameFlowState>>,
    pub designations: Shared<DesignationSet>,
    pub knowledge: Shared<KnowledgeState>,
    pub execution: ExecutionState,
    /// What the rules read of the game's past.
    pub rules_history: super::RulesHistory,
    pub commander_history: Shared<super::commander::CommanderHistory>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuspendedParent {
    pub game: GameInstanceId,
    pub flow: FlowId,
    pub continuation: ContinuationId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GameInstanceStatus {
    Running,
    Complete {
        event: EventSeq,
        outcomes: Vec<PlayerOutcome>,
        reason: EndReason,
    },
    Retired {
        event: EventSeq,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GameFlowState {
    pub id: FlowId,
    pub status: FlowStatus,
    pub turn: TurnMachineState,
    pub stack: StackState,
    pub priority: PriorityState,
    pub combat: Option<Shared<CombatState>>,
    pub pending_triggers: VecDeque<PendingTrigger>,
    pub influence: Shared<InfluenceSnapshot>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FlowStatus {
    Runnable { ticket: u64 },
    AwaitingDecision { decision: DecisionId },
    SuspendedBySubgame { child: GameInstanceId },
    Complete { event: EventSeq },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FlowAddress {
    pub game: GameInstanceId,
    pub flow: FlowId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FlowScheduler {
    /// Selected rules context, retained while its flow waits for a decision.
    /// `current` only identifies work executing in the runnable scheduler.
    pub active: FlowAddress,
    pub runnable: Shared<VecDeque<FlowAddress>>,
    pub current: Option<FlowAddress>,
    pub next_ticket: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InfluenceSnapshot {
    pub players: BTreeSet<PlayerId>,
    pub teams: BTreeSet<TeamId>,
    pub policy: RuleTag,
    pub captured_at: StateRevision,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerState {
    pub id: PlayerId,
    pub participation: PlayerParticipation,
    /// Immutable setup resource, independent of life changes during play.
    pub starting_life: GameInt,
    pub life: GameInt,
    pub speed: super::PlayerSpeed,
    pub counters: CounterBag,
    pub designations: DesignationSet,
    pub unlimited_mana: bool,
    pub mana: Vec<ManaUnit>,
    pub regions: PlayerRegions,
    pub outside_game: Vec<super::CardComponentId>,
    pub turn_usage: PlayerTurnUsage,
    pub failed_draw_attempts: u32,
    pub opening_hand: super::OpeningHandState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerRegions {
    pub library: RegionId,
    pub hand: RegionId,
    pub graveyard: RegionId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerParticipation {
    Playing,
    Lost { event: EventSeq, reason: EndReason },
    Conceded { event: EventSeq },
    Left { event: EventSeq },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerTurnUsage {
    pub turn: TurnId,
    pub lands_played: GameInt,
    pub cards_drawn: GameInt,
    /// The player drew a card in the current draw step of their own turn.
    pub drew_in_draw_step: bool,
    /// The player would have drawn a card this turn, beside the first card
    /// of one of their draw steps.
    pub would_draw: bool,
    pub spells_cast: GameInt,
    pub previous_turn_spells_cast: GameInt,
    pub nonhand_spells_cast: GameInt,
    pub qualified_spells_cast: [GameInt; vizier_content_magic::SpellCastQualifier::ALL.len()],
    pub attacks_declared: GameInt,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TeamState {
    pub id: TeamId,
    pub members: Vec<PlayerId>,
    pub participation: TeamParticipation,
    pub starting_shared_life: Option<GameInt>,
    pub shared_life: Option<GameInt>,
    pub counters: CounterBag,
    pub designations: DesignationSet,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TeamParticipation {
    Playing,
    Lost { event: EventSeq, reason: EndReason },
    Left { event: EventSeq },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecisionAuthority {
    SelfControlled,
    ControlledBy {
        player: PlayerId,
        source: ObjectReference,
    },
}

/// Rarely populated turn-schedule overrides: extra turns, skipped parts,
/// extra phases, and pending skips. Stored behind `Option<Box<...>>` on
/// `TurnMachineState` so ordinary turns stay compact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnScheduleExtras<U = TurnId, T = Timestamp, R = ObjectReference> {
    pub upcoming_turns: VecDeque<TurnGrant<R, T>>,
    pub skipped: BTreeSet<ScheduledPart<U>>,
    pub extra_phases: VecDeque<PhaseGrant<R, T>>,
    /// The phase of the printed turn order to enter after the added phases
    /// (CR 500.8). Present only while an added phase is in progress.
    pub resume_phase: Option<PhaseKind>,
    /// Occurrences that each player must still skip (CR 614.10a).
    pub pending_skips: BTreeMap<TurnSkip, u16>,
    /// The phase in progress holds only its upkeep step (CR 500.10).
    pub phase_upkeep_only: bool,
    /// Effects that give one player control of another player (CR 723), in
    /// the order of their creation.
    pub controls: Vec<super::PlayerControl<R>>,
    /// Extra turns that wait for the next turn that their player takes:
    /// each is taken after that turn (CR 500.7).
    pub turns_after_next: Vec<TurnGrant<R, T>>,
}

impl<U, T, R> Default for TurnScheduleExtras<U, T, R> {
    fn default() -> Self {
        Self {
            upcoming_turns: VecDeque::new(),
            skipped: BTreeSet::new(),
            extra_phases: VecDeque::new(),
            resume_phase: None,
            pending_skips: BTreeMap::new(),
            phase_upkeep_only: false,
            controls: Vec::new(),
            turns_after_next: Vec::new(),
        }
    }
}

impl<U, T, R> TurnScheduleExtras<U, T, R> {
    /// Removes the entries whose source object a rebuild binds later.
    #[inline]
    pub fn clear_referring(&mut self) {
        self.upcoming_turns.clear();
        self.extra_phases.clear();
        self.controls.clear();
        self.turns_after_next.clear();
    }

    #[must_use]
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.upcoming_turns.is_empty()
            && self.skipped.is_empty()
            && self.extra_phases.is_empty()
            && self.resume_phase.is_none()
            && self.pending_skips.is_empty()
            && !self.phase_upkeep_only
            && self.controls.is_empty()
            && self.turns_after_next.is_empty()
    }
}

#[derive(Debug)]
pub struct TurnMachineState<U = TurnId, T = Timestamp, R = ObjectReference> {
    pub turn: U,
    pub ordinal: u64,
    pub started_at: T,
    /// Each player's last actual turn start in this flow. An opponent's turn
    /// must not clear the continuous-control requirement for tap abilities.
    /// Snapshots share these maps. Turn and upkeep entry copy the map they update.
    pub player_turn_starts: Arc<BTreeMap<PlayerId, T>>,
    /// Last actual upkeep and the upkeep before it, including extra upkeeps.
    /// Echo needs the earlier boundary while the current upkeep is resolving.
    pub player_upkeep_starts: Arc<BTreeMap<PlayerId, T>>,
    pub previous_player_upkeep_starts: Arc<BTreeMap<PlayerId, T>>,
    pub player: TurnPlayer,
    /// Last normal-turn position; extra turns and departures do not advance it.
    pub normal_turn_player: PlayerId,
    pub phase: PhaseKind,
    pub step: Option<StepKind>,
    pub step_ordinal: u64,
    pub cleanup_iteration: u32,
    /// A postcombat main phase of this turn is over, so a later one is not
    /// the second main phase (CR 505.1b). Stored inline in padding so setting
    /// it never allocates `TurnScheduleExtras`.
    pub past_second_main: bool,
    /// Optional turn-schedule overrides; kept `None` when empty so
    /// `TurnMachineState` and `TurnChanged` events stay compact.
    pub schedule: Option<Box<TurnScheduleExtras<U, T, R>>>,
}

impl<U: Clone, T: Clone, R: Clone> Clone for TurnMachineState<U, T, R> {
    fn clone(&self) -> Self {
        if self.schedule.is_none() {
            Self {
                turn: self.turn.clone(),
                ordinal: self.ordinal,
                started_at: self.started_at.clone(),
                player_turn_starts: Arc::clone(&self.player_turn_starts),
                player_upkeep_starts: Arc::clone(&self.player_upkeep_starts),
                previous_player_upkeep_starts: Arc::clone(&self.previous_player_upkeep_starts),
                player: self.player,
                normal_turn_player: self.normal_turn_player,
                phase: self.phase,
                step: self.step,
                step_ordinal: self.step_ordinal,
                cleanup_iteration: self.cleanup_iteration,
                past_second_main: self.past_second_main,
                schedule: None,
            }
        } else {
            self.clone_with_schedule()
        }
    }
}

impl<U: Clone, T: Clone, R: Clone> TurnMachineState<U, T, R> {
    #[cold]
    #[inline(never)]
    fn clone_with_schedule(&self) -> Self {
        Self {
            turn: self.turn.clone(),
            ordinal: self.ordinal,
            started_at: self.started_at.clone(),
            player_turn_starts: Arc::clone(&self.player_turn_starts),
            player_upkeep_starts: Arc::clone(&self.player_upkeep_starts),
            previous_player_upkeep_starts: Arc::clone(&self.previous_player_upkeep_starts),
            player: self.player,
            normal_turn_player: self.normal_turn_player,
            phase: self.phase,
            step: self.step,
            step_ordinal: self.step_ordinal,
            cleanup_iteration: self.cleanup_iteration,
            past_second_main: self.past_second_main,
            schedule: self.schedule.clone(),
        }
    }
}

impl<U: PartialEq, T: PartialEq, R: PartialEq> PartialEq for TurnMachineState<U, T, R> {
    fn eq(&self, other: &Self) -> bool {
        self.turn == other.turn
            && self.ordinal == other.ordinal
            && self.started_at == other.started_at
            && self.player_turn_starts == other.player_turn_starts
            && self.player_upkeep_starts == other.player_upkeep_starts
            && self.previous_player_upkeep_starts == other.previous_player_upkeep_starts
            && self.player == other.player
            && self.normal_turn_player == other.normal_turn_player
            && self.phase == other.phase
            && self.step == other.step
            && self.step_ordinal == other.step_ordinal
            && self.cleanup_iteration == other.cleanup_iteration
            && self.past_second_main == other.past_second_main
            && self.schedule.as_deref().filter(|value| !value.is_empty())
                == other.schedule.as_deref().filter(|value| !value.is_empty())
    }
}

impl<U: Eq, T: Eq, R: Eq> Eq for TurnMachineState<U, T, R> {}

impl<U, T, R> TurnMachineState<U, T, R> {
    #[must_use]
    #[inline]
    pub fn schedule(&self) -> Option<&TurnScheduleExtras<U, T, R>> {
        self.schedule.as_deref()
    }

    #[inline]
    pub fn schedule_mut(&mut self) -> &mut TurnScheduleExtras<U, T, R> {
        self.schedule
            .get_or_insert_with(|| Box::new(TurnScheduleExtras::default()))
    }

    #[inline]
    pub fn normalize_schedule(&mut self) {
        if self
            .schedule
            .as_deref()
            .is_some_and(TurnScheduleExtras::is_empty)
        {
            self.schedule = None;
        }
    }

    #[must_use]
    #[inline]
    pub fn upcoming_turns_len(&self) -> usize {
        self.schedule
            .as_deref()
            .map_or(0, |schedule| schedule.upcoming_turns.len())
    }

    #[must_use]
    #[inline]
    pub fn extra_phases_len(&self) -> usize {
        self.schedule
            .as_deref()
            .map_or(0, |schedule| schedule.extra_phases.len())
    }

    #[must_use]
    #[inline]
    pub fn skipped_len(&self) -> usize {
        self.schedule
            .as_deref()
            .map_or(0, |schedule| schedule.skipped.len())
    }

    #[must_use]
    #[inline]
    pub fn pending_skips_len(&self) -> usize {
        self.schedule
            .as_deref()
            .map_or(0, |schedule| schedule.pending_skips.len())
    }

    #[must_use]
    #[inline]
    pub fn resume_phase(&self) -> Option<PhaseKind> {
        self.schedule
            .as_deref()
            .and_then(|schedule| schedule.resume_phase)
    }

    #[must_use]
    #[inline]
    pub fn phase_upkeep_only(&self) -> bool {
        self.schedule
            .as_deref()
            .is_some_and(|schedule| schedule.phase_upkeep_only)
    }

    #[must_use]
    #[inline]
    pub fn past_second_main(&self) -> bool {
        self.past_second_main
    }

    #[inline]
    pub fn upcoming_turns_iter(&self) -> impl Iterator<Item = &TurnGrant<R, T>> {
        self.schedule
            .as_deref()
            .into_iter()
            .flat_map(|schedule| schedule.upcoming_turns.iter())
    }
}

impl TurnMachineState {
    /// Records an actual entered upkeep, never a skipped or prospective step.
    #[inline]
    pub fn record_upkeep_start(&mut self, at: Timestamp) {
        let player = self.player.id();
        if let Some(previous) = Arc::make_mut(&mut self.player_upkeep_starts).insert(player, at) {
            Arc::make_mut(&mut self.previous_player_upkeep_starts).insert(player, previous);
        }
    }
}

/// Retains the current turn's ring position after its player leaves (CR 800.4j).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TurnPlayer {
    Active(PlayerId),
    Departed(PlayerId),
}

impl TurnPlayer {
    #[must_use]
    #[inline]
    pub const fn id(self) -> PlayerId {
        match self {
            Self::Active(player) | Self::Departed(player) => player,
        }
    }

    #[must_use]
    #[inline]
    pub const fn active(self) -> Option<PlayerId> {
        match self {
            Self::Active(player) => Some(player),
            Self::Departed(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScheduledPart<U = TurnId> {
    Turn(U),
    Phase(PhaseKind),
    Step(StepKind),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TurnGrant<R = ObjectReference, T = Timestamp> {
    pub player: PlayerId,
    pub source: Option<R>,
    pub created_at: T,
}

/// The player and the part of one pending skip.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct TurnSkip {
    pub player: PlayerId,
    pub part: vizier_rules::TurnSkipPart,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhaseGrant<R = ObjectReference, T = Timestamp> {
    pub phase: PhaseKind,
    /// A beginning phase that holds only its upkeep step (CR 500.10).
    pub upkeep_only: bool,
    pub source: R,
    pub created_at: T,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PriorityState {
    Unavailable,
    TriggerPlacement {
        holder: PlayerId,
    },
    Window {
        holder: PlayerId,
        started_with: PlayerId,
        passed: Vec<PlayerId>,
        revision: StateRevision,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackState {
    pub region: RegionId,
    pub resolving: Option<ObjectReference>,
    pub resolving_since: Option<Timestamp>,
    /// The resolving object's controller had drawn this many cards this turn.
    pub resolving_draw_floor: Option<u32>,
    /// The targets of the resolving object that were illegal as it began to
    /// resolve (CR 608.2b), only when several programs validate targets.
    pub illegal_slots: Vec<u32>,
}

impl StackState {
    /// A live object available to stages that still require its stack presence.
    #[must_use]
    #[inline]
    pub const fn live_resolving(&self) -> Option<ObjectId> {
        match &self.resolving {
            Some(ObjectReference::Live(object)) => Some(*object),
            Some(ObjectReference::LastKnown(_)) | None => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CombatState<C = CombatId, O = ObjectId, R = ObjectReference, E = EventSeq, B = BandId> {
    pub id: C,
    pub phase_owner: PlayerId,
    pub attacking_players: Vec<PlayerId>,
    pub defending_players: Vec<PlayerId>,
    /// The defending players that have declared blockers while another has
    /// not (rules 509.1, 802.4). Empty before the first and after the last
    /// declaration.
    pub declared_defenders: BTreeSet<PlayerId>,
    /// Declared direct player attacks (attacker controller, opponent), deduplicated.
    pub player_attacks: BTreeSet<(PlayerId, PlayerId)>,
    /// CR 508.8: declared or entered attacking in this combat, even if removed.
    pub had_attackers: bool,
    pub stage: CombatStage,
    pub attackers: Vec<AttackerAssignment<O, R, E, B>>,
    pub blockers: Vec<BlockerAssignment<O, E>>,
    pub damage_step: Option<Box<DamageStepState<O, R>>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatStage {
    Beginning,
    AttackersDeclared,
    BlockersDeclared,
    Damage,
    Complete,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum DefenderRef<R = ObjectReference> {
    Player(PlayerId),
    Planeswalker(R),
    Battle(R),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttackOrigin {
    Declared,
    PutAttacking,
    EffectMadeAttacking,
    /// Put onto the battlefield attacking the player that the effect states
    /// (rule 508.4). No choice of a defender follows.
    PutAttackingStated,
    /// Put onto the battlefield attacking the player that the effect states
    /// or a planeswalker of that player, which the controller chooses as it
    /// enters (rule 508.4). The answer gives it `PutAttacking`.
    PutAttackingSide,
    /// The defender waits for a new choice (rule 508.7). Only a frozen plan
    /// holds it: the answer restores the origin that the creature had.
    Reselecting,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockStatus<E = EventSeq> {
    Unblocked,
    BecameBlocked { event: E },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttackerAssignment<O = ObjectId, R = ObjectReference, E = EventSeq, B = BandId> {
    pub attacker: O,
    pub controller: PlayerId,
    pub origin: AttackOrigin,
    pub declared_defender: DefenderRef<R>,
    pub current_defender: Option<DefenderRef<R>>,
    pub defending_player: PlayerId,
    pub declared_at: E,
    pub block_status: BlockStatus<E>,
    pub band: Option<B>,
    /// Unique blocker incarnations seen during this attacker's combat participation.
    pub blockers_seen: BTreeSet<R>,
}

impl CombatState {
    #[inline]
    pub fn bandmates(&self, object: ObjectId) -> impl Iterator<Item = ObjectId> + '_ {
        let band = self
            .attackers
            .iter()
            .find(|attacker| attacker.attacker == object)
            .and_then(|attacker| attacker.band);
        self.attackers
            .iter()
            .filter(move |attacker| {
                band.is_some() && attacker.band == band && attacker.attacker != object
            })
            .map(|attacker| attacker.attacker)
    }

    #[inline]
    pub fn preserves_attack_history(&self, before: Option<&Self>) -> bool {
        self.had_attackers
            == (!self.attackers.is_empty()
                || before.is_some_and(|before| before.id == self.id && before.had_attackers))
    }

    /// Add current blocking pairs without forgetting creatures that stopped blocking.
    #[inline]
    pub fn record_blockers(&mut self) {
        let indexes = self
            .attackers
            .iter()
            .enumerate()
            .map(|(index, value)| (value.attacker, index))
            .collect::<BTreeMap<_, _>>();
        for blocker in &self.blockers {
            for attacker in &blocker.attackers {
                if let Some(index) = indexes.get(attacker) {
                    self.attackers[*index]
                        .blockers_seen
                        .insert(ObjectReference::Live(blocker.blocker));
                }
            }
        }
    }

    pub fn preserves_blocker_history(&self, before: Option<&Self>) -> bool {
        let before_has_seen = before
            .filter(|before| before.id == self.id)
            .is_some_and(|before| {
                before
                    .attackers
                    .iter()
                    .any(|attacker| !attacker.blockers_seen.is_empty())
            });
        if !before_has_seen {
            if self.blockers.is_empty() {
                return self
                    .attackers
                    .iter()
                    .all(|attacker| attacker.blockers_seen.is_empty());
            }
            return self.attackers.iter().all(|attacker| {
                let id = attacker.attacker;
                for blocker in &self.blockers {
                    if blocker.attackers.contains(&id)
                        && !attacker
                            .blockers_seen
                            .contains(&ObjectReference::Live(blocker.blocker))
                    {
                        return false;
                    }
                }
                attacker.blockers_seen.iter().all(|seen| {
                    matches!(seen, ObjectReference::Live(blocker_id)
                        if self.blockers.iter().any(|blocker| {
                            blocker.blocker == *blocker_id && blocker.attackers.contains(&id)
                        }))
                })
            });
        }
        let mut expected = before
            .filter(|before| before.id == self.id)
            .map(|before| {
                before
                    .attackers
                    .iter()
                    .map(|attacker| (attacker.attacker, attacker.blockers_seen.clone()))
                    .collect::<BTreeMap<_, _>>()
            })
            .unwrap_or_default();
        for blocker in &self.blockers {
            for attacker in &blocker.attackers {
                expected
                    .entry(*attacker)
                    .or_default()
                    .insert(ObjectReference::Live(blocker.blocker));
            }
        }
        self.attackers.iter().all(|attacker| {
            expected.get(&attacker.attacker).map_or_else(
                || attacker.blockers_seen.is_empty(),
                |expected| *expected == attacker.blockers_seen,
            )
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BlockerAssignment<O = ObjectId, E = EventSeq> {
    pub blocker: O,
    pub controller: PlayerId,
    pub attackers: Vec<O>,
    pub origin: BlockOrigin,
    pub declared_at: E,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BlockOrigin {
    Declared,
    PutBlocking,
    EffectMadeBlocking,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageStepKind {
    FirstStrike,
    Regular,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DamageAssignmentPhase {
    /// No assignment-time reveal separates the two groups.
    #[default]
    Combined,
    Attackers,
    /// Attacker divisions are locked before the remaining blockers assign.
    Blockers,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamageStepState<O = ObjectId, R = ObjectReference> {
    pub kind: DamageStepKind,
    pub assignment_phase: DamageAssignmentPhase,
    pub first_step_occurred: bool,
    pub first_step_non_strikers: Vec<O>,
    pub assignments: Vec<CombatDamageAssignment<O, R>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CombatDamageAssignment<O = ObjectId, R = ObjectReference> {
    pub source: O,
    pub recipients: Vec<DamageDivision<R>>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CombatDamageRecipient<R = ObjectReference> {
    Object(R),
    Defender(DefenderRef<R>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamageDivision<R = ObjectReference> {
    pub recipient: CombatDamageRecipient<R>,
    pub amount: GameInt,
}

pub type PendingTrigger = vizier_engine::trigger::PendingTrigger<
    TriggerId,
    super::PendingTriggerOrigin,
    PlayerId,
    EventSeq,
    Vec<TypedValue>,
>;
pub use vizier_engine::trigger::TriggerPlacement;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnowledgeState {
    pub viewers: BTreeMap<PlayerId, ViewerKnowledge>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewerKnowledge {
    pub controlled_player_grants: Vec<ControlledPlayerKnowledgeGrant>,
    pub object_grants: Vec<ObjectKnowledgeGrant>,
    pub component_grants: Vec<ComponentKnowledgeGrant>,
    pub region_grants: Vec<RegionKnowledgeGrant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct KnowledgeMask(pub u16);

impl KnowledgeMask {
    pub const EXISTENCE: Self = Self(1 << 0);
    pub const DEFINITION: Self = Self(1 << 1);
    pub const FACE: Self = Self(1 << 2);
    pub const CHARACTERISTICS: Self = Self(1 << 3);
    pub const POSITION: Self = Self(1 << 4);
    pub const ORDER: Self = Self(1 << 5);
    pub const INSPECT: Self = Self(1 << 6);
    pub const ALL: Self = Self((1 << 7) - 1);

    #[must_use]
    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    #[must_use]
    #[inline]
    pub const fn is_valid(self) -> bool {
        self.0 != 0 && self.0 & !Self::ALL.0 == 0
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ControlledPlayerKnowledgeGrant {
    pub id: KnowledgeGrantId,
    pub game: GameInstanceId,
    pub player: PlayerId,
    pub source: RulesSource,
    pub created_at: Timestamp,
    pub duration: super::Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectKnowledgeGrant {
    pub id: KnowledgeGrantId,
    pub game: GameInstanceId,
    pub object: ObjectId,
    pub facts: KnowledgeMask,
    pub source: RulesSource,
    pub created_at: Timestamp,
    pub duration: super::Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentKnowledgeGrant {
    pub id: KnowledgeGrantId,
    pub game: GameInstanceId,
    pub component: super::CardComponentId,
    pub facts: KnowledgeMask,
    pub source: RulesSource,
    pub created_at: Timestamp,
    pub duration: super::Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionKnowledgeGrant {
    pub id: KnowledgeGrantId,
    pub game: GameInstanceId,
    pub region: RegionId,
    pub container: Option<RegionContainerId>,
    pub identity_epoch: u64,
    pub facts: KnowledgeMask,
    pub source: RulesSource,
    pub created_at: Timestamp,
    pub duration: super::Duration,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExecutionState {
    Ready,
    Running {
        flow: FlowId,
        transaction: Box<TransactionState>,
    },
    AwaitingDecision {
        flow: FlowId,
        transaction: Box<TransactionState>,
        decision: Box<DecisionState>,
        continuation: Box<ContinuationState>,
    },
    /// Resolution waits across child commands, independently of their
    /// transactions and revision-fenced decisions.
    SuspendedBySubgame {
        flow: FlowId,
        child: GameInstanceId,
        source: ObjectReference,
        controller: PlayerId,
        result_players: vizier_content_magic::SubgameResultPlayers,
        continuation: Box<ContinuationState>,
    },
    BoundaryWork {
        flow: FlowId,
        stage: BoundaryStage,
    },
    Faulted {
        flow: Option<FlowId>,
        code: RuleTag,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransactionState {
    pub id: TransactionId,
    pub command: ClientCommandId,
    pub base_revision: StateRevision,
    pub staged_events: Vec<EventSeq>,
    pub proposals: Vec<EventProposal>,
    pub consumed_replacements: BTreeSet<super::EffectId>,
    pub rng_checkpoint: RngSnapshot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventProposal {
    pub source: super::RulesSource,
    pub kind: EventProposalKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EventProposalKind {
    Damage(super::DamageEvent),
    LifeChange {
        game: GameInstanceId,
        player: PlayerId,
        amount: GameInt,
    },
    ZoneChange(super::ZoneChangeBatch),
    DrawCards {
        game: GameInstanceId,
        player: PlayerId,
        count: u32,
    },
    CounterChange {
        subject: CounterSubject,
        kind: super::CounterKindId,
        amount: GameInt,
    },
    CreateToken {
        game: GameInstanceId,
        controller: PlayerId,
        definition: vizier_content_magic::TokenDefId,
        destination: super::ObjectLocation,
        count: u32,
    },
    Discard {
        object: ObjectId,
    },
    TapState {
        object: ObjectId,
        tapped: bool,
    },
}

impl EventProposalKind {
    #[must_use]
    #[inline]
    pub const fn proposal_kind(&self) -> vizier_rules::ProposalKind {
        match self {
            Self::Damage(_) => vizier_rules::ProposalKind::Damage,
            Self::LifeChange { .. } => vizier_rules::ProposalKind::LifeChange,
            Self::ZoneChange(_) => vizier_rules::ProposalKind::ZoneMove,
            Self::DrawCards { .. } => vizier_rules::ProposalKind::Draw,
            Self::CounterChange { .. } => vizier_rules::ProposalKind::CounterChange,
            Self::CreateToken { .. } => vizier_rules::ProposalKind::CreateToken,
            Self::Discard { .. } => vizier_rules::ProposalKind::Discard,
            Self::TapState { .. } => vizier_rules::ProposalKind::TapState,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CounterSubject {
    Object(ObjectId),
    Player {
        game: GameInstanceId,
        player: PlayerId,
    },
    Team {
        game: GameInstanceId,
        team: TeamId,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecisionState {
    pub id: DecisionId,
    pub kind: RuleTag,
    pub subject: PlayerId,
    pub authority: PlayerId,
    pub choices: Vec<TypedValue>,
    pub expected_revision: StateRevision,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContinuationState {
    pub id: ContinuationId,
    pub program: vizier_content_magic::ProgramId,
    pub instruction: u32,
    pub frames: Vec<u32>,
    pub registers: Vec<TypedValue>,
    pub live_objects: Vec<ObjectId>,
    pub semantic_work: u64,
    pub choices: Option<StackChoices>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoundaryStage {
    StateBasedActions,
    TriggerCollection,
    TriggerPlacement,
    PriorityGrant,
    SubgameReturn,
    Evaluation,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MatchStatus {
    InProgress,
    Ended {
        event: EventSeq,
        outcomes: Vec<PlayerOutcome>,
        reason: EndReason,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayerOutcome {
    pub player: PlayerId,
    pub result: WinLossDraw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinLossDraw {
    Win,
    Loss,
    Draw,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EndReason {
    LifeTotal,
    EmptyLibrary,
    Concession,
    Rule(RuleTag),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SeatState {
    pub seat: SeatId,
    pub player: PlayerId,
}
