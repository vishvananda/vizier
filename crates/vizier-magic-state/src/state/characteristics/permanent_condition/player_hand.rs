//! Hand conditions read "you": the derived controller, or the owner of a card
//! that no player controls.
use super::super::{CharacteristicError, CharacteristicRules};
use crate::state::{MagicState, ObjectRole, RegionScope, ZoneKind};
use vizier_content_magic::DefinitionCatalog;
use vizier_core::ObjectId;

pub fn controller_hand_empty(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
) -> Result<bool, CharacteristicError> {
    Ok(controller_hand_count(state, catalog, rules, source, 1)? == Some(0))
}

pub(super) fn controller_hand_at_least(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    minimum: u32,
) -> Result<bool, CharacteristicError> {
    let minimum = usize::try_from(minimum).unwrap_or(usize::MAX);
    Ok(controller_hand_count(state, catalog, rules, source, minimum)? == Some(minimum))
}

/// Read at most the requested number of cards from the controller's hand.
/// A source without a controller cannot satisfy either hand condition.
fn controller_hand_count(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    limit: usize,
) -> Result<Option<usize>, CharacteristicError> {
    crate::state::note_board_read();
    let object = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?;
    let Some(controller) = super::source_player(state, catalog, rules, source)? else {
        return Ok(None);
    };
    let game = state
        .instances
        .get(object.game)
        .ok_or(CharacteristicError::UnknownObject)?;
    let Some((id, hand)) = game.regions.iter().find(|(_, region)| {
        region.kind == ZoneKind::Hand && region.scope == RegionScope::Player(controller)
    }) else {
        return Ok(None);
    };
    let count = hand
        .loose_objects
        .iter()
        .chain(
            hand.containers
                .iter()
                .flat_map(|(_, container)| container.objects.iter()),
        )
        .filter(|&&candidate| {
            state.objects().get(candidate).is_some_and(|card| {
                card.game == object.game
                    && card.location.region == id
                    && matches!(card.role, ObjectRole::ZoneCard)
            })
        })
        .take(limit)
        .count();
    Ok(Some(count))
}
