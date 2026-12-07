use vizier_rules::{ActionKind, Register};

use super::{EvaluationError, ProgramEffect, RegisterFile, target_value};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [first, second] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Fight));
    };
    effects.push(ProgramEffect::Fight {
        first: target_value(registers, first.index)?.clone(),
        second: target_value(registers, second.index)?.clone(),
    });
    Ok(())
}
