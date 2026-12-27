//! Lock chosen objects to the snapshots produced by their cost zone moves.
use super::{LastKnownId, ObjectReference, StackChoices, ZoneChangeRequest};

/// The objects that one cost names move at the same time, so they are one
/// event (rules 601.2h and 603.2c).
pub(super) fn append_batch(
    requests: &mut Vec<Vec<ZoneChangeRequest>>,
    choices: &mut StackChoices,
    moves: Vec<(ZoneChangeRequest, LastKnownId)>,
) {
    let mut batch = Vec::with_capacity(moves.len());
    for (index, (request, last_known)) in moves.into_iter().enumerate() {
        batch.push(request);
        choices.ordered_objects[index] = ObjectReference::LastKnown(last_known);
    }
    if !batch.is_empty() {
        requests.push(batch);
    }
}

/// Make one event of the batches that one cost added from `start`.
pub(super) fn merge_from(requests: &mut Vec<Vec<ZoneChangeRequest>>, start: usize) {
    if requests.len() > start.saturating_add(1) {
        let batch = requests.drain(start..).flatten().collect();
        requests.push(batch);
    }
}
