//! Operands of a static spell cost adjustment (rule 601.2f).

#![forbid(clippy::wildcard_enum_match_arm)]

/// Who casts the spell, relative to the source of the cost adjustment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpellCostPayer {
    Any,
    SourceController,
    Opponent,
    /// A player whose turn it is not: "except during its controller's turn".
    Nonactive,
}

impl SpellCostPayer {
    /// The integer operand of `SpellCostIncreaseForTypes`.
    #[must_use]
    pub const fn operand(self) -> i64 {
        match self {
            Self::Any => 0,
            Self::SourceController => 1,
            Self::Opponent => 2,
            Self::Nonactive => 3,
        }
    }

    /// The tag of `EmitSpellCostAdjustment` in hashes and on the wire.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Any => 1,
            Self::SourceController => 2,
            Self::Opponent => 3,
            Self::Nonactive => 4,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Any),
            2 => Some(Self::SourceController),
            3 => Some(Self::Opponent),
            4 => Some(Self::Nonactive),
            _ => None,
        }
    }
}
