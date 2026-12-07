//! CR 702.146: the front face grants a graveyard cast of its back face.
use super::{MagicEngine, ObjectId, PlayerId};
use crate::state::{RuleTag, ZoneKind};
use vizier_content_magic::CostExprId;

pub(super) const DISTURB_CAST: RuleTag = RuleTag(702_146);

pub(super) fn cost_id(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Option<CostExprId> {
    let current = engine.state.active_object(object)?;
    (current.location == engine.location(ZoneKind::Graveyard, Some(player))
        && engine.owner(object) == Some(player))
    .then_some(())?;
    let definition = engine.card_definition(object)?;
    engine.pack.cast_back_face(definition)?;
    engine.pack.default_face(definition)?.disturb_cost
}

pub(super) fn can_cast(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    cost_id(engine, object, player).is_some()
}

/// A back-face declaration selects disturb independently of other front-face permissions.
pub(super) fn cast_method(
    engine: &MagicEngine,
    subject: super::in_flight::InFlightSubject,
    player: PlayerId,
) -> Option<crate::state::CastMethod> {
    (matches!(subject, super::in_flight::InFlightSubject::CastBack(_))
        && can_cast(engine, subject.object(), player))
    .then_some(crate::state::CastMethod::Alternative(DISTURB_CAST))
}

#[cfg(test)]
#[path = "disturb_tests.rs"]
pub(crate) mod tests;
