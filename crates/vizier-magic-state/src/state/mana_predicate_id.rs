//! Bit layouts of one predicate literal in a restriction ID and of one rider
//! in a rider ID. Unknown or non-canonical bits decode to nothing.
//!
//! A term: tag 0xc (4), group + 1 (4), payments (8), negated (1), atom kind
//! (4), atom value (11). The one fixed ID of the same tag has a zero group.
//!
//! A rider of whatever spell the mana pays for: its effect tag alone. A
//! conditional rider: effect (4), negated (1), zero (4), atom kind (4), atom
//! value (11), card type (8).
#![forbid(clippy::wildcard_enum_match_arm)]
use vizier_content_magic::{
    CardTypeId, MAXIMUM_MANA_SPEND_RESTRICTIONS, ManaColor, ManaRiderEffect, ManaRiderSpell,
    ManaSpendAtom, ManaSpendFact, ManaSpendQuality, ManaSpendRider, ManaSpendSubjectFact,
    ManaSpendTerm, SubtypeId, SupertypeId,
};

use super::ManaRiderId;

const TAG: u32 = 0xc000_0000;
const TAG_MASK: u32 = 0xf000_0000;
const GROUP_SHIFT: u32 = 24;
const GROUP_MASK: u32 = 0xf;
const PAYMENT_SHIFT: u32 = 16;
const TERM_NEGATED: u32 = 1 << 15;
const KIND_SHIFT: u32 = 11;
const KIND_MASK: u32 = 0xf;
const VALUE_MASK: u32 = (1 << KIND_SHIFT) - 1;

const EFFECT_SHIFT: u32 = 28;
const RIDER_NEGATED: u32 = 1 << 27;
const RIDER_ZERO: u32 = 0x0780_0000;
const RIDER_ATOM_SHIFT: u32 = 8;
const CARD_TYPE_MASK: u32 = 0xff;

const ANY: u32 = 1;
const CARD_TYPE: u32 = 2;
const SUBTYPE: u32 = 3;
const SUPERTYPE: u32 = 4;
const COLOR: u32 = 5;
const COLORLESS: u32 = 6;
const MULTICOLORED: u32 = 7;
const VARIABLE_COST: u32 = 8;
const NO_ABILITIES: u32 = 9;
const COMMANDER: u32 = 10;
const CHOSEN_CREATURE_TYPE: u32 = 11;
const SUBJECT: u32 = 12;
const MANA_VALUE_AT_LEAST: u32 = 13;
const EXACT_COLOR_COUNT: u32 = 14;

/// The atom kind and value of a quality that a literal can hold.
const fn encode_quality(quality: ManaSpendQuality) -> Option<u32> {
    let (kind, value) = match quality {
        ManaSpendQuality::Any => (ANY, 0),
        ManaSpendQuality::CardType(id) => (CARD_TYPE, id.index()),
        ManaSpendQuality::Subtype(id) => (SUBTYPE, id.index()),
        ManaSpendQuality::Supertype(id) => (SUPERTYPE, id.index()),
        ManaSpendQuality::Color(color) => (
            COLOR,
            match color {
                ManaColor::White => 0,
                ManaColor::Blue => 1,
                ManaColor::Black => 2,
                ManaColor::Red => 3,
                ManaColor::Green => 4,
                ManaColor::Colorless => return None,
            },
        ),
        ManaSpendQuality::Colorless => (COLORLESS, 0),
        ManaSpendQuality::Multicolored => (MULTICOLORED, 0),
        ManaSpendQuality::Fact(fact) => match fact {
            ManaSpendFact::VariableCost => (VARIABLE_COST, 0),
            ManaSpendFact::NoAbilities => (NO_ABILITIES, 0),
            ManaSpendFact::Commander => (COMMANDER, 0),
            ManaSpendFact::ChosenCreatureType => (CHOSEN_CREATURE_TYPE, 0),
            ManaSpendFact::ManaValueAtLeast(value) => (MANA_VALUE_AT_LEAST, value as u32),
            ManaSpendFact::ExactColorCount(value) if value <= 5 => {
                (EXACT_COLOR_COUNT, value as u32)
            }
            ManaSpendFact::ExactColorCount(_) => return None,
        },
    };
    if value > VALUE_MASK {
        return None;
    }
    Some((kind << KIND_SHIFT) | value)
}

/// `atom` holds the kind and the value alone.
const fn decode_quality(atom: u32) -> Option<ManaSpendQuality> {
    let value = atom & VALUE_MASK;
    Some(match (atom >> KIND_SHIFT) & KIND_MASK {
        ANY if value == 0 => ManaSpendQuality::Any,
        CARD_TYPE => ManaSpendQuality::CardType(CardTypeId::from_index(value)),
        SUBTYPE => ManaSpendQuality::Subtype(SubtypeId::from_index(value)),
        SUPERTYPE => ManaSpendQuality::Supertype(SupertypeId::from_index(value)),
        COLOR => ManaSpendQuality::Color(match value {
            0 => ManaColor::White,
            1 => ManaColor::Blue,
            2 => ManaColor::Black,
            3 => ManaColor::Red,
            4 => ManaColor::Green,
            _ => return None,
        }),
        COLORLESS if value == 0 => ManaSpendQuality::Colorless,
        MULTICOLORED if value == 0 => ManaSpendQuality::Multicolored,
        VARIABLE_COST if value == 0 => ManaSpendQuality::Fact(ManaSpendFact::VariableCost),
        NO_ABILITIES if value == 0 => ManaSpendQuality::Fact(ManaSpendFact::NoAbilities),
        COMMANDER if value == 0 => ManaSpendQuality::Fact(ManaSpendFact::Commander),
        CHOSEN_CREATURE_TYPE if value == 0 => {
            ManaSpendQuality::Fact(ManaSpendFact::ChosenCreatureType)
        }
        EXACT_COLOR_COUNT => ManaSpendQuality::Fact(ManaSpendFact::ExactColorCount(match value {
            0 => 0,
            1 => 1,
            2 => 2,
            3 => 3,
            4 => 4,
            5 => 5,
            _ => return None,
        })),
        // The value field holds the largest bound a restriction can state.
        MANA_VALUE_AT_LEAST if value != 0 => {
            ManaSpendQuality::Fact(ManaSpendFact::ManaValueAtLeast(value as u16))
        }
        _ => return None,
    })
}

pub(super) const fn is_term(bits: u32) -> bool {
    bits & TAG_MASK == TAG && (bits >> GROUP_SHIFT) & GROUP_MASK != 0
}

pub(super) const fn encode_term(term: ManaSpendTerm<ManaSpendQuality>) -> Option<u32> {
    if term.group as usize >= MAXIMUM_MANA_SPEND_RESTRICTIONS || term.payments == 0 {
        return None;
    }
    let atom = match term.atom {
        ManaSpendAtom::Quality(quality) => match encode_quality(quality) {
            Some(atom) => atom,
            None => return None,
        },
        ManaSpendAtom::Subject(fact) => (SUBJECT << KIND_SHIFT) | fact.tag() as u32,
    };
    let negated = if term.negated { TERM_NEGATED } else { 0 };
    Some(
        TAG | ((term.group as u32 + 1) << GROUP_SHIFT)
            | ((term.payments as u32) << PAYMENT_SHIFT)
            | negated
            | atom,
    )
}

pub(super) const fn decode_term(bits: u32) -> Option<ManaSpendTerm<ManaSpendQuality>> {
    let group = (bits >> GROUP_SHIFT) & GROUP_MASK;
    let payments = (bits >> PAYMENT_SHIFT).to_le_bytes()[0];
    if !is_term(bits) || group as usize > MAXIMUM_MANA_SPEND_RESTRICTIONS || payments == 0 {
        return None;
    }
    let atom_bits = bits & ((KIND_MASK << KIND_SHIFT) | VALUE_MASK);
    let atom = if (atom_bits >> KIND_SHIFT) == SUBJECT {
        let value = atom_bits & VALUE_MASK;
        if value > 0xff {
            return None;
        }
        match ManaSpendSubjectFact::from_tag(value.to_le_bytes()[0]) {
            Some(fact) => ManaSpendAtom::Subject(fact),
            None => return None,
        }
    } else {
        match decode_quality(atom_bits) {
            Some(quality) => ManaSpendAtom::Quality(quality),
            None => return None,
        }
    };
    Some(ManaSpendTerm {
        group: (group - 1).to_le_bytes()[0],
        payments,
        negated: bits & TERM_NEGATED != 0,
        atom,
    })
}

impl ManaRiderId {
    /// The applied forms: what a payment record carries.
    pub const CANT_BE_COUNTERED: Self = Self(1);
    pub const PLUS_ONE_COUNTER: Self = Self(2);
    pub const HASTE: Self = Self(3);
    pub const HASTE_UNTIL_END_OF_TURN: Self = Self(4);
    pub const TRIGGERS_ABILITY: Self = Self(5);
    pub const COUNTER_PER_COMMAND_CAST: Self = Self(6);

    #[must_use]
    pub const fn applied(effect: ManaRiderEffect) -> Self {
        match effect {
            ManaRiderEffect::CantBeCountered => Self::CANT_BE_COUNTERED,
            ManaRiderEffect::EntersWithPlusOneCounter => Self::PLUS_ONE_COUNTER,
            ManaRiderEffect::GainsHaste => Self::HASTE,
            ManaRiderEffect::GainsHasteUntilEndOfTurn => Self::HASTE_UNTIL_END_OF_TURN,
            ManaRiderEffect::TriggersAbility => Self::TRIGGERS_ABILITY,
            ManaRiderEffect::CommanderCounterPerCast => Self::COUNTER_PER_COMMAND_CAST,
        }
    }

    /// Encodes a rider with the condition that a payment must meet.
    #[must_use]
    pub const fn from_definition(
        rider: ManaSpendRider<ManaSpendQuality, CardTypeId>,
    ) -> Option<Self> {
        let Some(spell) = rider.spell else {
            return Some(Self::applied(rider.effect));
        };
        let Some(atom) = encode_quality(spell.quality) else {
            return None;
        };
        // Zero means no card type.
        let card_type = match spell.card_type {
            None => 0,
            Some(id) => {
                if id.index() >= CARD_TYPE_MASK {
                    return None;
                }
                id.index() + 1
            }
        };
        let negated = if spell.negated { RIDER_NEGATED } else { 0 };
        Some(Self(
            ((rider.effect.tag() as u32) << EFFECT_SHIFT)
                | negated
                | (atom << RIDER_ATOM_SHIFT)
                | card_type,
        ))
    }

    #[must_use]
    pub const fn definition(self) -> Option<ManaSpendRider<ManaSpendQuality, CardTypeId>> {
        let tag = (self.0 >> EFFECT_SHIFT).to_le_bytes()[0];
        if tag == 0 {
            if self.0 > 0xff {
                return None;
            }
            return match ManaRiderEffect::from_tag(self.0.to_le_bytes()[0]) {
                Some(effect) => Some(ManaSpendRider {
                    effect,
                    spell: None,
                }),
                None => None,
            };
        }
        let Some(effect) = ManaRiderEffect::from_tag(tag) else {
            return None;
        };
        if self.0 & RIDER_ZERO != 0 {
            return None;
        }
        let atom = (self.0 >> RIDER_ATOM_SHIFT) & ((KIND_MASK << KIND_SHIFT) | VALUE_MASK);
        let Some(quality) = decode_quality(atom) else {
            return None;
        };
        let card_type = match self.0 & CARD_TYPE_MASK {
            0 => None,
            stored => Some(CardTypeId::from_index(stored - 1)),
        };
        Some(ManaSpendRider {
            effect,
            spell: Some(ManaRiderSpell {
                negated: self.0 & RIDER_NEGATED != 0,
                quality,
                card_type,
            }),
        })
    }
}

#[cfg(test)]
mod exact_color_count_tests {
    use super::*;

    #[test]
    fn exact_color_count_codec_rejects_unknown_and_out_of_range() {
        for count in 0..=5 {
            let quality = ManaSpendQuality::Fact(ManaSpendFact::ExactColorCount(count));
            let bits = encode_quality(quality).unwrap();
            assert_eq!(decode_quality(bits), Some(quality));
        }
        assert!(
            encode_quality(ManaSpendQuality::Fact(ManaSpendFact::ExactColorCount(6))).is_none()
        );
        assert!(decode_quality((EXACT_COLOR_COUNT << KIND_SHIFT) | 6).is_none());
        assert!(decode_quality((EXACT_COLOR_COUNT << KIND_SHIFT) | 256).is_none());
        assert!(decode_quality(15 << KIND_SHIFT).is_none());
    }
}
