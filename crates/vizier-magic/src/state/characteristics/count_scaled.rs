use super::{
    CharacteristicError, CharacteristicQuery, CurrentCharacteristics, PowerToughnessDelta,
    apply_scaled_delta,
};
use vizier_core::{CheckedI64, ObjectId};

pub(super) fn apply_scaled(
    query: &CharacteristicQuery<'_>,
    current: &mut CurrentCharacteristics,
    source: ObjectId,
    object: ObjectId,
    modifier: &vizier_content_magic::StaticOperation,
) -> Result<bool, CharacteristicError> {
    let vizier_content_magic::StaticOperation::ModifyPowerToughnessByCount {
        count: selector,
        subject_count,
        power,
        toughness,
    } = modifier
    else {
        return Err(CharacteristicError::UnknownEffectSelector);
    };
    let count = super::static_contribution::object_characteristic_count(
        query.state,
        query.catalog,
        query.rules,
        if *subject_count { object } else { source },
        *selector,
    )?;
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
#[path = "artifact_count_tests.rs"]
pub(super) mod tests;

#[cfg(test)]
#[path = "virtuous_count_tests.rs"]
mod virtuous_tests;
