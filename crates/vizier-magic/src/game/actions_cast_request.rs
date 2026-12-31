//! Build the ordinary cast request from its locked spell state and selected face.
use super::{
    MagicEngine,
    in_flight::{InFlightAction, InFlightSubject},
};
use crate::state::{
    ObjectRole, RegionPlacement, SpellState, ZoneChangeRequest, ZoneDestination, ZoneKind,
};

pub(super) fn request(
    engine: &MagicEngine,
    subject: InFlightSubject,
    in_flight: Option<&InFlightAction>,
    spell: SpellState,
) -> Option<ZoneChangeRequest> {
    let method = spell.cast_via;
    let request = ZoneChangeRequest::move_to(
        subject.object(),
        engine.state.active_game_id(),
        engine.location(ZoneKind::Stack, None),
        RegionPlacement::Top,
        ObjectRole::Spell(vizier_core::Shared::new(spell)),
    );
    let mut request = engine
        .cast_request_face(subject, in_flight, request)?
        // A rebuilt root reads a counted flashback cost only when the card
        // says that the cast was a flashback cast.
        .with_cast_method(super::cast_method::face_marker(method).or_else(|| {
            engine
                .flashback_x_parts(subject)
                .map(|_| super::flashback::FLASHBACK_CAST)
        }))
        .with_face_down(None)
        .with_completed_cast();
    let current_face = engine
        .state
        .objects()
        .get(subject.object())?
        .representation
        .card_like()?
        .face
        .face;
    let ZoneDestination::Move { role, face, .. } = &mut request.destination else {
        return None;
    };
    let selected = request
        .chosen_split_face
        .or(request.face)
        .or(*face)
        .unwrap_or(current_face);
    let ObjectRole::Spell(spell) = role.as_mut() else {
        return None;
    };
    spell.choices.cast_outside_sorcery_timing =
        super::flash_cleanup::capture(engine, selected, spell.controller);
    Some(request)
}
