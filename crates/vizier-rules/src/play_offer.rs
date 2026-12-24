//! The offer to cast or play cards while an instruction resolves (rules
//! 601.2, 608.2g and 305).
//!
//! `ActionKind::OfferPlays` takes the player, the offered cards, the code of
//! `OfferTerms`, the number of plays and the card types a spell must have.
//! The optional last operand is the greatest mana value of a spell.

use crate::PlayTerms;

/// The most cards that one offer can hold and the most plays it can give. A
/// count of "any number" is this value.
pub const MAXIMUM_OFFERED_PLAYS: u16 = 1024;

/// What an offer lets the player do with the offered cards.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OfferTerms {
    /// The player can play a land (rules 305.2 and 305.3).
    pub lands: bool,
    /// The terms of a permitted cast. An offer states `free` and `exiles`.
    pub terms: PlayTerms,
    /// The offer is of copies of the cards, this many of each (rule 707.12).
    /// Zero offers the cards themselves. A copy that no play takes ceases to
    /// exist when the offer ends (rule 704.5e).
    pub copies: u8,
    /// The offer gives at most one play of the cards of each owner: after a
    /// play, the other cards of that owner leave the offer.
    pub one_per_owner: bool,
}

/// The most copies of each card that one offer makes.
pub const MAXIMUM_CARD_COPIES: u8 = 7;

impl OfferTerms {
    const LANDS: i64 = 1;
    /// A spell costs what it normally costs.
    const PAID: i64 = 2;
    const EXILES: i64 = 4;
    /// The place of the number of copies, above the terms.
    const COPIES: i64 = 8;
    /// Above each number of copies.
    const ONE_PER_OWNER: i64 = Self::COPIES * (MAXIMUM_CARD_COPIES as i64 + 1);

    #[must_use]
    pub const fn code(self) -> i64 {
        (if self.lands { Self::LANDS } else { 0 })
            | (if self.terms.free { 0 } else { Self::PAID })
            | (if self.terms.exiles { Self::EXILES } else { 0 })
            | (self.copies as i64 * Self::COPIES)
            | (if self.one_per_owner {
                Self::ONE_PER_OWNER
            } else {
                0
            })
    }

    /// The terms of a code. An unknown bit gives no terms.
    #[must_use]
    #[expect(
        clippy::cast_sign_loss,
        reason = "the first test bounds the number of copies"
    )]
    pub const fn from_code(code: i64) -> Option<Self> {
        if code < 0 || code >= 2 * Self::ONE_PER_OWNER {
            return None;
        }
        Some(Self {
            lands: code & Self::LANDS != 0,
            one_per_owner: code & Self::ONE_PER_OWNER != 0,
            copies: ((code % Self::ONE_PER_OWNER) / Self::COPIES) as u8,
            terms: PlayTerms {
                free: code & Self::PAID == 0,
                mana: crate::GrantMana::Normal,
                exiles: code & Self::EXILES != 0,
                entry: crate::EntryTerm::None,
            },
        })
    }
}
