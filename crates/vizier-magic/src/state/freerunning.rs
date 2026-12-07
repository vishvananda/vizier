/// Whether this spell elected its printed freerunning alternative cost.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum FreerunningCost {
    #[default]
    Unpaid,
    Paid,
}
