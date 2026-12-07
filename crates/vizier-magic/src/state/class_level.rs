//! Class level is an incarnation property: neither a counter nor a copiable value.
use super::{
    CLASS_LEVEL_DESIGNATION, CurrentCharacteristics, DesignationState, ObjectRole, ObjectState,
    TypedValue,
};
use vizier_content_magic::{AbilityTrait, DefinitionCatalog};

pub(crate) fn designated_level(designations: &[DesignationState]) -> u32 {
    designations
        .iter()
        .find_map(|designation| {
            if designation.kind == CLASS_LEVEL_DESIGNATION
                && let TypedValue::Integer(value) = designation.value
            {
                u32::try_from(value.get()).ok()
            } else {
                None
            }
        })
        .unwrap_or(1)
}

pub(crate) fn level(object: &ObjectState) -> u32 {
    designated_level(&object.designations)
}

pub(crate) fn filter_abilities(
    object: &ObjectState,
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
) {
    current.abilities.retain(|id| {
        catalog.ability(*id).is_some_and(|ability| {
            ability.traits.iter().all(|value| match value {
                AbilityTrait::ClassLevel(required) => {
                    matches!(object.role, ObjectRole::Permanent(_)) && level(object) >= *required
                }
                _ => true,
            })
        })
    });
}
