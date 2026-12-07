//! A game can safely replace historical work with a finite suffix bound.
use vizier_engine::continuation::{SequenceCursor, SequenceFrame};
use vizier_engine::continuation_work::remaining;

pub(crate) fn active_suffixes_and_remaining_iterations_are_priced_once() {
    let root = [7_u64, 11];
    let body = [2_u64, 3, 5];
    let nested = [13_u64, 17];
    let cursor: SequenceCursor<u8, u64, ()> = SequenceCursor {
        root_next: 1,
        frames: vec![
            SequenceFrame {
                path: vec![0],
                next: 2,
                iteration: Some(2_u64),
                group: None,
            },
            SequenceFrame {
                path: vec![0, 1],
                next: 1,
                iteration: None,
                group: None,
            },
        ],
        complete: false,
    };
    let bound = remaining(
        &cursor,
        &root,
        |path| match path {
            [0] => Some(body.as_slice()),
            [0, 1] => Some(nested.as_slice()),
            _ => None,
        },
        |block| block.iter().try_fold(0_u64, |sum, n| sum.checked_add(*n)),
        |count| Some(*count),
    );
    assert_eq!(bound, Some(11 + 5 + 2 * 10 + 17));
}

pub(crate) fn invalid_positions_missing_paths_and_overflow_refuse_a_bound() {
    let root = [1_u64];
    let mut cursor: SequenceCursor<u8, u64, ()> = SequenceCursor::new();
    let price = |block: &[u64]| block.iter().try_fold(0_u64, |sum, n| sum.checked_add(*n));
    cursor.root_next = 2;
    assert_eq!(
        remaining(&cursor, &root, |_| None, price, |n| Some(*n)),
        None
    );
    cursor.root_next = 0;
    cursor.frames.push(SequenceFrame {
        path: vec![0],
        next: 0,
        iteration: Some(u64::MAX),
        group: None,
    });
    assert_eq!(
        remaining(&cursor, &root, |_| None, price, |n| Some(*n)),
        None
    );
    assert_eq!(
        remaining(
            &cursor,
            &root,
            |_| Some(root.as_slice()),
            price,
            |n| Some(*n)
        ),
        None
    );
    cursor.complete = true;
    assert_eq!(
        remaining(&cursor, &root, |_| None, price, |n| Some(*n)),
        Some(0)
    );
}
