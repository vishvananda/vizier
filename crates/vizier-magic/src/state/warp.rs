/// Whether this spell elected its printed warp alternative cost.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum WarpCost {
    #[default]
    Unpaid,
    Paid,
}
