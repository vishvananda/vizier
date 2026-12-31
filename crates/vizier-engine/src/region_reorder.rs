//! Validate and commit an order or concealed identity permutation of a region.
use crate::region::{RegionOrder, RegionState};
use vizier_core::ObjectId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReorderPolicy {
    OrderedOnly,
    ConcealedUnordered,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidReorder;

#[derive(Clone, Copy)]
pub struct Reorder<'a> {
    pub before: &'a [ObjectId],
    pub after: &'a [ObjectId],
    pub affected: &'a [ObjectId],
    pub before_epoch: u64,
    pub after_epoch: u64,
}

/// Reorder exactly the current membership and rotate its identity epoch once.
/// The game hook explicitly authorizes concealed permutations when location
/// positions themselves have no rules meaning.
///
/// # Errors
/// Refuses stale orders/epochs, changed membership, empty or duplicate affected
/// sets, or an unordered region without the game hook's concealment authority.
pub fn apply<Z, K>(
    region: &mut RegionState<Z, K>,
    change: Reorder<'_>,
    policy: ReorderPolicy,
) -> Result<(), InvalidReorder> {
    let mut before = change.before.to_vec();
    let mut after = change.after.to_vec();
    before.sort_unstable();
    after.sort_unstable();
    let affected = change
        .affected
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    if (region.order == RegionOrder::Unordered && policy == ReorderPolicy::OrderedOnly)
        || region.loose_objects.as_slice() != change.before
        || region.identity_epoch != change.before_epoch
        || change.before_epoch.checked_add(1) != Some(change.after_epoch)
        || before != after
        || affected.is_empty()
        || affected.len() != change.affected.len()
        || affected.iter().any(|object| !before.contains(object))
    {
        return Err(InvalidReorder);
    }
    region.loose_objects = change.after.to_vec().into();
    region.identity_epoch = change.after_epoch;
    Ok(())
}
