//! The act of searching a library (rule 701.23).

use vizier_core::PlayerId;

use super::MagicEngine;
use crate::state::{MagicEventKind, PerformedKeywordAction};

/// The event of one search by a player of their own library.
pub(super) fn performed(engine: &MagicEngine, player: PlayerId) -> MagicEventKind {
    event(engine.state.active_game_id(), player)
}

pub(super) const fn event(game: crate::state::GameInstanceId, player: PlayerId) -> MagicEventKind {
    MagicEventKind::KeywordActionPerformed {
        game,
        player,
        action: PerformedKeywordAction::SearchLibrary,
        amount: 0,
        object: None,
        other: None,
    }
}
