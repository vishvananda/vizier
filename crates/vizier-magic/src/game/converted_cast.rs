//! CR 702.162: an alternative cost selects the back face of a permitted spell.
use super::{MagicEngine, ObjectId, PlayerId};
use crate::state::{CastMethod, RuleTag};
use vizier_content_magic::CostExprId;

pub(super) const CONVERTED_CAST: RuleTag = RuleTag(702_162);

pub(super) fn cost_id(engine: &MagicEngine, object: ObjectId) -> Option<CostExprId> {
    let definition = engine.card_definition(object)?;
    engine.pack.default_face(definition)?.converted_cast_cost
}

/// This keyword supplies no independent hand, exile, library or graveyard right.
pub(super) fn can_elect(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    cost_id(engine, object).is_some()
        && (engine.can_play_card_from_hand_or_exile(object, player)
            || super::library_top_permission::can_cast(engine, player, object, true))
}

pub(super) fn cast_method(
    engine: &MagicEngine,
    subject: super::in_flight::InFlightSubject,
    player: PlayerId,
) -> Option<CastMethod> {
    (matches!(subject, super::in_flight::InFlightSubject::CastBack(_))
        && can_elect(engine, subject.object(), player))
    .then_some(CastMethod::Alternative(CONVERTED_CAST))
}

#[cfg(test)]
#[path = "converted_cast_tests.rs"]
pub(crate) mod tests;
