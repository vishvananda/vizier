//! Infusion reads actual gains, not the current life total or net life change.
use super::query::RulesQuery;
use crate::state::HistoryFactKind;
use vizier_core::PlayerId;

pub(super) fn active(query: RulesQuery<'_>, player: PlayerId) -> Option<bool> {
    query.player(player)?;
    Some(super::turn_history::this_turn(query).any(
        |fact| matches!(fact, HistoryFactKind::LifeGained { player: gained } if *gained == player),
    ))
}

pub(crate) fn state_active(
    state: &crate::state::MagicState,
    game: crate::state::GameInstanceId,
    player: PlayerId,
) -> bool {
    let Some(context) = state.active_or_enclosing_flow(game) else {
        return false;
    };
    state.instances.get(game).is_some_and(|instance| instance.rules_history.facts.iter().any(|fact|
        fact.flow == context.address().flow && fact.turn == context.flow().turn.turn && fact.span == crate::state::HistorySpan::Turn
        && matches!(fact.kind, HistoryFactKind::LifeGained { player: gained } if gained == player)))
}

#[cfg(test)]
#[path = "infusion_tests.rs"]
pub(crate) mod tests;
