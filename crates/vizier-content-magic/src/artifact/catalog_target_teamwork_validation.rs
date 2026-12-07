//! The card-type IDs use ordinary target validation; the numeric bound is nonnegative.
use super::{ArtifactError, TargetPredicate};

pub(super) fn validate(predicate: &TargetPredicate) -> Result<(), ArtifactError> {
    if matches!(predicate, TargetPredicate::TeamworkConditionalManaValue { maximum, .. } if *maximum < 0)
    {
        return Err(ArtifactError::InvalidReference);
    }
    if let TargetPredicate::CreaturePowerAtMost(maximum) = predicate
        && *maximum < 0
    {
        return Err(ArtifactError::InvalidReference);
    }
    if let TargetPredicate::CreaturePowerToughness { power, toughness } = predicate
        && (*power < 0 || *toughness < 0)
    {
        return Err(ArtifactError::InvalidReference);
    }
    if let TargetPredicate::CreatureToughnessAtMost { maximum, .. } = predicate
        && *maximum < 0
    {
        return Err(ArtifactError::InvalidReference);
    }
    Ok(())
}
