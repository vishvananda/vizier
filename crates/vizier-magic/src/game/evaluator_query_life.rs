use vizier_rules::{QueryKind, Register};

use super::{EvaluationError, RegisterFile, RuntimeQueries, RuntimeValue, int_value};

pub(super) fn any_player_at_most(
    queries: &dyn RuntimeQueries,
    out: Register,
    threshold: Register,
    registers: &mut RegisterFile,
) -> Result<(), EvaluationError> {
    let threshold = int_value(registers, threshold.index)?;
    let matched = queries
        .players_in_turn_order()
        .into_iter()
        .map(|player| queries.player_life_total(player))
        .collect::<Option<Vec<_>>>()
        .ok_or(EvaluationError::MissingStateQuery(
            QueryKind::AnyPlayerLifeAtMost,
        ))?
        .into_iter()
        .any(|life| life <= threshold);
    registers.insert(out.index, RuntimeValue::Bool(matched));
    Ok(())
}
