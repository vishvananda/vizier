//! Per-player setup facts, shared by root games and subgames.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpeningHandState {
    pub starting_size: u32,
    pub free_mulligans: u32,
    pub mulligans_taken: u32,
    pub status: OpeningHandStatus,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OpeningHandStatus {
    ChoosingStartingPlayer,
    Deciding,
    Kept,
    MulliganDeclared,
    Bottoming,
    PregameFinished,
}

impl OpeningHandState {
    #[must_use]
    pub const fn new(starting_size: u32, free_mulligans: u32) -> Self {
        Self {
            starting_size,
            free_mulligans,
            mulligans_taken: 0,
            status: OpeningHandStatus::Deciding,
        }
    }

    #[must_use]
    pub const fn bottom_count(self) -> u32 {
        match self.mulligans_taken.checked_sub(self.free_mulligans) {
            Some(count) => count,
            None => 0,
        }
    }

    #[must_use]
    pub const fn can_mulligan(self) -> bool {
        self.bottom_count() < self.starting_size
    }

    #[must_use]
    pub const fn is_valid(self) -> bool {
        self.bottom_count() <= self.starting_size
            && match self.status {
                OpeningHandStatus::MulliganDeclared => self.can_mulligan(),
                OpeningHandStatus::Bottoming => self.bottom_count() > 0,
                OpeningHandStatus::ChoosingStartingPlayer => self.mulligans_taken == 0,
                OpeningHandStatus::Deciding
                | OpeningHandStatus::Kept
                | OpeningHandStatus::PregameFinished => true,
            }
    }

    #[must_use]
    pub fn permits(self, after: Self) -> bool {
        self.starting_size == after.starting_size
            && self.free_mulligans == after.free_mulligans
            && after.is_valid()
            && match (self.status, after.status) {
                (
                    OpeningHandStatus::Deciding,
                    OpeningHandStatus::Kept | OpeningHandStatus::MulliganDeclared,
                )
                | (
                    OpeningHandStatus::ChoosingStartingPlayer | OpeningHandStatus::Bottoming,
                    OpeningHandStatus::Deciding,
                )
                | (OpeningHandStatus::Kept, OpeningHandStatus::PregameFinished) => {
                    self.mulligans_taken == after.mulligans_taken
                }
                (
                    OpeningHandStatus::MulliganDeclared,
                    OpeningHandStatus::Deciding | OpeningHandStatus::Bottoming,
                ) => self.mulligans_taken.checked_add(1) == Some(after.mulligans_taken),
                _ => false,
            }
    }
}
