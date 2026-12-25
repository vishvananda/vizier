//! Bind discover's library owner and numeric limit before any zone changes.
use super::super::{EvaluationError, ProgramEffect, RegisterFile, int_value, player_value};
use vizier_rules::{ActionKind, Register};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, limit] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Discover));
    };
    effects.push(ProgramEffect::ResolveDiscover {
        player: player_value(registers, player.index)?,
        // A calculated negative discover limit uses zero (rule 107.1b).
        limit: int_value(registers, limit.index)?.max(0),
    });
    Ok(())
}
