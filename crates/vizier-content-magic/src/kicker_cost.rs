//! Kicker is an optional additional mana cost; multikicker permits repetition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KickerCost<M> {
    pub mana_cost: M,
    pub repeatable: bool,
}
impl<M> KickerCost<M> {
    #[must_use]
    pub const fn once(mana_cost: M) -> Self {
        Self {
            mana_cost,
            repeatable: false,
        }
    }
}
