//! The offer to cast or play cards while an instruction resolves (rules
//! 601.2, 608.2g and 305).
//!
//! `ActionKind::OfferPlays` takes the player, the offered cards, the code of
//! `OfferTerms`, the number of plays and the code of `OfferFace`. The
//! optional operands are the greatest mana value of a spell and then either a
//! subtype that the spell must have or an object that the spell must share a
//! card type with (rule 601.3e). That last test reads the card types of the
//! object, Kindred with them (rule 308.1).
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::{PlayTerms, SpellGraveyard};

/// The most cards that one offer can hold and the most plays it can give. A
/// count of "any number" is this value.
pub const MAXIMUM_OFFERED_PLAYS: u16 = 1024;

/// What an offer lets the player do with the offered cards.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OfferTerms {
    /// The player can play a land (rules 305.2 and 305.3).
    pub lands: bool,
    /// The terms of a permitted cast. A graveyard replacement applies to the spell.
    pub terms: PlayTerms,
    /// The offer is of copies of the cards, this many of each (rule 707.12).
    /// Zero offers the cards themselves. A copy that no play takes ceases to
    /// exist when the offer ends (rule 704.5e).
    pub copies: u8,
    /// The offer gives at most one play of the cards of each owner: after a
    /// play, the other cards of that owner leave the offer.
    pub one_per_owner: bool,
    /// The player cannot decline while a card can be cast without the
    /// activation of a mana ability (rules 601.3 and 608.2g).
    pub mandatory: bool,
    /// What a spell costs instead of its mana cost, apart from life. The
    /// terms of such a cast are `free`.
    pub parts: OfferedParts,
}

/// One part of a cost that takes the place of a mana cost (rule 118.9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferedPart {
    /// Discard one card.
    DiscardCard,
    /// Pay the suspend cost of the card (rule 702.62a). Only a card that has
    /// one can be cast so.
    SuspendCost,
}

impl OfferedPart {
    const fn bit(self) -> u8 {
        match self {
            Self::DiscardCard => 1,
            Self::SuspendCost => 2,
        }
    }
}

/// The parts of an alternative cost of an offered cast. All of them are paid.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct OfferedParts {
    /// One bit for each kind of [`OfferedPart`].
    kinds: u8,
    /// The generic mana of the price (rule 107.4b); zero asks none.
    generic: u8,
}

impl OfferedParts {
    /// Each kind of part, in the order of payment.
    const KINDS: [OfferedPart; 2] = [OfferedPart::DiscardCard, OfferedPart::SuspendCost];
    /// Above each set of kinds.
    const KIND_SETS: i64 = 4;
    /// Above each value of [`Self::code`].
    const END: i64 = Self::KIND_SETS * 256;

    pub const NONE: Self = Self {
        kinds: 0,
        generic: 0,
    };

    #[must_use]
    pub const fn with(self, part: OfferedPart) -> Self {
        Self {
            kinds: self.kinds | part.bit(),
            ..self
        }
    }

    /// The same parts and this much generic mana.
    #[must_use]
    pub const fn with_generic(self, generic: u8) -> Self {
        Self { generic, ..self }
    }

    #[must_use]
    pub const fn generic(self) -> u8 {
        self.generic
    }

    #[must_use]
    pub const fn has(self, part: OfferedPart) -> bool {
        self.kinds & part.bit() != 0
    }

    #[must_use]
    pub const fn is_empty(self) -> bool {
        self.kinds == 0 && self.generic == 0
    }

    pub fn iter(self) -> impl Iterator<Item = OfferedPart> {
        Self::KINDS.into_iter().filter(move |&part| self.has(part))
    }

    const fn code(self) -> i64 {
        self.kinds as i64 + Self::KIND_SETS * self.generic as i64
    }

    /// The parts of a code below [`Self::END`].
    const fn from_code(code: i64) -> Self {
        Self {
            kinds: (code % Self::KIND_SETS).to_le_bytes()[0],
            generic: (code / Self::KIND_SETS).to_le_bytes()[0],
        }
    }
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
    /// A spell costs life equal to its mana value instead of its mana cost.
    const LIFE: i64 = 2 * Self::ONE_PER_OWNER;
    const MANDATORY: i64 = 2 * Self::LIFE;
    /// The place of the parts of an alternative cost, above the terms.
    const PARTS: i64 = 2 * Self::MANDATORY;
    /// The place of the mana spending term, above the parts.
    const MANA: i64 = OfferedParts::END * Self::PARTS;
    /// Above each term.
    const BOTTOM: i64 = 4 * Self::MANA;
    const FILTERED_EXILE: i64 = 2 * Self::BOTTOM;
    const END: i64 = 2 * Self::FILTERED_EXILE;

    #[must_use]
    pub const fn code(self) -> i64 {
        (if self.lands { Self::LANDS } else { 0 })
            | (if self.terms.free { 0 } else { Self::PAID })
            | match self.terms.graveyard {
                SpellGraveyard::Unchanged => 0,
                SpellGraveyard::Exile => Self::EXILES,
                SpellGraveyard::ExileOwnedInstantOrSorcery => Self::FILTERED_EXILE,
                SpellGraveyard::OwnersLibraryBottom => Self::BOTTOM,
            }
            | (self.copies as i64 * Self::COPIES)
            | (if self.one_per_owner {
                Self::ONE_PER_OWNER
            } else {
                0
            })
            | (if self.terms.life { Self::LIFE } else { 0 })
            | (if self.mandatory { Self::MANDATORY } else { 0 })
            | (self.parts.code() * Self::PARTS)
            | (match self.terms.mana {
                crate::GrantMana::Normal => 0,
                crate::GrantMana::AnyColor => 1,
                crate::GrantMana::AnyType => 2,
                crate::GrantMana::ColorlessAsAnyColor => 3,
            } * Self::MANA)
    }

    /// The terms of a code. An unknown bit gives no terms.
    #[must_use]
    #[expect(
        clippy::cast_sign_loss,
        reason = "the first test bounds the number of copies"
    )]
    pub const fn from_code(code: i64) -> Option<Self> {
        if code < 0
            || code >= Self::END
            || (code & Self::FILTERED_EXILE != 0 && code != (Self::FILTERED_EXILE | Self::PAID))
            || (code & Self::BOTTOM != 0
                && (code & (Self::EXILES | Self::LANDS | Self::LIFE) != 0
                    || code & Self::PAID == 0
                    || code % Self::ONE_PER_OWNER >= Self::COPIES))
            || (code & Self::LIFE != 0 && code & Self::PAID == 0)
            || (code % Self::MANA >= Self::PARTS && code & Self::PAID != 0)
        {
            return None;
        }
        Some(Self {
            lands: code & Self::LANDS != 0,
            one_per_owner: code & Self::ONE_PER_OWNER != 0,
            mandatory: code & Self::MANDATORY != 0,
            parts: OfferedParts::from_code(code % Self::MANA / Self::PARTS),
            copies: ((code % Self::ONE_PER_OWNER) / Self::COPIES) as u8,
            terms: PlayTerms {
                free: code & Self::PAID == 0,
                life: code & Self::LIFE != 0,
                mana: match (code % Self::BOTTOM) / Self::MANA {
                    0 => crate::GrantMana::Normal,
                    1 => crate::GrantMana::AnyColor,
                    2 => crate::GrantMana::AnyType,
                    3 => crate::GrantMana::ColorlessAsAnyColor,
                    _ => return None,
                },
                graveyard: if code & Self::FILTERED_EXILE != 0 {
                    SpellGraveyard::ExileOwnedInstantOrSorcery
                } else if code & Self::EXILES != 0 {
                    SpellGraveyard::Exile
                } else if code & Self::BOTTOM != 0 {
                    SpellGraveyard::OwnersLibraryBottom
                } else {
                    SpellGraveyard::Unchanged
                },
                entry: crate::EntryTerm::None,
            },
        })
    }
}

/// How the card types and the subtype of an offer join.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FaceTypes {
    /// The face has one of the card types, and the subtype if one is stated.
    #[default]
    OneOf,
    /// "A Vehicle or artifact creature spell": the face has the stated
    /// subtype, or every one of the card types and none of the excluded ones.
    SubtypeOrEvery,
}

/// What the face of an offered spell must be (rule 601.3e), apart from its
/// mana value and its subtype, which have their own operands. Zero accepts
/// every face.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each restriction has its own bit in the operand"
)]
pub struct OfferFace {
    /// The spell has one of these card types, as the runtime bits of the
    /// region card types. Zero accepts every type.
    pub card_types: u8,
    /// The spell has none of these card types.
    pub excluded_types: u8,
    /// The spell has one of these colors, as the runtime bits of the mana
    /// colors. Zero accepts every color.
    pub colors: u8,
    /// The mana value equals the bound of the offer instead of not exceeding
    /// it.
    pub exact_value: bool,
    /// The spell is cast transformed: only the back face of the card.
    pub transformed: bool,
    /// How the card types and the subtype join.
    pub types: FaceTypes,
    /// The spell is not legendary.
    pub nonlegendary: bool,
    /// The spell shares a name with a spell cast by any player this turn.
    pub name_cast_this_turn: bool,
    /// The mana value is at least this, below 16.
    pub minimum_value: u8,
}

impl OfferFace {
    const COLORS: u32 = 0x1f;

    #[must_use]
    pub const fn code(self) -> u32 {
        self.card_types as u32
            | ((self.excluded_types as u32) << 8)
            | ((self.colors as u32) << 16)
            | ((self.exact_value as u32) << 21)
            | ((self.transformed as u32) << 22)
            | (((self.minimum_value & 0xf) as u32) << 23)
            | (matches!(self.types, FaceTypes::SubtypeOrEvery) as u32) << 27
            | ((self.nonlegendary as u32) << 28)
            | ((self.name_cast_this_turn as u32) << 29)
    }

    /// The face of a code. An unknown bit gives none.
    #[must_use]
    pub const fn from_code(code: u32) -> Option<Self> {
        if code >= 1 << 30 {
            return None;
        }
        let bytes = code.to_le_bytes();
        Some(Self {
            card_types: bytes[0],
            excluded_types: bytes[1],
            colors: (bytes[2] as u32 & Self::COLORS) as u8,
            exact_value: code & (1 << 21) != 0,
            transformed: code & (1 << 22) != 0,
            minimum_value: ((code >> 23) & 0xf) as u8,
            types: if code & (1 << 27) == 0 {
                FaceTypes::OneOf
            } else {
                FaceTypes::SubtypeOrEvery
            },
            nonlegendary: code & (1 << 28) != 0,
            name_cast_this_turn: code & (1 << 29) != 0,
        })
    }
}

#[cfg(test)]
mod destination_tests {
    use super::*;

    #[test]
    fn filtered_exile_is_only_a_paid_single_card_offer() {
        let mut offer = OfferTerms::default();
        offer.terms.graveyard = SpellGraveyard::ExileOwnedInstantOrSorcery;
        assert_eq!(offer.terms.code(), 220);
        assert_eq!(PlayTerms::from_code(220), Some(offer.terms));
        assert_eq!(PlayTerms::from_code(255), None);
        let code = offer.code();
        assert_eq!(code, (1 << 22) | 2);
        assert_eq!(OfferTerms::from_code(code), Some(offer));
        for bit in 0..=23 {
            if bit != 22 {
                assert_eq!(OfferTerms::from_code(code ^ (1 << bit)), None);
            }
        }
    }

    #[test]
    fn stack_graveyard_destination_is_exact_and_refuses_conflicts() {
        let ordinary = OfferTerms::default();
        assert_eq!(ordinary.code(), 2);
        let mut exile = ordinary;
        exile.terms.graveyard = SpellGraveyard::Exile;
        assert_eq!(exile.code(), 6);
        for mana in [
            crate::GrantMana::Normal,
            crate::GrantMana::AnyColor,
            crate::GrantMana::AnyType,
        ] {
            let mut bottom = ordinary;
            bottom.terms.mana = mana;
            bottom.terms.graveyard = SpellGraveyard::OwnersLibraryBottom;
            assert_eq!(OfferTerms::from_code(bottom.code()), Some(bottom));
            assert_eq!(OfferTerms::from_code(bottom.code() | exile.code()), None);
            assert_eq!(OfferTerms::from_code(bottom.code() | (1 << 22)), None);
            assert_eq!(OfferTerms::from_code(bottom.code() & !2), None);
        }
        assert_eq!(OfferTerms::from_code(-1), None);
    }
}
