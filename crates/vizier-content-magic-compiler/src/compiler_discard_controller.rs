//! Controller-directed discard reuses the canonical chosen-discard action.
use super::{
    AbilityKind, Capability, NumberExpr, Program, lower_chosen_discard,
    lower_counted_chosen_discard, resolution_program_kind,
};
pub(super) fn lower(count: &NumberExpr, kind: AbilityKind) -> Option<Program> {
    let NumberExpr::Constant(count) = count else {
        return None;
    };
    let mut program = if *count == 1 {
        lower_chosen_discard()
    } else {
        lower_counted_chosen_discard(*count)
    };
    program.operations.remove(0);
    program
        .required_capabilities
        .remove(&Capability::TargetValidation);
    program.kind = resolution_program_kind(kind);
    Some(program)
}
