//! Celebration observes entries at their event, not permanents still present.
use super::{GameInstanceId, HistoryFactKind, MagicState};
use vizier_core::PlayerId;

pub(crate) fn active(state: &MagicState, game: GameInstanceId, player: PlayerId) -> bool {
    let Some(context) = state.active_or_enclosing_flow(game) else {
        return false;
    };
    state.instances.get(game).is_some_and(|game| {
        game.rules_history.facts.iter().filter(|fact| {
            fact.flow == context.address().flow
                && fact.turn == context.flow().turn.turn
                && matches!(fact.kind, HistoryFactKind::NonlandPermanentEntered { controller } if controller == player)
        }).take(2).count() == 2
    })
}
