use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ScheduleBoundaryKind, ValueType,
};

pub(super) fn linked_program(boundary_value: ScheduleBoundaryKind, cost_value: u32) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let player = Register::new(1, ValueType::Player);
    let boundary = Register::new(2, ValueType::ScheduleBoundary);
    let cost = Register::new(3, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![ability, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::ScheduleCancellableProgram,
        )]),
        operations: vec![
            Operation::ConstScheduleBoundary {
                out: boundary,
                value: boundary_value,
            },
            Operation::ConstInt {
                out: cost,
                value: i64::from(cost_value),
            },
            Operation::ApplyAction {
                kind: ActionKind::ScheduleCancellableProgram,
                inputs: vec![ability, boundary, player, cost],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
