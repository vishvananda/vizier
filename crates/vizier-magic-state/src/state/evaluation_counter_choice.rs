//! The retained choice of counters to remove or move (rule 608.2d).

use vizier_core::{ObjectId, PlayerId};

use super::CounterKindId;

/// One number of the counters of one kind on one holder. A number above the
/// largest of a question takes more than one of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CounterNumberPick {
    /// The place of the holder in the holders of the choice.
    pub holder: u16,
    pub kind: CounterKindId,
    pub number: u8,
    /// Whether the same holder and kind take a further number.
    pub more: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CounterChoiceInstruction {
    pub player: PlayerId,
    /// The permanents that held counters as the instruction began.
    pub holders: Vec<ObjectId>,
    /// The permanent that each chosen counter goes to. A removal has none.
    pub destination: Option<ObjectId>,
    /// The least and the most counters of all picks together.
    pub minimum: u32,
    pub maximum: u32,
    /// The answers so far, and the numbers that were not asked. No counter
    /// changes until the last one.
    pub picks: Vec<CounterNumberPick>,
}
