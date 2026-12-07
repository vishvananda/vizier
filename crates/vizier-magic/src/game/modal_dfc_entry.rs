use vizier_content_magic::{AbilityDefId, CardDefId};
use vizier_core::ObjectId;

use super::MagicEngine;

pub(super) fn abilities_for_entry(
    engine: &MagicEngine,
    object: ObjectId,
    definition: CardDefId,
) -> Vec<AbilityDefId> {
    let face = engine
        .state
        .objects()
        .get(object)
        .and_then(|state| state.representation.card_like())
        .map(|card| card.face.face);
    face.map_or_else(
        || engine.pack.abilities(definition),
        |face| engine.pack.abilities_of_face(face),
    )
    .into_iter()
    .map(|ability| ability.id)
    .collect()
}
