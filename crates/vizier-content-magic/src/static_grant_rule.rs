//! The changes that a granted static ability can make (rule 613.6). The
//! engine and the compiler ask here, so a grant is admitted exactly when the
//! engine applies it.

use crate::{BasicLandType, CardTypeChangeMode, PermanentType, StaticOperation};

/// Whether the change applies in the type layer (rule 613.1d).
#[must_use]
pub const fn changes_types(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::ChangeSelectedCardTypes { .. }
            | StaticOperation::ChangeToSourceChosenSubtype { .. }
            | StaticOperation::SetCreatureTypesFromSet { .. }
            | StaticOperation::SetBasicLandType(_)
            | StaticOperation::SetNonbasicLandType(_)
            | StaticOperation::GrantSelectedSupertype(_)
            | StaticOperation::RemoveSelectedSupertype(_)
            | StaticOperation::SetAttachedChosenBasicLandType
            | StaticOperation::AnimateBasicLand { .. }
            | StaticOperation::AnimateNoncreatureArtifactManaValue { .. }
    )
}

/// Whether one of the changes applies before layer 6, where abilities begin.
#[must_use]
pub fn starts_before_ability_layer(operations: &[StaticOperation]) -> bool {
    operations.iter().any(|operation| {
        changes_types(operation)
            || matches!(
                operation,
                StaticOperation::SetCardName(_)
                    | StaticOperation::SetControllerToSourceController
                    | StaticOperation::SetControllerToMonarch
                    | StaticOperation::SetColorSet(_)
                    | StaticOperation::AddColorSet(_)
                    | StaticOperation::SetToSourceChosenColor
                    | StaticOperation::AddSourceChosenColor
            )
    })
}

/// Basic-land replacement removes the source's own rules text in layer 4.
#[must_use]
pub fn removes_abilities_in_type_layer(operation: &StaticOperation) -> bool {
    match operation {
        StaticOperation::SetBasicLandType(_)
        | StaticOperation::SetNonbasicLandType(_)
        | StaticOperation::SetAttachedChosenBasicLandType => true,
        StaticOperation::ChangeSelectedCardTypes {
            card_types,
            subtype: Some(subtype),
            type_change: CardTypeChangeMode::Replace,
        } => {
            card_types.contains(&Some(PermanentType::Land))
                && BasicLandType::ALL
                    .into_iter()
                    .any(|land| land.oracle_name() == *subtype)
        }
        _ => false,
    }
}

/// Whether a contribution of a granted ability applies. The ability exists
/// from layer 6, so a change of an earlier layer never starts (rule 613.6).
/// A loss of abilities from a granted ability is not read.
#[must_use]
pub fn applies_from_a_grant(operations: &[StaticOperation]) -> bool {
    !starts_before_ability_layer(operations)
        && !operations.iter().any(|operation| {
            matches!(
                operation,
                StaticOperation::RemoveAllAbilities { .. }
                    | StaticOperation::RemoveSelectedKeyword(_)
            ) || removes_abilities_in_type_layer(operation)
        })
}
