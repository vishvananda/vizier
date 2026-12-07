use super::{
    ActionKind, EvaluationError, ProgramEffect, Register, RegisterFile, int_value, object_value,
};
pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    let [source, count] = inputs else {
        return Err(EvaluationError::UnsupportedAction(
            ActionKind::CopyStackObject,
        ));
    };
    let count = int_value(registers, count.index)?;
    let count = u16::try_from(count)
        .ok()
        .filter(|n| *n <= item_bound)
        .ok_or(EvaluationError::UnsupportedAction(
            ActionKind::CopyStackObject,
        ))?;
    effects.push(ProgramEffect::CopyStackObject {
        loyalty_x: kind == ActionKind::CasualtyLoyaltyCopy,
        source: object_value(registers, source.index)?.clone(),
        count,
    });
    Ok(())
}
