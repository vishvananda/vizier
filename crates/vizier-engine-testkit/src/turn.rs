//! The turn-structure contract.

use std::fmt::Debug;

use vizier_engine::turn::TurnStructure;

/// Checks a declared turn: it has at least one part, lists each part once,
/// reports positions in order, and its successor relation walks from the
/// first part through every part to the last.
///
/// # Panics
///
/// Panics with the first violated contract.
pub fn check_turn_structure<P, S>(turn: &TurnStructure<P, S>)
where
    P: Copy + PartialEq + Debug + 'static,
    S: Copy + PartialEq + Debug + 'static,
{
    let parts = turn.parts();
    assert!(!parts.is_empty(), "a turn declares at least one part");
    assert!(
        turn.parts_are_distinct(),
        "a turn lists each part once: {parts:?}"
    );
    assert_eq!(turn.first(), parts.first().copied(), "first part");
    assert_eq!(turn.last(), parts.last().copied(), "last part");
    let mut walked = Vec::with_capacity(parts.len());
    let mut current = turn.first();
    while let Some(part) = current {
        walked.push(part);
        current = turn.successor(part);
    }
    assert_eq!(
        walked.as_slice(),
        parts,
        "the successor relation walks every part in order"
    );
    for (index, part) in parts.iter().enumerate() {
        assert_eq!(turn.position(*part), Some(index), "position of {part:?}");
    }
}
