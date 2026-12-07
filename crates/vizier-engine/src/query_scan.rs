//! Ordered, short-circuiting scans over game-owned stable collections.
//! Games own source admission, resumable cursors and per-item prices.
use std::{num::NonZeroU64, ops::ControlFlow};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Progress<K, V> {
    pub value: V,
    pub consumed: u64,
    pub last: Option<K>,
    pub complete: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error<E> {
    CollectionBound,
    Query(E),
    Overflow,
}

/// Scan an admitted suffix. Charge before qualification, including excluded
/// items. `Break` completes the query at that item without inspecting later
/// identities. Exhaustion also completes; insufficient credit retains a prefix.
/// Identity enumeration may inspect the next item to detect exhaustion, but the
/// reducer never runs without credit. Callers must validate retained prefixes.
///
/// # Errors
/// Propagates the first reducer failure or count overflow. The caller owns
/// rollback of consumed credit and any game-owned hook side effects.
pub fn advance<I, K, T, V, E>(
    items: I,
    value: V,
    credit: &mut u64,
    price: NonZeroU64,
    mut reduce: impl FnMut(V, T) -> Result<ControlFlow<V, V>, Error<E>>,
) -> Result<Progress<K, V>, Error<E>>
where
    I: IntoIterator<Item = (K, T)>,
{
    let mut items = items.into_iter().peekable();
    let mut progress = Progress {
        value,
        consumed: 0,
        last: None,
        complete: false,
    };
    while items.peek().is_some() {
        if !crate::work::spend(credit, price.get()) {
            return Ok(progress);
        }
        if let Some((key, item)) = items.next() {
            let result = reduce(progress.value, item)?;
            let complete = result.is_break();
            progress.value = match result {
                ControlFlow::Continue(value) | ControlFlow::Break(value) => value,
            };
            progress.consumed = progress.consumed.checked_add(1).ok_or(Error::Overflow)?;
            progress.last = Some(key);
            if complete {
                progress.complete = true;
                return Ok(progress);
            }
        }
    }
    progress.complete = true;
    Ok(progress)
}

/// Drain a finite collection through the same reducer used by sliced scans.
/// Check a game-declared collection bound before invoking the reducer.
///
/// # Errors
/// Refuses an oversized collection, arithmetic overflow or a reducer failure.
pub fn drain<I, V, E>(
    items: I,
    maximum_items: Option<usize>,
    value: V,
    reduce: impl FnMut(V, I::Item) -> Result<ControlFlow<V, V>, Error<E>>,
) -> Result<V, Error<E>>
where
    I: IntoIterator,
    I::IntoIter: ExactSizeIterator,
{
    let items = items.into_iter();
    if maximum_items.is_some_and(|maximum| items.len() > maximum) {
        return Err(Error::CollectionBound);
    }
    let mut credit = u64::MAX;
    let progress = advance(
        items.enumerate(),
        value,
        &mut credit,
        NonZeroU64::MIN,
        reduce,
    )?;
    if !progress.complete {
        return Err(Error::Overflow);
    }
    Ok(progress.value)
}

#[cfg(test)]
#[path = "query_scan_tests.rs"]
mod tests;
