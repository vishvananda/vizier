//! Deterministic shuffling for staging and validating a committed permutation.
use vizier_core::{DeterministicRng, ObjectId, RngDraw};

/// Permute the eligible slots, leaving excluded objects in their original slots.
/// The exclusion list is canonical and must be a subset of the region.
pub(crate) fn permute(
    objects: &mut [ObjectId],
    excluded: &[ObjectId],
    rng: &mut DeterministicRng,
    mut record: impl FnMut(RngDraw) -> Option<()>,
) -> Option<()> {
    if excluded.is_empty() {
        return fisher_yates(objects.len(), rng, record, |a, b| objects.swap(a, b));
    }
    if excluded.windows(2).any(|pair| pair[0] >= pair[1]) {
        return None;
    }
    let slots = objects
        .iter()
        .enumerate()
        .filter_map(|(slot, object)| excluded.binary_search(object).is_err().then_some(slot))
        .collect::<Vec<_>>();
    if slots.len().checked_add(excluded.len())? != objects.len() {
        return None;
    }
    fisher_yates(slots.len(), rng, &mut record, |a, b| {
        objects.swap(slots[a], slots[b]);
    })
}

fn fisher_yates(
    count: usize,
    rng: &mut DeterministicRng,
    mut record: impl FnMut(RngDraw) -> Option<()>,
    mut swap: impl FnMut(usize, usize),
) -> Option<()> {
    for upper in (2..=count).rev() {
        let draw = rng.uniform_index(u64::try_from(upper).ok()?).ok()?;
        let other = usize::try_from(draw.result).ok()?;
        swap(upper - 1, other);
        record(draw)?;
    }
    Some(())
}
