//! Prefix work and side effects never enter a retained suffix's bound.
use vizier_engine::continuation::{SequenceCursor, SequenceFrame};

pub(crate) fn nested_suffix_counts_only_unexecuted_iterations_and_rejects_invalid_progress() {
    let root = [99_u64, 2];
    let outer = [3_u64, 5];
    let inner = [7_u64, 11];
    let mut cursor: SequenceCursor<u8, u64, ()> = SequenceCursor::new();
    cursor.root_next = 1;
    cursor.frames = vec![
        SequenceFrame {
            path: vec![0],
            next: 1,
            iteration: Some(2),
            group: None,
        },
        SequenceFrame {
            path: vec![0, 1],
            next: 1,
            iteration: None,
            group: None,
        },
    ];
    let bound = |cursor: &SequenceCursor<u8, u64, ()>| {
        cursor.suffix_work_bound(
            &root,
            |path| match path {
                [0] => Ok(&outer[..]),
                [0, 1] => Ok(&inner[..]),
                _ => Err(()),
            },
            |block| {
                block
                    .iter()
                    .try_fold(0_u64, |sum, value| sum.checked_add(*value).ok_or(()))
            },
            |remaining| Ok(*remaining),
            || (),
        )
    };
    assert_eq!(bound(&cursor), Ok(2 + 5 + 2 * 8 + 11));
    cursor.frames[0].iteration = Some(1);
    assert_eq!(bound(&cursor), Ok(2 + 5 + 8 + 11));
    cursor.frames[0].next = 3;
    assert_eq!(bound(&cursor), Err(()));
    cursor.frames[0].next = 1;
    cursor.frames[0].iteration = Some(u64::MAX);
    assert_eq!(bound(&cursor), Err(()));
    cursor.frames[0].iteration = Some(1);
    cursor.frames[0].group = Some(());
    assert_eq!(bound(&cursor), Err(()));
    cursor.frames[0].group = None;
    cursor.complete = true;
    assert_eq!(bound(&cursor), Err(()));
}
