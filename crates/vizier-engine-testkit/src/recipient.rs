//! The observation-cursor contract: a recipient stream advances by exactly
//! one sequence with a matching previous digest, repeats are recognized, and
//! stale or skipped positions are refused.

use vizier_core::Hash256;
use vizier_engine::recipient::{
    CursorError, CursorUpdate, ObservationCursor, ObservationHeader, Position, StreamScope,
};

/// Checks the cursor contract for one stream scope.
///
/// # Panics
///
/// Panics with the first violated contract, or when the scope itself is not
/// a valid cursor scope.
pub fn check_cursor_contract(scope: StreamScope) {
    let head = Position {
        sequence: 1,
        digest: Hash256([1; 32]),
    };
    let next = Position {
        sequence: 2,
        digest: Hash256([2; 32]),
    };
    let cursor = ObservationCursor::new(scope, head).expect("a valid scope opens a cursor");
    let advance = ObservationHeader {
        scope,
        previous: head,
        next,
    };
    let CursorUpdate::Next(advanced) = cursor
        .check(advance)
        .expect("the next position is accepted")
    else {
        panic!("advancing is not a duplicate");
    };
    assert_eq!(
        advanced.record().head,
        next,
        "the head moves to the next position"
    );
    assert_eq!(
        advanced.check(advance),
        Ok(CursorUpdate::Duplicate),
        "the same header again is a duplicate"
    );
    assert_eq!(
        advanced.check(ObservationHeader {
            scope,
            previous: head,
            next: Position {
                sequence: 2,
                digest: Hash256([9; 32]),
            },
        }),
        Err(CursorError::ConflictingDuplicate),
        "a different payload at the same position conflicts"
    );
    assert_eq!(
        cursor.check(ObservationHeader {
            scope,
            previous: Position {
                sequence: 0,
                digest: Hash256([0; 32]),
            },
            next: head,
        }),
        Err(CursorError::Stale),
        "a position behind the head is stale"
    );
    assert_eq!(
        cursor.check(ObservationHeader {
            scope,
            previous: next,
            next: Position {
                sequence: 3,
                digest: Hash256([3; 32]),
            },
        }),
        Err(CursorError::Gap),
        "a position past the head is a gap"
    );
    assert_eq!(
        cursor.check(ObservationHeader {
            scope,
            previous: Position {
                sequence: 1,
                digest: Hash256([7; 32]),
            },
            next,
        }),
        Err(CursorError::PreviousDigestMismatch),
        "the previous digest must chain"
    );
    assert_eq!(
        cursor.check(ObservationHeader {
            scope,
            previous: head,
            next: Position {
                sequence: 4,
                digest: Hash256([4; 32]),
            },
        }),
        Err(CursorError::InvalidSequence),
        "a header advances by exactly one"
    );
}
