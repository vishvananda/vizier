//! Timestamp admission for noncopiable grants removed in layer 6.
use super::{
    CharacteristicEffectOperation, CharacteristicError, CharacteristicQuery,
    CurrentCharacteristics, layer_order, matching_static_contributions,
};
use crate::state::Timestamp;
use vizier_content_magic::StaticOperation;
use vizier_core::ObjectId;

pub(super) fn survives(
    query: &mut CharacteristicQuery<'_>,
    object: ObjectId,
    current: &CurrentCharacteristics,
    timestamp: Timestamp,
) -> Result<bool, CharacteristicError> {
    if query
        .state
        .objects()
        .get(object)
        .and_then(|object| crate::state::perpetual::lost_all_abilities(&object.designations))
        .is_some_and(|removal| removal >= timestamp)
    {
        return Ok(false);
    }
    for effect in layer_order::ordered_applicable_effects(query.state, object)? {
        if effect.timestamp >= timestamp
            && query.rules.effect_operation(effect.operation)
                == Some(CharacteristicEffectOperation::RemoveAllAbilities)
        {
            return Ok(false);
        }
    }
    let creature = query.catalog.registries.card_types.id_for("Creature");
    for contribution in
        matching_static_contributions(query.state, query.catalog, query.rules, object, current)?
    {
        if contribution.timestamp >= timestamp
            && matches!(
                contribution.operation,
                StaticOperation::RemoveAllAbilities { .. }
            )
            && !(contribution.excludes_creatures
                && creature
                    .is_some_and(|creature| current.type_line.card_types.contains(&creature)))
            && contribution.condition_holds(query)?
        {
            return Ok(false);
        }
    }
    Ok(true)
}
