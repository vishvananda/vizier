//! Contracts for the perpetual changes of digital cards.

use super::{
    ActionContract, ActionKind, ActionSuspension, ActionVisibility, ProgramKind, ValueType,
};

/// The characteristic that a `PerpetualCharacteristic` action changes, with
/// the meaning of its value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PerpetualCharacteristic {
    /// The base power.
    BasePower,
    /// The base toughness.
    BaseToughness,
    /// A mask of permanent types that the card gains.
    AddCardTypes,
    /// A mask of permanent types that replace the card types.
    SetCardTypes,
    /// A mask of colors that the card gains.
    AddColors,
    /// A mask of colors that replace the colors.
    SetColors,
    /// No value: the card loses all abilities.
    LoseAllAbilities,
    /// The tag of a keyword that the card loses.
    LoseKeyword,
    /// An amount by which the cards of the set intensify.
    Intensify,
    /// An amount by which every card that the controller owns with the
    /// definition of the card of the set intensifies.
    IntensifyNamesakes,
    /// An amount by which every Chorus card that the controller owns
    /// intensifies.
    IntensifyChorus,
}

impl PerpetualCharacteristic {
    const ALL: [Self; 11] = [
        Self::BasePower,
        Self::BaseToughness,
        Self::AddCardTypes,
        Self::SetCardTypes,
        Self::AddColors,
        Self::SetColors,
        Self::LoseAllAbilities,
        Self::LoseKeyword,
        Self::Intensify,
        Self::IntensifyNamesakes,
        Self::IntensifyChorus,
    ];

    #[must_use]
    pub const fn tag(self) -> i64 {
        match self {
            Self::BasePower => 1,
            Self::BaseToughness => 2,
            Self::AddCardTypes => 3,
            Self::SetCardTypes => 4,
            Self::AddColors => 5,
            Self::SetColors => 6,
            Self::LoseAllAbilities => 7,
            Self::LoseKeyword => 8,
            Self::Intensify => 9,
            Self::IntensifyNamesakes => 10,
            Self::IntensifyChorus => 11,
        }
    }

    #[must_use]
    pub fn from_tag(tag: i64) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.tag() == tag)
    }
}

/// Every change acts on the cards of one set, and its work is one row per card.
pub(super) const fn contract(kind: ActionKind) -> ActionContract {
    let inputs: &[ValueType] = if matches!(
        kind,
        ActionKind::PerpetualPowerToughness | ActionKind::PerpetualCharacteristic
    ) {
        // Two numbers: power and toughness, or a characteristic and its value.
        &[ValueType::ObjectSet, ValueType::Int, ValueType::Int]
    } else if matches!(kind, ActionKind::PerpetualSubtype) {
        &[ValueType::ObjectSet, ValueType::Subtype]
    } else {
        // A keyword tag, a change of the generic cost or a companion ordinal.
        &[ValueType::ObjectSet, ValueType::Int]
    };
    ActionContract {
        inputs,
        required_capabilities: &[],
        allowed_program_kinds: &[ProgramKind::Resolution, ProgramKind::TriggerResolution],
        visibility: ActionVisibility::Public,
        suspension: ActionSuspension::Never,
        base_work: 1,
        per_item_work: 1,
    }
}
