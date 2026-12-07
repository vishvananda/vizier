/// Whether this spell elected its printed spectacle alternative cost.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum SpectacleCost {
    #[default]
    Unpaid,
    Paid,
}
