//! Typed opponent-damage history query for bloodthirst's entry replacement.
use super::{EvaluationError, RegisterFile, RuntimeQueries, RuntimeValue, player_value};
use vizier_rules::{QueryKind, Register};
pub(super) fn evaluate(
    queries: &dyn RuntimeQueries,
    out: Register,
    kind: QueryKind,
    inputs: &[Register],
    registers: &mut RegisterFile,
) -> Result<bool, EvaluationError> {
    if let (QueryKind::OpponentsDamageThisTurn, [player]) = (kind, inputs) {
        let damage = queries
            .opponents_damage_this_turn(player_value(registers, player.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?;
        registers.insert(out.index, RuntimeValue::Int(damage));
        return Ok(true);
    }
    Ok(false)
}
