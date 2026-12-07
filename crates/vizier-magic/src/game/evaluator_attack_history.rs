//! Player and object attack-history queries share the evaluator's typed binding.

use super::{
    EvaluationError, QueryKind, Register, RegisterFile, RuntimeQueries, RuntimeValue, int_value,
    object_value, player_value,
};

pub(super) fn evaluate(
    queries: &dyn RuntimeQueries,
    out: Register,
    kind: QueryKind,
    inputs: &[Register],
    registers: &mut RegisterFile,
) -> Result<bool, EvaluationError> {
    if let (QueryKind::PlayerOpponentsAttackedThisCombat, [player]) = (kind, inputs) {
        let count = queries
            .player_opponents_attacked_this_combat(player_value(registers, player.index)?)
            .ok_or(EvaluationError::MissingStateQuery(kind))?;
        registers.insert(out.index, RuntimeValue::Int(count));
        return Ok(true);
    }
    let result = match (kind, inputs) {
        (QueryKind::ObjectContinuouslyControlledSinceTimestamp, [object, player, timestamp]) => {
            queries.object_continuously_controlled_since_timestamp(
                object_value(registers, object.index)?,
                player_value(registers, player.index)?,
                int_value(registers, timestamp.index)?,
            )
        }
        (QueryKind::PlayerAttackedThisTurn, [player]) => {
            queries.player_attacked_this_turn(player_value(registers, player.index)?)
        }
        (QueryKind::ObjectCouldAttackThisTurn, [object]) => {
            queries.object_could_attack_this_turn(object_value(registers, object.index)?)
        }
        (QueryKind::ObjectAttackedThisTurn, [object]) => {
            queries.object_attacked_this_turn(object_value(registers, object.index)?)
        }
        _ => return Ok(false),
    }
    .ok_or(EvaluationError::MissingStateQuery(kind))?;
    registers.insert(out.index, RuntimeValue::Bool(result));
    Ok(true)
}
