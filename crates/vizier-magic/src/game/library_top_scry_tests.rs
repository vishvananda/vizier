use vizier_core::{ObjectId, PlayerId};

use super::super::{Choice, ChoiceMode, Progress, scry_progress};
use crate::state::RegionId;

pub(in crate::game) fn check_scry_choice_separates_bottom_selection_from_top_order() {
    let first = ObjectId::from_parts(1, 1);
    let second = ObjectId::from_parts(2, 1);
    let third = ObjectId::from_parts(3, 1);
    let stack = ObjectId::from_parts(4, 1);
    let choice = Choice {
        controller: PlayerId(1),
        target: PlayerId(1),
        region: RegionId::from_index(1),
        top: vec![first, second, third],
        count: 3,
        mode: ChoiceMode::Scry,
        schedule: None,
    };
    assert!(
        matches!(scry_progress(&choice, stack, &[]), Some(Progress::ScryBottom(cards)) if cards == vec![first, second, third, stack])
    );
    assert!(
        matches!(scry_progress(&choice, stack, &[second]), Some(Progress::ScryBottom(cards)) if cards == vec![first, third, stack])
    );
    assert!(
        matches!(scry_progress(&choice, stack, &[second, stack]), Some(Progress::ScryTop(cards)) if cards == vec![first, third])
    );
    assert!(matches!(
        scry_progress(&choice, stack, &[second, stack, third]),
        Some(Progress::Complete)
    ));
    assert!(scry_progress(&choice, stack, &[second, second]).is_none());
}
