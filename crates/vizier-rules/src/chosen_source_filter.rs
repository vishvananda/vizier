/// Characteristic used to restrict a player-selected damage source.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ChosenSourceFilterKind {
    Any,
    Color,
    PermanentType,
    Source,
    /// The color that a permanent holds. The second operand is that color as
    /// `QueryKind::ObjectChosenColor` reads it, not a mask.
    ChosenColor,
}

impl ChosenSourceFilterKind {
    #[must_use]
    pub const fn runtime_tag(self) -> i64 {
        match self {
            Self::Any => 0,
            Self::Color => 1,
            Self::PermanentType => 2,
            Self::Source => 3,
            Self::ChosenColor => 4,
        }
    }

    #[must_use]
    pub const fn from_runtime_tag(tag: i64) -> Option<Self> {
        match tag {
            0 => Some(Self::Any),
            1 => Some(Self::Color),
            2 => Some(Self::PermanentType),
            3 => Some(Self::Source),
            4 => Some(Self::ChosenColor),
            _ => None,
        }
    }
}
