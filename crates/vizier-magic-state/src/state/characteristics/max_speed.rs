//! Player speed is persistent player state; source control determines the player.
use vizier_content_magic::DefinitionCatalog;
use vizier_core::ObjectId;

use super::{CharacteristicError, CharacteristicRules, derive_controller};
use crate::state::MagicState;

pub(super) fn controller_has_max_speed(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
) -> Result<bool, CharacteristicError> {
    crate::state::note_read(crate::state::MemoReads::PLAYER_STATE);
    let object = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?;
    // A card without a controller uses its owner for "you".
    let controller = derive_controller(state, catalog, rules, source)?
        .or_else(|| super::card_owner(state, source));
    let game = state
        .instances
        .get(object.game)
        .ok_or(CharacteristicError::UnknownObject)?;
    Ok(controller
        .and_then(|player| game.players.get(&player))
        .is_some_and(|player| player.speed.value == 4))
}
