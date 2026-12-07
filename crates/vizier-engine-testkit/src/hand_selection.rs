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
