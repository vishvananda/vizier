use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, Register, RegisterFile, int_value,
    player_value,
};
use vizier_rules::ActionKind;

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [controller, times] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Populate));
    };
    let times = int_value(registers, times.index)?;
    if times < 0 {
        return Err(EvaluationError::InvalidActionCount(times));
    }
    if times > 0 {
        effects.push(ProgramEffect::CoreAction(CoreActionEffect::Populate {
            controller: player_value(registers, controller.index)?,
            times,
        }));
    }
    Ok(())
}

#[cfg(test)]
#[path = "evaluator_action_populate_tests.rs"]
pub(crate) mod tests;
