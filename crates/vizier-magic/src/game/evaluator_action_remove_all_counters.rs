//! Decode the typed all-counter removal action without mutating game state.
use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile, target_value,
};
use vizier_rules::ActionKind;

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [target] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::RemoveAllCountersFromObject,
        ));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::RemoveAllCountersFromObject {
            target: target_value(registers, target.index)?.clone(),
        },
    ));
    Ok(())
}
