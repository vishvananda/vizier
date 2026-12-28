//! The evaluator reads the same controller-history predicate as static layers.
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
    if !matches!(
        kind,
        QueryKind::PlayerCelebration | QueryKind::PlayerHasCitysBlessing
    ) {
        return Ok(false);
    }
    let [player] = inputs else {
        return Ok(false);
    };
    let player = player_value(registers, player.index)?;
    let holds = match kind {
        QueryKind::PlayerCelebration => queries.player_celebration(player),
        QueryKind::PlayerHasCitysBlessing => queries.player_has_citys_blessing(player),
        _ => return Ok(false),
    }
    .ok_or(EvaluationError::MissingStateQuery(kind))?;
    registers.insert(out.index, RuntimeValue::Bool(holds));
    Ok(true)
}
