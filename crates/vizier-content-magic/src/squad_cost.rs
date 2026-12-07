//! Printed squad costs; the election count belongs to the exact ability instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SquadCost<M> {
    Mana(M),
    ExileGraveyard(u16),
}
