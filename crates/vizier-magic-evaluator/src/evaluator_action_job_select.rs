//! Typed operand evaluation for the Equipment entry keyword.
use super::super::{
    EvaluationError, ProgramEffect, RegisterFile, player_value, token_definition_value,
};
use vizier_rules::{ActionKind, Register};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [definition, controller] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::JobSelect));
    };
    effects.push(ProgramEffect::JobSelect {
        definition: token_definition_value(registers, definition.index)?,
        controller: player_value(registers, controller.index)?,
    });
    Ok(())
}
