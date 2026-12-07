//! Public captured defenders and the exact created incarnations of myriad.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::TypedValue;
use vizier_content_magic::{AbilityDefinition, AbilityLinkRole, DefinitionCatalog};

pub(super) fn valid(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    if vizier_content_magic::is_myriad_keyword(catalog, ability) {
        return matches!(values, [TypedValue::Player(_)]);
    }
    let Some(producer) = catalog
        .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
        .and_then(|id| catalog.ability(id))
    else {
        return false;
    };
    vizier_content_magic::is_myriad_keyword(catalog, producer)
        && catalog.linked_ability_pair(producer.id) == Some(ability.id)
        && !values.is_empty()
        && values.len() <= usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
        && values.iter().all(|value| match value {
            TypedValue::Object(_) => true,
            TypedValue::AbilityDefinition(_)
            | TypedValue::BasicLandType(_)
            | TypedValue::Bool(_)
            | TypedValue::CardDefinition(_)
            | TypedValue::CardName(_)
            | TypedValue::Color(_)
            | TypedValue::Component(_)
            | TypedValue::Integer(_)
            | TypedValue::KeywordAbility(_)
            | TypedValue::Player(_)
            | TypedValue::CreatureType(_)
            | TypedValue::CardType(_)
            | TypedValue::Rule(_) => false,
        })
}
