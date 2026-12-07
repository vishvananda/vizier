//! A threshold on one opponent, never a sum across opponents.
use crate::CounterKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpponentCounterThreshold {
    pub counter: CounterKind,
    pub count: u32,
}
