//! Origins of active static grants, in their canonical contribution order.
use super::super::{
    CharacteristicEffectOperation, CharacteristicError, CharacteristicQuery, CharacteristicRules,
    derive_characteristics, layer_order, matching_static_contributions,
};
use crate::state::MagicState;
use vizier_content_magic::{AbilityDefId, DefinitionCatalog, StaticOperation};
use vizier_core::ObjectId;

pub(crate) fn sources(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    ability: AbilityDefId,
) -> Result<Vec<ObjectId>, CharacteristicError> {
    let current = derive_characteristics(state, catalog, rules, object)?;
    if !current.abilities.contains(&ability) {
        return Ok(Vec::new());
    }
    let contributions = matching_static_contributions(state, catalog, rules, object, &current)?;
    let effects = layer_order::ordered_applicable_effects(state, object)?;
    let mut query = CharacteristicQuery::reference(state, catalog, rules);
    let mut removal =
        effects
            .iter()
            .filter(|part| {
                matches!(
                    rules.effect_operation(part.operation),
                    Some(CharacteristicEffectOperation::RemoveAllAbilities)
                )
            })
            .map(|part| part.timestamp)
            .max()
            .max(state.objects().get(object).and_then(|object| {
                crate::state::perpetual::lost_all_abilities(&object.designations)
            }));
    for contribution in &contributions {
        if matches!(
            contribution.operation,
            StaticOperation::RemoveAllAbilities { .. }
        ) && contribution.condition_holds(&mut query)?
        {
            removal = Some(removal.map_or(contribution.timestamp, |previous| {
                previous.max(contribution.timestamp)
            }));
        }
    }
    let mut result = Vec::new();
    for contribution in &contributions {
        let StaticOperation::GrantAbility {
            independent: false,
            ordinal,
            only_if_no_rampage: false,
        } = contribution.operation
        else {
            continue;
        };
        if removal.is_some_and(|timestamp| contribution.timestamp < timestamp)
            || !contribution.condition_holds(&mut query)?
        {
            continue;
        }
        let source = catalog
            .ability(contribution.source_ability)
            .ok_or(CharacteristicError::UnknownAbility)?;
        if catalog.ability_on_owner(source.owner, ordinal) == Some(ability) {
            result.push(contribution.source);
        }
    }
    Ok(result)
}

pub(crate) fn graveyard_materials(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    object: ObjectId,
    current: &crate::state::CurrentCharacteristics,
    ability: AbilityDefId,
) -> Result<Vec<ObjectId>, CharacteristicError> {
    let matches_grant = |id: AbilityDefId| {
        catalog.ability(id).is_some_and(|ability| {
            ability.static_contributions.iter().any(|value| {
                catalog.program(value.program).is_some_and(|program| {
                    matches!(
                        vizier_content_magic::decode_static_operation(program),
                        Ok(StaticOperation::GrantActivatedAbilitiesFromAllGraveyards)
                    )
                })
            })
        })
    };
    if current
        .abilities
        .iter()
        .copied()
        .filter(|id| matches_grant(*id))
        .count()
        != 1
    {
        return Ok(Vec::new());
    }
    let mut material = Vec::new();
    super::graveyard_abilities::visit_creature_abilities(
        state,
        catalog,
        rules,
        object,
        |source, definition| {
            if definition == ability {
                material.push(source);
            }
        },
    )?;
    Ok(material)
}
