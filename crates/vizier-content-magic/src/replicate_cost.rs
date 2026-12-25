//! Printed replicate costs, attached to the exact cast-trigger instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ReplicateCost<M> {
    Mana(M),
    Energy(u16),
    /// The mana cost of the spell that has the ability.
    SpellMana,
}
