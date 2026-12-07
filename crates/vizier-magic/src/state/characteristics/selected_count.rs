//! Magic's subtype/controller qualification over the shared aggregate owner.
use super::{
    CharacteristicError, CharacteristicQuery, CharacteristicRules, CurrentCharacteristics,
    DefinitionCatalog, MagicState, ObjectId, ObjectRole, PowerToughnessDelta, apply_scaled_delta,
    derive_before_power_toughness,
};
use vizier_core::CheckedI64;

pub(crate) fn count(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    subtype: &str,
) -> Result<CheckedI64, CharacteristicError> {
    let subtype = catalog
        .registries
        .subtypes
        .id_for(subtype)
        .ok_or(CharacteristicError::UnknownEffectSelector)?;
    let source_state = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?;
    let Some(controller) = derive_before_power_toughness(state, catalog, rules, source)?.controller
    else {
        return Ok(CheckedI64::new(0));
    };
    let objects = state.objects().iter().collect::<Vec<_>>();
    vizier_engine::query_aggregate::integer(
        objects,
        None,
        vizier_engine::query_aggregate::Reduction::Sum,
        |(id, object)| {
            let ObjectRole::Permanent(permanent) = &object.role else {
                return Ok(None);
            };
            if id == source || object.game != source_state.game || permanent.phased_out {
                return Ok(None);
            }
            let candidate = derive_before_power_toughness(state, catalog, rules, id)?;
            Ok((candidate.controller == Some(controller)
                && candidate.type_line.subtypes.contains(&subtype))
            .then_some(1))
        },
    )
    .map(CheckedI64::new)
    .map_err(|error| match error {
        vizier_engine::query_aggregate::Error::Query(error) => error,
        vizier_engine::query_aggregate::Error::Overflow
        | vizier_engine::query_aggregate::Error::CollectionBound => {
            CharacteristicError::NumericOverflow
        }
    })
}

pub(super) fn apply(
    query: &CharacteristicQuery<'_>,
    current: &mut CurrentCharacteristics,
    source: ObjectId,
    modifier: &vizier_content_magic::StaticOperation,
) -> Result<bool, CharacteristicError> {
    let vizier_content_magic::StaticOperation::ModifyPowerToughnessByOtherControlledSubtype {
        subtype,
        power,
        toughness,
    } = modifier
    else {
        return Err(CharacteristicError::UnknownEffectSelector);
    };
    let count = count(query.state, query.catalog, query.rules, source, subtype)?;
    apply_scaled_delta(
        current,
        PowerToughnessDelta {
            power: CheckedI64::new(*power),
            toughness: CheckedI64::new(*toughness),
        },
        count,
    )?;
    Ok(true)
}

#[cfg(test)]
#[path = "selected_count_tests.rs"]
pub(crate) mod tests;
