//! Owned typed interpreter state for checkpoints and work slices.

use std::collections::{BTreeMap, BTreeSet};

use vizier_content_magic::{AbilityDefId, TokenDefId};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{DurationKind, ScheduleBoundaryKind, ValueType};

use super::{EvaluatedProposal, ManaRequirement, ObjectLocation, ObjectReference, TargetRef};

#[path = "evaluation_validation.rs"]
mod validation;
pub use validation::{EvaluationError, evaluation_block_at};

impl EvaluationValue {
    #[must_use]
    pub const fn value_type(&self) -> ValueType {
        match self {
            Self::Bool(_) => ValueType::Bool,
            Self::CardName(_) => ValueType::CardName,
            Self::Color(_) | Self::PlayerColors(_) => ValueType::Color,
            Self::BasicLandType(_) => ValueType::BasicLandType,
            Self::DecisionOptions(_) | Self::CounterKindOptions(_) => ValueType::DecisionOptionSet,
            Self::CounterKind(_) => ValueType::CounterKind,
            Self::PendingChoice(kind) => kind.value_type(),
            Self::Int(_) => ValueType::Int,
            Self::Player(_) => ValueType::Player,
            Self::Ability(_) => ValueType::Ability,
            Self::Object(_) => ValueType::Object,
            Self::Region(_) => ValueType::Region,
            Self::TokenDefinition(_) => ValueType::Definition,
            Self::Duration(_) => ValueType::Duration,
            Self::ScheduleBoundary(_) => ValueType::ScheduleBoundary,
            Self::VoteDomain(_) => ValueType::VoteDomain,
            Self::EntryValueDomain(_) => ValueType::EntryValueDomain,
            Self::CapturedRule(_) => ValueType::CapturedRule,
            Self::CombatMembership(_) => ValueType::CombatMembership,
            Self::Target(_) => ValueType::Target,
            Self::TargetSet(_) => ValueType::TargetSet,
            Self::ObjectSet(_) => ValueType::ObjectSet,
            Self::PlayerSet(_) => ValueType::PlayerSet,
            Self::Subtype(_) | Self::CreatureType(_) | Self::CreatureTypes(_) => ValueType::Subtype,
            Self::DamageResult(_) | Self::ResolvedDamage(_) => ValueType::DamageResult,
        }
    }
}

impl EvaluationRegisterFile {
    #[must_use]
    pub fn new(verified_register_count: usize) -> Self {
        Self {
            values: vec![None; verified_register_count],
        }
    }

    #[must_use]
    pub fn get(&self, register: u16) -> Option<&EvaluationValue> {
        self.values.get(usize::from(register))?.as_ref()
    }

    pub fn insert(&mut self, register: u16, value: EvaluationValue) -> Option<EvaluationValue> {
        let index = usize::from(register);
        if index >= self.values.len() {
            self.values.resize_with(index + 1, || None);
        }
        self.values[index].replace(value)
    }

    pub fn remove(&mut self, register: u16) -> Option<EvaluationValue> {
        self.values.get_mut(usize::from(register))?.take()
    }
}

/// What has the counters of which a player chooses a kind (rule 122.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CounterHolder {
    Object(ObjectId),
    Player(PlayerId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvaluationValue {
    Bool(bool),
    CardName(vizier_content_magic::CardNameId),
    Color(super::Color),
    BasicLandType(vizier_content_magic::BasicLandType),
    DecisionOptions(vizier_rules::ScalarChoiceKind),
    CounterKindOptions(Option<CounterHolder>),
    CounterKind(super::CounterKindId),
    PendingChoice(vizier_rules::ScalarChoiceKind),
    Int(i64),
    Player(PlayerId),
    Ability(AbilityDefId),
    Object(ObjectReference),
    Region(ObjectLocation),
    TokenDefinition(TokenDefId),
    Duration(DurationKind),
    ScheduleBoundary(ScheduleBoundaryKind),
    EntryValueDomain(vizier_rules::EntryValueKind),
    VoteDomain(vizier_rules::VoteDomain),
    CapturedRule(vizier_rules::CapturedRuleKind),
    CombatMembership(vizier_rules::CombatMembershipKind),
    Target(TargetRef),
    TargetSet(Vec<TargetRef>),
    ObjectSet(Vec<ObjectReference>),
    PlayerSet(Vec<PlayerId>),
    Subtype(String),
    CreatureType(vizier_content_magic::SubtypeId),
    /// Public answers in turn order, before taking their union for a predicate.
    CreatureTypes(Vec<vizier_content_magic::SubtypeId>),
    /// One answer per completed player in APNAP order, including repeats.
    PlayerColors(Vec<super::Color>),
    DamageResult(u16),
    ResolvedDamage(DamageOutcome),
}

/// Facts captured when a damage proposal finishes, before later instructions
/// can change a recipient's life, characteristics or incarnation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamageOutcome {
    pub total: i64,
    pub recipients: Vec<DamageRecipientOutcome>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamageRecipientOutcome {
    pub target: TargetRef,
    pub amount: i64,
    pub bound: i64,
    /// The damage past lethal damage to a creature, or past the loyalty of a
    /// planeswalker (rule 120.10).
    pub excess: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationRegisterFile {
    pub values: Vec<Option<EvaluationValue>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationState {
    pub validated_targets: BTreeSet<u16>,
    pub invalid_registers: BTreeSet<u16>,
    pub captures: BTreeMap<u16, EvaluationValue>,
    pub invalid_captures: BTreeSet<u16>,
    pub remaining_work: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EvaluationBranch {
    Then,
    Else,
    Iteration,
    Simultaneous,
    ZoneMoveThen,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationBlockStep {
    pub instruction: u32,
    pub branch: EvaluationBranch,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationIteration {
    pub item: u16,
    pub values: Vec<EvaluationValue>,
    pub next: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvaluationGroup {
    Simultaneous {
        maximum: u16,
        effects: Vec<EvaluatedProposal>,
    },
    ZoneMoveThen {
        movement: super::EvaluatedZoneMove,
        effects: Vec<EvaluatedProposal>,
    },
}

pub type EvaluationFrame = vizier_engine::continuation::SequenceFrame<
    EvaluationBlockStep,
    EvaluationIteration,
    EvaluationGroup,
>;

pub type EvaluationCursor = vizier_engine::continuation::SequenceCursor<
    EvaluationBlockStep,
    EvaluationIteration,
    EvaluationGroup,
>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationContinuation {
    pub registers: EvaluationRegisterFile,
    pub state: EvaluationState,
    pub cursor: EvaluationCursor,
    pub failed: bool,
}

impl EvaluationContinuation {
    pub fn information_references(&self) -> impl Iterator<Item = &ObjectReference> {
        self.registers
            .values
            .iter()
            .flatten()
            .chain(self.state.captures.values())
            .chain(
                self.cursor
                    .frames
                    .iter()
                    .filter_map(|frame| frame.iteration.as_ref())
                    .flat_map(|iteration| &iteration.values),
            )
            .flat_map(|value| match value {
                EvaluationValue::Object(reference) => std::slice::from_ref(reference),
                EvaluationValue::ObjectSet(references) => references.as_slice(),
                _ => &[],
            })
    }

    /// Rebind information about an old incarnation without retargeting effects.
    /// Targets and grouped proposals keep their original mutation identities.
    pub fn try_map_information_references<E>(
        &mut self,
        mut map: impl FnMut(&mut ObjectReference) -> Result<(), E>,
    ) -> Result<(), E> {
        let values = self
            .registers
            .values
            .iter_mut()
            .flatten()
            .chain(self.state.captures.values_mut())
            .chain(
                self.cursor
                    .frames
                    .iter_mut()
                    .filter_map(|frame| frame.iteration.as_mut())
                    .flat_map(|iteration| &mut iteration.values),
            );
        for value in values {
            match value {
                EvaluationValue::Object(reference) => map(reference)?,
                EvaluationValue::ObjectSet(references) => {
                    for reference in references {
                        map(reference)?;
                    }
                }
                EvaluationValue::CardName(_)
                | EvaluationValue::Color(_)
                | EvaluationValue::BasicLandType(_)
                | EvaluationValue::CounterKindOptions(_)
                | EvaluationValue::CounterKind(_)
                | EvaluationValue::DecisionOptions(_)
                | EvaluationValue::PendingChoice(_)
                | EvaluationValue::Bool(_)
                | EvaluationValue::Int(_)
                | EvaluationValue::Player(_)
                | EvaluationValue::Ability(_)
                | EvaluationValue::Region(_)
                | EvaluationValue::TokenDefinition(_)
                | EvaluationValue::Duration(_)
                | EvaluationValue::ScheduleBoundary(_)
                | EvaluationValue::VoteDomain(_)
                | EvaluationValue::EntryValueDomain(_)
                | EvaluationValue::CapturedRule(_)
                | EvaluationValue::CombatMembership(_)
                | EvaluationValue::Target(_)
                | EvaluationValue::TargetSet(_)
                | EvaluationValue::PlayerSet(_)
                | EvaluationValue::Subtype(_)
                | EvaluationValue::CreatureType(_)
                | EvaluationValue::CreatureTypes(_)
                | EvaluationValue::PlayerColors(_)
                | EvaluationValue::DamageResult(_)
                | EvaluationValue::ResolvedDamage(_) => {}
            }
        }
        Ok(())
    }
}

/// Evaluated execution state bound to one program in the owner's pinned pack.
/// The enclosing decision or work record owns the game, source and revision fence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProgramEvaluation {
    pub splice_ordinal: Option<u32>,
    /// One-based position in the selected modes, including repeated occurrences.
    /// The selections themselves remain in printed order.
    pub mode_ordinal: Option<u32>,
    /// Unspent verified work carried from completed modes.
    pub completed_mode_credit: u64,
    /// Verified work replenished by completed mandatory clash repetitions.
    pub clash_replenished_work: u64,
    /// Completed public ballot history authenticates ordered payoff resumptions.
    pub completed_vote: Option<Box<super::VotingInstruction>>,
    /// Ordered as-copy choices for the current uncommitted token entry.
    pub entry_copy_answers: Vec<Option<vizier_core::ObjectId>>,
    /// A placement question holds a discard of the next instructions. The IR
    /// cursor is before them, so the answer evaluates them again (rule 614.1).
    pub awaits_discard_placement: bool,
    pub program: vizier_content_magic::ProgramId,
    pub continuation: EvaluationContinuation,
    /// Ordered requests emitted by the current instruction. The IR cursor is
    /// already past that instruction; choices must not reevaluate its operands.
    pub requests: std::collections::VecDeque<EvaluationRequest>,
    /// The resolution that waits while this event body runs inside it.
    pub caller: Option<Box<CallerFrame>>,
}

/// The most resolutions that can wait for event bodies, one inside another.
pub const MAXIMUM_CALLER_FRAMES: usize = 4;

/// A resolution that stopped after an instruction whose event has a body. It
/// goes on at its next instruction when the body has resolved (rule 615.5).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CallerFrame {
    /// The stack object of the waiting resolution.
    pub object: vizier_core::ObjectId,
    /// When that object began to resolve.
    pub since: Option<super::Timestamp>,
    /// Its controller's draws of the turn at that time.
    pub draw_floor: Option<u32>,
    /// Its targets that were illegal at that time.
    pub illegal_slots: Vec<u32>,
    pub evaluation: ProgramEvaluation,
}

impl ProgramEvaluation {
    /// The number of resolutions that wait for this one.
    #[must_use]
    pub fn caller_depth(&self) -> usize {
        std::iter::successors(self.caller.as_deref(), |frame| {
            frame.evaluation.caller.as_deref()
        })
        .count()
    }

    /// Map each object that this evaluation holds in a register or a capture,
    /// with the targets and the damage results that name one. A viewer's graph
    /// uses it to name the objects of a waiting resolution. A target holds the
    /// object that a mapped record is of, as `recorded` gives it.
    pub fn try_map_held_objects<E>(
        &mut self,
        mut map: impl FnMut(&mut ObjectReference) -> Result<(), E>,
        recorded: impl Fn(super::LastKnownId) -> Result<ObjectId, E>,
    ) -> Result<(), E> {
        let continuation = &mut self.continuation;
        let values = continuation
            .registers
            .values
            .iter_mut()
            .flatten()
            .chain(continuation.state.captures.values_mut())
            .chain(
                continuation
                    .cursor
                    .frames
                    .iter_mut()
                    .filter_map(|frame| frame.iteration.as_mut())
                    .flat_map(|iteration| &mut iteration.values),
            );
        let current = |object: &mut vizier_core::ObjectId,
                       map: &mut dyn FnMut(&mut ObjectReference) -> Result<(), E>|
         -> Result<(), E> {
            let mut reference = ObjectReference::Live(*object);
            map(&mut reference)?;
            *object = match reference {
                ObjectReference::Live(mapped) => mapped,
                ObjectReference::LastKnown(departed) => recorded(departed)?,
            };
            Ok(())
        };
        for value in values {
            match value {
                EvaluationValue::Object(reference) => map(reference)?,
                EvaluationValue::ObjectSet(references) => {
                    for reference in references {
                        map(reference)?;
                    }
                }
                EvaluationValue::Target(super::TargetRef::Object(object))
                | EvaluationValue::CounterKindOptions(Some(CounterHolder::Object(object))) => {
                    current(object, &mut map)?;
                }
                EvaluationValue::TargetSet(targets) => {
                    for target in targets {
                        if let super::TargetRef::Object(object) = target {
                            current(object, &mut map)?;
                        }
                    }
                }
                EvaluationValue::ResolvedDamage(outcome) => {
                    for recipient in &mut outcome.recipients {
                        if let super::TargetRef::Object(object) = &mut recipient.target {
                            current(object, &mut map)?;
                        }
                    }
                }
                EvaluationValue::CardName(_)
                | EvaluationValue::Color(_)
                | EvaluationValue::BasicLandType(_)
                | EvaluationValue::CounterKindOptions(None | Some(CounterHolder::Player(_)))
                | EvaluationValue::CounterKind(_)
                | EvaluationValue::DecisionOptions(_)
                | EvaluationValue::PendingChoice(_)
                | EvaluationValue::Bool(_)
                | EvaluationValue::Int(_)
                | EvaluationValue::Player(_)
                | EvaluationValue::Ability(_)
                | EvaluationValue::Region(_)
                | EvaluationValue::TokenDefinition(_)
                | EvaluationValue::Duration(_)
                | EvaluationValue::ScheduleBoundary(_)
                | EvaluationValue::VoteDomain(_)
                | EvaluationValue::EntryValueDomain(_)
                | EvaluationValue::CapturedRule(_)
                | EvaluationValue::CombatMembership(_)
                | EvaluationValue::Target(
                    super::TargetRef::Player(_) | super::TargetRef::Team(_),
                )
                | EvaluationValue::PlayerSet(_)
                | EvaluationValue::Subtype(_)
                | EvaluationValue::CreatureType(_)
                | EvaluationValue::CreatureTypes(_)
                | EvaluationValue::PlayerColors(_)
                | EvaluationValue::DamageResult(_) => {}
            }
        }
        Ok(())
    }

    #[must_use]
    pub fn pending_draw(&self) -> Option<DrawInstruction> {
        match self.requests.front() {
            Some(EvaluationRequest::Draw(draw)) => Some(*draw),
            _ => None,
        }
    }
}

/// A choice of one card from outside the game (rule 400.11). The chooser
/// alone knows the candidates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutsideCardInstruction {
    pub player: PlayerId,
    /// The cards of the pool, fixed as the instruction is followed.
    pub candidates: Vec<super::CardComponentId>,
    pub reveal: bool,
    /// The chosen card goes on top of the library instead of into the hand.
    pub top_of_library: bool,
}

pub use vizier_engine::bidding::{BidAction, Position as BidPosition, Turn as BidTurn};

/// Public answers only. Rebuild the winner and next question from the
/// production opening terms and turn ring, never from a supplied tally.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BiddingInstruction {
    pub controller: PlayerId,
    pub fixed_zero: bool,
    pub turns: Vec<BidTurn<PlayerId>>,
}

impl BiddingInstruction {
    #[must_use]
    pub fn position(
        &self,
        ring: &[PlayerId],
        playing: impl Fn(PlayerId) -> bool,
    ) -> Option<BidPosition<PlayerId>> {
        let mut order = Vec::with_capacity(ring.len());
        for &player in ring {
            if playing(player)
                || self
                    .turns
                    .iter()
                    .any(|turn| turn.player == player && turn.action == BidAction::Leave)
            {
                order.push(player);
            }
        }
        if self
            .turns
            .iter()
            .any(|turn| turn.action == BidAction::Leave && playing(turn.player))
        {
            return None;
        }
        vizier_engine::bidding::position(
            &order,
            self.controller,
            self.fixed_zero.then_some(0),
            &self.turns,
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EvaluationRequest {
    Vote(Box<super::VotingInstruction>),
    ObjectSelection(ObjectSelectionInstruction),
    PublicLibraryPiles(super::PublicLibraryPileRequest),
    CounterDistribution(CounterDistributionInstruction),
    StackCopy(StackCopyInstruction),
    Retarget(Box<RetargetInstruction>),
    CounterChoice(super::CounterChoiceInstruction),
    Bidding(Box<BiddingInstruction>),
    BoundedPlayerDraws(BoundedDrawBatch),
    SimultaneousSacrifice(super::SimultaneousSacrificeInstruction),
    PlayersObjectSelection(super::PlayersObjectSelectionInstruction),
    AttackingCopies(super::AttackingCopyInstruction),
    OutsideCard(OutsideCardInstruction),
    Clash(super::ClashInstruction),
    ManaPayment(ManaPaymentInstruction),
    CounterPayment(CounterPaymentInstruction),
    AdjustExistingCounters(CounterAdjustmentInstruction),
    EntryDevour(EntryDevourInstruction),
    EntryInteger(EntryIntegerInstruction),
    BasicLandSearch(BasicLandSearchInstruction),
    RegionCardMove(RegionCardMoveInstruction),
    PerformBlight(BlightInstruction),
    Populate(PopulateInstruction),
    CloakSubset(PlayerId),
    Proliferate(ProliferateInstruction),
    Venture(VentureInstruction),
    ResourcePayment(ResourcePaymentInstruction),
    ValueChoice(ValueChoiceInstruction),
    Draw(DrawInstruction),
    MiracleReveal {
        card: ObjectId,
        remainder: Option<DrawInstruction>,
    },
    DrawCast(DrawCastInstruction),
    Discard(DiscardInstruction),
    Discover(DiscoverInstruction),
    ConniveDiscard(ConniveDiscardInstruction),
    ConniveCounter(ConniveCounterInstruction),
    PhaseOutSubset(PhaseOutSubsetInstruction),
    SourceChoice(SourceChoiceInstruction),
    Damage(DamageInstruction),
    CoordinatedLandSelection(CoordinatedLandSelectionInstruction),
    LibraryTopChoice(LibraryTopChoiceInstruction),
    Scry(ScryInstruction),
    RandomHandLife(RandomHandLifeInstruction),
    ObjectCoinFlips(ObjectCoinFlipInstruction),
    CalledCoinSeries(CalledCoinSeriesInstruction),
    LibraryMillWalk(LibraryMillWalk),
}

/// Progress through the live tops of one targeted player's library.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LibraryMillWalk {
    pub player: PlayerId,
    pub maximum_arrivals: i64,
    pub visits: u64,
    pub arrivals: i64,
    pub creature: Option<ObjectId>,
}

impl LibraryMillWalk {
    #[must_use]
    pub fn valid_progress(self) -> bool {
        // A rule that replaces the number of one mill can put more cards
        // there than the maximum (rule 701.17a).
        self.maximum_arrivals > 0
            && u64::try_from(self.arrivals).is_ok_and(|arrivals| arrivals <= self.visits)
            && (self.arrivals > 0 || self.creature.is_none())
    }
}

/// Public call before the next flip of an exact until-loss procedure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CalledCoinSeriesInstruction {
    pub player: PlayerId,
    pub wins: u64,
    /// The latest authenticated native win; reconstructed roots already received
    /// its projected proof from the enclosing `PlayerView` delivery.
    pub last_win: Option<vizier_core::EventSeq>,
}

/// Flip once per selected permanent, then destroy the settled tails as a batch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectCoinFlipInstruction {
    pub player: PlayerId,
    pub objects: Vec<ObjectId>,
    pub regeneration_allowed: bool,
    pub next: u16,
    pub tails: Vec<ObjectId>,
}

impl ObjectCoinFlipInstruction {
    #[must_use]
    pub fn valid_progress(&self) -> bool {
        let bound = usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS);
        let next = usize::from(self.next);
        self.objects.len() <= bound
            && self.objects.windows(2).all(|pair| pair[0] < pair[1])
            && self.tails.windows(2).all(|pair| pair[0] < pair[1])
            && self.objects.get(..next).is_some_and(|prefix| {
                self.tails
                    .iter()
                    .all(|tail| prefix.binary_search(tail).is_ok())
            })
    }

    #[must_use]
    pub fn complete(&self) -> bool {
        usize::from(self.next) == self.objects.len()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DevourEntry {
    Spell {
        object: ObjectId,
        controller: PlayerId,
        copy: Option<Box<super::CopyState>>,
        designations: Vec<super::DesignationState>,
    },
    Effects {
        complete: bool,
        match_id: vizier_core::MatchId,
        mutations: Vec<super::ResolutionMutation>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryDevourInstruction {
    pub entry: DevourEntry,
    /// One optional sacrifice group for each instance on each incoming object.
    pub answers: Vec<Vec<ObjectId>>,
}

/// Public selection and actual draws in one verified coordinated draw procedure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundedDrawBatch {
    pub controller: PlayerId,
    pub terms: vizier_content_magic::bounded_player_draws::Terms,
    pub progress: BoundedDrawProgress,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoundedDrawProgress {
    pub participants: Vec<BoundedDrawParticipant>,
    pub next_choice: u16,
    pub next_draw: u16,
    pub payoff_index: Option<u16>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundedDrawParticipant {
    pub player: PlayerId,
    pub chosen: Option<u16>,
    pub processed: u16,
    pub drawn: i64,
    pub draws_before: i64,
    pub payoff: Option<BoundedDrawPayoff>,
}

/// The draw substituted for this player's already-processed life rider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BoundedDrawPayoff {
    pub count: u16,
    pub processed: u16,
    pub drawn: i64,
}

/// The instruction's operands and ordered mutations are frozen before its entry choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryIntegerInstruction {
    pub complete: bool,
    pub match_id: vizier_core::MatchId,
    pub mutations: Vec<super::ResolutionMutation>,
    pub answered: Vec<ObjectId>,
    /// Chosen defenders, in effect-entry order; these are not targets.
    pub defenders: Vec<(ObjectId, TargetRef)>,
    pub values: Vec<(ObjectId, Vec<Option<super::TypedValue>>)>,
    /// Set when the program replay cannot rebuild this request: a commit or a
    /// card selection froze the entry. It holds the cards that the resolution
    /// chose to put onto the battlefield.
    pub recorded: Option<Vec<ObjectId>>,
    /// Set when the entry copy questions are answered and each chosen copy is
    /// written to its entrant. They are asked before every other question.
    pub copies_settled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CounterAdjustmentInstruction {
    pub target: ObjectId,
    pub player: PlayerId,
    pub maximum: u16,
    /// The current key of the one live, public bag. No counters are staged
    /// until every answer has been supplied.
    pub current_kind: Option<super::CounterKindId>,
    pub add: Vec<bool>,
}

/// The copies that one instruction makes of an object on the stack, while
/// their controller chooses new targets (rules 707.10 and 707.10c).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StackCopyInstruction {
    pub source: ObjectReference,
    pub controller: PlayerId,
    pub count: u16,
    pub loyalty_x: bool,
    pub may_choose_new_targets: bool,
    /// The definition that lists the exceptions of each copy (rule 707.9).
    pub exceptions: Option<TokenDefId>,
    /// The exceptions apply only to a copy of a permanent spell.
    pub permanent_exceptions: bool,
}

/// A change of the targets of an object on the stack, while its chooser
/// answers (rule 115.7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RetargetInstruction {
    /// The controller of the resolving object.
    pub controller: PlayerId,
    pub target: ObjectReference,
    /// `None` if the controller chooses.
    pub chooser: Option<PlayerId>,
    pub rule: vizier_content_magic::RetargetRule,
    /// The one target that the effect names (rule 115.7b).
    pub named: Option<ObjectReference>,
}

impl RetargetInstruction {
    #[must_use]
    pub const fn deciding_player(&self) -> PlayerId {
        match self.chooser {
            Some(chooser) => chooser,
            None => self.controller,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CounterDistributionInstruction {
    pub chooser: PlayerId,
    pub counter: super::CounterKindId,
    pub total: i64,
    pub candidates: Vec<ObjectId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CounterPaymentInstruction {
    pub target: ObjectId,
    pub player: PlayerId,
    pub amount: crate::state::GameInt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiscoverInstruction {
    pub player: PlayerId,
    pub limit: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BasicLandSearchInstruction {
    pub player: PlayerId,
    pub tapped: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegionCardMoveInstruction {
    pub player: PlayerId,
    pub source: super::ObjectLocation,
    pub destination: super::ObjectLocation,
    pub card_types: u8,
    pub revealed_top: Option<(u16, u16)>,
    pub entering_aura: Option<ObjectId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlightInstruction {
    pub controller: PlayerId,
    pub amount: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopulateInstruction {
    pub controller: PlayerId,
    pub remaining: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VentureInstruction {
    pub player: PlayerId,
    pub entrance: super::dungeon::DungeonEntrance,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProliferateInstruction {
    pub controller: PlayerId,
    pub remaining: i64,
    /// Includes choices of no objects or players.
    pub completed: i64,
}

impl ProliferateInstruction {
    /// Total repetitions after replacement, invariant across answers.
    #[must_use]
    pub fn total(self) -> Option<i64> {
        if self.remaining <= 0 || self.completed < 0 {
            return None;
        }
        self.remaining.checked_add(self.completed)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RandomHandLifeInstruction {
    pub player: PlayerId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LibraryTopChoiceInstruction {
    pub player: PlayerId,
    pub count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScryInstruction {
    pub player: PlayerId,
    pub count: i64,
    pub bottom: Option<Vec<ObjectId>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CoordinatedLandSelectionInstruction {
    pub controller: PlayerId,
    pub players: Vec<PlayerId>,
    pub phase: CoordinatedLandSelectionPhase,
    pub tapped: Vec<CoordinatedLandSelectionTappedCreature>,
    pub chosen_plains: Vec<ObjectId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CoordinatedLandSelectionTappedCreature {
    pub player: PlayerId,
    pub creature: ObjectId,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoordinatedLandSelectionPhase {
    Tap { player: u32 },
    ChoosePlains { player: u32, creature: u32 },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DamageInstruction {
    pub targets: Vec<(TargetRef, i64)>,
    pub result: Option<u16>,
    pub progress: Option<Box<super::DamagePreventionProgress>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChosenSourceFilter {
    Any,
    Color(u8),
    PermanentTypes(u8),
}

impl ChosenSourceFilter {
    /// Stable IR operand tags also carry the evaluated restriction in an effect.
    pub fn operands(self) -> (i64, i64) {
        use vizier_rules::ChosenSourceFilterKind as Kind;
        let (kind, mask) = match self {
            Self::Any => (Kind::Any, 0),
            Self::Color(mask) => (Kind::Color, mask),
            Self::PermanentTypes(mask) => (Kind::PermanentType, mask),
        };
        (kind.runtime_tag(), i64::from(mask))
    }

    pub fn from_operands(kind: i64, mask: i64) -> Option<Self> {
        use vizier_rules::ChosenSourceFilterKind as Kind;
        let mask = u8::try_from(mask).ok()?;
        let filter = match (Kind::from_runtime_tag(kind)?, mask) {
            (Kind::Any, 0) => Self::Any,
            (Kind::Color, mask) => Self::Color(mask),
            (Kind::PermanentType, mask) => Self::PermanentTypes(mask),
            // A permanent with no chosen color describes no source.
            (Kind::ChosenColor, color) => Self::Color(
                vizier_content_magic::ManaColor::ALL
                    .into_iter()
                    .find(|candidate| *candidate as u8 == color)
                    .map_or(0, vizier_content_magic::ManaColor::runtime_bit),
            ),
            (Kind::Any | Kind::Source, _) => return None,
        };
        SourceChoiceInstruction::Bind(filter)
            .is_valid()
            .then_some(filter)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceChoiceInstruction {
    Prevention(ChosenSourceFilter),
    HalfPrevention,
    Redirection(ObjectId),
    GainLife,
    Reflection,
    UnblockedCombat {
        unprevented: i64,
    },
    /// Only choose: the answer is captured for a later instruction.
    Bind(ChosenSourceFilter),
}

impl SourceChoiceInstruction {
    #[must_use]
    pub fn is_valid(self) -> bool {
        match self {
            Self::Prevention(ChosenSourceFilter::Color(mask)) => mask != 0 && mask & !0b1_1111 == 0,
            // A choice by the color of a permanent that has none offers nothing.
            Self::Bind(ChosenSourceFilter::Color(mask)) => mask & !0b1_1111 == 0,
            Self::Prevention(ChosenSourceFilter::PermanentTypes(mask))
            | Self::Bind(ChosenSourceFilter::PermanentTypes(mask)) => {
                let known = vizier_content_magic::PermanentType::ALL
                    .into_iter()
                    .fold(0, |known, value| known | value.runtime_bit());
                mask != 0 && mask & !known == 0
            }
            Self::UnblockedCombat { unprevented } => unprevented >= 0,
            Self::Prevention(ChosenSourceFilter::Any)
            | Self::Bind(ChosenSourceFilter::Any)
            | Self::HalfPrevention
            | Self::Redirection(_)
            | Self::GainLife
            | Self::Reflection => true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DiscardInstruction {
    pub player: PlayerId,
    pub chooser: PlayerId,
    pub count: i64,
    pub only_if_drawn: bool,
    /// When present, publicly reveal the hand and choose only a matching
    /// instant or sorcery. `None` preserves ordinary discard behavior.
    pub revealed_spell_types: Option<vizier_rules::RevealedHandSpellTypes>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConniveDiscardInstruction {
    pub player: PlayerId,
    pub creature: ObjectId,
    pub count: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ConniveCounterInstruction {
    pub creature: ObjectId,
    pub count: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectSelectionInstruction {
    pub player: PlayerId,
    pub candidates: Vec<ObjectId>,
    pub count: u16,
    pub library_owner: Option<PlayerId>,
    pub policy: vizier_rules::LibrarySelectionPolicy,
    /// The game draws the objects at random; no player decides.
    pub by_chance: bool,
    /// What the whole answer meets.
    pub test: Option<super::SelectionTest>,
    /// The selection searches its library (rule 701.23).
    pub search: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PhaseOutSubsetInstruction {
    pub player: PlayerId,
    pub candidates: Vec<ObjectId>,
}

/// Unfinished interpreter work inside an uncommitted command boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EvaluationWork {
    pub object: vizier_core::ObjectId,
    pub evaluation: ProgramEvaluation,
    pub initial_remaining_work: u64,
    pub initial_clash_replenished_work: u64,
    pub credit: u64,
    pub last_decision_revision: Option<vizier_core::StateRevision>,
    pub resume_hash: vizier_core::Hash256,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DrawCastInstruction {
    /// Explicit copy provenance; absent for the original revealed-draw instruction.
    pub copy: Option<CopyCastInstruction>,
    pub exile_play: Option<ExilePlayStage>,
    /// An offer to cast or play cards of a set (rule 608.2g). Then `drawn`
    /// holds the offered cards that are left, and `count` the plays left.
    pub offer: Option<OfferCast>,
    pub player: PlayerId,
    pub count: u16,
    pub drawn: Vec<ObjectId>,
    pub selected: Option<ObjectId>,
}

/// The terms of an offer and what an offered spell must be. The conditions
/// read the face that is cast (rule 601.3e), so each face of a card is tested
/// by itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferCast {
    pub terms: vizier_rules::OfferTerms,
    pub face: vizier_rules::OfferFace,
    pub subtype: Option<String>,
    /// The bound of the mana value, which `face` reads.
    pub maximum_mana_value: Option<i64>,
    /// The object that a spell must share a card type with, as it is or as
    /// it last was (rule 608.2h).
    pub shares_card_type: Option<super::ObjectReference>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExilePlayStage {
    ExileTop,
    PlayArrivals,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DrawInstruction {
    pub player: PlayerId,
    pub count: i64,
    pub observation: Option<DrawObservation>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrawObservation {
    /// Retain the instructed arrival for a later private choice (rule 121.6).
    RetainCard,
    RevealOnly,
    RevealAndDiscardUnlessCardTypes {
        allowed_type_mask: u8,
        discard_nonmatching: bool,
    },
}

/// One locked mana cost that a resolving instruction asks a player to pay.
/// The player can always decline.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManaPaymentInstruction {
    pub player: PlayerId,
    /// Locked when the instruction began (rules 601.2f and 608.2h).
    pub cost: Vec<ManaRequirement>,
    pub settlement: ManaPaymentSettlement,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManaPaymentSettlement {
    /// Later instructions read from this register whether the player paid.
    Answer(u16),
    /// Waterbend: tapped artifacts and creatures help to pay (rule 701.67),
    /// and a player who does not pay discards this many cards.
    WaterbendOrDiscard(u16),
}

impl ManaPaymentInstruction {
    /// The generic mana in the cost.
    #[must_use]
    pub fn generic_amount(&self) -> u32 {
        self.cost
            .iter()
            .filter_map(|requirement| match requirement {
                ManaRequirement::Generic(amount) => u32::try_from(amount.get()).ok(),
                ManaRequirement::Colored(..)
                | ManaRequirement::Hybrid(..)
                | ManaRequirement::Colorless(_)
                | ManaRequirement::Snow(_) => None,
            })
            .fold(0, u32::saturating_add)
    }

    /// The most that permanents can help with, for a waterbend payment.
    #[must_use]
    pub fn waterbend_maximum(&self) -> Option<u32> {
        match self.settlement {
            ManaPaymentSettlement::WaterbendOrDiscard(_) => Some(self.generic_amount()),
            ManaPaymentSettlement::Answer(_) => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ValueChoiceInstruction {
    pub player: PlayerId,
    pub domain: vizier_rules::ScalarChoiceKind,
    pub result: u16,
    pub counter_source: Option<CounterHolder>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum DecisionValue {
    VoteOption(u16),
    CardName(vizier_content_magic::CardNameId),
    Color(super::Color),
    Bool(bool),
    BasicLandType(vizier_content_magic::BasicLandType),
    CreatureType(vizier_content_magic::SubtypeId),
    LandType(vizier_content_magic::LandType),
    CardType(vizier_content_magic::DeckCardType),
    CounterKind(super::CounterKindId),
    Player(PlayerId),
}

impl DecisionValue {
    #[must_use]
    pub const fn domain(self) -> vizier_rules::ScalarChoiceKind {
        match self {
            Self::VoteOption(_) => vizier_rules::ScalarChoiceKind::VoteOption,
            Self::CardName(_) => vizier_rules::ScalarChoiceKind::CardName,
            Self::Color(_) => vizier_rules::ScalarChoiceKind::Color,
            Self::Bool(_) => vizier_rules::ScalarChoiceKind::Boolean,
            Self::BasicLandType(_) => vizier_rules::ScalarChoiceKind::BasicLandType,
            Self::CreatureType(_) => vizier_rules::ScalarChoiceKind::CreatureType,
            Self::LandType(_) => vizier_rules::ScalarChoiceKind::LandType,
            Self::CardType(_) => vizier_rules::ScalarChoiceKind::CardTypeSubset(
                vizier_content_magic::DeckCardType::ALL_MASK,
            ),
            Self::CounterKind(_) => vizier_rules::ScalarChoiceKind::CounterKind,
            Self::Player(_) => vizier_rules::ScalarChoiceKind::Player,
        }
    }
    /// Whether the value answers a decision of this domain. A choice among
    /// instructions takes a numbered option.
    #[must_use]
    pub fn is_in(self, domain: vizier_rules::ScalarChoiceKind) -> bool {
        match self {
            Self::VoteOption(option) => {
                matches!(
                    domain,
                    vizier_rules::ScalarChoiceKind::VoteOption
                        | vizier_rules::ScalarChoiceKind::EnergyAmount
                        | vizier_rules::ScalarChoiceKind::LifeAmount
                ) || matches!(domain, vizier_rules::ScalarChoiceKind::Branch(count)
                        if option < u16::from(count))
                    || matches!(domain, vizier_rules::ScalarChoiceKind::BranchSubset(mask)
                        if option < 8 && u16::from(mask) & (1 << option) != 0)
                    || matches!(domain, vizier_rules::ScalarChoiceKind::NumberRange { min, max }
                        if (u16::from(min)..=u16::from(max)).contains(&option))
                    || matches!(domain, vizier_rules::ScalarChoiceKind::NumberPair { first, second }
                        if option == u16::from(first) || option == u16::from(second))
            }
            Self::Color(color) => {
                domain == vizier_rules::ScalarChoiceKind::Color
                    || matches!(domain, vizier_rules::ScalarChoiceKind::ColorSubset(mask)
                        if mask & (1 << color as u8) != 0)
            }
            Self::Player(player) => {
                matches!(
                    domain,
                    vizier_rules::ScalarChoiceKind::Player
                        | vizier_rules::ScalarChoiceKind::Opponent
                        | vizier_rules::ScalarChoiceKind::RandomPlayer
                        | vizier_rules::ScalarChoiceKind::RandomOpponent
                        | vizier_rules::ScalarChoiceKind::OtherPlayer
                ) || matches!(
                    domain,
                    vizier_rules::ScalarChoiceKind::PlayerSubset(mask)
                        if player.0 < vizier_rules::PLAYER_SUBSET_BITS
                            && u32::from(mask) & (1 << player.0) != 0
                )
            }
            Self::CardName(_) => matches!(
                domain,
                vizier_rules::ScalarChoiceKind::CardName
                    | vizier_rules::ScalarChoiceKind::CardNameWithin(_)
            ),
            Self::CreatureType(_) => matches!(
                domain,
                vizier_rules::ScalarChoiceKind::CreatureType
                    | vizier_rules::ScalarChoiceKind::CreatureTypeExceptWall
            ),
            Self::CardType(kind) => matches!(
                domain,
                vizier_rules::ScalarChoiceKind::CardTypeSubset(mask)
                    if mask & kind.bit() != 0
            ),
            Self::Bool(_) | Self::BasicLandType(_) | Self::LandType(_) | Self::CounterKind(_) => {
                self.domain() == domain
            }
        }
    }
    /// The answer that an evaluation holds for a decision of this kind.
    #[must_use]
    pub fn from_evaluation(
        value: &EvaluationValue,
        kind: vizier_rules::DecisionKind,
    ) -> Option<Self> {
        use vizier_rules::DecisionKind as Kind;
        let answer = match (kind, value) {
            (Kind::NameCard, EvaluationValue::CardName(value)) => Self::CardName(*value),
            (Kind::Color, EvaluationValue::Color(value)) => Self::Color(*value),
            (Kind::Boolean, EvaluationValue::Bool(value)) => Self::Bool(*value),
            (Kind::BasicLandType, EvaluationValue::BasicLandType(value)) => {
                Self::BasicLandType(*value)
            }
            (Kind::CreatureType, EvaluationValue::CreatureType(value)) => {
                Self::CreatureType(*value)
            }
            (Kind::CounterKind, EvaluationValue::CounterKind(value)) => Self::CounterKind(*value),
            (Kind::Player, EvaluationValue::Player(value)) => Self::Player(*value),
            (Kind::Branch, EvaluationValue::Int(value)) => {
                Self::VoteOption(u16::try_from(*value).ok()?)
            }
            (Kind::LandType, EvaluationValue::Int(value)) => Self::LandType(
                vizier_content_magic::LandType::from_tag((*value).try_into().ok()?)?,
            ),
            (Kind::CardType, EvaluationValue::Int(value)) => Self::CardType(
                vizier_content_magic::DeckCardType::from_runtime_tag(*value)?,
            ),
            _ => return None,
        };
        Some(answer)
    }
    #[must_use]
    pub const fn evaluation_value(self) -> EvaluationValue {
        match self {
            Self::VoteOption(value) => EvaluationValue::Int(value as i64),
            Self::CardName(value) => EvaluationValue::CardName(value),
            Self::Color(value) => EvaluationValue::Color(value),
            Self::Bool(value) => EvaluationValue::Bool(value),
            Self::BasicLandType(value) => EvaluationValue::BasicLandType(value),
            Self::CreatureType(value) => EvaluationValue::CreatureType(value),
            Self::LandType(value) => EvaluationValue::Int(value.tag() as i64),
            Self::CardType(value) => EvaluationValue::Int(value.tag() as i64),
            Self::CounterKind(value) => EvaluationValue::CounterKind(value),
            Self::Player(value) => EvaluationValue::Player(value),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResourcePaymentInstruction {
    pub player: PlayerId,
    pub resource: vizier_rules::ResourcePaymentKind,
    pub life_loss: i64,
    pub optional: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopyCastInstruction {
    pub target: TargetRef,
    pub convert_source: ObjectReference,
}
