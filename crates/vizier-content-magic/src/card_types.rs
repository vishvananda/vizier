//! Card types that a card of a deck can have (rules 205.2a and 300.1).
#![forbid(clippy::wildcard_enum_match_arm)]

/// One of the nine card types that a printed card of a deck can have.
///
/// Kindred sits outside the 8-bit `RegionCardType` mask, so this type carries
/// its own 9-bit mask for value choices and predicates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum DeckCardType {
    Artifact = 1,
    Battle = 2,
    Creature = 3,
    Enchantment = 4,
    Instant = 5,
    Kindred = 6,
    Land = 7,
    Planeswalker = 8,
    Sorcery = 9,
}

impl DeckCardType {
    pub const ALL: [Self; 9] = [
        Self::Artifact,
        Self::Battle,
        Self::Creature,
        Self::Enchantment,
        Self::Instant,
        Self::Kindred,
        Self::Land,
        Self::Planeswalker,
        Self::Sorcery,
    ];

    /// Bitmask of all nine card types.
    pub const ALL_MASK: u16 = 0b1_1111_1111;

    /// Bitmask of the six permanent types (rule 110.4a).
    pub const PERMANENT_MASK: u16 = Self::Artifact.bit()
        | Self::Battle.bit()
        | Self::Creature.bit()
        | Self::Enchantment.bit()
        | Self::Land.bit()
        | Self::Planeswalker.bit();

    #[must_use]
    pub const fn tag(self) -> u8 {
        self as u8
    }

    #[must_use]
    pub const fn bit(self) -> u16 {
        1_u16 << (self as u8 - 1)
    }

    #[must_use]
    pub fn from_tag(tag: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.tag() == tag)
    }

    #[must_use]
    pub fn from_runtime_tag(tag: i64) -> Option<Self> {
        u8::try_from(tag).ok().and_then(Self::from_tag)
    }

    #[must_use]
    pub const fn oracle_name(self) -> &'static str {
        match self {
            Self::Artifact => "Artifact",
            Self::Battle => "Battle",
            Self::Creature => "Creature",
            Self::Enchantment => "Enchantment",
            Self::Instant => "Instant",
            Self::Kindred => "Kindred",
            Self::Land => "Land",
            Self::Planeswalker => "Planeswalker",
            Self::Sorcery => "Sorcery",
        }
    }

    #[must_use]
    pub fn from_oracle_name(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.oracle_name().eq_ignore_ascii_case(name))
    }
}
