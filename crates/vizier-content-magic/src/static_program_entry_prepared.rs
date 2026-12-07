//! Immediate entry designation decoded from the typed prepare action.
use super::StaticOperation;
use vizier_rules::{ActionKind, Operation, Program, ProgramKind, ValueType};

pub(super) fn decode(program: &Program) -> Option<StaticOperation> {
    let [incoming] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::PrepareObject,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::Replacement
        && program.captures.is_empty()
        && incoming.value_type == ValueType::Target
        && inputs.as_slice() == [*incoming])
    .then_some(StaticOperation::EntersPrepared)
}
