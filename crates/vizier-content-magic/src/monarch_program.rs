//! Card-independent typed programs for the monarch's rule abilities.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, ProposalKind, Register, ValueType,
};

#[must_use]
pub fn acquire(kind: ProgramKind) -> Program {
    let player = Register::new(0, ValueType::Player);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::BecomeMonarch),
            Capability::DrawProposal,
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::BecomeMonarch,
                inputs: vec![player],
                item_bound: 1,
                continuation_slot: None,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn draw() -> Program {
    let player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::DrawProposal]),
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![player, count],
            },
            Operation::Return,
        ],
    }
}
