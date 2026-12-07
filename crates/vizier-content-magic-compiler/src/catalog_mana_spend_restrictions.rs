//! Resolve spending predicates once for both activation and resolution mana.
use crate::{
    CatalogError, ManaSpendRestrictionDefinition as Definition, ManaSpendRestrictionSpec as Spec,
    SemanticRegistries,
};

pub(super) fn link(
    registries: &SemanticRegistries,
    restrictions: &[Spec],
) -> Result<Vec<Definition>, CatalogError> {
    restrictions
        .iter()
        .map(|restriction| match restriction {
            Spec::CastSpellWithPermanentType(kind) => Ok(Definition::CastSpellWithCardType(
                super::registry_id(&registries.card_types, kind.oracle_name())?,
            )),
            Spec::ActivateAbilityOfPermanentType(kind) => {
                Ok(Definition::ActivateAbilityOfCardType(super::registry_id(
                    &registries.card_types,
                    kind.oracle_name(),
                )?))
            }
            Spec::CastSpellWithPermanentTypeOrNonSpellCosts(kind) => {
                Ok(Definition::CastSpellWithCardTypeOrNonSpellCosts(
                    super::registry_id(&registries.card_types, kind.oracle_name())?,
                ))
            }
            Spec::NotForGenericCosts => Ok(Definition::NotForGenericCosts),
            Spec::CastAnySpell => Ok(Definition::CastAnySpell),
            Spec::ActivateAbility => Ok(Definition::ActivateAbility),
            Spec::PayCumulativeUpkeep => Ok(Definition::PayCumulativeUpkeep),
            Spec::CastEquipmentOrActivateEquip => Ok(Definition::CastEquipmentOrActivateEquip),
        })
        .collect()
}
