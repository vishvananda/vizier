//! Target occurrence groups and explicit quantity divisions.
use crate::ids::{TargetOccurrenceId, TargetSpecId};
use vizier_core::CheckedI64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetGroup<T> {
    pub occurrence: TargetOccurrenceId,
    pub restriction: TargetSpecId,
    pub targets: Vec<T>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DivisionAssignment {
    pub occurrence: TargetOccurrenceId,
    pub target_index: u16,
    pub amount: CheckedI64,
}

/// Selection limits for one target occurrence. Repetition is scoped to this
/// occurrence, so separate occurrences may select the same target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SelectionLimits {
    pub minimum: u32,
    pub maximum: u32,
    pub allow_repeated: bool,
}

/// A restricted group may choose targets from any one of its candidate sets.
#[must_use]
pub fn in_single_partition<T: PartialEq>(partitions: &[Vec<T>], targets: &[T]) -> bool {
    partitions.is_empty()
        || targets.is_empty()
        || partitions
            .iter()
            .any(|partition| targets.iter().all(|target| partition.contains(target)))
}

/// Check selection shape before consulting the game's live eligibility query.
/// Target identity, zone, controller and protection rules belong to that query.
/// No target or choice storage is changed.
///
/// # Errors
/// Propagates an eligibility-query error without treating it as an illegal target.
pub fn validate_selection<T: PartialEq, E>(
    targets: &[T],
    limits: SelectionLimits,
    mut legal: impl FnMut(&T) -> Result<bool, E>,
) -> Result<bool, E> {
    let Ok(count) = u32::try_from(targets.len()) else {
        return Ok(false);
    };
    if count < limits.minimum
        || count > limits.maximum
        || (!limits.allow_repeated
            && targets
                .iter()
                .enumerate()
                .any(|(index, target)| targets[index + 1..].contains(target)))
    {
        return Ok(false);
    }
    for target in targets {
        if !legal(target)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Decide whether resolution stops because every selected target is illegal.
/// An empty selection does not stop resolution. The iterator carries whatever
/// occurrence/restriction context the game's query needs. Stop at the first
/// legal target, preserving query order and avoiding unnecessary queries.
///
/// # Errors
/// Propagates a game-owned query failure rather than classifying it as illegality.
pub fn all_illegal<T, E>(
    selected: impl IntoIterator<Item = T>,
    mut legal: impl FnMut(T) -> Result<bool, E>,
) -> Result<bool, E> {
    let mut selected_any = false;
    for target in selected {
        selected_any = true;
        if legal(target)? {
            return Ok(false);
        }
    }
    Ok(selected_any)
}
