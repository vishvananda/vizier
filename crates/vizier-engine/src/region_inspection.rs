//! Partition an inspected top window, moving one item and burying the rest.
//!
//! The caller owns visibility, destination, randomness and event commitment.
//! Orders use the region convention that the top is at the end.

/// Storage and ordering policy supplied by the game adapter.
pub trait InspectionAccess {
    type Item: Copy + Eq;
    type Error;

    fn ordered_items(&self) -> &[Self::Item];
    /// # Errors
    /// Returns the adapter's entropy or ordering failure.
    fn random_order(&mut self, items: &mut [Self::Item]) -> Result<(), Self::Error>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InspectionPartition<T> {
    pub selected: Option<T>,
    pub inspected: Vec<T>,
    /// The region's complete order after removing the selected item.
    pub remaining: Vec<T>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InspectionError<E> {
    InvalidSelection,
    Ordering(E),
}

/// Inspect at most `count` items, require one choice unless the window is empty,
/// then randomly place the unselected window below every uninspected item.
/// Reject a stale or absent selection before consuming any entropy.
///
/// # Errors
/// Returns `InvalidSelection` for a choice outside the inspected window, or
/// propagates the adapter's randomization failure as `Ordering`.
pub fn choose_and_bury<A: InspectionAccess>(
    access: &mut A,
    count: usize,
    selected: Option<A::Item>,
) -> Result<InspectionPartition<A::Item>, InspectionError<A::Error>> {
    let chosen = selected.into_iter().collect::<Vec<_>>();
    let partition = crate::region_inspection_many::choose_many_and_bury(access, count, 1, &chosen)?;
    Ok(InspectionPartition {
        selected,
        inspected: partition.inspected,
        remaining: partition.remaining,
    })
}
