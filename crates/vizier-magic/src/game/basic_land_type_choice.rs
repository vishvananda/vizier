use crate::state::{CHOSEN_BASIC_LAND_TYPE_DESIGNATION, ObjectReference, TypedValue};

pub(super) fn current_designation<'a>(
    query: impl Into<super::query::RulesQuery<'a>>,
    object: &ObjectReference,
) -> Option<i64> {
    let object = query.into().reference_object(object)?;
    object.designations.iter().rev().find_map(|designation| {
        (designation.kind == CHOSEN_BASIC_LAND_TYPE_DESIGNATION && designation.slot == 0)
            .then_some(&designation.value)
            .and_then(|value| match value {
                TypedValue::BasicLandType(land_type) => Some(i64::from(land_type.runtime_bit())),
                _ => None,
            })
    })
}
