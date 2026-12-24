//! CR 702.138: a graveyard alternative cost, without a leave-stack replacement.
use super::{MagicEngine, ObjectId, PlayerId};
use crate::state::{RuleTag, ZoneKind};
use vizier_content_magic::EscapeDefinition;

pub(super) const ESCAPE_CAST: RuleTag = RuleTag(70_238);

pub(super) fn definition(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Option<EscapeDefinition> {
    let current = engine.state.active_object(object)?;
    (current.location == engine.location(ZoneKind::Graveyard, Some(player))
        && engine.owner(object) == Some(player))
    .then_some(())?;
    let face = engine.pack.default_face(engine.card_definition(object)?)?;
    let held = super::casting_abilities::held(engine, object);
    super::casting_abilities::escape(&engine.pack, face, held.as_deref())
}

pub(super) fn can_cast(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    definition(engine, object, player).is_some()
}

pub(super) fn cost_id(
    engine: &MagicEngine,
    object: ObjectId,
    player: PlayerId,
) -> Option<vizier_content_magic::CostExprId> {
    Some(definition(engine, object, player)?.cost)
}

#[cfg(test)]
#[path = "escape_tests.rs"]
pub(in crate::game) mod tests;
