use super::{
    CardComponentId, CombatState, ComponentOwner, CopyState, CounterKindId, DamageState, EffectId,
    EffectState, EventProvenance, ExecutionState, FaceState, FlowId, FlowScheduler, FlowStatus,
    GameInstanceId, GameInt, MagicState, ManaUnit, MatchStatus, ObjectKnowledgeGrant,
    ObjectReference, ObjectRole, ObjectState, PendingTrigger, PermanentState, PlayerParticipation,
    PlayerTurnUsage, PriorityState, RegionId, RegionPlacement, RelationId, RelationState,
    StackChoices, StateValidationError, TeamId, TeamParticipation, Timestamp, TurnMachineState,
    VisibilityScope, ZoneChangeBatch, ZoneChangeError, apply_zone_change_batch_in_event,
};
use crate::CommandOrigin;
use std::collections::{BTreeMap, VecDeque};
use std::fmt;
use std::sync::Arc;
use vizier_core::{
    ActorId, CanonicalHasher, ClientCommandId, DeterministicRng, EventSeq, Hash256, ObjectId,
    PlayerId, RngDraw, RngSnapshot, StateRevision,
};
#[path = "event_collect_evidence.rs"]
mod collect_evidence;
#[path = "event_damage.rs"]
mod damage;
#[path = "event_designation.rs"]
mod designation;
#[path = "event_error.rs"]
mod error;
#[path = "event_index_invalidation.rs"]
mod indexes;
#[path = "event_infect.rs"]
mod infect;
#[path = "event_journal.rs"]
pub mod journal;
#[path = "event_region.rs"]
mod region;
use region::{apply_region_random_selection, apply_region_reorder, apply_region_shuffle};
#[path = "event_room.rs"]
mod room;
#[path = "event_subgame.rs"]
mod subgame;
#[path = "event_trigger.rs"]
mod trigger;
use damage::{apply_cards_drawn, apply_damage};
pub use error::EventApplyError;
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedEvent {
    pub sequence: EventSeq,
    pub provenance: EventProvenance,
    pub visibility: VisibilityScope,
    pub kind: MagicEventKind,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommittedBatch {
    pub command: ClientCommandId,
    pub actor: ActorId,
    pub origin: CommandOrigin,
    pub base_revision: StateRevision,
    pub revision: StateRevision,
    pub first_event: EventSeq,
    pub events: Vec<CommittedEvent>,
    pub result: CommittedResult,
    pub event_chain_hash: Hash256,
    pub state_hash: Hash256,
}
/// The instruction that disclosed the cards, when it explicitly looked at or
/// revealed them. Ordinary knowledge grants carry neither observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardObservation {
    Looked,
    Revealed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommittedResult {
    Applied,
}
pub type DamageEvent =
    vizier_engine::damage::DamageEvent<DamageSourceAssignment, DamagePrevention, DamageLifeLoss>;
pub type DamagePreventionResult = vizier_engine::damage::DamagePreventionResult<EffectId>;

/// A replacement for the default life loss caused by a batch of damage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DamageLifeLoss {
    pub game: GameInstanceId,
    pub player: PlayerId,
    pub amount: GameInt,
}

/// Shield consumption proves a state change. A receipt describes the damage
/// that was prevented, including prevention without a finite shield.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DamagePrevention {
    Shield(DamagePreventionResult),
    Receipt(Box<PreventedDamageReceipt>),
}

impl DamagePrevention {
    #[must_use]
    pub const fn shield(&self) -> Option<&DamagePreventionResult> {
        match self {
            Self::Shield(shield) => Some(shield),
            Self::Receipt(_) => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PreventedDamageReceipt {
    pub source: ObjectReference,
    pub recipient: DamageRecipient,
    pub by: Option<ObjectReference>,
}

impl PreventedDamageReceipt {
    #[must_use]
    pub fn amount(&self) -> GameInt {
        match self.recipient {
            DamageRecipient::Player { amount, .. } | DamageRecipient::Object { amount, .. } => {
                amount
            }
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamageSourceAssignment {
    pub source: ObjectReference,
    pub combat: bool,
    pub deathtouch: bool,
    pub infect: Option<InfectDamage>,
    pub recipients: Vec<DamageRecipient>,
    pub exceptions: DamageExceptions,
}

/// The object recipients that lack a type which one result of damage needs
/// (rules 120.3c, 120.3e and 120.3h). Each list is sorted. Captured on the
/// final recipients before committing damage, as infect's creatures are.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DamageExceptions {
    /// Permanents that hold loyalty counters and are not planeswalkers.
    pub keeps_loyalty: Vec<ObjectId>,
    /// Permanents that hold defense counters and are not battles.
    pub keeps_defense: Vec<ObjectId>,
    /// Permanents that are not creatures: no damage is marked on them.
    pub unmarked: Vec<ObjectId>,
}

impl DamageExceptions {
    pub fn is_empty(&self) -> bool {
        self.keeps_loyalty.is_empty() && self.keeps_defense.is_empty() && self.unmarked.is_empty()
    }

    /// The lists in the order of their wire fields and of the hashes.
    pub fn lists(&self) -> [&Vec<ObjectId>; 3] {
        [&self.keeps_loyalty, &self.keeps_defense, &self.unmarked]
    }
}
impl vizier_engine::damage::Assignment for DamageSourceAssignment {
    type Source = ObjectReference;
    type Recipient = DamageRecipient;
    fn source(&self) -> &Self::Source {
        &self.source
    }
    fn recipients(&self) -> &[Self::Recipient] {
        &self.recipients
    }
}

/// Infect and wither are captured on the source before prevention; creature identities are
/// captured on the final recipients before committing damage. Replay needs no
/// catalog or live characteristics to determine the damage's consequences.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InfectDamage {
    /// Wither shares infect's creature counters but leaves player damage ordinary.
    pub creatures_only: bool,
    pub creatures: Vec<ObjectId>,
    /// Recipients that can't get the counters of this damage (rule 101.2).
    pub spared_creatures: Vec<ObjectId>,
    pub spared_players: Vec<PlayerId>,
    /// The recipients whose number of -1/-1 counters is not their damage:
    /// the number that replacements leave (rule 614.6). Sorted by object.
    pub counted_creatures: Vec<(ObjectId, GameInt)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionShuffleEvent {
    pub game: GameInstanceId,
    pub region: RegionId,
    pub before: Vec<ObjectId>,
    pub after: Vec<ObjectId>,
    pub excluded: Vec<ObjectId>,
    pub before_identity_epoch: u64,
    pub after_identity_epoch: u64,
    pub rng_before: RngSnapshot,
    pub rng_after: RngSnapshot,
    pub draws: Vec<RngDraw>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionReorderEvent {
    pub game: GameInstanceId,
    pub region: RegionId,
    pub before: Vec<ObjectId>,
    pub after: Vec<ObjectId>,
    pub affected: Vec<ObjectId>,
    pub before_identity_epoch: u64,
    pub after_identity_epoch: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegionRandomSelectionEvent {
    pub game: GameInstanceId,
    pub region: RegionId,
    pub candidates: Vec<ObjectId>,
    pub selected: Vec<ObjectId>,
    pub rng_before: RngSnapshot,
    pub rng_after: RngSnapshot,
    pub draws: Vec<RngDraw>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RandomOutcomeEvent {
    pub game: GameInstanceId,
    pub rng_before: RngSnapshot,
    pub rng_after: RngSnapshot,
    pub draw: RngDraw,
}

/// A settled uncalled coin assigned to one live battlefield incarnation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ObjectCoinFlipEvent {
    pub random: RandomOutcomeEvent,
    pub player: PlayerId,
    pub object: ObjectId,
    pub ordinal: u16,
}

impl ObjectCoinFlipEvent {
    #[must_use]
    pub const fn heads(&self) -> bool {
        self.random.draw.result == 1
    }
}

/// Settled called coin with the call made before sampling.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalledCoinFlipEvent {
    pub random: RandomOutcomeEvent,
    pub player: PlayerId,
    pub call_heads: bool,
    /// One-based within this exact resolving ability.
    pub ordinal: u64,
}

impl CalledCoinFlipEvent {
    #[must_use]
    pub const fn heads(&self) -> bool {
        self.random.draw.result == 1
    }

    #[must_use]
    pub const fn won(&self) -> bool {
        self.heads() == self.call_heads
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageRecipient {
    Player {
        game: GameInstanceId,
        player: PlayerId,
        amount: GameInt,
    },
    Object {
        object: ObjectId,
        amount: GameInt,
    },
}

/// The keyword actions whose completion no other committed change records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PerformedKeywordAction {
    /// CR 701.22.
    Scry,
    /// CR 701.34.
    Proliferate,
    /// CR 706. The roll itself names no player.
    RollDie,
    /// CR 701.54d: the Ring tempted the player.
    RingTempts,
    /// CR 701.23: the player searched their own library.
    SearchLibrary,
    /// CR 701.62.
    ManifestDread,
    /// CR 701.30.
    Clash,
    /// CR 701.30d.
    WinClash,
    /// CR 702.24: the player paid the cumulative upkeep of the object.
    PayCumulativeUpkeep,
    /// CR 702.24: the player did not pay the cumulative upkeep of the object.
    DeclineCumulativeUpkeep,
    /// CR 701.22: a scry put one or more cards on the bottom.
    BottomWhileScry,
    /// CR 702.122b: the object was tapped to crew the other one.
    Crew,
    /// CR 702.171c: the object was tapped to saddle the other one.
    Saddle,
    /// CR 702.154c: the object enlisted the other one.
    Enlist,
    /// CR 706.2: a die showed the highest number on it. It follows the
    /// record of the roll, which does not keep the number of sides.
    RollHighestNatural,
    /// CR 701.44b: the object explored.
    Explore,
    /// CR 311.7: chaos ensued for the planar controller.
    ChaosEnsues,
    /// CR 701.52a: a roll to visit visited the object.
    VisitAttraction,
    /// CR 701.6a: the player's spell or ability countered a spell.
    Counter,
    /// CR 305.1: the player played a land card from exile.
    PlayLandFromExile,
    /// CR 702.174: the player gave the promised gift.
    GiveGift,
    /// CR 701.57: the player discovered. The amount is the number.
    Discover,
    /// The player, not the actor: an opponent's spell or ability destroyed a
    /// noncreature permanent of theirs (CR 701.8).
    LoseNoncreatureToOpponent,
    /// The player, not the actor: an opponent's spell or ability countered a
    /// creature spell that they cast (CR 701.6a).
    LoseCreatureSpellToOpponent,
    /// CR 601.3: the player played the card `object`, which a delayed ability
    /// of the permission watches.
    UsePlayPermission,
    /// CR 305.1: the player played a land card from a zone other than their
    /// hand or exile.
    PlayLandElsewhere,
    /// CR 901.9: a roll of the planar die. The amount is the face: 0 blank,
    /// 1 the Planeswalker symbol, 2 the chaos symbol.
    RollPlanarDie,
    /// CR 701.50b: the object connived.
    Connive,
    /// CR 701.14a: the object fought.
    Fight,
    /// CR 702.100b: the object evolved.
    Evolve,
    /// CR 702.194a: the object was tapped to pay a teamwork cost.
    Teamwork,
    /// CR 702.149c: the object trained.
    Train,
    /// CR 702.30a: the echo cost of the object was paid.
    PayEcho,
    /// CR 708. The actor turning a permanent face up can differ from its
    /// controller after the change.
    TurnPermanentFaceUp,
}

impl PerformedKeywordAction {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Scry => 1,
            Self::Proliferate => 2,
            Self::RollDie => 3,
            Self::RingTempts => 4,
            Self::SearchLibrary => 5,
            Self::ManifestDread => 6,
            Self::Clash => 7,
            Self::WinClash => 8,
            Self::PayCumulativeUpkeep => 9,
            Self::DeclineCumulativeUpkeep => 10,
            Self::BottomWhileScry => 11,
            Self::Crew => 12,
            Self::Saddle => 13,
            Self::Enlist => 14,
            Self::RollHighestNatural => 15,
            Self::Explore => 16,
            Self::ChaosEnsues => 17,
            Self::VisitAttraction => 18,
            Self::Counter => 19,
            Self::PlayLandFromExile => 20,
            Self::GiveGift => 22,
            Self::Discover => 23,
            Self::LoseNoncreatureToOpponent => 24,
            Self::LoseCreatureSpellToOpponent => 25,
            Self::UsePlayPermission => 83,
            Self::PlayLandElsewhere => 103,
            Self::RollPlanarDie => 105,
            Self::Connive => 125,
            Self::Fight => 126,
            Self::Evolve => 127,
            Self::Teamwork => 147,
            Self::Train => 148,
            Self::PayEcho => 149,
            Self::TurnPermanentFaceUp => 150,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u32) -> Option<Self> {
        match tag {
            1 => Some(Self::Scry),
            2 => Some(Self::Proliferate),
            3 => Some(Self::RollDie),
            4 => Some(Self::RingTempts),
            5 => Some(Self::SearchLibrary),
            6 => Some(Self::ManifestDread),
            7 => Some(Self::Clash),
            8 => Some(Self::WinClash),
            9 => Some(Self::PayCumulativeUpkeep),
            10 => Some(Self::DeclineCumulativeUpkeep),
            11 => Some(Self::BottomWhileScry),
            12 => Some(Self::Crew),
            13 => Some(Self::Saddle),
            14 => Some(Self::Enlist),
            15 => Some(Self::RollHighestNatural),
            16 => Some(Self::Explore),
            17 => Some(Self::ChaosEnsues),
            18 => Some(Self::VisitAttraction),
            19 => Some(Self::Counter),
            20 => Some(Self::PlayLandFromExile),
            22 => Some(Self::GiveGift),
            23 => Some(Self::Discover),
            24 => Some(Self::LoseNoncreatureToOpponent),
            25 => Some(Self::LoseCreatureSpellToOpponent),
            83 => Some(Self::UsePlayPermission),
            103 => Some(Self::PlayLandElsewhere),
            105 => Some(Self::RollPlanarDie),
            125 => Some(Self::Connive),
            126 => Some(Self::Fight),
            127 => Some(Self::Evolve),
            147 => Some(Self::Teamwork),
            148 => Some(Self::Train),
            149 => Some(Self::PayEcho),
            150 => Some(Self::TurnPermanentFaceUp),
            _ => None,
        }
    }
}

/// Large replacement payloads are boxed to reduce the stride of event vectors.
/// Preconditions remain inline; canonical and wire encodings write the same values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MagicEventKind {
    DungeonProgressChanged {
        game: GameInstanceId,
        player: PlayerId,
        before: super::DungeonProgress,
        after: super::DungeonProgress,
    },
    /// The player completed one collect-evidence action or cost (CR 701.59).
    EvidenceCollected {
        game: GameInstanceId,
        player: PlayerId,
        reflexive: Option<(ObjectReference, vizier_content_magic::AbilityDefId)>,
    },
    /// A completed surveil. The count is public and carries no card identities.
    Surveilled {
        game: GameInstanceId,
        player: PlayerId,
        requested: u64,
        looked: u64,
    },
    /// A completed keyword action that leaves no other record of who did it
    /// (CR 701.22, 701.34). It carries no private card identities.
    KeywordActionPerformed {
        game: GameInstanceId,
        player: PlayerId,
        action: PerformedKeywordAction,
        /// The result of a roll, or the number of cards that a scry looked
        /// at (rules 706.2 and 701.22a). Another action has none.
        amount: u64,
        /// The permanent that the action is about, as for the payment of a
        /// cumulative upkeep, or the first graveyard arrival of manifest dread.
        object: Option<ObjectId>,
        /// The permanent that `object` acts on, for an act of one object on
        /// another, or a second graveyard arrival of manifest dread.
        other: Option<ObjectId>,
    },
    /// A public instruction inspected hidden cards. Identities are disclosed
    /// only by the separate recipient-scoped knowledge event.
    CardsLookedAt {
        game: GameInstanceId,
        player: PlayerId,
        count: u64,
    },
    /// An atomic, nonempty Room door unlock and its actual actor.
    RoomDoorsUnlocked {
        game: GameInstanceId,
        room: ObjectId,
        player: PlayerId,
        before: Vec<super::DesignationState>,
        after: Vec<super::DesignationState>,
    },
    RoomFullyUnlocked {
        game: GameInstanceId,
        room: ObjectId,
        player: PlayerId,
    },
    OpeningHandChanged {
        game: GameInstanceId,
        player: PlayerId,
        before: super::OpeningHandState,
        after: super::OpeningHandState,
    },
    GameInstanceCreated(Box<super::GameInstanceState>),
    GameInstanceStatusChanged {
        game: GameInstanceId,
        before: super::GameInstanceStatus,
        after: super::GameInstanceStatus,
    },
    DayNightChanged {
        game: GameInstanceId,
        before: super::DayNight,
        after: super::DayNight,
    },
    RegionShuffled(Box<RegionShuffleEvent>),
    RegionReordered(RegionReorderEvent),
    RegionRandomSelection(Box<RegionRandomSelectionEvent>),
    RandomOutcome(Box<RandomOutcomeEvent>),
    ObjectCoinFlip(Box<ObjectCoinFlipEvent>),
    CalledCoinFlip(Box<CalledCoinFlipEvent>),
    DamageDealt(DamageEvent),
    CardsDrawn {
        game: GameInstanceId,
        player: PlayerId,
        cards: ZoneChangeBatch,
    },
    ZoneChanged(ZoneChangeBatch),
    InherentAbilityRemoved {
        object: Box<ObjectState>,
    },
    ObjectsMerged {
        target: ObjectId,
        over: bool,
        spell: ZoneChangeBatch,
    },
    ObjectCreated {
        object: Box<ObjectState>,
        placement: RegionPlacement,
    },
    ManaChanged {
        game: GameInstanceId,
        player: PlayerId,
        before: Vec<ManaUnit>,
        after: Vec<ManaUnit>,
    },
    LifeChanged {
        game: GameInstanceId,
        player: PlayerId,
        before: GameInt,
        after: GameInt,
    },
    SpeedChanged {
        game: GameInstanceId,
        player: PlayerId,
        before: super::PlayerSpeed,
        after: super::PlayerSpeed,
    },
    TurnUsageChanged {
        game: GameInstanceId,
        player: PlayerId,
        before: PlayerTurnUsage,
        after: PlayerTurnUsage,
    },
    /// What the rules read of the game's past changed: facts recorded, or
    /// the facts of a turn gone as the next begins.
    RulesHistoryChanged {
        game: GameInstanceId,
        before: super::RulesHistory,
        after: super::RulesHistory,
    },
    /// Append-only history facts recorded without replacing or pruning earlier
    /// facts. Keeps the event O(delta) and lets the state mutate in place.
    RulesHistoryAppended {
        game: GameInstanceId,
        added: Vec<super::HistoryFact>,
    },
    FailedDrawAttemptsChanged {
        game: GameInstanceId,
        player: PlayerId,
        before: u32,
        after: u32,
    },
    PlayerDesignationsChanged {
        game: GameInstanceId,
        player: PlayerId,
        before: Vec<super::DesignationState>,
        after: Vec<super::DesignationState>,
    },
    ObjectDesignationsChanged {
        object: ObjectId,
        before: super::SharedDesignationSet,
        after: super::SharedDesignationSet,
    },
    ParticipationChanged {
        game: GameInstanceId,
        player: PlayerId,
        before: PlayerParticipation,
        after: PlayerParticipation,
    },
    TeamParticipationChanged {
        game: GameInstanceId,
        team: TeamId,
        before: TeamParticipation,
        after: TeamParticipation,
    },
    PermanentChanged {
        object: ObjectId,
        /// The player who performed a tap. Historical events can omit it.
        tapped_by: Option<PlayerId>,
        before: PermanentState,
        after: PermanentState,
    },
    ObjectInformationCaptured(Box<super::LastKnownState>),
    CopyStateChanged {
        object: ObjectId,
        before: Option<Box<CopyState>>,
        after: Option<Box<CopyState>>,
    },
    FaceStateChanged {
        object: ObjectId,
        before: FaceState,
        after: FaceState,
    },
    /// A card becomes another definition of its specialize family.
    CardSpecialized(super::CardSpecialization),
    StackChoicesChanged {
        object: ObjectId,
        before: Box<StackChoices>,
        after: Box<StackChoices>,
    },
    /// An effect gives control of a spell on the stack to another player
    /// (rules 608.2c and 608.3).
    SpellControllerChanged {
        object: ObjectId,
        before: PlayerId,
        after: PlayerId,
    },
    DamageChanged {
        object: ObjectId,
        before: DamageState,
        after: DamageState,
    },
    ObjectCounterChanged {
        object: ObjectId,
        kind: CounterKindId,
        before: GameInt,
        after: GameInt,
        /// The player who puts or removes the counters (rule 122.6). The
        /// staging of the event names them. `None` where no player does, as
        /// for a state-based action.
        by: Option<PlayerId>,
    },
    ComponentOwnerChanged {
        component: CardComponentId,
        before: ComponentOwner,
        after: ComponentOwner,
    },
    ObjectKnowledgeGranted {
        game: GameInstanceId,
        viewer: PlayerId,
        grants: Vec<ObjectKnowledgeGrant>,
        observation: Option<CardObservation>,
    },
    PlayerCounterChanged {
        game: GameInstanceId,
        player: PlayerId,
        kind: CounterKindId,
        before: GameInt,
        after: GameInt,
    },
    TeamCounterChanged {
        game: GameInstanceId,
        team: TeamId,
        kind: CounterKindId,
        before: GameInt,
        after: GameInt,
    },
    EffectCreated(Box<EffectState>),
    EffectRemoved {
        effect: EffectId,
        before: Box<EffectState>,
    },
    RegenerationShieldUsed {
        effect: EffectId,
        before: Box<EffectState>,
    },
    EffectChanged {
        effect: EffectId,
        before: Box<EffectState>,
        after: Box<EffectState>,
    },
    RelationCreated(RelationState),
    RelationRemoved {
        relation: RelationId,
        before: RelationState,
    },
    PriorityChanged {
        game: GameInstanceId,
        flow: FlowId,
        before: PriorityState,
        after: PriorityState,
    },
    TurnChanged {
        game: GameInstanceId,
        flow: FlowId,
        before: TurnMachineState,
        after: TurnMachineState,
    },
    CombatChanged {
        game: GameInstanceId,
        flow: FlowId,
        before: Option<vizier_core::Shared<CombatState>>,
        after: Option<vizier_core::Shared<CombatState>>,
    },
    PendingTriggersChanged {
        game: GameInstanceId,
        flow: FlowId,
        before: VecDeque<PendingTrigger>,
        after: VecDeque<PendingTrigger>,
    },
    StackResolvingChanged {
        game: GameInstanceId,
        flow: FlowId,
        before: Option<ObjectId>,
        after: Option<ObjectId>,
        observed_start: Option<Timestamp>,
        observed_draw_floor: Option<u32>,
        /// Targets that are illegal as `after` begins to resolve.
        illegal_slots: Vec<u32>,
    },
    FlowStatusChanged {
        game: GameInstanceId,
        flow: FlowId,
        before: FlowStatus,
        after: FlowStatus,
    },
    ExecutionChanged {
        game: GameInstanceId,
        before: Box<ExecutionState>,
        after: Box<ExecutionState>,
    },
    SchedulerChanged {
        before: FlowScheduler,
        after: FlowScheduler,
    },
    MatchStatusChanged {
        before: MatchStatus,
        after: MatchStatus,
    },
}

/// Applies one committed event atomically through the canonical state reducer.
///
/// # Errors
///
/// Returns an error when event metadata is stale, a mutation precondition does
/// not match, an arena identity differs, arithmetic overflows, or the resulting
/// state fails structural validation. The input state is unchanged on error.
pub fn apply_committed_event(
    state: &mut MagicState,
    event: &CommittedEvent,
) -> Result<(), EventApplyError> {
    journal::apply_batch(state, std::slice::from_ref(event))
}

/// Applies one complete command transaction atomically through the canonical
/// state reducer.
///
/// All events in the slice share one transaction identity. Event sequences
/// advance within the private transaction, while the public revision,
/// transaction cursor, and timestamp advance exactly once after the final
/// event validates.
///
/// # Errors
///
/// Returns an error when the batch is empty, event metadata is stale, a
/// mutation fails, or the resulting committed state is invalid. The input
/// state is unchanged on error.
pub fn apply_committed_batch(
    state: &mut MagicState,
    events: &[CommittedEvent],
) -> Result<(), EventApplyError> {
    journal::apply_batch(state, events)
}

pub fn apply_committed_batch_production(
    state: &mut MagicState,
    events: &[CommittedEvent],
) -> Result<(), EventApplyError> {
    journal::apply_batch_production(state, events)
}

pub fn apply_committed_batch_pinned(
    state: &mut MagicState,
    events: &[CommittedEvent],
    catalog: &vizier_content_magic::DefinitionCatalog,
) -> Result<(), EventApplyError> {
    journal::apply_batch_pinned(state, events, catalog)
}

fn validate_event_cursor(
    state: &MagicState,
    event: &CommittedEvent,
) -> Result<(), EventApplyError> {
    if event.sequence != state.next_event || event.provenance.transaction != state.next_transaction
    {
        Err(EventApplyError::StaleEvent)
    } else if let MagicEventKind::StackResolvingChanged {
        after,
        observed_start,
        observed_draw_floor,
        ..
    } = &event.kind
        && (observed_start.is_some() || observed_draw_floor.is_some())
        && event.provenance.source != super::RulesSource::Rule(super::SEMANTIC_SETUP_RULE)
        // A resolution that waited for an event body goes on from its start.
        && !after.is_some_and(|object| waiting_resolution(state, object).is_some())
    {
        Err(EventApplyError::Precondition)
    } else if let MagicEventKind::ObjectKnowledgeGranted { viewer, .. } = &event.kind
        && event.visibility != VisibilityScope::Players(vec![*viewer])
    {
        Err(EventApplyError::InvalidVisibility)
    } else if !valid_event_visibility(state, &event.visibility) {
        Err(EventApplyError::InvalidVisibility)
    } else {
        Ok(())
    }
}

/// The spell or ability that goes on after an event body. The body can make its
/// owner leave the game, and its last known information then stands for it
/// (rules 608.2m and 800.4a).
fn waiting_resolution(state: &MagicState, object: ObjectId) -> Option<super::ObjectReference> {
    let resolves =
        |role: &ObjectRole| matches!(role, ObjectRole::Spell(_) | ObjectRole::StackAbility(_));
    if let Some(row) = state.objects().get(object) {
        return resolves(&row.role).then_some(super::ObjectReference::Live(object));
    }
    let known = state.last_known.latest_for(object)?;
    resolves(&state.last_known.get(known)?.object.role)
        .then_some(super::ObjectReference::LastKnown(known))
}

fn valid_event_visibility(state: &MagicState, visibility: &VisibilityScope) -> bool {
    let VisibilityScope::Players(players) = visibility else {
        return true;
    };
    !players.is_empty()
        && players.windows(2).all(|pair| pair[0] < pair[1])
        && players.iter().all(|player| {
            state
                .participants
                .seats
                .iter()
                .any(|seat| seat.player == *player)
        })
}

fn advance_event_cursor(
    state: &mut MagicState,
    event: &CommittedEvent,
) -> Result<(), EventApplyError> {
    state.next_event = EventSeq(
        event
            .sequence
            .0
            .checked_add(1)
            .ok_or(EventApplyError::CursorOverflow)?,
    );
    Ok(())
}

fn commit_transaction_cursor(
    state: &mut MagicState,
    transaction: super::TransactionId,
) -> Result<(), EventApplyError> {
    if state.next_transaction != transaction {
        return Err(EventApplyError::StaleEvent);
    }
    state.revision = StateRevision(
        state
            .revision
            .0
            .checked_add(1)
            .ok_or(EventApplyError::CursorOverflow)?,
    );
    state.next_transaction = super::TransactionId(
        state
            .next_transaction
            .0
            .checked_add(1)
            .ok_or(EventApplyError::CursorOverflow)?,
    );
    state.next_timestamp = Timestamp(
        state
            .next_timestamp
            .0
            .checked_add(1)
            .ok_or(EventApplyError::CursorOverflow)?,
    );
    Ok(())
}

fn chain_hash(previous: Hash256, event: &CommittedEvent) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-mtg-complete-event-chain-v5");
    hash.hash(previous);
    super::event_hash::hash_committed_event(&mut hash, event);
    hash.finish()
}

fn mutate_speed(
    state: &mut MagicState,
    game: GameInstanceId,
    player: PlayerId,
    before: &super::PlayerSpeed,
    after: &super::PlayerSpeed,
) -> Result<(), EventApplyError> {
    if !before.is_valid() || !after.is_valid() {
        return Err(EventApplyError::Precondition);
    }
    mutate_player(state, game, player, |value| {
        replace_checked(&mut value.speed, before, after)
    })
}

fn apply_event_kind(
    state: &mut MagicState,
    kind: &MagicEventKind,
    event: EventSeq,
) -> Result<(), EventApplyError> {
    indexes::invalidate_for_event(state, kind);
    match kind {
        MagicEventKind::PriorityChanged {
            game,
            flow,
            before,
            after,
        } => mutate_flow(state, *game, *flow, |value| {
            replace_checked(&mut value.priority, before, after)
        }),
        MagicEventKind::TurnChanged {
            game,
            flow,
            before,
            after,
        } => apply_turn_change(state, *game, *flow, before, after),
        MagicEventKind::CombatChanged {
            game,
            flow,
            before,
            after,
        } => mutate_flow(state, *game, *flow, |value| {
            validate_combat_history(before.as_deref(), after.as_deref())?;
            if value.combat != *before {
                return Err(EventApplyError::Precondition);
            }
            value.combat.clone_from(after);
            Ok(())
        }),
        MagicEventKind::StackResolvingChanged {
            game,
            flow,
            before,
            after,
            observed_start,
            observed_draw_floor,
            illegal_slots,
        } => change_resolving(
            state,
            *game,
            *flow,
            *before,
            *after,
            (*observed_start, *observed_draw_floor),
            illegal_slots,
        ),
        MagicEventKind::PendingTriggersChanged {
            game,
            flow,
            before,
            after,
        } => trigger::replace_pending(state, *game, *flow, before, after),
        MagicEventKind::RulesHistoryChanged {
            game,
            before,
            after,
        } => replace_checked(
            &mut state
                .instances
                .get_mut(*game)
                .ok_or(EventApplyError::UnknownGame)?
                .rules_history,
            before,
            after,
        ),
        MagicEventKind::RulesHistoryAppended { game, added } => {
            if added.is_empty()
                || added
                    .iter()
                    .any(|fact| matches!(fact.kind, super::HistoryFactKind::TurnEnded { .. }))
            {
                return Err(EventApplyError::Precondition);
            }
            let history = &mut state
                .instances
                .get_mut(*game)
                .ok_or(EventApplyError::UnknownGame)?
                .rules_history;
            history.facts.extend(added.iter().cloned());
            Ok(())
        }
        MagicEventKind::ManaChanged { .. }
        | MagicEventKind::LifeChanged { .. }
        | MagicEventKind::TurnUsageChanged { .. } => apply_player_mutation(state, kind),
        MagicEventKind::DamageDealt(_)
        | MagicEventKind::CardsDrawn { .. }
        | MagicEventKind::ZoneChanged(_)
        | MagicEventKind::ObjectCreated { .. } => apply_object_event_kind(state, kind, event),
        value
        @ (MagicEventKind::PermanentChanged { .. } | MagicEventKind::DamageChanged { .. }) => {
            apply_object_mutation(state, value)
        }
        MagicEventKind::EffectCreated(effect) => create_effect(state, effect),
        MagicEventKind::EffectRemoved { effect, before } => remove_effect(state, *effect, before),
        _ => apply_rare_event_kind(state, kind, event),
    }
}

#[cold]
#[inline(never)]
fn apply_rare_event_kind(
    state: &mut MagicState,
    kind: &MagicEventKind,
    event: EventSeq,
) -> Result<(), EventApplyError> {
    match kind {
        MagicEventKind::DungeonProgressChanged { .. }
        | MagicEventKind::OpeningHandChanged { .. }
        | MagicEventKind::FailedDrawAttemptsChanged { .. }
        | MagicEventKind::ParticipationChanged { .. }
        | MagicEventKind::PlayerCounterChanged { .. } => apply_player_mutation(state, kind),
        MagicEventKind::RegionShuffled(_)
        | MagicEventKind::RegionReordered(_)
        | MagicEventKind::RegionRandomSelection(_)
        | MagicEventKind::RandomOutcome(_)
        | MagicEventKind::ObjectCoinFlip(_)
        | MagicEventKind::CalledCoinFlip(_) => apply_object_event_kind(state, kind, event),
        value @ (MagicEventKind::CopyStateChanged { .. }
        | MagicEventKind::FaceStateChanged { .. }
        | MagicEventKind::StackChoicesChanged { .. }
        | MagicEventKind::SpellControllerChanged { .. }) => apply_object_mutation(state, value),
        MagicEventKind::ObjectCounterChanged {
            object,
            kind,
            before,
            after,
            ..
        } => {
            let timestamp = state.next_timestamp;
            let object = state
                .objects_mut()
                .get_mut(*object)
                .ok_or(EventApplyError::UnknownObject)?;
            mutate_counter(&mut object.counters, *kind, *before, *after)?;
            super::keyword_counter_stamps::apply_change(
                &mut object.keyword_counter_stamps,
                *kind,
                *before,
                *after,
                timestamp,
            );
            Ok(())
        }
        MagicEventKind::EffectChanged {
            effect,
            before,
            after,
        } => change_effect(state, *effect, before, after),
        MagicEventKind::RelationCreated(relation) => create_relation(state, relation),
        MagicEventKind::RelationRemoved { relation, before } => {
            remove_relation(state, *relation, before)
        }
        MagicEventKind::PlayerDesignationsChanged { .. }
        | MagicEventKind::ObjectDesignationsChanged { .. } => {
            designation::apply(state, kind).map(|_| ())
        }
        MagicEventKind::RoomFullyUnlocked { .. } => room::validate(state, kind),
        MagicEventKind::RoomDoorsUnlocked { .. } => room::apply_unlock(state, kind),
        MagicEventKind::EvidenceCollected { .. } => collect_evidence::validate(state, kind),
        MagicEventKind::Surveilled {
            game,
            player,
            requested,
            looked,
        } => {
            if looked > requested {
                return Err(EventApplyError::Precondition);
            }
            state
                .instances
                .get(*game)
                .and_then(|instance| instance.players.get(player))
                .ok_or(EventApplyError::UnknownPlayer)?;
            Ok(())
        }
        MagicEventKind::KeywordActionPerformed { game, player, .. } => {
            state
                .instances
                .get(*game)
                .and_then(|instance| instance.players.get(player))
                .ok_or(EventApplyError::UnknownPlayer)?;
            Ok(())
        }
        MagicEventKind::CardsLookedAt {
            game,
            player,
            count,
        } => {
            if *count == 0 {
                return Err(EventApplyError::Precondition);
            }
            state
                .instances
                .get(*game)
                .and_then(|instance| instance.players.get(player))
                .ok_or(EventApplyError::UnknownPlayer)?;
            Ok(())
        }
        MagicEventKind::InherentAbilityRemoved { object } => {
            super::speed::remove_ability(state, object)
        }
        MagicEventKind::SpeedChanged {
            game,
            player,
            before,
            after,
        } => mutate_speed(state, *game, *player, before, after),
        MagicEventKind::ObjectsMerged {
            target,
            over,
            spell,
        } => super::mutated_components::apply(state, *target, *over, spell),
        MagicEventKind::ObjectInformationCaptured(snapshot) => {
            super::object_information::apply(state, snapshot, event)
        }
        MagicEventKind::GameInstanceCreated(_)
        | MagicEventKind::GameInstanceStatusChanged { .. } => subgame::apply(state, kind, event),
        MagicEventKind::TeamParticipationChanged {
            game,
            team,
            before,
            after,
        } => mutate_team(state, *game, *team, |value| {
            replace_checked(&mut value.participation, before, after)
        }),
        MagicEventKind::ComponentOwnerChanged {
            component,
            before,
            after,
        } => apply_component_owner_change(state, *component, *before, *after),
        MagicEventKind::CardSpecialized(change) => super::specialized_card::apply(state, *change),
        MagicEventKind::ObjectKnowledgeGranted {
            game,
            viewer,
            grants,
            ..
        } => grant_object_knowledge(state, *game, *viewer, grants),
        MagicEventKind::TeamCounterChanged {
            game,
            team,
            kind,
            before,
            after,
        } => {
            let counters = &mut state
                .instances
                .get_mut(*game)
                .and_then(|instance| instance.teams.get_mut(team))
                .ok_or(EventApplyError::UnknownTeam)?
                .counters;
            mutate_counter(counters, *kind, *before, *after)
        }
        MagicEventKind::RegenerationShieldUsed { effect, before } => {
            super::regeneration_receipt::apply(state, *effect, before)
        }
        MagicEventKind::DayNightChanged {
            game,
            before,
            after,
        } => {
            if *after == super::DayNight::Neither {
                return Err(EventApplyError::IdentityMismatch);
            }
            let instance = state
                .instances
                .get_mut(*game)
                .ok_or(EventApplyError::UnknownGame)?;
            replace_checked(&mut instance.day_night, before, after)
        }
        MagicEventKind::FlowStatusChanged {
            game,
            flow,
            before,
            after,
        } => mutate_flow(state, *game, *flow, |value| {
            replace_checked(&mut value.status, before, after)
        }),
        MagicEventKind::ExecutionChanged {
            game,
            before,
            after,
        } => {
            let execution = &mut state
                .instances
                .get_mut(*game)
                .ok_or(EventApplyError::UnknownGame)?
                .execution;
            replace_checked(execution, before, after)
        }
        MagicEventKind::SchedulerChanged { before, after } => {
            replace_checked(&mut state.scheduler, before, after)
        }
        MagicEventKind::MatchStatusChanged { before, after } => {
            replace_checked(&mut state.status, before, after)
        }
        _ => unreachable!("hot event handled in apply_event_kind"),
    }
}

#[inline(never)]
fn apply_player_mutation(
    state: &mut MagicState,
    kind: &MagicEventKind,
) -> Result<(), EventApplyError> {
    match kind {
        MagicEventKind::DungeonProgressChanged {
            game,
            player,
            before,
            after,
        } => super::dungeon_progress::apply(state, *game, *player, before, after),
        MagicEventKind::OpeningHandChanged {
            game,
            player,
            before,
            after,
        } => {
            if !before.permits(*after) {
                return Err(EventApplyError::Precondition);
            }
            mutate_player(state, *game, *player, |value| {
                replace_copy_checked(&mut value.opening_hand, *before, *after)
            })
        }
        MagicEventKind::ManaChanged {
            game,
            player,
            before,
            after,
        } => {
            if before == after {
                let current = state
                    .instances
                    .get(*game)
                    .and_then(|instance| instance.players.get(player))
                    .ok_or(EventApplyError::UnknownPlayer)?;
                return if current.mana == *before {
                    Ok(())
                } else {
                    Err(EventApplyError::Precondition)
                };
            }
            mutate_player(state, *game, *player, |value| {
                replace_checked(&mut value.mana, before, after)
            })
        }
        MagicEventKind::LifeChanged {
            game,
            player,
            before,
            after,
        } => {
            if before == after {
                let current = state
                    .instances
                    .get(*game)
                    .and_then(|instance| instance.players.get(player))
                    .ok_or(EventApplyError::UnknownPlayer)?;
                return if current.life == *before {
                    Ok(())
                } else {
                    Err(EventApplyError::Precondition)
                };
            }
            mutate_player(state, *game, *player, |value| {
                replace_copy_checked(&mut value.life, *before, *after)
            })
        }
        MagicEventKind::TurnUsageChanged {
            game,
            player,
            before,
            after,
        } => {
            if before == after {
                let current = state
                    .instances
                    .get(*game)
                    .and_then(|instance| instance.players.get(player))
                    .ok_or(EventApplyError::UnknownPlayer)?;
                return if current.turn_usage == *before {
                    Ok(())
                } else {
                    Err(EventApplyError::Precondition)
                };
            }
            mutate_player(state, *game, *player, |value| {
                replace_checked(&mut value.turn_usage, before, after)
            })
        }
        MagicEventKind::FailedDrawAttemptsChanged {
            game,
            player,
            before,
            after,
        } => mutate_player(state, *game, *player, |value| {
            replace_copy_checked(&mut value.failed_draw_attempts, *before, *after)
        }),
        MagicEventKind::ParticipationChanged {
            game,
            player,
            before,
            after,
        } => mutate_player(state, *game, *player, |value| {
            replace_checked(&mut value.participation, before, after)
        }),
        MagicEventKind::PlayerCounterChanged {
            game,
            player,
            kind,
            before,
            after,
        } => mutate_player(state, *game, *player, |value| {
            mutate_counter(&mut value.counters, *kind, *before, *after)
        }),
        _ => unreachable!("player mutation dispatched by event kind"),
    }
}

fn apply_object_designations(
    state: &mut MagicState,
    object: ObjectId,
    before: &super::SharedDesignationSet,
    after: &super::SharedDesignationSet,
) -> Result<(), EventApplyError> {
    let is_combat_history = |d: &super::DesignationState| {
        matches!(
            d.kind,
            super::COULD_ATTACK
                | super::DECLARED_DEFENDER
                | super::ATTACKED_PLAYER
                | super::BLOCKED_SINCE_UPKEEP_DESIGNATION
                | super::BLOCKED_THIS_TURN_DESIGNATION
        )
    };
    let only_combat_history_diff = (after.len() >= before.len()
        && after[..before.len()] == before[..]
        && after[before.len()..].iter().all(is_combat_history))
        || (before.len() >= after.len()
            && before[..after.len()] == after[..]
            && before[after.len()..].iter().all(is_combat_history));
    let designations = if only_combat_history_diff {
        &mut state
            .objects_mut()
            .get_mut_markers_only(object)
            .ok_or(EventApplyError::UnknownObject)?
            .designations
    } else {
        &mut state
            .objects_mut()
            .get_mut(object)
            .ok_or(EventApplyError::UnknownObject)?
            .designations
    };
    super::exile_record::replace_beside_record(designations, before, after)
}

#[inline(never)]
fn apply_object_mutation(
    state: &mut MagicState,
    kind: &MagicEventKind,
) -> Result<(), EventApplyError> {
    match kind {
        MagicEventKind::PermanentChanged {
            object,
            before,
            after,
            tapped_by,
        } => {
            if let Some(player) = tapped_by {
                let game = state
                    .objects()
                    .get(*object)
                    .ok_or(EventApplyError::UnknownObject)?
                    .game;
                if before.tapped
                    || !after.tapped
                    || before.phased_out
                    || after.phased_out
                    || !state
                        .instances
                        .get(game)
                        .is_some_and(|instance| instance.players.contains_key(player))
                {
                    return Err(EventApplyError::Precondition);
                }
            }
            mutate_permanent(state, *object, before, after)
        }
        MagicEventKind::CopyStateChanged {
            object,
            before,
            after,
        } => mutate_copy_state(state, *object, before.as_deref(), after.as_deref()),
        MagicEventKind::FaceStateChanged {
            object,
            before,
            after,
        } => mutate_face_state(state, *object, before, after),
        MagicEventKind::StackChoicesChanged {
            object,
            before,
            after,
        } => mutate_stack_choices(state, *object, before, after),
        MagicEventKind::SpellControllerChanged {
            object,
            before,
            after,
        } => mutate_spell_controller(state, *object, *before, *after),
        MagicEventKind::DamageChanged {
            object,
            before,
            after,
        } => mutate_damage(state, *object, before, after),
        _ => unreachable!("object mutation dispatcher received another event"),
    }
}

fn grant_object_knowledge(
    state: &mut MagicState,
    game: GameInstanceId,
    viewer: PlayerId,
    grants: &[ObjectKnowledgeGrant],
) -> Result<(), EventApplyError> {
    if grants.is_empty() {
        return Err(EventApplyError::Precondition);
    }
    let knowledge = state
        .instances
        .get_mut(game)
        .ok_or(EventApplyError::UnknownGame)?
        .knowledge
        .viewers
        .get_mut(&viewer)
        .ok_or(EventApplyError::UnknownPlayer)?;
    knowledge.object_grants.extend_from_slice(grants);
    Ok(())
}

#[inline(never)]
fn apply_object_event_kind(
    state: &mut MagicState,
    kind: &MagicEventKind,
    event: EventSeq,
) -> Result<(), EventApplyError> {
    match kind {
        MagicEventKind::RegionShuffled(shuffle) => apply_region_shuffle(state, shuffle),
        MagicEventKind::RegionReordered(reorder) => apply_region_reorder(state, reorder),
        MagicEventKind::RegionRandomSelection(selection) => {
            apply_region_random_selection(state, selection)
        }
        MagicEventKind::RandomOutcome(outcome) => apply_random_outcome(state, outcome),
        MagicEventKind::ObjectCoinFlip(outcome) => {
            if outcome.random.game != state.active_game_id()
                || outcome.random.draw.domain != 2
                || outcome.ordinal >= vizier_rules::MAXIMUM_BOUNDED_ITEMS
                || state.instances.get(outcome.random.game)
                    .is_none_or(|game| !game.players.contains_key(&outcome.player))
                || !state.active_object(outcome.object).is_some_and(|object| {
                    matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
                })
            {
                return Err(EventApplyError::InvalidRandomOutcome);
            }
            apply_random_outcome(state, &outcome.random)
        }
        MagicEventKind::CalledCoinFlip(outcome) => {
            if outcome.random.game != state.active_game_id()
                || outcome.random.draw.domain != 2
                || outcome.ordinal == 0
                || !state
                    .active_instance()
                    .players
                    .contains_key(&outcome.player)
            {
                return Err(EventApplyError::InvalidRandomOutcome);
            }
            apply_random_outcome(state, &outcome.random)
        }
        MagicEventKind::DamageDealt(damage) => apply_damage(state, event, damage),
        MagicEventKind::CardsDrawn {
            game,
            player,
            cards,
        } => apply_cards_drawn(state, *game, *player, cards),
        MagicEventKind::ZoneChanged(batch) => {
            apply_zone_change_batch_in_event(state, batch).map_err(EventApplyError::Zone)
        }
        MagicEventKind::ObjectCreated { object, placement } => {
            create_object(state, object, *placement)
        }
        _ => unreachable!("object event kind"),
    }
}

fn apply_component_owner_change(
    state: &mut MagicState,
    component: CardComponentId,
    before: ComponentOwner,
    after: ComponentOwner,
) -> Result<(), EventApplyError> {
    let owner = &mut Arc::make_mut(&mut state.components)
        .get_mut(component)
        .ok_or(EventApplyError::UnknownComponent)?
        .owner;
    replace_copy_checked(owner, before, after)
}

fn mutate_player(
    state: &mut MagicState,
    game: GameInstanceId,
    player: PlayerId,
    mutate: impl FnOnce(&mut super::PlayerState) -> Result<(), EventApplyError>,
) -> Result<(), EventApplyError> {
    let player = state
        .instances
        .get_mut(game)
        .and_then(|instance| instance.players.get_mut(&player))
        .ok_or(EventApplyError::UnknownPlayer)?;
    mutate(player)
}

fn mutate_team(
    state: &mut MagicState,
    game: GameInstanceId,
    team: TeamId,
    mutate: impl FnOnce(&mut super::TeamState) -> Result<(), EventApplyError>,
) -> Result<(), EventApplyError> {
    let team = state
        .instances
        .get_mut(game)
        .and_then(|instance| instance.teams.get_mut(&team))
        .ok_or(EventApplyError::UnknownTeam)?;
    mutate(team)
}

fn change_resolving(
    state: &mut MagicState,
    game: GameInstanceId,
    flow: FlowId,
    before: Option<ObjectId>,
    after: Option<ObjectId>,
    (observed_start, observed_draw_floor): (Option<Timestamp>, Option<u32>),
    illegal_slots: &[u32],
) -> Result<(), EventApplyError> {
    let instance = state
        .instances
        .get(game)
        .ok_or(EventApplyError::UnknownFlow)?;
    let flow_state = instance
        .flows
        .get(flow)
        .ok_or(EventApplyError::UnknownFlow)?;
    let current = &flow_state.stack.resolving;
    let incarnation = current
        .as_ref()
        .map(|reference| {
            super::object_information::incarnation(state, reference)
                .ok_or(EventApplyError::Precondition)
        })
        .transpose()?;
    if incarnation != before
        || observed_start.is_some_and(|start| after.is_none() || start > state.next_timestamp)
        || observed_draw_floor.is_some() != observed_start.is_some()
    {
        return Err(EventApplyError::Precondition);
    }
    let started_at = after.map(|_| observed_start.unwrap_or(state.next_timestamp));
    let draw_floor = after.map(|object| {
        observed_draw_floor.unwrap_or_else(|| {
            let player = state.objects().get(object).and_then(|row| match &row.role {
                ObjectRole::StackAbility(ability) => Some(ability.controller),
                ObjectRole::Spell(spell) => Some(spell.controller),
                ObjectRole::ZoneCard
                | ObjectRole::Permanent(_)
                | ObjectRole::InherentAbility(_)
                | ObjectRole::Emblem { .. } => None,
            });
            player.map_or(0, |player| {
                instance
                    .rules_history
                    .facts
                    .iter()
                    .filter(|fact| fact.flow == flow && fact.turn == flow_state.turn.turn)
                    .filter_map(|fact| match fact.kind {
                        super::HistoryFactKind::Drew {
                            player: drew,
                            ordinal,
                            ..
                        } if drew == player => Some(ordinal),
                        _ => None,
                    })
                    .max()
                    .unwrap_or(0)
            })
        })
    });
    let reference = after
        .map(|object| {
            if observed_start.is_none() || state.objects().get(object).is_some() {
                return Ok(super::ObjectReference::Live(object));
            }
            waiting_resolution(state, object).ok_or(EventApplyError::UnknownObject)
        })
        .transpose()?;
    mutate_flow(state, game, flow, |value| {
        value.stack.resolving = reference;
        value.stack.resolving_since = started_at;
        value.stack.resolving_draw_floor = draw_floor;
        value.stack.illegal_slots = after.map_or_else(Vec::new, |_| illegal_slots.to_vec());
        Ok(())
    })
}

fn apply_turn_change(
    state: &mut MagicState,
    game: GameInstanceId,
    flow: FlowId,
    before: &TurnMachineState,
    after: &TurnMachineState,
) -> Result<(), EventApplyError> {
    mutate_flow(state, game, flow, |value| {
        replace_checked(&mut value.turn, before, after)
    })?;
    if let Some(instance) = state.instances.get_mut(game) {
        super::player_control::apply(instance, before, after);
    }
    super::forecast_reveal::expire(state, game, flow, before, after);
    Ok(())
}

fn mutate_flow(
    state: &mut MagicState,
    game: GameInstanceId,
    flow: FlowId,
    mutate: impl FnOnce(&mut super::GameFlowState) -> Result<(), EventApplyError>,
) -> Result<(), EventApplyError> {
    let flow = state
        .instances
        .get_mut(game)
        .and_then(|instance| instance.flows.get_mut(flow))
        .ok_or(EventApplyError::UnknownFlow)?;
    mutate(flow)
}

fn mutate_permanent(
    state: &mut MagicState,
    object: ObjectId,
    before: &PermanentState,
    after: &PermanentState,
) -> Result<(), EventApplyError> {
    super::object_information::validate_phase_change(state, object, before, after)?;
    let tap_or_attack_only = before.base_controller == after.base_controller
        && before.controlled_since == after.controlled_since
        && before.phased_out == after.phased_out
        && before.battlefield_timestamp == after.battlefield_timestamp
        && before.damage == after.damage;
    let object = if tap_or_attack_only {
        state
            .objects_mut()
            .get_mut_unchanged(object)
            .ok_or(EventApplyError::UnknownObject)?
    } else {
        state
            .objects_mut()
            .get_mut(object)
            .ok_or(EventApplyError::UnknownObject)?
    };
    let ObjectRole::Permanent(permanent) = &mut object.role else {
        return Err(EventApplyError::WrongObjectRole);
    };
    replace_checked(permanent, before, after)
}

fn mutate_copy_state(
    state: &mut MagicState,
    object: ObjectId,
    before: Option<&CopyState>,
    after: Option<&CopyState>,
) -> Result<(), EventApplyError> {
    let object = state
        .objects_mut()
        .get_mut(object)
        .ok_or(EventApplyError::UnknownObject)?;
    let super::Representation::CardLike(card_like) = &mut object.representation else {
        return Err(EventApplyError::WrongObjectRole);
    };
    let current = card_like.copy.as_deref().cloned();
    if current.as_ref() != before || before == after {
        return Err(EventApplyError::Precondition);
    }
    // A later copy effect leaves a token copy its two faces.
    let two_faces = card_like
        .copy
        .as_ref()
        .is_some_and(|copy| copy.other_face.is_some());
    card_like.copy = after.cloned().map(Box::new);
    if two_faces && let Some(copy) = &mut card_like.copy {
        super::keep_both_faces(copy);
    }
    Ok(())
}

fn mutate_face_state(
    state: &mut MagicState,
    object: ObjectId,
    before: &FaceState,
    after: &FaceState,
) -> Result<(), EventApplyError> {
    let object = state
        .objects_mut()
        .get_mut(object)
        .ok_or(EventApplyError::UnknownObject)?;
    let super::Representation::CardLike(card_like) = &mut object.representation else {
        return Err(EventApplyError::WrongObjectRole);
    };
    replace_checked(&mut card_like.face, before, after)?;
    // A token copy that turns over shows the values of its other face.
    if before.orientation != after.orientation
        && let Some(copy) = &mut card_like.copy
    {
        super::turn_over(copy);
    }
    Ok(())
}

fn mutate_stack_choices(
    state: &mut MagicState,
    object: ObjectId,
    before: &StackChoices,
    after: &StackChoices,
) -> Result<(), EventApplyError> {
    let object = state
        .objects_mut()
        .get_mut(object)
        .ok_or(EventApplyError::UnknownObject)?;
    let choices = match &mut object.role {
        ObjectRole::Spell(spell) => &mut spell.choices,
        ObjectRole::StackAbility(ability) => &mut ability.choices,
        ObjectRole::ZoneCard
        | ObjectRole::Permanent(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => {
            return Err(EventApplyError::WrongObjectRole);
        }
    };
    if choices != before || before == after {
        return Err(EventApplyError::Precondition);
    }
    *choices = after.clone();
    Ok(())
}

fn mutate_spell_controller(
    state: &mut MagicState,
    object: ObjectId,
    before: PlayerId,
    after: PlayerId,
) -> Result<(), EventApplyError> {
    let object = state
        .objects_mut()
        .get_mut(object)
        .ok_or(EventApplyError::UnknownObject)?;
    let ObjectRole::Spell(spell) = &mut object.role else {
        return Err(EventApplyError::WrongObjectRole);
    };
    if spell.controller != before || before == after {
        return Err(EventApplyError::Precondition);
    }
    spell.controller = after;
    Ok(())
}

fn mutate_damage(
    state: &mut MagicState,
    object: ObjectId,
    before: &DamageState,
    after: &DamageState,
) -> Result<(), EventApplyError> {
    let object = state
        .objects_mut()
        .get_mut(object)
        .ok_or(EventApplyError::UnknownObject)?;
    let ObjectRole::Permanent(permanent) = &mut object.role else {
        return Err(EventApplyError::WrongObjectRole);
    };
    replace_checked(&mut permanent.damage, before, after)
}

fn mutate_counter(
    counters: &mut super::CounterBag,
    kind: CounterKindId,
    before: GameInt,
    after: GameInt,
) -> Result<(), EventApplyError> {
    if counters.get(&kind).copied().unwrap_or(GameInt::ZERO) != before {
        return Err(EventApplyError::Precondition);
    }
    if after == GameInt::ZERO {
        counters.remove(&kind);
    } else {
        counters.insert(kind, after);
    }
    Ok(())
}

fn create_effect(state: &mut MagicState, effect: &EffectState) -> Result<(), EventApplyError> {
    let id = state
        .effects_mut()
        .insert(effect.clone())
        .map_err(|_| EventApplyError::Arena)?;
    if id != effect.id {
        return Err(EventApplyError::IdentityMismatch);
    }
    state.proposal_effect_created(effect);
    state.conditional_duration_effect_created(effect);
    state.created_watcher_effect_created(effect);
    Ok(())
}

pub(super) fn remove_effect(
    state: &mut MagicState,
    effect: EffectId,
    before: &EffectState,
) -> Result<(), EventApplyError> {
    if state.effects().get(effect) != Some(before) {
        return Err(EventApplyError::Precondition);
    }
    state
        .effects_mut()
        .remove(effect)
        .map_err(|_| EventApplyError::Arena)?;
    state.proposal_effect_removed(before);
    state.conditional_duration_effect_removed(before);
    state.created_watcher_effect_removed(before);
    Ok(())
}

fn change_effect(
    state: &mut MagicState,
    effect: EffectId,
    before: &EffectState,
    after: &EffectState,
) -> Result<(), EventApplyError> {
    let current = state
        .effects_mut()
        .get_mut(effect)
        .ok_or(EventApplyError::Arena)?;
    if current != before || after.id != effect || after.game != before.game {
        return Err(EventApplyError::Precondition);
    }
    *current = after.clone();
    state.proposal_effect_changed(before, after);
    state.conditional_duration_effect_changed(before, after);
    state.created_watcher_effect_changed(before, after);
    Ok(())
}

fn create_relation(
    state: &mut MagicState,
    relation: &RelationState,
) -> Result<(), EventApplyError> {
    let id = state
        .relations_mut()
        .insert(relation.clone())
        .map_err(|_| EventApplyError::Arena)?;
    (id == relation.id)
        .then_some(())
        .ok_or(EventApplyError::IdentityMismatch)
}

fn remove_relation(
    state: &mut MagicState,
    relation: RelationId,
    before: &RelationState,
) -> Result<(), EventApplyError> {
    if state.relations().get(relation) != Some(before) {
        return Err(EventApplyError::Precondition);
    }
    state
        .relations_mut()
        .remove(relation)
        .map(|_| ())
        .map_err(|_| EventApplyError::Arena)
}

fn validate_combat_history(
    before: Option<&CombatState>,
    after: Option<&CombatState>,
) -> Result<(), EventApplyError> {
    if after.is_some_and(|after| {
        !after.preserves_attack_history(before) || !after.preserves_blocker_history(before)
    }) {
        return Err(EventApplyError::State(StateValidationError::InvalidCombat));
    }
    Ok(())
}

fn replace_checked<T: Clone + PartialEq>(
    current: &mut T,
    before: &T,
    after: &T,
) -> Result<(), EventApplyError> {
    if current != before {
        return Err(EventApplyError::Precondition);
    }
    current.clone_from(after);
    Ok(())
}

fn replace_copy_checked<T: Copy + PartialEq>(
    current: &mut T,
    before: T,
    after: T,
) -> Result<(), EventApplyError> {
    if *current != before {
        return Err(EventApplyError::Precondition);
    }
    *current = after;
    Ok(())
}

fn create_object(
    state: &mut MagicState,
    object: &ObjectState,
    placement: RegionPlacement,
) -> Result<(), EventApplyError> {
    // A copied trigger gets an occurrence identity without observing or queueing
    // another trigger. The creation event owns this allocation for replay/undo.
    let next_trigger = trigger::copied_occurrence_cursor(state, object)?;
    let outside_components = super::event_component_creation::outside(state, object)?;
    let id = state
        .objects_mut()
        .insert(object.clone())
        .map_err(|_| EventApplyError::Arena)?;
    if id != object.id {
        return Err(EventApplyError::IdentityMismatch);
    }
    super::add_membership(state, object, placement).map_err(EventApplyError::Zone)?;
    for (component, game, player) in outside_components {
        Arc::make_mut(&mut state.components)
            .get_mut(component)
            .expect("validated outside-game component")
            .current_object = Some(object.id);
        let outside = &mut state
            .instances
            .get_mut(game)
            .expect("validated component game")
            .players
            .get_mut(&player)
            .expect("validated component owner")
            .outside_game;
        let index = outside
            .iter()
            .position(|candidate| *candidate == component)
            .expect("validated outside-game membership");
        outside.remove(index);
    }
    state.next_trigger = next_trigger;
    Ok(())
}

fn apply_random_outcome(
    state: &mut MagicState,
    outcome: &RandomOutcomeEvent,
) -> Result<(), EventApplyError> {
    if state.instances.get(outcome.game).is_none()
        || state.rng != outcome.rng_before
        || outcome.draw.domain == 0
    {
        return Err(EventApplyError::InvalidRandomOutcome);
    }
    let mut rng = DeterministicRng::from_snapshot(outcome.rng_before);
    let draw = rng
        .uniform_index(outcome.draw.domain)
        .map_err(|_| EventApplyError::InvalidRandomOutcome)?;
    if draw != outcome.draw || rng.snapshot() != outcome.rng_after {
        return Err(EventApplyError::InvalidRandomOutcome);
    }
    state.rng = outcome.rng_after;
    Ok(())
}
