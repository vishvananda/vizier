//! Identity families. The game-neutral families come from the kernel; the
//! families below name Magic concepts and stay in the rules module.

use vizier_content_magic::CardTypeId;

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

const MANA_RESTRICTION_KIND_MASK: u32 = 0xc000_0000;
const MANA_RESTRICTION_CAST_SPELL_CARD_TYPE: u32 = 0x4000_0000;
const MANA_RESTRICTION_ACTIVATE_CARD_TYPE: u32 = 0x8000_0000;
const MANA_RESTRICTION_PAY_CUMULATIVE_UPKEEP: u32 = 0xc000_0000;
const MANA_RESTRICTION_EQUIPMENT_OR_EQUIP: u32 = 0xc000_0001;
const MANA_RESTRICTION_NOT_GENERIC: u32 = 0xc000_0002;
const MANA_RESTRICTION_CAST_ANY_SPELL: u32 = 0xc000_0003;
const MANA_RESTRICTION_ACTIVATE: u32 = 0xc000_0004;
const MANA_RESTRICTION_VALUE_MASK: u32 = !MANA_RESTRICTION_KIND_MASK;

impl ManaRestrictionId {
    /// Encodes a typed restriction in its stable, disjoint range.
    #[must_use]
    pub const fn from_definition(
        value: vizier_content_magic::ManaSpendRestrictionDefinition,
    ) -> Option<Self> {
        use vizier_content_magic::ManaSpendRestrictionDefinition as Restriction;
        if let Restriction::CastSpellWithCardTypeOrNonSpellCosts(card_type) = value {
            return if card_type.index() < MANA_RESTRICTION_VALUE_MASK {
                Some(Self(card_type.index() + 1))
            } else {
                None
            };
        }
        let (tag, card_type) = match value {
            Restriction::CastSpellWithCardType(card_type) => {
                (MANA_RESTRICTION_CAST_SPELL_CARD_TYPE, card_type)
            }
            Restriction::ActivateAbilityOfCardType(card_type) => {
                (MANA_RESTRICTION_ACTIVATE_CARD_TYPE, card_type)
            }
            Restriction::CastSpellWithCardTypeOrNonSpellCosts(_) => unreachable!(),
            Restriction::PayCumulativeUpkeep => {
                return Some(Self(MANA_RESTRICTION_PAY_CUMULATIVE_UPKEEP));
            }
            Restriction::NotForGenericCosts => return Some(Self(MANA_RESTRICTION_NOT_GENERIC)),
            Restriction::CastAnySpell => return Some(Self(MANA_RESTRICTION_CAST_ANY_SPELL)),
            Restriction::ActivateAbility => return Some(Self(MANA_RESTRICTION_ACTIVATE)),
            Restriction::CastEquipmentOrActivateEquip => {
                return Some(Self(MANA_RESTRICTION_EQUIPMENT_OR_EQUIP));
            }
        };
        if card_type.index() <= MANA_RESTRICTION_VALUE_MASK {
            Some(Self(tag | card_type.index()))
        } else {
            None
        }
    }

    /// Decodes the complete spending restriction, including its action kind.
    #[must_use]
    pub const fn definition(self) -> Option<vizier_content_magic::ManaSpendRestrictionDefinition> {
        use vizier_content_magic::ManaSpendRestrictionDefinition as Restriction;
        if self.0 == MANA_RESTRICTION_ACTIVATE {
            return Some(Restriction::ActivateAbility);
        }
        if self.0 == MANA_RESTRICTION_NOT_GENERIC {
            return Some(Restriction::NotForGenericCosts);
        }
        if self.0 == MANA_RESTRICTION_CAST_ANY_SPELL {
            return Some(Restriction::CastAnySpell);
        }
        if self.0 == MANA_RESTRICTION_PAY_CUMULATIVE_UPKEEP {
            return Some(Restriction::PayCumulativeUpkeep);
        }
        if self.0 != 0 && self.0 & MANA_RESTRICTION_KIND_MASK == 0 {
            return Some(Restriction::CastSpellWithCardTypeOrNonSpellCosts(
                CardTypeId::from_index(self.0 - 1),
            ));
        }
        if self.0 == MANA_RESTRICTION_EQUIPMENT_OR_EQUIP {
            return Some(Restriction::CastEquipmentOrActivateEquip);
        }
        let card_type = CardTypeId::from_index(self.0 & MANA_RESTRICTION_VALUE_MASK);
        match self.0 & MANA_RESTRICTION_KIND_MASK {
            MANA_RESTRICTION_CAST_SPELL_CARD_TYPE => {
                Some(Restriction::CastSpellWithCardType(card_type))
            }
            MANA_RESTRICTION_ACTIVATE_CARD_TYPE => {
                Some(Restriction::ActivateAbilityOfCardType(card_type))
            }
            _ => None,
        }
    }

    /// The catalog card type required by either spending action.
    #[must_use]
    pub const fn card_type(self) -> Option<CardTypeId> {
        use vizier_content_magic::ManaSpendRestrictionDefinition as Restriction;
        match self.definition() {
            Some(
                Restriction::CastSpellWithCardType(card_type)
                | Restriction::CastSpellWithCardTypeOrNonSpellCosts(card_type)
                | Restriction::ActivateAbilityOfCardType(card_type),
            ) => Some(card_type),
            Some(
                Restriction::PayCumulativeUpkeep
                | Restriction::CastEquipmentOrActivateEquip
                | Restriction::NotForGenericCosts
                | Restriction::CastAnySpell
                | Restriction::ActivateAbility,
            )
            | None => None,
        }
    }

    /// Encodes a catalog card type in the stable cast-spell restriction range.
    #[must_use]
    pub const fn cast_spell_with_card_type(card_type: CardTypeId) -> Option<Self> {
        Self::from_definition(
            vizier_content_magic::ManaSpendRestrictionDefinition::CastSpellWithCardType(card_type),
        )
    }

    /// Decodes only a cast-spell restriction.
    #[must_use]
    pub const fn cast_spell_card_type(self) -> Option<CardTypeId> {
        match self.definition() {
            Some(vizier_content_magic::ManaSpendRestrictionDefinition::CastSpellWithCardType(
                card_type,
            )) => Some(card_type),
            _ => None,
        }
    }
}
