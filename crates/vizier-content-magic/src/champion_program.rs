//! CR 702.72's two trigger programs, shared by lowering and decoding.
use vizier_rules::{
    ActionKind, Capability, LinkedExileProcedureKind, Operation, Program, ProgramKind, Register,
    ValueType,
};

#[must_use]
pub fn entry() -> Program {
    let source = Register::new(0, ValueType::Target);
    let chosen = Register::new(1, ValueType::ObjectSet);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, chosen],
        captures: vec![],
        required_capabilities: [
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::Champion),
        ]
        .into(),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::Champion,
                inputs: vec![source, chosen],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn leave() -> Program {
    let source = Register::new(0, ValueType::Target);
    let mode = Register::new(1, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: vec![],
        required_capabilities: [
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ManageLinkedExile),
        ]
        .into(),
        operations: vec![
            Operation::ConstInt {
                out: mode,
                value: i64::from(LinkedExileProcedureKind::ReturnChampion.tag()),
            },
            Operation::ApplyAction {
                kind: ActionKind::ManageLinkedExile,
                inputs: vec![source, mode],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
