use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, int_value, target_value,
};
use vizier_rules::{ActionKind, Register};

pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [target, amount] = inputs else {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Monstrosity));
    };
    let amount = int_value(registers, amount.index)?;
    if amount < 0 {
        return Err(EvaluationError::UnsupportedAction(ActionKind::Monstrosity));
    }
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::Monstrosity {
        target: target_value(registers, target.index)?.clone(),
        amount,
    }));
    Ok(())
}
