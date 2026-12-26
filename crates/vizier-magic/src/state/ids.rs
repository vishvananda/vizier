//! Identity families. The game-neutral families come from the kernel; the
//! families below name Magic concepts and stay in the rules module.

use vizier_content_magic::CardTypeId;

#[path = "mana_predicate_id.rs"]
mod mana_predicate_id;

pub use vizier_engine::ids::*;

macro_rules! scalar_id {
    ($name:ident, $inner:ty) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub struct $name(pub $inner);
    };
}

scalar_id!(BandId, u64);
scalar_id!(CombatId, u64);
scalar_id!(ManaRestrictionId, u32);
scalar_id!(ManaRiderId, u32);

// The limit on generic costs and the producer of the mana are no terms. Every
// other range outside the terms of `mana_predicate_id` once named an older
// restriction form. Those bits are retired: they decode to nothing and take no
// new meaning.
const MANA_RESTRICTION_NOT_GENERIC: u32 = 0xc000_0002;
// A literal of atom kind 14 that names no payment, so it is never a term.
const MANA_FROM_BASIC_LAND: u32 = 0xc100_7000;
const MANA_FROM_CREATURE: u32 = 0xc100_7001;

impl ManaRestrictionId {
    /// Encodes a typed restriction.
    #[must_use]
    pub const fn from_definition(
        value: vizier_content_magic::ManaSpendRestrictionDefinition,
    ) -> Option<Self> {
        use vizier_content_magic::ManaSpendRestrictionDefinition as Restriction;
        match value {
            Restriction::NotForGenericCosts => Some(Self(MANA_RESTRICTION_NOT_GENERIC)),
            Restriction::ProducedBy(vizier_content_magic::ManaProducer::BasicLand) => {
                Some(Self(MANA_FROM_BASIC_LAND))
            }
            Restriction::ProducedBy(vizier_content_magic::ManaProducer::Creature) => {
                Some(Self(MANA_FROM_CREATURE))
            }
            Restriction::Term(term) => match mana_predicate_id::encode_term(term) {
                Some(bits) => Some(Self(bits)),
                None => None,
            },
            // A rider is no restriction; units carry it as a rider ID.
            Restriction::Rider(_) => None,
        }
    }

    /// Decodes the complete spending restriction.
    #[must_use]
    pub const fn definition(self) -> Option<vizier_content_magic::ManaSpendRestrictionDefinition> {
        use vizier_content_magic::ManaSpendRestrictionDefinition as Restriction;
        if self.0 == MANA_RESTRICTION_NOT_GENERIC {
            return Some(Restriction::NotForGenericCosts);
        }
        if self.0 == MANA_FROM_BASIC_LAND {
            return Some(Restriction::ProducedBy(
                vizier_content_magic::ManaProducer::BasicLand,
            ));
        }
        if self.0 == MANA_FROM_CREATURE {
            return Some(Restriction::ProducedBy(
                vizier_content_magic::ManaProducer::Creature,
            ));
        }
        match mana_predicate_id::decode_term(self.0) {
            Some(term) => Some(Restriction::Term(term)),
            None => None,
        }
    }

    /// The restriction "only to cast spells" of one card type.
    #[must_use]
    pub const fn cast_spell_with_card_type(card_type: CardTypeId) -> Option<Self> {
        Self::from_definition(
            vizier_content_magic::ManaSpendRestrictionDefinition::cast_card_type(card_type),
        )
    }
}
