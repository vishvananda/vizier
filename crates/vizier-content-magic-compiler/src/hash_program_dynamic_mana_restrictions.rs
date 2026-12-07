//! Dynamic mana retains the original restriction operand encoding.
use vizier_core::CanonicalHasher;

pub(super) fn hash(
    hash: &mut CanonicalHasher,
    spend_restrictions: &[crate::ManaSpendRestrictionSpec],
) {
    for restriction in spend_restrictions {
        match restriction {
            crate::ManaSpendRestrictionSpec::CastSpellWithPermanentType(permanent_type) => {
                hash.tag(1);
                hash.tag(permanent_type.runtime_bit());
            }
            crate::ManaSpendRestrictionSpec::ActivateAbilityOfPermanentType(permanent_type) => {
                hash.tag(2);
                hash.tag(permanent_type.runtime_bit());
            }
            crate::ManaSpendRestrictionSpec::CastSpellWithPermanentTypeOrNonSpellCosts(kind) => {
                hash.tag(4);
                hash.u32(u32::from(kind.runtime_bit()));
            }
            crate::ManaSpendRestrictionSpec::PayCumulativeUpkeep => hash.tag(3),
            crate::ManaSpendRestrictionSpec::CastEquipmentOrActivateEquip => hash.tag(5),
            crate::ManaSpendRestrictionSpec::NotForGenericCosts => hash.tag(6),
            crate::ManaSpendRestrictionSpec::CastAnySpell => hash.tag(7),
            crate::ManaSpendRestrictionSpec::ActivateAbility => hash.tag(8),
        }
    }
}
