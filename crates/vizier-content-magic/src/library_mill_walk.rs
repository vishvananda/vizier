//! The terminal mill-until-creature and exact-arrival reanimation program.

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

#[must_use]
pub fn program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let chosen_x = Register::new(1, ValueType::Int);
    let kind = ActionKind::MillUntilAndReanimate;
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, chosen_x],
        captures: Vec::new(),
        required_capabilities: [
            Capability::CoreAction(kind),
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::ZoneMoveProposal,
        ]
        .into(),
        operations: vec![
            Operation::ApplyAction {
                kind,
                inputs: vec![target, chosen_x],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn matches_program(program: &Program) -> bool {
    let [target, chosen_x] = program.parameters.as_slice() else {
        return false;
    };
    program.kind == ProgramKind::Resolution
        && target.value_type == ValueType::Target
        && chosen_x.value_type == ValueType::Int
        && program.captures.is_empty()
        && matches!(
            program.operations.as_slice(),
            [
                Operation::ApplyAction {
                    kind: ActionKind::MillUntilAndReanimate,
                    inputs,
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ] if inputs.as_slice() == [*target, *chosen_x]
        )
}
