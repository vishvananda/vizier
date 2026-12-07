//! Neutral effect operands over game-owned numeric and selection vocabularies.
//!
//! An authoring node does not imply that every combination is executable. The
//! game compiler retains admission, targeting and lowering; its enclosing effect
//! type owns compound procedures and effects outside this shared vocabulary.

use crate::characteristics::{CharacteristicKeys, CharacteristicValues};
use std::fmt::Debug;

/// Games supply typed operand vocabularies, not callbacks or wire encodings.
/// Unavailable operations can use an uninhabited operand type.
pub trait EffectVocabulary<const N: usize = 2>: Debug + Clone + PartialEq + Eq {
    type CountedRevealReward: Debug + Clone + PartialEq + Eq;
    type Voting: Debug + Clone + PartialEq + Eq;
    type ResourcePaymentKind: Debug + Clone + PartialEq + Eq;
    type ResourceKindSource: Debug + Clone + PartialEq + Eq;
    type ResourceKind: Debug + Clone + PartialEq + Eq;
    type ResourceRecipient: Debug + Clone + PartialEq + Eq;
    type ResourceCount: Debug + Clone + PartialEq + Eq;
    type ResourceValidation: Debug + Clone + PartialEq + Eq;
    type CreationTrigger: Debug + Clone + PartialEq + Eq;
    type CreationToken: Debug + Clone + PartialEq + Eq;
    type StoredIntegerRecipient: Debug + Clone + PartialEq + Eq;
    type StoredIntegerSlot: Debug + Clone + PartialEq + Eq;
    type SearchPlan: Debug + Clone + PartialEq + Eq;
    type ShuffleRegion: Debug + Clone + PartialEq + Eq;
    type ObjectOwner: Debug + Clone + PartialEq + Eq;
    type CopySubject: Debug + Clone + PartialEq + Eq;
    type CopySpec: Debug + Clone + PartialEq + Eq;
    type Designation: Debug + Clone + PartialEq + Eq;
    type ObjectDesignation: Debug + Clone + PartialEq + Eq;
    type DesignationRecipient: Debug + Clone + PartialEq + Eq;
    type LifeAmount: Debug + Clone + PartialEq + Eq;
    type LifeRecipient: Debug + Clone + PartialEq + Eq;
    type DrawCount: Debug + Clone + PartialEq + Eq;
    type DrawLifeCount: Debug + Clone + PartialEq + Eq;
    type DrawRecipient: Debug + Clone + PartialEq + Eq;
    type DamagePermanentTypes: Debug + Clone + PartialEq + Eq;
    type DamageSubtypes: Debug + Clone + PartialEq + Eq;
    type DamageKeyword: Debug + Clone + PartialEq + Eq;
    type DamageAmount: Debug + Clone + PartialEq + Eq;
    type DamageRecipient: Debug + Clone + PartialEq + Eq;
    type DamageKind: Debug + Clone + PartialEq + Eq;
    type PreventionAmount: Debug + Clone + PartialEq + Eq;
    type PreventionSubject: Debug + Clone + PartialEq + Eq;
    type DamageSource: Debug + Clone + PartialEq + Eq;
    type PreventionKind: Debug + Clone + PartialEq + Eq;
    type PreventionRider: Debug + Clone + PartialEq + Eq;
    type ReplacementAmount: Debug + Clone + PartialEq + Eq;
    type ReplacementRecipient: Debug + Clone + PartialEq + Eq;
    type ReplacementOutcome: Debug + Clone + PartialEq + Eq;
    type Characteristics: CharacteristicKeys<N>;
    type CharacteristicAmount: Debug + Clone + PartialEq + Eq;
    type StaticCharacteristicAmount: Debug + Clone + PartialEq + Eq;
    type CharacteristicExpression: Debug + Clone + PartialEq + Eq;
    type BaseCharacteristicValue: Debug + Clone + PartialEq + Eq;
    type CharacteristicRecipient: Debug + Clone + PartialEq + Eq;
    type CharacteristicSelector: Debug + Clone + PartialEq + Eq;
    type CharacteristicCount: Debug + Clone + PartialEq + Eq;
    type RegionCardRegion: Debug + Clone + PartialEq + Eq;
    type RegionCardFilter: Debug + Clone + PartialEq + Eq;
    type LinkedMovementRecipient: Debug + Clone + PartialEq + Eq;
    type LinkedMovementKind: Debug + Clone + PartialEq + Eq;
    type OptionalEffect: Debug + Clone + PartialEq + Eq;
    type MovementDestination: Debug + Clone + PartialEq + Eq;
    type MovementFollowup: Debug + Clone + PartialEq + Eq;
    type MovementObject: Debug + Clone + PartialEq + Eq;
    type MovementEntry: Debug + Clone + PartialEq + Eq;
    type TargetMovement: Debug + Clone + PartialEq + Eq;
    type MovementSetSelection: Debug + Clone + PartialEq + Eq;
    type AttachedMovementPolicy: Debug + Clone + PartialEq + Eq;
    type CounterChangeAmount: Debug + Clone + PartialEq + Eq;
    type CounterRecipient: Debug + Clone + PartialEq + Eq;
    type CounterSetSelection: Debug + Clone + PartialEq + Eq;
    type CounterKind: Debug + Clone + PartialEq + Eq;
    type PlayerCounterAmount: Debug + Clone + PartialEq + Eq;
    type PlayerCounterRecipients: Debug + Clone + PartialEq + Eq;
    type CounterDistributionAmount: Debug + Clone + PartialEq + Eq;
    type CounterCountSource: Debug + Clone + PartialEq + Eq;
    type CharacteristicSetSelection: Debug + Clone + PartialEq + Eq;
    type CharacteristicRider: Debug + Clone + PartialEq + Eq;
}

/// A game-defined measure or the cardinality of a selected object collection.
/// Games retain the qualification rules and which combinations they admit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CountBasis<C, S> {
    Measure(C),
    /// Evaluate the measure on each affected subject rather than the source.
    SubjectMeasure(C),
    SelectedObjects(S),
}

/// How movement selects from an eligible set or an ordered region.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectSetChoice {
    All,
    /// The counted top prefix of an ordered region, without a player choice.
    Top(u16),
    /// A mandatory, nontargeting choice. An empty eligible set moves nothing.
    One,
}

/// The boundary at which a stored choice is made. Games bind entry to their
/// object-entry procedure; resolution chooses on an already available subject.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoredIntegerTiming {
    Resolution,
    Entry,
}

/// A source-relative move, reusable inside game-owned sequencing envelopes.
/// The game binds the source incarnation and interprets the destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceMovementObject<R> {
    Source,
    /// The next incarnation, provided it is still in the required region.
    ImmediateSuccessor {
        origin: R,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceMovement<D, F = (), R = ()> {
    pub object: SourceMovementObject<R>,
    pub optional: bool,
    pub destination: D,
    /// The game decides when movement permits this continuation to execute.
    pub followup: F,
}

/// What must be discarded before the draw can proceed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DiscardSelection {
    /// Discard one card if possible; draw only if a card was discarded.
    OneIfPossible,
    /// Discard the entire hand, including an empty hand, then draw.
    EntireHand,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EffectPrimitive<G: EffectVocabulary<N>, const N: usize = 2> {
    /// Offer a selected resource payment to each recipient, applying life loss on refusal.
    ResourcePayment {
        resource: G::ResourcePaymentKind,
        life_loss: i64,
        optional: bool,
        recipient: G::LifeRecipient,
    },
    /// Reveal the object set supplied by the invocation's resolution selection.
    Reveal,
    /// Search a game-selected hidden region, move the chosen objects, then shuffle.
    /// The game owns eligibility, reveal policy and the optional resolution prompt.
    SearchRegion {
        plan: G::SearchPlan,
        destination: G::MovementDestination,
        optional: bool,
    },
    /// Choose one of two characteristic modifiers during resolution.
    CharacteristicModifierChoice {
        alternatives: [CharacteristicValues<G::Characteristics, G::CharacteristicAmount, N>; 2],
        recipient: G::CharacteristicRecipient,
    },
    /// Capture and reveal one top object per recipient's region, then apply a
    /// game-owned reward using the number outside the excluded characteristic set.
    CountedTopReveal {
        recipient: G::DrawRecipient,
        region: G::RegionCardRegion,
        excluded_types: G::RegionCardFilter,
        reward: G::CountedRevealReward,
    },
    /// Choose counters on a bound subject or one supplied token. A zero amount
    /// does nothing; an unavailable subject forces token creation. Games bind
    /// the subject's controller, counter kind and token characteristics.
    CountersOrToken {
        recipient: G::CounterRecipient,
        counter: G::CounterKind,
        amount: u16,
        token: G::CreationToken,
    },
    /// Collect ordered public ballots; the game supplies choices and consequences.
    ConductVote(G::Voting),
    /// Transfer counters between two game-selected bound subjects.
    /// Games bind incarnations, counter replacement and optional-choice timing.
    TransferCounters {
        donor: G::CounterRecipient,
        recipient: G::CounterRecipient,
        counter: G::CounterKind,
        count: u32,
        optional: bool,
    },
    /// Produce resources using game-owned recipient and kind bindings.
    ProduceResources {
        choices: Vec<Vec<G::ResourceKind>>,
        recipient: G::ResourceRecipient,
        stored_kind: Option<G::ResourceKindSource>,
        dynamic_count: Option<G::ResourceCount>,
        validation: G::ResourceValidation,
    },
    /// Create one object attached to a bound subject. The game supplies
    /// attachment legality, the subject incarnation and creation vocabulary.
    TokenCreationAttached {
        token: G::CreationToken,
        recipient: G::CharacteristicRecipient,
        /// A game-defined reflexive ability observing successful creation.
        trigger: Option<Box<G::CreationTrigger>>,
    },
    /// Create one object, then attach the resolving source in one transaction.
    TokenCreationWithSourceAttachment {
        token: G::CreationToken,
    },
    /// Choose within inclusive bounds and store on the game-selected subject.
    /// The game owns chooser admission, slot binding and optional-choice timing.
    ChooseStoredInteger {
        timing: StoredIntegerTiming,
        recipient: G::StoredIntegerRecipient,
        slot: G::StoredIntegerSlot,
        minimum: i64,
        maximum: i64,
        optional: bool,
    },
    /// Randomize a region selected by the game; entropy and visibility stay game-owned.
    ShuffleRegion {
        region: G::ShuffleRegion,
    },
    /// Change a captured object's owner, optionally gated on its current region.
    /// The game resolves identity, permissions and the new owner reference.
    ChangeResolutionObjectOwner {
        object: G::MovementObject,
        owner: G::ObjectOwner,
        required_region: Option<G::RegionCardRegion>,
    },
    Copy {
        subject: G::CopySubject,
        copy: G::CopySpec,
    },
    /// Optionally choose a matching card in a region and move it to the destination top.
    RegionCardSelection {
        source: G::RegionCardRegion,
        destination: G::RegionCardRegion,
        filter: G::RegionCardFilter,
    },
    /// Acquire a game-owned exclusive designation, releasing its previous holder.
    AssignExclusiveDesignation {
        designation: G::Designation,
        recipient: G::DesignationRecipient,
    },
    /// Add an idempotent game-owned designation to one recipient.
    AssignDesignation {
        designation: G::ObjectDesignation,
        recipient: G::DesignationRecipient,
        optional: bool,
    },
    /// Remove a designation while preserving unrelated records.
    RemoveDesignation {
        designation: G::ObjectDesignation,
        recipient: G::DesignationRecipient,
    },
    /// Each opponent loses life; the beneficiary gains the total actually lost.
    DrainOpponentLife {
        amount: G::LifeAmount,
        beneficiary: G::LifeRecipient,
    },
    /// Choose cards in a recipient's hand for discard, with a distinct decision authority.
    ChosenDiscard {
        count: G::DrawCount,
        player: G::DrawRecipient,
        chooser: G::DrawRecipient,
    },
    /// Privately inspect a hand and choose matching cards to discard.
    /// Games bind the filter, affected player and decision authority.
    LookAtHandAndChooseDiscard {
        optional: bool,
        count: G::DrawCount,
        player: G::DrawRecipient,
        chooser: G::DrawRecipient,
        excluded_types: G::RegionCardFilter,
    },
    /// Reveal a player's entire hand, then require a filtered discard chosen by another player.
    RevealHandAndChooseDiscard {
        count: G::DrawCount,
        player: G::DrawRecipient,
        chooser: G::DrawRecipient,
        excluded_types: G::RegionCardFilter,
    },
    /// Copy the copiable values of an identified object; the game binds its incarnation.
    CopyObject {
        object: G::MovementObject,
    },
    /// Move a counted prefix of a player's library to their graveyard.
    Mill {
        count: G::DrawCount,
        recipient: G::DrawRecipient,
    },
    Draw {
        count: G::DrawCount,
        recipient: G::DrawRecipient,
    },
    /// Increase each positive life gain for the bound recipient, once per event.
    IncreaseLifeGain {
        amount: G::LifeAmount,
        recipient: G::LifeRecipient,
    },
    /// Ordered draw and chosen discard, optionally guarded by actual draws.
    DrawThenDiscardChosen {
        draw_count: u16,
        discard_count: u16,
        recipient: G::DrawRecipient,
        only_if_drawn: bool,
        optional: bool,
    },
    LifeGain {
        amount: G::DamageAmount,
        recipient: G::DrawRecipient,
    },
    /// Exchange two life totals using the announced players.
    ExchangeLifeTotals {
        two_targets: bool,
        maximum_difference: Option<u64>,
    },
    /// Bind one quantity before drawing, then lose that quantity of life.
    BoundDrawAndLifeLoss {
        count: G::DrawLifeCount,
        recipient: G::DrawRecipient,
    },
    /// One discard procedure followed by a draw, with explicit selection and
    /// acceptance rules. The legacy name remains stable when selecting a hand.
    DiscardOneThenDraw {
        discard: DiscardSelection,
        count: G::DrawCount,
        recipient: G::DrawRecipient,
        optional: bool,
    },
    /// Damage a selected set simultaneously; each game supplies its characteristic filters.
    MassDamage {
        amount: G::DamageAmount,
        permanent_types: G::DamagePermanentTypes,
        required_subtypes: G::DamageSubtypes,
        excluded_subtypes: G::DamageSubtypes,
        keyword: G::DamageKeyword,
        attacking: bool,
        players: bool,
        opponents_only: bool,
        exclude_source: bool,
    },
    DealDamage {
        amount: G::DamageAmount,
        recipient: G::DamageRecipient,
        kind: G::DamageKind,
    },
    /// Deal damage using the source's attached object as the damage source.
    /// Games bind the attachment and its information reference at resolution.
    AttachedObjectDamage {
        amount: G::DamageAmount,
        recipient: G::DamageRecipient,
    },
    PreventDamage {
        amount: G::PreventionAmount,
        subject: G::PreventionSubject,
        source: G::DamageSource,
        kind: G::PreventionKind,
        rider: G::PreventionRider,
    },
    ReplaceDamage {
        amount: G::ReplacementAmount,
        recipient: G::ReplacementRecipient,
        source: G::DamageSource,
        outcome: G::ReplacementOutcome,
    },
    /// Move each legal target using the game's destination and placement policy.
    MoveTarget(G::TargetMovement),
    /// Move a set selected by the game, retaining its ownership and capture rules.
    MoveObjectSet {
        choice: ObjectSetChoice,
        selection: G::MovementSetSelection,
        destination: G::MovementDestination,
    },
    /// Move the attached object using the game's relation and placement policy.
    /// Entry readiness, region ordering and incarnation rules remain game-owned.
    MoveAttachedObject {
        destination: G::MovementDestination,
        policy: G::AttachedMovementPolicy,
    },
    /// Remove the live source's outgoing attachment relationships.
    DetachSource,
    /// Temporarily relocate objects, retaining a game-defined source relationship.
    ManageLinkedExile {
        recipient: G::LinkedMovementRecipient,
        kind: G::LinkedMovementKind,
    },
    MoveSource(SourceMovement<G::MovementDestination, G::MovementFollowup, G::RegionCardRegion>),
    /// An optional ordered sequence. An absent chooser uses the ability controller.
    /// Games validate required leading instructions before offering the choice.
    Optional {
        chooser: Option<G::DrawRecipient>,
        effects: Vec<G::OptionalEffect>,
    },
    /// Move a captured object using the game's identity and entry policy.
    /// Shared authoring does not resolve the identity or interpret entry riders.
    MoveResolutionObject {
        object: G::MovementObject,
        destination: G::MovementDestination,
        entry: G::MovementEntry,
    },
    /// Change counters on a game-selected recipient. The game owns quantity queries
    /// and optional-choice timing; the shared counter planner owns the changes.
    ChangeObjectCounters {
        optional: bool,
        /// `Some` selects one kind; `None` selects every kind.
        /// Games admit only meaningful combinations of selection and amount.
        counter: Option<G::CounterKind>,
        amount: G::CounterChangeAmount,
        recipient: G::CounterRecipient,
    },
    /// Apply the same counter change to every object in a game-selected set.
    PlaceCountersOnSet {
        counter: G::CounterKind,
        amount: i64,
        selection: G::CounterSetSelection,
    },
    /// Apply counters to players selected by the game's recipient vocabulary.
    ApplyPlayerCounters {
        counter: G::CounterKind,
        amount: G::PlayerCounterAmount,
        recipients: G::PlayerCounterRecipients,
    },
    /// Distribute a quantity over the ability's game-owned target selection.
    /// Allocation constraints and decision timing remain in the game adapter.
    DistributeCounters {
        counter: G::CounterKind,
        amount: G::CounterDistributionAmount,
    },
    /// Add the amounts multiplied by a game-defined characteristic count.
    ScaleCharacteristics {
        count: CountBasis<G::CharacteristicCount, G::CharacteristicSelector>,
        changes: CharacteristicValues<G::Characteristics, G::StaticCharacteristicAmount, N>,
        selector: G::CharacteristicSelector,
    },
    /// Add amounts scaled by counters, preserving the game's count-source rule.
    ScaleCharacteristicsByCounters {
        changes: CharacteristicValues<G::Characteristics, G::StaticCharacteristicAmount, N>,
        counter: G::CounterKind,
        selector: G::CharacteristicSelector,
        count_source: G::CounterCountSource,
    },
    /// Define only the present slots; absence is distinct from a zero expression.
    DefineCharacteristics {
        definitions:
            CharacteristicValues<G::Characteristics, Option<G::CharacteristicExpression>, N>,
    },
    /// Set base values using a game-owned expression, rather than adding a delta.
    SetBaseCharacteristics {
        value: G::BaseCharacteristicValue,
        recipient: G::CharacteristicRecipient,
    },
    /// Capture a selected set, then add changes, optionally scaled by its size.
    ModifyCharacteristicsOfSet {
        changes: CharacteristicValues<G::Characteristics, G::CharacteristicAmount, N>,
        selection: G::CharacteristicSetSelection,
        scale_by_count: bool,
        rider: G::CharacteristicRider,
    },
}

impl<G: EffectVocabulary<N>, const N: usize> EffectPrimitive<G, N> {
    /// The mandatory form draws before its controller chooses discards.
    #[must_use]
    pub fn draw_then_discard_chosen(
        draw_count: u16,
        discard_count: u16,
        recipient: G::DrawRecipient,
    ) -> Self {
        Self::DrawThenDiscardChosen {
            draw_count,
            discard_count,
            recipient,
            only_if_drawn: false,
            optional: false,
        }
    }
}
