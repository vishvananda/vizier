//! Projection of the suspend special action for an owned card in hand.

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
    let Some(ordinal) = crate::game::suspend::hand_action_ordinal(engine, viewer, object) else {
        return;
    };
    builder.push(
        VisibleActionKind::ActivateAbility,
        Some(projection.handle(object)),
        "Suspend",
    );
    builder
        .offers
        .last_mut()
        .expect("inserted offer")
        .ability_ordinal = Some(ordinal);
}
