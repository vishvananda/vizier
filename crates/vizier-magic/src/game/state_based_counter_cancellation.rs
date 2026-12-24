//! CR 122.3 and 704.5q remove equal numbers of opposing counters.
use super::super::{MINUS_ONE_MINUS_ONE_COUNTER, PLUS_ONE_PLUS_ONE_COUNTER};
use crate::state::{CounterKindId, MagicEventKind, ObjectState};

pub(in crate::game) fn is_opposing_kind(kind: CounterKindId) -> bool {
    matches!(
        kind,
        PLUS_ONE_PLUS_ONE_COUNTER | MINUS_ONE_MINUS_ONE_COUNTER
    )
}

/// The rules pass considers only phased-in permanents. A departed permanent
/// keeps its pre-action counter bag in its zone transition under rule 704.8.
pub(super) fn mutations(object: &ObjectState) -> Option<[MagicEventKind; 2]> {
    let plus = object.counters.get(&PLUS_ONE_PLUS_ONE_COUNTER).copied()?;
    let minus = object.counters.get(&MINUS_ONE_MINUS_ONE_COUNTER).copied()?;
    let count = plus.min(minus).get();
    if count <= 0 {
        return None;
    }
    Some(
        [
            (PLUS_ONE_PLUS_ONE_COUNTER, plus),
            (MINUS_ONE_MINUS_ONE_COUNTER, minus),
        ]
        .map(|(kind, before)| MagicEventKind::ObjectCounterChanged {
            object: object.id,
            kind,
            before,
            after: (before.get() - count).into(),
            by: None,
        }),
    )
}
