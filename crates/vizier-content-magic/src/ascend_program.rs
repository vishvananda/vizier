//! Typed spell form of ascend. Permanent ascend is an intrinsic static keyword.
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

#[must_use]
pub fn spell() -> Program {
    let player = Register::new(0, ValueType::Player);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::Ascend)]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::Ascend,
                inputs: vec![player],
                item_bound: 1,
                continuation_slot: None,
            },
            Operation::Return,
        ],
    }
}
