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
    /// One answer for each player that has answered, in the order asked.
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
