/// Whether this spell elected its printed offspring additional cost.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum OffspringCost {
    #[default]
    Unpaid,
    Paid,
}
