//! Typed linked-keyword casting actions have no dynamic operands.
use super::{ActionKind, EvaluationError, ProgramEffect, Register};
pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    if !inputs.is_empty() {
        return Err(EvaluationError::UnsupportedAction(kind));
    }
    effects.push(match kind {
        ActionKind::MiracleChoice => ProgramEffect::MiracleCastInstruction,
        ActionKind::MadnessChoice => ProgramEffect::ResolveMadness,
        ActionKind::ReboundChoice => ProgramEffect::ResolveRebound,
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    });
    Ok(())
}
