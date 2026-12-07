//! Immediate changes to selected objects' participation in combat.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatMembershipKind {
    Remove,
    BecomeUnblocked,
}

impl CombatMembershipKind {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Remove => 1,
            Self::BecomeUnblocked => 2,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Remove),
            2 => Some(Self::BecomeUnblocked),
            _ => None,
        }
    }
}
