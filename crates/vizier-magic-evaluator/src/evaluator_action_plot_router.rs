//! Route independent card and inspection actions without growing the core dispatcher.
use super::{ActionKind, EvaluationError, ProgramEffect, Register, RegisterFile};
#[path = "evaluator_action_plot.rs"]
mod plot;
pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Option<Result<(), EvaluationError>> {
    if kind == ActionKind::Hideaway {
        return Some(super::hideaway::evaluate(inputs, registers, bound, effects));
    }
    if matches!(
        kind,
        ActionKind::Cloak
            | ActionKind::ManifestCards
            | ActionKind::ManifestFromInspectedLibraryTop
            | ActionKind::CompleteManifestDread
    ) {
        return Some(super::manifest::evaluate(
            kind, inputs, registers, bound, effects,
        ));
    }
    plot::evaluate(kind, inputs, registers, bound, effects)
        .or_else(|| super::inspection::evaluate(kind, inputs, registers, bound, effects))
}
