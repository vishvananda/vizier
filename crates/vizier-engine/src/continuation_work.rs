//! Conservative remaining work for a cursor with nested finite iterations.
use crate::continuation::SequenceCursor;

/// Price each active suffix and the not-yet-started iterations of its frame.
/// The game supplies block prices, path resolution and its iteration cardinality.
/// Returns `None` for an invalid position, missing path or arithmetic overflow.
#[must_use]
pub fn remaining<'a, S, I, G, O: 'a>(
    cursor: &SequenceCursor<S, I, G>,
    root: &'a [O],
    resolve: impl Fn(&[S]) -> Option<&'a [O]>,
    price: impl Fn(&[O]) -> Option<u64>,
    repetitions: impl Fn(&I) -> Option<u64>,
) -> Option<u64> {
    if cursor.complete {
        return Some(0);
    }
    let mut work = price(root.get(usize::try_from(cursor.root_next).ok()?..)?)?;
    for frame in &cursor.frames {
        let block = resolve(&frame.path)?;
        work = work.checked_add(price(block.get(usize::try_from(frame.next).ok()?..)?)?)?;
        if let Some(iteration) = &frame.iteration {
            work = work.checked_add(price(block)?.checked_mul(repetitions(iteration)?)?)?;
        }
    }
    Some(work)
}
