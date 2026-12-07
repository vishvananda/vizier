//! Exact one-step object continuity, independent of a game's regions or storage.

/// Select a unique immediate successor from the caller's admitted region.
/// A later incarnation in the same component lineage never qualifies.
pub fn immediate_successor<I, O>(
    predecessor: O,
    candidates: I,
    mut prior: impl FnMut(O) -> Option<O>,
) -> Option<O>
where
    I: IntoIterator<Item = O>,
    O: Copy + Eq,
{
    let mut matching = candidates
        .into_iter()
        .filter(|object| prior(*object) == Some(predecessor));
    let current = matching.next()?;
    matching.next().is_none().then_some(current)
}
