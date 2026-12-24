//! Immediate changes to selected objects' participation in combat.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatMembershipKind {
    Remove,
    BecomeUnblocked,
    /// Rule 509.1h: an effect makes an attacking creature blocked.
    BecomeBlocked,
}

impl CombatMembershipKind {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Remove => 1,
            Self::BecomeUnblocked => 2,
            Self::BecomeBlocked => 3,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Remove),
            2 => Some(Self::BecomeUnblocked),
            3 => Some(Self::BecomeBlocked),
            _ => None,
        }
    }
}
