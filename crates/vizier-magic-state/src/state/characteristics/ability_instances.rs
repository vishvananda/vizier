//! Count explicit continuous grant instances in the canonical characteristic owner.
use super::{CharacteristicEffectOperation, CharacteristicError, CharacteristicRules, layer_order};
use crate::state::{MagicState, ObjectReference, TypedValue};
use vizier_content_magic::AbilityDefId;
use vizier_core::ObjectId;

pub fn independent_grant_instance_count(
    state: &MagicState,
    rules: &CharacteristicRules,
    object: ObjectId,
    ability: AbilityDefId,
) -> Result<usize, CharacteristicError> {
    Ok(independent_grant_instances(state, rules, object, ability)?.len())
}

pub fn independent_grant_instances(
    state: &MagicState,
    rules: &CharacteristicRules,
    object: ObjectId,
    ability: AbilityDefId,
) -> Result<Vec<crate::state::EffectId>, CharacteristicError> {
    let mut instances = Vec::new();
    let mut removal = state
        .objects()
        .get(object)
        .and_then(|object| crate::state::perpetual::lost_all_abilities(&object.designations));
    for part in layer_order::ordered_applicable_effects(state, object)? {
        if removal.is_some_and(|removal| part.timestamp > removal) {
            instances.clear();
            removal = None;
        }
        match rules.effect_operation(part.operation) {
            Some(
                CharacteristicEffectOperation::GrantAbilityInstance {
                    target_capture,
                    ability_capture,
                }
                | CharacteristicEffectOperation::GrantAbilityWithSpending {
                    target_capture,
                    ability_capture,
                    ..
                },
            ) if part.captures.get(target_capture)
                == Some(&TypedValue::Object(ObjectReference::Live(object)))
                && part.captures.get(ability_capture)
                    == Some(&TypedValue::AbilityDefinition(ability)) =>
            {
                instances.push(part.effect);
            }
            Some(CharacteristicEffectOperation::RemoveAllAbilities) => instances.clear(),
            _ => {}
        }
    }
    if removal.is_some() {
        instances.clear();
    }
    Ok(instances)
}

/// The controllers of the effects that gave `ability` to `object`. Work: one
/// pass over the effects that apply to the object.
pub(super) fn granting_players(
    state: &MagicState,
    rules: &CharacteristicRules,
    object: ObjectId,
    ability: AbilityDefId,
) -> Result<Vec<vizier_core::PlayerId>, CharacteristicError> {
    let mut players = Vec::new();
    for part in layer_order::ordered_applicable_effects(state, object)? {
        let operation = rules.effect_operation(part.operation);
        if matches!(
            operation,
            Some(CharacteristicEffectOperation::RemoveAllAbilities)
        ) {
            players.clear();
        }
        let Some(
            CharacteristicEffectOperation::GrantAbility {
                target_capture,
                ability_capture,
            }
            | CharacteristicEffectOperation::GrantAbilityWithSpending {
                target_capture,
                ability_capture,
                ..
            }
            | CharacteristicEffectOperation::GrantAbilityInstance {
                target_capture,
                ability_capture,
            },
        ) = operation
        else {
            continue;
        };
        if part.captures.get(target_capture)
            == Some(&TypedValue::Object(ObjectReference::Live(object)))
            && part.captures.get(ability_capture) == Some(&TypedValue::AbilityDefinition(ability))
            && let Some(player) = state
                .effects()
                .get(part.effect)
                .and_then(|effect| effect.controller)
            && !players.contains(&player)
        {
            players.push(player);
        }
    }
    Ok(players)
}
