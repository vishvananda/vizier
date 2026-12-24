use crate::{
    BasicLandType, CardTypeId, CounterKind, ExpansionCode, ManaColor, SubtypeId, SupertypeId,
};

/// A player value relative to the permanent supplying a set condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermanentSetController {
    SourceController,
    OpponentOfSourceController,
    SourceChosenPlayer { slot: u16 },
    AttachedObjectController,
}

/// A color word, a source-chosen color, or either of two colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PermanentSetColor {
    Constant(ManaColor),
    SourceChosenColor { slot: u16 },
    AnyOfTwo(ManaColor, ManaColor),
}

/// Whose turn the condition observes, relative to the source's controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SourceControllerTurnScope {
    /// The source's controller is the active player.
    ActivePlayer,
    /// The source's controller is not the active player.
    NonActivePlayer,
}

/// A registry-linked condition selector. Graveyard counts use the card
/// type or subtype fields only. Other predicates refer to the battlefield.
///
/// Required card types form a union; required subtypes form an intersection.
/// This describes an untargeted set, so targeting protections do not apply.
/// `source_controller_turn` is an independent conjunct: the condition holds
/// when the selected set is non-empty and the turn scope also holds.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PermanentSetPredicate {
    pub card_types: Vec<CardTypeId>,
    pub required_supertypes: Vec<SupertypeId>,
    pub required_subtypes: Vec<SubtypeId>,
    pub excluded_subtypes: Vec<SubtypeId>,
    pub controller: Option<PermanentSetController>,
    pub color: Option<PermanentSetColor>,
    pub nontoken: bool,
    pub original_expansion: Option<ExpansionCode>,
    pub exclude_source: bool,
    pub attached_basic_land_type: Option<BasicLandType>,
    pub source_controller_turn: Option<SourceControllerTurnScope>,
}

impl PermanentSetPredicate {
    /// The graveyard itself supplies the owner and excludes tokens.
    pub(crate) fn valid_graveyard_filter(&self) -> bool {
        (self.required_subtypes.is_empty()
            || (self.card_types.is_empty() && self.required_subtypes.len() == 1))
            && self.required_supertypes.is_empty()
            && self.excluded_subtypes.is_empty()
            && self.controller.is_none()
            && self.color.is_none()
            && !self.nontoken
            && self.original_expansion.is_none()
            && !self.exclude_source
            && self.source_controller_turn.is_none()
            && self.attached_basic_land_type.is_none()
    }

    /// Whether the predicate names a permanent set at all. A predicate that
    /// only carries a turn scope observes the turn and selects nothing.
    #[must_use]
    pub fn constrains_permanents(&self) -> bool {
        !self.card_types.is_empty()
            || !self.required_supertypes.is_empty()
            || !self.required_subtypes.is_empty()
            || !self.excluded_subtypes.is_empty()
            || self.controller.is_some()
            || self.color.is_some()
            || self.nontoken
            || self.original_expansion.is_some()
            || self.exclude_source
            || self.attached_basic_land_type.is_some()
    }
}

/// What a permanent-set condition asks of the selected set.
///
/// The default asks only whether the set has a member. A color comparison
/// instead reads the predicate's color as the color under test and asks
/// whether it is strictly the most common color across the rest of the set,
/// so a tie fails.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum PermanentSetQuantifier {
    #[default]
    AnyPermanent,
    OpponentCountersAtLeast(crate::OpponentCounterThreshold),
    SourceControllerHasCitysBlessing,
    SourceControllerHasEnduringStory,
    /// Hellbent observes the current controller's hand, without card identities.
    SourceControllerHandEmpty,
    /// The source controller has at least this many cards in hand.
    SourceControllerHandSizeAtLeast(u32),
    /// The source has at least one Equipment attached to it.
    SourceEquipped,
    /// Current life of the derived source controller, including the threshold.
    SourceControllerLifeAtMost(i64),
    /// At least one physical commander designated for this player is controlled by them.
    SourceControllerControlsOwnCommander,
    SourceControllerGainedLifeThisTurn,
    /// Positive threshold on the current controller’s actual draws.
    SourceControllerCardsDrawnThisTurnAtLeast(u32),
    /// Positive threshold on the current controller's spells at cast time.
    SourceControllerSpellsCastThisTurnAtLeast(Option<crate::SpellCastQualifier>, u32),
    SourceControllerCelebration,
    UniqueMostCommonColor,
    /// At least this many battlefield permanents satisfy the predicate.
    CountAtLeast(u32),
    SourceCounterCountExact {
        counter: CounterKind,
        count: u32,
    },
    SourceCounterCountAtLeast {
        counter: CounterKind,
        count: u32,
    },
    /// Whether the source controller has max speed (CR 702.178).
    SourceControllerMaxSpeed,
    /// Permanent cards (CR 110.4a), counted once each in the controller's graveyard.
    SourceControllerGraveyardPermanentCardCountAtLeast(u32),
    SourceControllerGraveyardCardCountAtLeast(u32),
    /// Distinct card types among cards in the source controller's graveyard.
    SourceControllerGraveyardCardTypesAtLeast(u32),
    /// Whether the permanent attached to the source has this current card type.
    AttachedObjectHasCardType(CardTypeId),
    /// Whether a different Aura shares the source's attached permanent.
    AttachedObjectHasOtherAura,
    AttachedObjectHasColor(ManaColor),
    AttachedObjectControllerControlsAnother(CardTypeId),
    /// Whether this condition program accepts the source and its controller.
    /// It is evaluated on layers 1 to 5 only, so the predicate stays empty.
    Program(crate::ProgramId),
}

/// A test over a selected set of permanents, or the negation of that test.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PermanentSetCondition {
    pub predicate: PermanentSetPredicate,
    pub quantifier: PermanentSetQuantifier,
    pub negated: bool,
}
