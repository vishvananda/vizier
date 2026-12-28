//! Immutable casting election; paying the associated additional cost commits it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum CasualtyPayment {
    #[default]
    Unpaid,
    Paid,
}
impl CasualtyPayment {
    #[must_use]
    pub const fn is_paid(self) -> bool {
        matches!(self, Self::Paid)
    }
}
impl From<bool> for CasualtyPayment {
    fn from(paid: bool) -> Self {
        if paid { Self::Paid } else { Self::Unpaid }
    }
}
