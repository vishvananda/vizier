//! CR 702.127: face-local graveyard permission, restriction and exile replacement.
use super::{MagicEngine, ObjectId, PlayerId};
use crate::CardPack;
use crate::state::{
    CastMethod, MagicState, ObjectRole, RegionPlacement, ZoneChangeRequest, ZoneDestination,
    ZoneKind,
};
use vizier_content_magic::FaceDefId;

pub(super) fn has(pack: &CardPack, face: FaceDefId) -> bool {
    pack.aftermath_keyword.is_some_and(|keyword| {
        pack.catalog()
            .face(face)
            .is_some_and(|face| face.keywords.contains(&keyword))
    })
}

pub(super) fn can_cast(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    engine.object_in_player_region(object, ZoneKind::Graveyard, player)
        && engine.owner(object) == Some(player)
        && engine
            .card_definition(object)
            .and_then(|card| engine.pack.catalog().card(card))
            .is_some_and(|card| card.faces.iter().any(|face| has(&engine.pack, *face)))
}

pub(super) fn face_allowed(
    engine: &MagicEngine,
    object: ObjectId,
    face: FaceDefId,
    player: PlayerId,
) -> bool {
    if has(&engine.pack, face) {
        engine.state.active_object(object).is_some_and(|object| {
            engine
                .state
                .active_instance()
                .regions
                .get(object.location.region)
                .is_some_and(|region| region.kind == ZoneKind::Graveyard)
        })
    } else {
        // This keyword's permission only applies to the half that prints it.
        !can_cast(engine, object, player)
            || engine.can_play_card_from_hand_or_exile(object, player)
            || super::library_top_permission::can_cast(engine, player, object, false)
            || super::flashback::can_cast(engine, object, player)
            || super::graveyard_power_cast::can_cast(engine, object, player)
            || super::jump_start::can_cast(engine, object, player)
            || super::graveyard_discard::can_cast(engine, object, player)
            || super::retrace::can_cast(engine, object, player)
            || super::escape::can_cast(engine, object, player)
            || super::blitz::graveyard_allowed(engine, object, player)
            || super::warp::graveyard_allowed(engine, object, player)
            || super::graveyard_spell_permission::grants(
                engine,
                player,
                object,
                face,
                &crate::state::StackChoices::default(),
            )
            .allows_cast()
    }
}

pub(super) fn selected_allowed(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    engine
        .selected_spell_face(object)
        .is_none_or(|face| face_allowed(engine, object, face, player))
}

#[cfg(test)]
pub(super) fn replace_stack_departures(
    state: &MagicState,
    pack: &CardPack,
    requests: &[ZoneChangeRequest],
) -> Vec<ZoneChangeRequest> {
    replace_stack_departures_cow(state, pack, std::borrow::Cow::Borrowed(requests)).into_owned()
}

pub(super) fn replace_stack_departures_cow<'a>(
    state: &MagicState,
    pack: &CardPack,
    mut requests: std::borrow::Cow<'a, [ZoneChangeRequest]>,
) -> std::borrow::Cow<'a, [ZoneChangeRequest]> {
    for index in 0..requests.len() {
        let request = &requests[index];
        let Some(object) = state.active_object(request.object) else {
            continue;
        };
        let ObjectRole::Spell(spell) = &object.role else {
            continue;
        };
        if spell.cast_via == CastMethod::Copy
            || state
                .active_instance()
                .regions
                .get(spell.cast_from.region)
                .is_none_or(|region| region.kind != ZoneKind::Graveyard)
            || !(spell.cast_via == CastMethod::Alternative(super::jump_start::JUMP_START_CAST)
                || spell.cast_via == CastMethod::Alternative(super::flashback::FLASHBACK_CAST)
                || spell.cast_via
                    == CastMethod::Alternative(super::graveyard_power_cast::HARMONIZE_CAST)
                || object
                    .representation
                    .card_like()
                    .is_some_and(|card| has(pack, card.face.face)))
        {
            continue;
        }
        let ZoneDestination::Move { game, location, .. } = &request.destination else {
            continue;
        };
        if *game == state.active_game_id() && *location == object.location {
            continue;
        }
        let exile = super::query::location(state, ZoneKind::Exile, None);
        let request = &mut requests.to_mut()[index];
        if let ZoneDestination::Move {
            game,
            location,
            placement,
            role,
            ..
        } = &mut request.destination
        {
            *game = state.active_game_id();
            *location = exile;
            *placement = RegionPlacement::Top;
            **role = ObjectRole::ZoneCard;
        }
        // A place in a library says nothing about the exile.
        request.library_placement = None;
    }
    requests
}

#[cfg(test)]
#[path = "aftermath_tests.rs"]
pub(crate) mod tests;
