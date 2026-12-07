//! Exact created incarnations retained by a typed batch’s delayed exile.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::state::TypedValue;
use vizier_content_magic::{AbilityDefinition, AbilityLinkRole, DefinitionCatalog};

pub(super) fn valid(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    values: &[TypedValue],
) -> bool {
    let Some(producer) = catalog
        .linked_ability_with_role(ability.id, AbilityLinkRole::LinkedReference)
        .and_then(|id| catalog.ability(id))
    else {
        return false;
    };
    producer.kind == vizier_content_magic::AbilityKind::Activated
        && producer
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            == Some(
                &vizier_content_magic::token_lifecycle_program::source_power_batch(
                    vizier_rules::ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End),
                ),
            )
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            == Some(&vizier_content_magic::captured_set_exile_program())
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
