use super::{PendingTrigger, TriggerPlacement, ordered_rows};
use crate::state::{ObjectReference, PendingTriggerOrigin, TriggerId};
use vizier_core::{EventSeq, ObjectId, PlayerId};

fn queued(id: u64, controller: PlayerId, placement: TriggerPlacement) -> PendingTrigger {
    PendingTrigger {
        origin: PendingTriggerOrigin::Card {
            ability: vizier_content_magic::AbilityDefId::from_index(0),
            program: vizier_content_magic::ProgramId::from_index(0),
            source: ObjectReference::Live(ObjectId::from_parts(1, 1)),
        },
        id: TriggerId(id),
        placement,
        controller,
        caused_by: EventSeq(0),
        captured: Vec::new(),
    }
}

/// Rule 603.3b: one player has ordered, and the triggers of the next player
/// still wait. Only the ordered rows stay behind the choice.
#[test]
fn only_the_ordered_triggers_of_the_chooser_stay_behind_a_target_choice() {
    let queue = [
        queued(1, PlayerId(1), TriggerPlacement::Ordered),
        queued(2, PlayerId(2), TriggerPlacement::Ready),
        queued(3, PlayerId(1), TriggerPlacement::Ordered),
        queued(4, PlayerId(2), TriggerPlacement::Ready),
    ]
    .into_iter()
    .collect();
    let ids = |player| {
        ordered_rows(&queue, player)
            .into_iter()
            .map(|trigger| trigger.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids(PlayerId(1)), [TriggerId(1), TriggerId(3)]);
    assert!(ids(PlayerId(2)).is_empty());
}
