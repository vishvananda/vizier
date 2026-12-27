//! Owned hand plot offers use the same eligibility and cost as execution.
use super::{MagicEngine, ObjectId, OfferBuilder, PlayerId, ViewerProjection, VisibleActionKind};
#[cold]
#[inline(never)]
pub(super) fn project_hand_action(
    engine: &MagicEngine,
    viewer: PlayerId,
    object: ObjectId,
    projection: &mut ViewerProjection,
    builder: &mut OfferBuilder,
) {
    for ordinal in crate::game::plot::hand_action_ordinals(engine, viewer, object) {
        builder.push(
            VisibleActionKind::ActivateAbility,
            Some(projection.handle(object)),
            "Plot",
        );
        builder.offers.last_mut().expect("offer").ability_ordinal = Some(ordinal);
    }
}
