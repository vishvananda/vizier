//! "Put a card from exile into its owner's graveyard" as a cost (rules 118.3
//! and 601.2h): a card that an opponent owns, or a card that is exiled with
//! the source. The payer chooses one.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::{ObjectId, PlayerId};

use super::super::MagicEngine;
use super::super::evaluator::RuntimeQueries;
use super::super::query::object_card_has_type;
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

/// The cards that are exiled with `source`, the creature cards alone when
/// `creature` (rule 607.2a). Work is one read of the record of the source.
pub(in crate::game) fn with_source(
    engine: &MagicEngine,
    source: ObjectId,
    creature: bool,
) -> Vec<ObjectId> {
    let query = engine.rules_query();
    RuntimeQueries::cards_exiled_with(&query, &ObjectReference::Live(source))
        .unwrap_or_default()
        .into_iter()
        .filter_map(|card| {
            let ObjectReference::Live(object) = card else {
                return None;
            };
            let creature_card =
                !creature || object_card_has_type(engine, object, engine.pack.creature_type());
            creature_card.then_some(object)
        })
        .collect()
}

/// The move of the one chosen card to its owner's graveyard, with the record
/// that the stack object keeps.
pub(in crate::game) fn plan(
    engine: &MagicEngine,
    allowed: impl Fn(ObjectId) -> bool,
    objects: &[ObjectReference],
    preceding_zone_changes: usize,
) -> Option<(ZoneChangeRequest, LastKnownId)> {
    let [ObjectReference::Live(object)] = objects else {
        return None;
    };
    if !allowed(*object) {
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
