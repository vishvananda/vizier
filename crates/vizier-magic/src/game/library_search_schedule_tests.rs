use super::*;
use crate::state::RegionId;
use vizier_content_magic::AbilityDefId;
use vizier_rules::{ScheduleBoundaryKind, ScheduleStep};

pub(crate) fn scheduled_search_keeps_three_choices_from_four_candidates() {
    let player = PlayerId(1);
    let library = ObjectLocation {
        region: RegionId::from_index(1),
        container: None,
    };
    let exile = ObjectLocation {
        region: RegionId::from_index(2),
        container: None,
    };
    let effects = vec![
        ProgramEffect::CoreAction(CoreActionEffect::SearchRegion {
            library_owner: player,
            decision_player: player,
            source: library,
            destination: exile,
            count: 3,
        }),
        ProgramEffect::CoreAction(CoreActionEffect::ShuffleLibrary(
            crate::state::LibraryShuffle::whole(player),
        )),
        ProgramEffect::ScheduleProgram {
            second: false,
            ability: AbilityDefId::from_index(0),
            boundary: ScheduleBoundaryKind::any(ScheduleStep::Upkeep),
            captures: Vec::new(),
        },
    ];
    assert!(handles(&effects));
    assert!(!handles(&effects[..1]));
    let candidates = (0..4)
        .map(|slot| ObjectId::from_parts(slot, 1))
        .collect::<Vec<_>>();
    let plan = SearchPlan {
        decision_player: player,
        source: library,
        destination: exile,
        shuffle_player: player,
        count: 3,
        minimum: 3,
        reveal: false,
    };
    assert_eq!(
        remaining(plan, &candidates, &candidates[..2]),
        Some(candidates[2..].to_vec())
    );
    assert_eq!(
        remaining(plan, &candidates, &candidates[..3]),
        Some(Vec::new())
    );
}
