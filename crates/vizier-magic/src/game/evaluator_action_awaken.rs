//! Decode the typed Awaken action; the planner uses the canonical layer owners.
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
        return Err(EvaluationError::UnsupportedAction(ActionKind::Awaken));
    };
    let amount = u16::try_from(int_value(registers, amount.index)?)
        .map_err(|_| EvaluationError::UnsupportedAction(ActionKind::Awaken))?;
    effects.push(ProgramEffect::CoreAction(CoreActionEffect::Awaken {
        target: target_value(registers, target.index)?.clone(),
        amount,
    }));
    Ok(())
}
