//! Typed operands for creation followed by attachment-counted counters.
use vizier_rules::{
    ActionKind, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, Register, ValueType,
};

/// The creature source and the captured granting incarnation, respectively.
#[must_use]
pub fn parameters(program: &Program) -> Option<(Register, Register)> {
    let [source, definition, controller, excluded] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::CreateTokenWithAttachmentCounters,
            inputs,
            continuation_slot: None,
            item_bound: MAXIMUM_BOUNDED_ITEMS,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && source.value_type == ValueType::Object
        && excluded.value_type == ValueType::Object
        && definition.value_type == ValueType::Definition
        && controller.value_type == ValueType::Player
        && inputs == &program.parameters)
        .then_some((*source, *excluded))
}
