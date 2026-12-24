//! Integer aggregation over a finite, game-owned query collection.
//!
//! The game supplies a stable collection and qualifies each item using its own
//! current-state rules. A collection bound applies before qualification, so
//! excluded items cannot hide an oversized scan. Games own persisted cursors,
//! source-state admission and the price of qualifying one item.

#[path = "query_aggregate_minimum.rs"]
mod minimum;
pub use minimum::minimum_keys;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reduction {
    Sum,
    Maximum { floor: i64 },
    Minimum { ceiling: i64 },
}

impl Reduction {
    fn add<E>(self, aggregate: i64, value: i64) -> Result<i64, Error<E>> {
        match self {
            Self::Sum => aggregate.checked_add(value).ok_or(Error::Overflow),
            Self::Maximum { .. } => Ok(aggregate.max(value)),
            Self::Minimum { .. } => Ok(aggregate.min(value)),
        }
    }
}

pub use crate::query_scan::Error;
pub type Progress<K> = crate::query_scan::Progress<K, i64>;

/// Qualify a suffix of an admitted, stable collection while credit remains.
/// Excluded items cost the same as matches. Identity enumeration may inspect the
/// next item to detect completion, but qualification never runs without credit.
/// Games retain the successful prefix and resume strictly after its last key.
/// This does not admit a checkpoint or validate a supplied prefix accumulator.
///
/// # Errors
/// Stops at the first query or arithmetic error. The caller owns rollback of
/// spent credit and any game-owned query side effects after a refusal.
pub fn advance<I, K, T, E>(
    items: I,
    reduction: Reduction,
    aggregate: i64,
    credit: &mut u64,
    price: std::num::NonZeroU64,
    mut value: impl FnMut(T) -> Result<Option<i64>, E>,
) -> Result<Progress<K>, Error<E>>
where
    I: IntoIterator<Item = (K, T)>,
{
    crate::query_scan::advance(items, aggregate, credit, price, |aggregate, item| {
        let result = match value(item).map_err(Error::Query)? {
            Some(value) => reduction.add(aggregate, value)?,
            None => aggregate,
        };
        Ok(std::ops::ControlFlow::Continue(result))
    })
}

/// Reduce qualified values in collection order. `None` excludes an item; a
/// count query contributes `Some(1)` for each match. Empty sums are zero and
/// empty extrema retain their declared floor or ceiling. `maximum_items` is the game's
/// admitted bound, when one exists; it is not a new gameplay limit.
///
/// # Errors
/// Refuses an oversized collection before querying any item. Propagates the
/// first query failure or arithmetic overflow without querying later items.
pub fn integer<I, E>(
    items: I,
    maximum_items: Option<usize>,
    reduction: Reduction,
    mut value: impl FnMut(I::Item) -> Result<Option<i64>, E>,
) -> Result<i64, Error<E>>
where
    I: IntoIterator,
    I::IntoIter: ExactSizeIterator,
{
    let initial = match reduction {
        Reduction::Sum => 0,
        Reduction::Maximum { floor } => floor,
        Reduction::Minimum { ceiling } => ceiling,
    };
    crate::query_scan::drain(items, maximum_items, initial, |aggregate, item| {
        let result = match value(item).map_err(Error::Query)? {
            Some(value) => reduction.add(aggregate, value)?,
            None => aggregate,
        };
        Ok(std::ops::ControlFlow::Continue(result))
    })
}

/// Largest equivalence class among qualified keys. Games supply the current
/// identities and predicates; excluded items still count toward the scan bound.
///
/// # Errors
/// Refuses an oversized collection before qualification, and propagates the
/// first qualification failure or integer overflow.
pub fn largest_group<I, K, E>(
    items: I,
    maximum_items: Option<usize>,
    mut key: impl FnMut(I::Item) -> Result<Option<K>, E>,
) -> Result<i64, Error<E>>
where
    I: IntoIterator,
    I::IntoIter: ExactSizeIterator,
    K: Ord,
{
    let counts = crate::query_scan::drain(
        items,
        maximum_items,
        std::collections::BTreeMap::<K, i64>::new(),
        |mut counts, item| {
            if let Some(key) = key(item).map_err(Error::Query)? {
                let count = counts.entry(key).or_default();
                *count = count.checked_add(1).ok_or(Error::Overflow)?;
            }
            Ok(std::ops::ControlFlow::Continue(counts))
        },
    )?;
    Ok(counts.into_values().max().unwrap_or(0))
}

#[cfg(test)]
#[path = "query_aggregate_tests.rs"]
mod tests;
