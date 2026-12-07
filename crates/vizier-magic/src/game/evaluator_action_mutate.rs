use super::{
    CoreActionEffect, EvaluationError, ProgramEffect, RegisterFile, bool_value, object_value,
    target_value,
};
use vizier_rules::{ActionKind, Register};
pub(super) fn evaluate(
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [source, target, over] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::MergeMutatingSpell,
        ));
    };
    effects.push(ProgramEffect::CoreAction(
        CoreActionEffect::MergeMutatingSpell {
            source: object_value(registers, source.index)?.clone(),
            target: target_value(registers, target.index)?.clone(),
            over: bool_value(registers, over.index)?,
        },
    ));
    Ok(())
}
