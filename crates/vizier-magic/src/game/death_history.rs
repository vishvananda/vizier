use super::RulesQuery;
use crate::game::EngineFault;

pub(super) fn creatures_died_this_turn(engine: &RulesQuery<'_>) -> Result<i64, EngineFault> {
    i64::try_from(crate::game::turn_history::deaths_this_turn(*engine).count())
        .map_err(|_| EngineFault::ProgramEvaluation)
}
