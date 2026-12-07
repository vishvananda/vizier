/// Whether a spell elected the emerge alternative cost (CR 702.119).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum EmergeCost {
    #[default]
    Unpaid,
    Paid,
}
impl EmergeCost {
    #[must_use]
    pub const fn is_paid(self) -> bool {
        matches!(self, Self::Paid)
    }
}
impl From<bool> for EmergeCost {
    fn from(value: bool) -> Self {
        if value { Self::Paid } else { Self::Unpaid }
    }
}
