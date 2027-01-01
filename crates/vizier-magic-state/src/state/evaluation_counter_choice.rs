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
    /// The permanents whose amounts are being chosen. With a common donor
    /// these are the recipients, otherwise they supply the counters.
    pub holders: Vec<ObjectId>,
    /// The permanent that each chosen counter goes to. A removal has none.
    pub destination: Option<ObjectId>,
    /// The only permanent supplying a divided move. Mutually exclusive
    /// with a common destination.
    pub donor: Option<ObjectId>,
    /// The only eligible counter kind, or None to allow any kind.
    pub kind: Option<CounterKindId>,
    /// The least and the most counters of all picks together.
    pub minimum: u32,
    pub maximum: u32,
    /// The answers so far, and the numbers that were not asked. No counter
    /// changes until the last one.
    pub picks: Vec<CounterNumberPick>,
}

impl CounterChoiceInstruction {
    /// A divided move chooses zero or more counters of a single kind
    /// from a common supply. Each recipient has its own question.
    #[must_use]
    pub fn valid_direction(&self) -> bool {
        self.donor.is_none_or(|source| {
            self.destination.is_none()
                && self.kind.is_some()
                && self.minimum == 0
                && self.maximum == u32::MAX
                && !self.holders.contains(&source)
                && self
                    .holders
                    .iter()
                    .collect::<std::collections::BTreeSet<_>>()
                    .len()
                    == self.holders.len()
        })
    }

    /// Whether a counter kind may be included in this instruction.
    #[must_use]
    pub fn allows_kind(&self, kind: CounterKindId) -> bool {
        self.kind.is_none_or(|allowed| allowed == kind)
    }

    /// Check the kind of every retained answer before using the instruction.
    #[must_use]
    pub fn has_valid_pick_kinds(&self) -> bool {
        self.picks.iter().all(|pick| self.allows_kind(pick.kind))
    }
}

#[cfg(test)]
mod tests {
    use super::{CounterChoiceInstruction, CounterKindId, CounterNumberPick};
    use vizier_core::PlayerId;

    #[test]
    fn retained_picks_obey_optional_kind_restriction() {
        let mut request = CounterChoiceInstruction {
            player: PlayerId(1),
            holders: vec![],
            destination: None,
            donor: None,
            kind: Some(CounterKindId(1)),
            minimum: 0,
            maximum: 4,
            picks: vec![CounterNumberPick {
                holder: 0,
                kind: CounterKindId(1),
                number: 2,
                more: false,
            }],
        };
        assert!(request.has_valid_pick_kinds());
        assert!(!request.allows_kind(CounterKindId(2)));
        request.picks[0].kind = CounterKindId(2);
        assert!(!request.has_valid_pick_kinds());
        request.kind = None;
        assert!(request.allows_kind(CounterKindId(2)));
        assert!(request.has_valid_pick_kinds());
    }
}
