/// Whether a spell elected the surge alternative cost (CR 702.117).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SurgeCost {
    #[default]
    Unpaid,
    Paid,
}
impl SurgeCost {
    #[must_use]
    pub const fn is_paid(self) -> bool {
        matches!(self, Self::Paid)
    }
}
impl From<bool> for SurgeCost {
    fn from(value: bool) -> Self {
        if value { Self::Paid } else { Self::Unpaid }
    }
}
