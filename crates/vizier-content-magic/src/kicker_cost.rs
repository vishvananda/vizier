//! Kicker is an optional additional mana cost; multikicker permits repetition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KickerCost<M> {
    pub mana_cost: M,
    pub repeatable: bool,
    /// The second cost of "Kicker A and/or B" (rule 702.33b). Each is paid
    /// at most once, and both are mana.
    pub second: Option<M>,
}
impl<M> KickerCost<M> {
    #[must_use]
    pub const fn once(mana_cost: M) -> Self {
        Self {
            mana_cost,
            repeatable: false,
            second: None,
        }
    }
}
