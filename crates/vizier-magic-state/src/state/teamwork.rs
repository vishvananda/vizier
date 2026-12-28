//! Immutable casting election; paying the associated additional cost commits it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum TeamworkPayment {
    #[default]
    Unpaid,
    Paid,
    Declined,
}
impl TeamworkPayment {
    #[must_use]
    pub const fn tag(self) -> u32 {
        match self {
            Self::Unpaid => 0,
            Self::Paid => 1,
            Self::Declined => 2,
        }
    }
    #[must_use]
    pub const fn is_paid(self) -> bool {
        matches!(self, Self::Paid)
    }
}
impl From<bool> for TeamworkPayment {
    fn from(paid: bool) -> Self {
        if paid { Self::Paid } else { Self::Unpaid }
    }
}
