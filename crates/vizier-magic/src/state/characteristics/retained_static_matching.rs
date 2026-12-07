use vizier_content_magic::DefinitionCatalog;
use vizier_core::ObjectId;

use super::super::{
    CharacteristicError, CharacteristicRules, CurrentCharacteristics, MatchingStaticContribution,
    condition_text, duration_active, static_selector, static_selector_matches,
    substitute_permanent_condition, substitute_static_operation,
};
use crate::state::{GameInstanceId, MagicState, ObjectRole, retained_static};

pub(in crate::state::characteristics) fn matching<'a>(
    state: &MagicState,
    catalog: &'a DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    current: &CurrentCharacteristics,
    game: GameInstanceId,
) -> Result<Vec<MatchingStaticContribution<'a>>, CharacteristicError> {
    let ids = state.retained_static_effects(game)?;
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let mut result = Vec::new();
    let creature = catalog.registries.card_types.id_for("Creature");
    for id in ids {
        let effect = state
            .effects()
            .get(id)
            .ok_or(CharacteristicError::UnknownEffectOperation)?;
        if !duration_active(state, &effect.duration) {
            continue;
        }
        let source = retained_static::source(state, effect)
            .ok_or(CharacteristicError::UnknownEffectOperation)?;
        let Some(controller) = effect.controller else {
            return Err(CharacteristicError::UnknownEffectOperation);
        };
        let ObjectRole::Permanent(permanent) = &source.object.role else {
            return Err(CharacteristicError::UnknownEffectOperation);
        };
        let (ability, ordinal, contribution, operations) =
            retained_static::definition(catalog, source, effect.program)
                .ok_or(CharacteristicError::UnknownEffectOperation)?;
        let text = &source.characteristics.text_substitutions;
        let selector =
            condition_text::substitute_static_selector(catalog, &contribution.selector, text)?;
        let enchanted = selector.object_relation
            == vizier_content_magic::StaticObjectRelation::EnchantedByAnyAura
            && static_selector::is_enchanted_by_any_aura(state, catalog, rules, object)?;
        if !static_selector_matches(
            state,
            object,
            source.object.id,
            &selector,
            controller,
            current,
            enchanted,
        ) {
            continue;
        }
        let condition = contribution
            .condition
            .as_ref()
            .map(|condition| substitute_permanent_condition(catalog, condition, text))
            .transpose()?
            .map(condition_text::StaticCondition::from);
        for (index, operation) in operations.iter().enumerate() {
            if retained_static::continues_after_departure(operation) {
                result.push(MatchingStaticContribution {
                    started_before_power_toughness: true,
                    excludes_creatures: creature.is_some_and(|creature| {
                        selector.excluded_permanent_types.contains(&creature)
                    }),
                    source: source.object.id,
                    source_controller: controller,
                    source_ability: ability.id,
                    source_position: (ability.ordinal, ordinal, index),
                    timestamp: permanent.battlefield_timestamp,
                    operation: substitute_static_operation(operation.clone(), text),
                    selected_keyword: None,
                    condition: condition.clone(),
                });
            }
        }
    }
    Ok(result)
}
