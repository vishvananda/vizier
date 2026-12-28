/// Whether the spell elected its printed blitz alternative cost.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum BlitzCost {
    #[default]
    Unpaid,
    Paid,
}
