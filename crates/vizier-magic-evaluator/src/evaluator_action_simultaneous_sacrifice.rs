//! Decode the mandatory pair and its actor without preparing any moves.
use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, int_value, player_value,
};
use crate::state::SimultaneousSacrificeInstruction;
use vizier_content_magic::simultaneous_sacrifice::SacrificePair;
use vizier_rules::{ActionKind, Register};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    maximum: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let unsupported = EvaluationError::UnsupportedAction(ActionKind::SimultaneousSacrifice);
    let [player, scope, first, second] = inputs else {
        return Err(unsupported);
    };
    let pair = SacrificePair::from_operands(
        int_value(registers, scope.index)?,
        int_value(registers, first.index)?,
        int_value(registers, second.index)?,
    )
    .ok_or(unsupported)?;
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::SimultaneousSacrifice(SimultaneousSacrificeInstruction {
            player: player_value(registers, player.index)?,
            pair,
            maximum,
            preparation: None,
        }),
    ));
    Ok(())
}
