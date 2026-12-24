use crate::{TargetGroupDefinition, TargetPredicate};

use super::ArtifactError;

pub(super) fn validate_target_dependencies(
    targets: &[TargetGroupDefinition],
) -> Result<(), ArtifactError> {
    for (index, target) in targets.iter().enumerate() {
        match &target.predicate {
            TargetPredicate::TargetPlayerZoneCards {
                player_target_group,
                ..
            } => {
                let referenced = referenced_target(targets, index, *player_target_group)?;
                if !matches!(
                    referenced.predicate,
                    TargetPredicate::Player | TargetPredicate::OpponentPlayer
                ) {
                    return Err(ArtifactError::InvalidReference);
                }
            }
            TargetPredicate::PermanentTypesMatchingTarget { target_group, .. } => {
                let referenced = referenced_target(targets, index, *target_group)?;
                if !matches!(
                    referenced.predicate,
                    TargetPredicate::PermanentAttachedToTypes { .. }
                ) {
                    return Err(ArtifactError::InvalidReference);
                }
            }
            TargetPredicate::PermanentOtherThanTarget { target_group } => {
                let referenced = referenced_target(targets, index, *target_group)?;
                if !is_single_permanent_reference(referenced) {
                    return Err(ArtifactError::InvalidReference);
                }
            }
            TargetPredicate::PermanentTypesOtherThanTarget { target_group, .. } => {
                let referenced = referenced_target(targets, index, *target_group)?;
                let bounded_controlled_group = (1..=2).contains(&referenced.maximum)
                    && referenced.distinct
                    && matches!(
                        referenced.predicate,
                        TargetPredicate::SourceControllerPermanentTypes(_)
                    );
                if !is_single_permanent_reference(referenced) && !bounded_controlled_group {
                    return Err(ArtifactError::InvalidReference);
                }
            }
            TargetPredicate::CreatureWithoutSharedTypesWithTarget { target_group } => {
                let referenced = referenced_target(targets, index, *target_group)?;
                if !matches!(referenced.predicate, TargetPredicate::PermanentTypes(_)) {
                    return Err(ArtifactError::InvalidReference);
                }
            }
            _ => {}
        }
    }
    Ok(())
}

fn is_single_permanent_reference(referenced: &TargetGroupDefinition) -> bool {
    referenced.minimum == 1
        && referenced.maximum == 1
        && matches!(
            referenced.predicate,
            TargetPredicate::Permanent
                | TargetPredicate::PermanentTypes(_)
                | TargetPredicate::PermanentCharacteristics { .. }
                // A typed filter can narrow the battlefield domain. The
                // target identity is still one announced permanent.
                | TargetPredicate::ObjectMatching {
                    domain: crate::TargetObjectDomain::Permanent,
                    ..
                }
        )
}

fn referenced_target(
    targets: &[TargetGroupDefinition],
    index: usize,
    target_group: u16,
) -> Result<&TargetGroupDefinition, ArtifactError> {
    usize::from(target_group)
        .checked_sub(1)
        .filter(|referenced| *referenced < index)
        .and_then(|referenced| targets.get(referenced))
        .ok_or(ArtifactError::InvalidReference)
}
