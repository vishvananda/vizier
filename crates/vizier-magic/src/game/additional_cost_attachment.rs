//! The attached permanent is tapped through the ordinary mutation owner.
use super::{MagicEngine, MagicEventKind, TargetRef};
pub(super) fn plan(
    engine: &MagicEngine,
    subject: super::super::in_flight::InFlightSubject,
    player: vizier_core::PlayerId,
) -> Option<MagicEventKind> {
    let object = engine.untapped_attachment_for_cost(subject)?;
    engine
        .set_tapped_mutation(&TargetRef::Object(object), true, Some(player))
        .ok()?
}
