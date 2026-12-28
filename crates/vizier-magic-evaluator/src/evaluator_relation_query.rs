//! Whether one player attacks, or has attacked, another one, and whether an
//! object's entry choice is one anchor word.
use super::{
    EvaluationError, RegisterFile, RuntimeQueries, RuntimeValue, int_value, object_value,
    player_value,
};
use vizier_rules::{QueryKind, Register};

pub(super) fn evaluate(
    queries: &dyn RuntimeQueries,
    out: Register,
    kind: QueryKind,
    inputs: &[Register],
    registers: &mut RegisterFile,
) -> Result<bool, EvaluationError> {
    if kind == QueryKind::ChosenAnchorWord {
        let [object, word] = inputs else {
            return Err(EvaluationError::UnsupportedOperation("Query"));
        };
        let holds = queries
            .object_chose_anchor_word(
                object_value(registers, object.index)?,
                int_value(registers, word.index)?,
            )
            .ok_or(EvaluationError::MissingStateQuery(kind))?;
        registers.insert(out.index, RuntimeValue::Bool(holds));
        return Ok(true);
    }
    if !matches!(
        kind,
        QueryKind::PlayerAttacksPlayer
            | QueryKind::PlayerAttackedPlayerThisTurn
            | QueryKind::PlayerAttackedPlayerLastTurn
    ) {
        return Ok(false);
    }
    let [attacker, defender] = inputs else {
        return Err(EvaluationError::UnsupportedOperation("Query"));
    };
    let holds = queries
        .players_relation(
            kind,
            player_value(registers, attacker.index)?,
            player_value(registers, defender.index)?,
        )
        .ok_or(EvaluationError::MissingStateQuery(kind))?;
    registers.insert(out.index, RuntimeValue::Bool(holds));
    Ok(true)
}
