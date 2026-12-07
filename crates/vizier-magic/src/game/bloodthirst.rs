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

#[cfg(test)]
#[path = "bloodthirst_tests.rs"]
pub(crate) mod tests;
