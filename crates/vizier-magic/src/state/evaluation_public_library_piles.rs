//! The public window and three resolution answers for a library partition.
use vizier_core::{CanonicalEncode, CanonicalHasher, ObjectId, PlayerId};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicLibraryPileRequest {
    pub controller: PlayerId,
    pub count: u16,
    pub opponent_separates: bool,
    /// Original library incarnations in top-to-bottom order.
    pub window: Vec<ObjectId>,
    pub phase: PublicLibraryPilePhase,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublicLibraryPilePhase {
    Reveal,
    Nominate {
        first: Option<u8>,
    },
    Partition {
        opponent: Option<PlayerId>,
    },
    Choose {
        opponent: PlayerId,
        first: u8,
    },
    OrderGraveyard {
        opponent: PlayerId,
        first: u8,
        choose_second: bool,
    },
}

impl CanonicalEncode for PublicLibraryPileRequest {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.u32(self.controller.0);
        hash.u32(u32::from(self.count));
        hash.bool(self.opponent_separates);
        hash.u32(u32::try_from(self.window.len()).expect("bounded library window"));
        for card in &self.window {
            hash.value(card);
        }
        match self.phase {
            PublicLibraryPilePhase::Reveal => hash.tag(0),
            PublicLibraryPilePhase::Nominate { first } => {
                hash.tag(1);
                hash.bool(first.is_some());
                if let Some(first) = first {
                    hash.tag(first);
                }
            }
            PublicLibraryPilePhase::Partition { opponent } => {
                hash.tag(2);
                hash.bool(opponent.is_some());
                if let Some(opponent) = opponent {
                    hash.u32(opponent.0);
                }
            }
            PublicLibraryPilePhase::Choose { opponent, first } => {
                hash.tag(3);
                hash.u32(opponent.0);
                hash.tag(first);
            }
            PublicLibraryPilePhase::OrderGraveyard {
                opponent,
                first,
                choose_second,
            } => {
                hash.tag(4);
                hash.u32(opponent.0);
                hash.tag(first);
                hash.bool(choose_second);
            }
        }
    }
}
