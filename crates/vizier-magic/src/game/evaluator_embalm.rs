//! Embalm copies its source's captured graveyard incarnation, without a target.
use super::{EvaluationError, ProgramEffect, Register, RegisterFile, object_value, player_value};
pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [source, definition, player] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            vizier_rules::ActionKind::Embalm,
        ));
    };
    effects.push(ProgramEffect::Embalm {
        copied: object_value(registers, source.index)?.clone(),
        definition: super::super::token_definition_value(registers, definition.index)?,
        controller: player_value(registers, player.index)?,
    });
    Ok(())
}
