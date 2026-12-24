//! Count explicit continuous grant instances in the canonical characteristic owner.
use super::{CharacteristicEffectOperation, CharacteristicError, CharacteristicRules, layer_order};
use crate::state::{MagicState, ObjectReference, TypedValue};
use vizier_content_magic::AbilityDefId;
use vizier_core::ObjectId;

pub(crate) fn independent_grant_instance_count(
    state: &MagicState,
    rules: &CharacteristicRules,
    object: ObjectId,
    ability: AbilityDefId,
) -> Result<usize, CharacteristicError> {
    Ok(independent_grant_instances(state, rules, object, ability)?.len())
}

pub(crate) fn independent_grant_instances(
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
            Some(CharacteristicEffectOperation::GrantAbilityInstance {
                target_capture,
                ability_capture,
            }) if part.captures.get(target_capture)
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
