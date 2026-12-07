use vizier_core::CanonicalHasher;

use crate::ManaSpendRestrictionDefinition;

pub(super) fn hash(hash: &mut CanonicalHasher, restriction: ManaSpendRestrictionDefinition) {
    match restriction {
        ManaSpendRestrictionDefinition::CastSpellWithCardType(card_type) => {
            hash.tag(1);
            hash.u32(card_type.index());
        }
        ManaSpendRestrictionDefinition::ActivateAbilityOfCardType(card_type) => {
            hash.tag(2);
            hash.u32(card_type.index());
        }
        ManaSpendRestrictionDefinition::PayCumulativeUpkeep => hash.tag(3),
        ManaSpendRestrictionDefinition::CastSpellWithCardTypeOrNonSpellCosts(card_type) => {
            hash.tag(4);
            hash.u32(card_type.index());
        }
        ManaSpendRestrictionDefinition::CastEquipmentOrActivateEquip => hash.tag(5),
        ManaSpendRestrictionDefinition::NotForGenericCosts => hash.tag(6),
        ManaSpendRestrictionDefinition::CastAnySpell => hash.tag(7),
        ManaSpendRestrictionDefinition::ActivateAbility => hash.tag(8),
    }
}
