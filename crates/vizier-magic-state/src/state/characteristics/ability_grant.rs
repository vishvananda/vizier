//! Timestamp admission for noncopiable grants removed in layer 6.
use super::{
    CharacteristicEffectOperation, CharacteristicError, CharacteristicQuery,
    CurrentCharacteristics, MatchingStaticContribution, layer_order, matching_static_contributions,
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
    let contributions =
        matching_static_contributions(query.state, query.catalog, query.rules, object, current)?;
    let removal = last_removal(query, object, current, &contributions)?;
    Ok(removal.is_none_or(|removal| removal < timestamp))
}

/// The timestamp of the newest effect that takes all abilities of the object
/// (rule 613.1f). A grant that is older is lost with them (rule 613.7).
pub(super) fn last_removal(
    query: &mut CharacteristicQuery<'_>,
    object: ObjectId,
    current: &CurrentCharacteristics,
    contributions: &[MatchingStaticContribution<'_>],
) -> Result<Option<Timestamp>, CharacteristicError> {
    let mut last = query
        .state
        .objects()
        .get(object)
        .and_then(|object| crate::state::perpetual::lost_all_abilities(&object.designations));
    for effect in layer_order::ordered_applicable_effects(query.state, object)? {
        if query.rules.effect_operation(effect.operation)
            == Some(CharacteristicEffectOperation::RemoveAllAbilities)
        {
            last = last.max(Some(effect.timestamp));
        }
    }
    let creature = query.catalog.registries.card_types.id_for("Creature");
    for contribution in contributions {
        if last < Some(contribution.timestamp)
            && matches!(
                contribution.operation,
                StaticOperation::RemoveAllAbilities { .. }
            )
            && !(contribution.excludes_creatures
                && creature
                    .is_some_and(|creature| current.type_line.card_types.contains(&creature)))
            && contribution.condition_holds(query)?
        {
            last = Some(contribution.timestamp);
        }
    }
    Ok(last)
}
