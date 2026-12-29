//! The qualities that restricted mana reads of a spell or a source (CR 106.6).
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    CardTypeId, ManaColor, RegionCardType, SemanticRegistries, SubtypeId, Supertype, SupertypeId,
};

/// The largest mana value bound a restriction can state.
pub const MAXIMUM_MANA_SPEND_VALUE: u16 = 2047;

/// A quality that is no printed type, color or supertype. Costs are paid
/// while the spell is on the stack, so it is read there (CR 601.2f-h).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ManaSpendFact {
    /// The chosen value of X counts (CR 202.3e).
    ManaValueAtLeast(u16),
    /// Exactly this many of the five colors.
    ExactColorCount(u8),
    /// A spell with {X} in its mana cost.
    VariableCost,
    NoAbilities,
    /// The commander of the player who pays (CR 903.3).
    Commander,
    /// The creature type chosen for the source. A unit of mana carries the
    /// chosen subtype itself, so one that still says this permits nothing.
    ChosenCreatureType,
}

impl ManaSpendFact {
    /// The stable codec, hash and state tag.
    #[must_use]
    pub const fn tag(&self) -> u8 {
        match self {
            Self::ManaValueAtLeast(_) => 2,
            Self::ExactColorCount(_) => 7,
            Self::VariableCost => 3,
            Self::NoAbilities => 4,
            Self::Commander => 5,
            Self::ChosenCreatureType => 6,
        }
    }
}

/// Source-level quality. A subtype is its registered name, which the catalog
/// resolves to an identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ManaSpendQualitySpec {
    Any,
    CardType(RegionCardType),
    Subtype(&'static str),
    Supertype(Supertype),
    /// One of the five colors. Colorless has its own quality.
    Color(ManaColor),
    Colorless,
    Multicolored,
    Fact(ManaSpendFact),
}

/// Catalog-level quality of a spell or an ability source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ManaSpendQuality {
    Any,
    CardType(CardTypeId),
    Subtype(SubtypeId),
    Supertype(SupertypeId),
    Color(ManaColor),
    Colorless,
    Multicolored,
    Fact(ManaSpendFact),
}

impl ManaSpendQuality {
    /// Every identity is in the catalog, a color is one of the five, and a
    /// bound is in range.
    #[must_use]
    pub fn is_registered(self, registries: &SemanticRegistries) -> bool {
        match self {
            Self::CardType(id) => registries.card_types.get(id).is_some(),
            Self::Subtype(id) => registries.subtypes.get(id).is_some(),
            Self::Supertype(id) => registries.supertypes.get(id).is_some(),
            Self::Color(color) => color.runtime_bit() != 0,
            Self::Fact(ManaSpendFact::ManaValueAtLeast(value)) => {
                (1..=MAXIMUM_MANA_SPEND_VALUE).contains(&value)
            }
            Self::Fact(ManaSpendFact::ExactColorCount(value)) => value <= 5,
            Self::Fact(
                ManaSpendFact::VariableCost
                | ManaSpendFact::NoAbilities
                | ManaSpendFact::Commander
                | ManaSpendFact::ChosenCreatureType,
            )
            | Self::Any
            | Self::Colorless
            | Self::Multicolored => true,
        }
    }
}
