use super::{ProgramId, TriggerStep};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActivationTiming {
    Any,
    Step {
        step: TriggerStep,
        /// Restricts the window to the activating player's turn, even when
        /// another player controls the ability's source.
        on_activators_turn: bool,
    },
    ControllerTurn,
    Sorcery,
    BeforeAttackers,
    /// The activating player's turn, before attackers have been declared.
    ActivatorTurnBeforeAttackers,
    OpponentTurnBeforeAttackers,
    Combat,
    ContinuouslyControlledSinceTurnStart,
    /// "Activate only as an instant": while the player has priority. A mana
    /// ability with this limit is never part of a payment (rule 605.3a).
    Instant,
}

impl ActivationTiming {
    #[must_use]
    pub const fn during_step(step: TriggerStep, on_activators_turn: bool) -> Self {
        Self::Step {
            step,
            on_activators_turn,
        }
    }

    /// Stable encoding tag. Upkeep windows retain their original tags;
    /// other step windows carry typed operands after tag 9.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Any => 1,
            Self::Step {
                step: TriggerStep::Upkeep,
                on_activators_turn: true,
            } => 2,
            Self::Step {
                step: TriggerStep::Upkeep,
                on_activators_turn: false,
            } => 7,
            Self::Step { .. } => 9,
            Self::ControllerTurn => 3,
            Self::OpponentTurnBeforeAttackers => 4,
            Self::Combat => 5,
            Self::Sorcery => 6,
            Self::ContinuouslyControlledSinceTurnStart => 8,
            Self::BeforeAttackers => 10,
            Self::ActivatorTurnBeforeAttackers => 11,
            Self::Instant => 12,
        }
    }

    /// Appends the canonical timing encoding to a semantic hasher.
    pub fn hash_into(self, hash: &mut vizier_core::CanonicalHasher) {
        hash.tag(self.tag());
        if let Self::Step {
            step,
            on_activators_turn,
        } = self
            && step != TriggerStep::Upkeep
        {
            hash.tag(step.tag());
            hash.bool(on_activators_turn);
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActivationAuthority {
    Controller,
    SourceOwner,
    AnyPlayer,
    AttachedController,
    OpponentsOfSourceController,
}

impl ActivationAuthority {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Controller => 1,
            Self::SourceOwner => 2,
            Self::AnyPlayer => 3,
            Self::AttachedController => 4,
            Self::OpponentsOfSourceController => 5,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Controller),
            2 => Some(Self::SourceOwner),
            3 => Some(Self::AnyPlayer),
            4 => Some(Self::AttachedController),
            5 => Some(Self::OpponentsOfSourceController),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActivationManaCost {
    AttachedObjectManaCost,
    /// Pay the registered mana cost, with CR 701.67 tapping assistance.
    Waterbend,
    /// Pay the mana cost of the activating source card itself.
    /// The catalog encoding is provisional until the next versioned wave.
    SourceObjectManaCost,
    /// "{X}, where X is its mana value": generic mana equal to the mana
    /// value of the card that has the ability.
    SourceObjectManaValue,
}

/// Generic mana that an activated ability's own text adds to or takes from
/// its total cost. The engine counts it once, as it determines that cost
/// (rules 601.2f and 602.2b). The program is read-only and reads the
/// ability's source and the activating player.
///
/// The compiler holds the program itself; a catalog holds its ID.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActivationCostAdjustment<P = ProgramId> {
    pub program: P,
    pub count: ActivationCostCount,
    /// Generic mana for each one counted.
    pub per: u32,
    /// Colored mana that a reduction also removes when its condition holds.
    pub colored: Option<crate::ColoredCostReduction>,
    pub direction: ActivationCostDirection,
}

/// What an [`ActivationCostAdjustment`] program counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivationCostCount {
    /// A condition: one when the program accepts, zero when it refuses.
    Condition,
    /// The integer that the program leaves in this register.
    Register(u16),
    /// A number of the object that the ability targets. The program does not
    /// run.
    OfTarget(ActivationTargetNumber),
}

/// The number that an [`ActivationCostCount::OfTarget`] reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivationTargetNumber {
    Power,
    ColorCount,
    /// Its counters of one kind (rule 122.1).
    Counters(vizier_rules::CounterKind),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivationCostDirection {
    Increase,
    Reduction,
}
