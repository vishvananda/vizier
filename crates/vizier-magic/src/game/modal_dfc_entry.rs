use vizier_content_magic::{AbilityDefId, CardDefId};
use vizier_core::ObjectId;

use super::MagicEngine;
use crate::state::ObjectState;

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
    let mut abilities: Vec<_> = face
        .map_or_else(
            || engine.pack.abilities(definition),
            |face| engine.pack.abilities_of_face(face),
        )
        .into_iter()
        .map(|ability| ability.id)
        .collect();
    abilities.extend(gained(engine.state.objects().get(object)));
    abilities
}

/// What the card has perpetually gained, which applies to its own entry.
pub(super) fn gained(object: Option<&ObjectState>) -> Vec<AbilityDefId> {
    object
        .map(|state| crate::state::perpetual::granted_abilities(&state.designations).collect())
        .unwrap_or_default()
}
