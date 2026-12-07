//! CR 702.102a: both halves are available only while the card is in hand.
use super::MagicEngine;
use crate::state::ZoneKind;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn selected_allowed(engine: &MagicEngine, object: ObjectId, player: PlayerId) -> bool {
    let fused = engine
        .card_definition(object)
        .and_then(|card| engine.pack.fused_face(card));
    fused.is_none()
        || engine.selected_spell_face(object) != fused
        || engine.object_in_player_region(object, ZoneKind::Hand, player)
}

/// Fusion chooses both ordered bodies without a second printed-mode decision.
pub(super) fn lock_bodies(
    engine: &MagicEngine,
    object: ObjectId,
    split_selected: bool,
    choices: &mut crate::state::StackChoices,
) {
    if split_selected
        && engine
            .card_definition(object)
            .and_then(|card| engine.pack.fused_face(card))
            .is_some_and(|face| engine.selected_spell_face(object) == Some(face))
    {
        choices.modes = vec![crate::state::ModeId(1), crate::state::ModeId(2)];
    }
}
