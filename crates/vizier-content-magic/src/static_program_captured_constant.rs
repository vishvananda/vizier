//! Resolution-created constant characteristic contributions reuse static operands.
use super::StaticOperation;
use vizier_rules::{Program, ProgramKind};

pub(super) fn eligible(operation: &StaticOperation) -> bool {
    matches!(
        operation,
        StaticOperation::SetCardName(_)
            | StaticOperation::SetColorSet(_)
            | StaticOperation::AddColorSet(_)
            | StaticOperation::SetConstantBasePowerToughness { .. }
            | StaticOperation::RemoveAllAbilities {
                continues_until_end_of_turn_after_source_leaves: false
            }
    )
}

pub(super) fn decode(program: &Program) -> Option<StaticOperation> {
    let [capture] = program.captures.as_slice() else {
        return None;
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !super::valid_object_capture(*capture)
    {
        return None;
    }
    let mut selected = program.clone();
    selected.captures.clear();
    let Ok(Some(operations)) = super::selected::decode_selected_permanent_effects(&selected) else {
        return None;
    };
    let [operation] = operations.as_slice() else {
        return None;
    };
    eligible(operation).then(|| operation.clone())
}
