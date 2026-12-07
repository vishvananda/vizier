use super::{EvaluationError, ProgramEffect, Register, RegisterFile, int_value, target_value};
pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [target, level] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            vizier_rules::ActionKind::AdvanceClassLevel,
        ));
    };
    let value = int_value(registers, level.index)?;
    let level = u32::try_from(value)
        .ok()
        .filter(|level| *level >= 2)
        .ok_or(EvaluationError::InvalidActionCount(value))?;
    effects.push(ProgramEffect::AdvanceClassLevel {
        target: target_value(registers, target.index)?.clone(),
        level,
    });
    Ok(())
}
