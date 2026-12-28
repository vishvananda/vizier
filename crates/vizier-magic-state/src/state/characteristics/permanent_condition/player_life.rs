//! Life guards follow the current derived controller, independent of ownership.
use super::super::{CharacteristicError, CharacteristicRules};
use crate::state::MagicState;
use vizier_content_magic::DefinitionCatalog;
use vizier_core::ObjectId;

pub fn controller_life_at_most(
    state: &MagicState,
    catalog: &DefinitionCatalog,
    rules: &CharacteristicRules,
    source: ObjectId,
    threshold: i64,
) -> Result<bool, CharacteristicError> {
    crate::state::note_board_read();
    let object = state
        .objects()
        .get(source)
        .ok_or(CharacteristicError::UnknownObject)?;
    let controller = super::source_player(state, catalog, rules, source)?;
    let game = state
        .instances
        .get(object.game)
        .ok_or(CharacteristicError::UnknownObject)?;
    Ok(controller
        .and_then(|player| game.players.get(&player))
        .is_some_and(|player| player.life.get() <= threshold))
}
