/// Whether this spell elected its printed dash alternative cost.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DashCost {
    #[default]
    Unpaid,
    Paid,
}
