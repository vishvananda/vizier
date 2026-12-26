//! Magic's bloodthirst hook reads committed, unprevented damage in this turn.
use super::{EngineFault, query::RulesQuery};
use vizier_core::PlayerId;

pub(super) fn opponents_damage(
    query: RulesQuery<'_>,
    controller: PlayerId,
) -> Result<i64, EngineFault> {
    super::turn_history::player_damage_this_turn(query)
        .filter(|damage| query.players_are_opponents(controller, damage.player))
        .try_fold(0_i64, |total, damage| {
            total
                .checked_add(damage.amount)
                .ok_or(EngineFault::ProgramEvaluation)
        })
}

/// The cards that the opponents of `player` drew this turn (rule 121.2).
pub(super) fn opponents_cards_drawn(query: RulesQuery<'_>, player: PlayerId) -> Option<i64> {
    let turn = query.active_flow().turn.turn;
    query
        .participating_players_iter()
        .filter(|candidate| query.players_are_opponents(player, *candidate))
        .try_fold(0_i64, |total, opponent| {
            let usage = &query.player(opponent)?.turn_usage;
            let drawn = if usage.turn == turn {
                usage.cards_drawn.get()
            } else {
                0
            };
            total.checked_add(drawn)
        })
}

#[cfg(test)]
#[path = "bloodthirst_tests.rs"]
pub(crate) mod tests;
