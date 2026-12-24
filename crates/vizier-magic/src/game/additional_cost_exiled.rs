//! "Put a card an opponent owns from exile into that player's graveyard" as a
//! cost (rules 118.3 and 601.2h). Exile is shared and public, so one pass over
//! it finds the cards, and the payer chooses one.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::{ObjectId, PlayerId};

use super::super::MagicEngine;
use crate::state::{
    LastKnownId, ObjectReference, ObjectRole, RegionPlacement, ZoneChangeRequest, ZoneKind,
};

/// Whether the object is a card in exile that an opponent of `player` owns.
pub(in crate::game) fn matches(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    let exile = engine.location(ZoneKind::Exile, None);
    engine.state.objects().get(object).is_some_and(|state| {
        state.location == exile
            && matches!(state.role, ObjectRole::ZoneCard)
            && state
                .representation
                .card_like()
                .is_some_and(|card| card.card_definition().is_some())
    }) && engine
        .owner(object)
        .is_some_and(|owner| engine.rules_query().players_are_opponents(owner, player))
}

/// The cards that the payer can choose.
pub(in crate::game) fn candidates(engine: &MagicEngine, player: PlayerId) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Exile, None))
        .iter()
        .copied()
        .filter(|object| matches(engine, player, *object))
        .collect()
}

/// The move of the one chosen card to its owner's graveyard, with the record
/// that the stack object keeps.
pub(in crate::game) fn plan(
    engine: &MagicEngine,
    player: PlayerId,
    objects: &[ObjectReference],
    preceding_zone_changes: usize,
) -> Option<(ZoneChangeRequest, LastKnownId)> {
    let [ObjectReference::Live(object)] = objects else {
        return None;
    };
    if !matches(engine, player, *object) {
        return None;
    }
    let owner = engine.owner(*object)?;
    let index = engine
        .state
        .last_known
        .len()
        .checked_add(preceding_zone_changes)?;
    Some((
        ZoneChangeRequest::move_to(
            *object,
            engine.state.active_game_id(),
            engine.location(ZoneKind::Graveyard, Some(owner)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        ),
        LastKnownId::from_index(u32::try_from(index).ok()?),
    ))
}
