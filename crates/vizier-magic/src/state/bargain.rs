//! Immutable casting election; paying the associated additional cost commits it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BargainPayment {
    #[default]
    Unpaid,
    Paid,
}
impl BargainPayment {
    #[must_use]
    pub const fn is_paid(self) -> bool {
        matches!(self, Self::Paid)
    }
}
impl From<bool> for BargainPayment {
    fn from(paid: bool) -> Self {
        if paid { Self::Paid } else { Self::Unpaid }
    }
}
