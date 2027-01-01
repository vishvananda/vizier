use super::EngineFault;
use super::query::{active_game, location, objects_in};
use crate::CardPack;
use crate::state::{
    CharacteristicRules, MagicEventKind, MagicState, ObjectRole, RegionPlacement,
    ZoneChangeContext, ZoneChangeRequest, ZoneKind, propose_zone_changes,
};
use vizier_core::PlayerId;

pub(super) use crate::state::{DrawInstruction, DrawObservation};

pub(super) fn card_types_allowed(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    object: vizier_core::ObjectId,
    allowed_type_mask: u8,
) -> Result<bool, EngineFault> {
    let current = crate::state::derive_characteristics(state, pack.catalog(), rules, object)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(vizier_content_magic::PermanentType::ALL
        .iter()
        .any(|card_type| {
            allowed_type_mask & card_type.runtime_bit() != 0
                && pack
                    .permanent_type_id(*card_type)
                    .is_some_and(|id| current.type_line.card_types.contains(&id))
        }))
}

pub(in crate::game) fn next_card_event(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    player: PlayerId,
) -> Result<Option<MagicEventKind>, EngineFault> {
    next_draw_event(
        state,
        pack,
        rules,
        player,
        crate::state::ZoneMoveReason::Ordinary,
    )
}

pub(in crate::game) fn next_draw_event(
    state: &MagicState,
    pack: &CardPack,
    rules: &CharacteristicRules,
    player: PlayerId,
    reason: crate::state::ZoneMoveReason,
) -> Result<Option<MagicEventKind>, EngineFault> {
    if !active_game(state).players.contains_key(&player) {
        return Err(EngineFault::DrawPlayer);
    }
    let library = location(state, ZoneKind::Library, Some(player));
    let Some(object) = objects_in(state, library).last().copied() else {
        return Ok(None);
    };
    let request = ZoneChangeRequest::move_to(
        object,
        state.active_game_id(),
        location(state, ZoneKind::Hand, Some(player)),
        RegionPlacement::Top,
        ObjectRole::ZoneCard,
    )
    .with_reason(reason);
    let cards = propose_zone_changes(
        state,
        &ZoneChangeContext {
            catalog: pack.catalog(),
            characteristic_rules: rules,
        },
        &[request],
    )
    .map_err(|_| EngineFault::ZoneChange)?;
    Ok(Some(MagicEventKind::CardsDrawn {
        game: state.active_game_id(),
        player,
        cards,
    }))
}

pub(super) fn top_card(
    state: &MagicState,
    player: PlayerId,
) -> Result<Option<vizier_core::ObjectId>, EngineFault> {
    if !active_game(state).players.contains_key(&player) {
        return Err(EngineFault::DrawPlayer);
    }
    Ok(
        objects_in(state, location(state, ZoneKind::Library, Some(player)))
            .last()
            .copied(),
    )
}
