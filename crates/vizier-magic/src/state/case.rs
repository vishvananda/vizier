//! CR 702.169: a Case's solved state gates its printed abilities.
use super::{CurrentCharacteristics, ObjectRole, ObjectState, SOLVED_DESIGNATION, TypedValue};
use vizier_content_magic::{AbilityTrait, DefinitionCatalog};
pub(crate) fn filter_abilities(
    object: &ObjectState,
    catalog: &DefinitionCatalog,
    current: &mut CurrentCharacteristics,
) {
    let solved = matches!(object.role, ObjectRole::Permanent(_))
        && object
            .designations
            .iter()
            .any(|d| d.kind == SOLVED_DESIGNATION && d.value == TypedValue::Bool(true));
    if !solved {
        current.abilities.retain(|id| {
            catalog
                .ability(*id)
                .is_some_and(|a| !a.traits.contains(&AbilityTrait::Solved))
        });
    }
}
