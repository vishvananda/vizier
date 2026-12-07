//! Distinct qualified values over a finite game-owned collection.
use crate::query_scan::Error;
use std::{collections::BTreeSet, ops::ControlFlow};

/// Count different keys, ignoring excluded items and repeated values.
/// Games supply current-state qualification and the admitted collection bound.
///
/// # Errors
/// Refuses an oversized collection before qualification, propagates the first
/// query failure and refuses a count that cannot be represented as an integer.
pub fn count<I, K: Ord, E>(
    items: I,
    maximum_items: Option<usize>,
    mut qualify: impl FnMut(I::Item) -> Result<Option<K>, E>,
) -> Result<i64, Error<E>>
where
    I: IntoIterator,
    I::IntoIter: ExactSizeIterator,
{
    count_all(items, maximum_items, |item| {
        qualify(item).map(|value| value.map(std::iter::once))
    })
}

/// Count the union of keys contributed by qualified items.
///
/// # Errors
/// Applies the same collection admission, query failure and integer bounds as `count`.
pub fn count_all<I, K: Ord, Keys, E>(
    items: I,
    maximum_items: Option<usize>,
    mut qualify: impl FnMut(I::Item) -> Result<Option<Keys>, E>,
) -> Result<i64, Error<E>>
where
    I: IntoIterator,
    I::IntoIter: ExactSizeIterator,
    Keys: IntoIterator<Item = K>,
{
    let distinct =
        crate::query_scan::drain(items, maximum_items, BTreeSet::new(), |mut values, item| {
            if let Some(keys) = qualify(item).map_err(Error::Query)? {
                values.extend(keys);
            }
            Ok(ControlFlow::Continue(values))
        })?;
    i64::try_from(distinct.len()).map_err(|_| Error::Overflow)
}
