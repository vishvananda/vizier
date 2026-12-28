//! Bind the controller's turn-departure predicate in the typed evaluator.
use super::{
    EvaluationError, QueryKind, Register, RegisterFile, RuntimeQueries, RuntimeValue, player_value,
};
pub(super) fn evaluate(
    queries: &dyn RuntimeQueries,
    out: Register,
    kind: QueryKind,
    inputs: &[Register],
    registers: &mut RegisterFile,
) -> Result<bool, EvaluationError> {
    let (QueryKind::PlayerPermanentLeftBattlefieldThisTurn, [player]) = (kind, inputs) else {
        return Ok(false);
    };
    let holds = queries
        .player_permanent_left_battlefield_this_turn(player_value(registers, player.index)?)
        .ok_or(EvaluationError::MissingStateQuery(kind))?;
    registers.insert(out.index, RuntimeValue::Bool(holds));
    Ok(true)
}
