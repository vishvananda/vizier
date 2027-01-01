//! The frozen candidates and finished answers of players who each choose
//! objects of theirs for one later instruction.
use vizier_core::{CanonicalEncode, CanonicalHasher, ObjectId, PlayerId};
use vizier_rules::ChoosingPlayers;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayersObjectSelectionInstruction {
    /// The player that `choosers` is relative to.
    pub player: PlayerId,
    pub choosers: ChoosingPlayers,
    /// The candidates of all players. Each chooser gets its own part.
    pub candidates: Vec<ObjectId>,
    pub minimum: u16,
    pub maximum: u16,
    /// The candidates are cards in the choosers' hands, which are hidden.
    pub hands: bool,
    /// Answers in the order asked. An owner can follow the library end
    /// selection with one order per end containing at least two cards.
    pub answers: Vec<PlayerObjectAnswer>,
    /// The descriptions that the chosen objects of one player stand for, each
    /// for one of its own. Empty when the bounds alone limit the answer.
    pub descriptions: Vec<Vec<ObjectId>>,
    /// The condition that the whole answer of one player meets. Such a player
    /// chooses any number of objects.
    pub test: Option<super::SelectionTest>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerObjectAnswer {
    pub player: PlayerId,
    pub objects: Vec<ObjectId>,
}

impl PlayersObjectSelectionInstruction {
    /// Validate the structure of a saved answer prefix before the resolution
    /// owner replays it against the exact live domains.
    #[must_use]
    pub fn valid_answer_sequence(&self) -> bool {
        use std::collections::BTreeSet;

        let edges = self.choosers == ChoosingPlayers::OwnerLibraryEdges;
        if edges
            && (self.minimum != 0
                || self.maximum != vizier_rules::MAXIMUM_BOUNDED_ITEMS
                || self.hands
                || !self.descriptions.is_empty()
                || self.test.is_some())
        {
            return false;
        }
        let mut seen = BTreeSet::new();
        for answers in self
            .answers
            .chunk_by(|left, right| left.player == right.player)
        {
            let [selection, orders @ ..] = answers else {
                return false;
            };
            if !seen.insert(selection.player) || (!edges && !orders.is_empty()) {
                return false;
            }
            if orders.is_empty() {
                continue;
            }
            // The optional orders are top first, then bottom. Some of the
            // selected objects can be tokens and require no card order.
            let top = selection.objects.iter().collect::<BTreeSet<_>>();
            let mut ends = orders.iter().map(|answer| {
                let subset = answer.objects.iter().all(|id| top.contains(id));
                let disjoint = answer.objects.iter().all(|id| !top.contains(id));
                (answer.objects.len() >= 2).then_some((subset, disjoint))
            });
            if !matches!(
                (ends.next(), ends.next(), ends.next()),
                (Some(Some((true, false) | (false, true))), None, None)
                    | (Some(Some((true, false))), Some(Some((false, true))), None)
            ) {
                return false;
            }
        }
        true
    }
}

impl CanonicalEncode for PlayersObjectSelectionInstruction {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.value(&self.player);
        hash.i64(self.choosers.operand());
        super::hash::hash_len(hash, self.candidates.len());
        for candidate in &self.candidates {
            hash.value(candidate);
        }
        hash.u32(u32::from(self.minimum));
        hash.u32(u32::from(self.maximum));
        hash.u32(u32::from(self.hands));
        super::hash::hash_len(hash, self.answers.len());
        for answer in &self.answers {
            hash.value(&answer.player);
            super::hash::hash_len(hash, answer.objects.len());
            for object in &answer.objects {
                hash.value(object);
            }
        }
        // A request without descriptions keeps its hash.
        if !self.descriptions.is_empty() {
            super::hash::hash_len(hash, self.descriptions.len());
            for description in &self.descriptions {
                super::hash::hash_len(hash, description.len());
                for object in description {
                    hash.value(object);
                }
            }
        }
        // A request without a test keeps its hash.
        if let Some(test) = &self.test {
            hash.value(test);
        }
    }
}
