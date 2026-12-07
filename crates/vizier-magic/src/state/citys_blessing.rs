//! The city's blessing belongs to the player for the rest of this game.
use super::{CITYS_BLESSING_DESIGNATION, GameInstanceId, MagicState, TypedValue};
use vizier_core::PlayerId;

pub(crate) fn has_blessing(state: &MagicState, game: GameInstanceId, player: PlayerId) -> bool {
    state
        .instances
        .get(game)
        .and_then(|instance| instance.players.get(&player))
        .is_some_and(|player| {
            player.designations.iter().any(|designation| {
                designation.kind == CITYS_BLESSING_DESIGNATION
                    && designation.value == TypedValue::Bool(true)
            })
        })
}
