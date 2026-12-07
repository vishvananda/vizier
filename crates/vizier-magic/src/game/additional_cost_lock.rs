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
