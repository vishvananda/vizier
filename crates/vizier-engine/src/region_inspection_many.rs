//! Choose several items from an inspected window and randomize only its remainder.
use crate::region_inspection::{InspectionAccess, InspectionError};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectionSetPartition<T> {
    pub selected: Vec<T>,
    pub inspected: Vec<T>,
    /// Complete region order with selected items removed and the remainder buried.
    pub remaining: Vec<T>,
}

/// Inspect at most `count` items; select exactly `take`, or every inspected item
/// when fewer exist. Randomize the remainder below the uninspected tail.
/// Validate the complete selection before consuming any entropy.
///
/// # Errors
/// Rejects missing, duplicate, stale or out-of-window choices, or propagates the
/// adapter's randomization failure.
pub fn choose_many_and_bury<A: InspectionAccess>(
    access: &mut A,
    count: usize,
    take: usize,
    selected: &[A::Item],
) -> Result<InspectionSetPartition<A::Item>, InspectionError<A::Error>> {
    let before = access.ordered_items();
    let window_start = before.len().saturating_sub(count);
    let inspected = before[window_start..].to_vec();
    if selected.len() != take.min(inspected.len())
        || selected.iter().any(|item| !inspected.contains(item))
        || selected
            .iter()
            .enumerate()
            .any(|(i, item)| selected[..i].contains(item))
    {
        return Err(InspectionError::InvalidSelection);
    }
    let untouched = before[..window_start].to_vec();
    let mut remaining = inspected
        .iter()
        .copied()
        .filter(|item| !selected.contains(item))
        .collect::<Vec<_>>();
    if remaining.len() > 1 {
        access
            .random_order(&mut remaining)
            .map_err(InspectionError::Ordering)?;
    }
    remaining.extend(untouched);
    Ok(InspectionSetPartition {
        selected: selected.to_vec(),
        inspected,
        remaining,
    })
}
