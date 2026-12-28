//! The resolving controller must be the retained hand caster, including copies.
use super::super::{EvaluationError, ProgramEffect, RegisterFile, int_value, player_value};
use vizier_rules::{ActionKind, Register};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [player, caster, limit] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::EnergyCast));
    };
    let player = player_value(registers, player.index)?;
    if player == player_value(registers, caster.index)? {
        effects.push(ProgramEffect::ResolveDiscover {
            player,
            limit: int_value(registers, limit.index)?,
        });
    }
    Ok(())
}
