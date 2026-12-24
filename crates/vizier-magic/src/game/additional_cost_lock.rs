//! Lock chosen objects to the snapshots produced by their cost zone moves.
use super::{LastKnownId, ObjectReference, StackChoices, ZoneChangeRequest};

pub(super) fn append_pairs(
    requests: &mut Vec<Vec<ZoneChangeRequest>>,
    choices: &mut StackChoices,
    moves: Vec<(ZoneChangeRequest, LastKnownId)>,
) {
    for (index, (request, last_known)) in moves.into_iter().enumerate() {
        requests.push(vec![request]);
        choices.ordered_objects[index] = ObjectReference::LastKnown(last_known);
    }
}

/// Like [`append_pairs`], for moves that are one event: the cards that one
/// discard cost names are discarded together (rules 601.2h and 603.2c).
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
