//! Contract coverage for simultaneous hand selections with a minimal game port.
use vizier_engine::hand_selection::{HandAccess, collect, collect_optional};
struct Hands;
impl HandAccess for Hands {
    type Player = u8;
    type Card = u8;
    type Error = ();
    fn candidates(&self, player: u8) -> Result<Vec<u8>, ()> {
        match player {
            1 => Ok(vec![11, 12]),
            2 => Ok(vec![]),
            3 => Ok(vec![31]),
            _ => Err(()),
        }
    }
}
pub(crate) fn hand_selection_buffers_choices_skips_empty_and_caps_short_hands() {
    let requests = [(1, 1, 1), (2, 2, 1), (3, 3, 2)];
    let batch = collect(&Hands, &requests, &[vec![12]]).unwrap();
    assert!(!batch.is_complete());
    assert_eq!(batch.pending().next().unwrap().player, 3);
    assert_eq!(batch.pending().next().unwrap().required, 1);
    let batch = collect(&Hands, &requests, &[vec![12], vec![31]]).unwrap();
    assert!(batch.is_complete());
    assert_eq!(batch.answers(), &[Some(vec![12]), Some(vec![31])]);
    // Rebuilding choices and retaining answers never changes the source hands.
    assert_eq!(Hands.candidates(1), Ok(vec![11, 12]));
}
pub(crate) fn hand_selection_refuses_foreign_duplicate_and_surplus_answers() {
    for answers in [
        vec![vec![31]],
        vec![vec![11, 11]],
        vec![vec![]],
        vec![vec![11], vec![12]],
    ] {
        assert!(collect(&Hands, &[(1, 1, 1)], &answers).is_err());
    }
    assert!(collect(&Hands, &[(4, 4, 1)], &[]).is_err());
}

pub(crate) fn optional_hand_selection_accepts_zero_and_validates_the_full_prefix() {
    let requests = [(1, 3, 1), (2, 3, 1), (3, 1, 2)];
    let pending = collect_optional(&Hands, &requests, &[vec![]]).unwrap();
    let empty = pending.pending().next().unwrap();
    assert_eq!(
        (empty.player, empty.chooser, empty.minimum, empty.required),
        (2, 3, 0, 0)
    );
    assert!(
        collect_optional(&Hands, &requests, &[vec![], vec![], vec![31]])
            .unwrap()
            .is_complete()
    );
    assert!(
        collect_optional(&Hands, &requests, &[vec![12], vec![], vec![]])
            .unwrap()
            .is_complete()
    );
    for answers in [
        vec![vec![31]],
        vec![vec![11, 12]],
        vec![vec![11, 11]],
        vec![vec![], vec![31]],
    ] {
        assert!(collect_optional(&Hands, &requests, &answers).is_err());
    }
    assert!(collect_optional(&Hands, &[(2, 1, 1)], &[vec![], vec![]]).is_err());
    assert_eq!(Hands.candidates(1), Ok(vec![11, 12]));
}

#[test]
fn each_discard_prefix_reads_each_hand_once_in_rule_order() {
    use std::cell::Cell;

    struct Table {
        size: usize,
        reads: Cell<[usize; 4]>,
    }
    impl HandAccess for Table {
        type Player = usize;
        type Card = usize;
        type Error = ();
        fn candidates(&self, player: usize) -> Result<Vec<usize>, ()> {
            let mut reads = self.reads.get();
            reads[player] += 1;
            self.reads.set(reads);
            let start = player * self.size;
            Ok((start..start + self.size).collect())
        }
    }

    let order = [2, 3, 0, 1];
    let requests = order.map(|player| (player, player, 3));
    for size in [50, 200, 800] {
        // Put the selected cards at the far end of each disjoint domain.
        let selections = order.map(|player| {
            let end = (player + 1) * size;
            vec![end - 1, end - 2, end - 3]
        });
        for count in 0..=order.len() {
            let table = Table {
                size,
                reads: Cell::default(),
            };
            let batch = collect(&table, &requests, &selections[..count]).unwrap();
            assert_eq!(table.reads.get(), [1; 4]);
            assert_eq!(batch.choices().len(), order.len());
            for (i, (choice, answer)) in batch.iter().enumerate() {
                assert_eq!((choice.player, choice.chooser), (order[i], order[i]));
                assert_eq!(choice.candidates.len(), size);
                assert_eq!(answer.as_ref(), selections[..count].get(i));
            }
            assert_eq!(
                batch.pending().next().map(|c| c.player),
                order.get(count).copied()
            );
        }
    }
}
