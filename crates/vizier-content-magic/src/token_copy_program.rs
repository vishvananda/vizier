//! Canonical typed creation with a copiable keyword exception and locked delayed move.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ScheduleBoundaryKind, ValueType,
};
#[must_use]
pub fn program(
    keyword: i64,
    loses_soulbond: bool,
    boundary_value: ScheduleBoundaryKind,
    kind: ProgramKind,
) -> Program {
    let source = Register::new(0, ValueType::Object);
    let definition = Register::new(1, ValueType::Definition);
    let controller = Register::new(2, ValueType::Player);
    let ability = Register::new(3, ValueType::Ability);
    let added = Register::new(4, ValueType::Int);
    let removed = Register::new(5, ValueType::Bool);
    let boundary = Register::new(6, ValueType::ScheduleBoundary);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![source, definition, controller, ability],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::TokenCopyWithKeywordException,
        )]),
        operations: vec![
            Operation::ConstInt {
                out: added,
                value: keyword,
            },
            Operation::ConstBool {
                out: removed,
                value: loses_soulbond,
            },
            Operation::ConstScheduleBoundary {
                out: boundary,
                value: boundary_value,
            },
            Operation::ApplyAction {
                kind: ActionKind::TokenCopyWithKeywordException,
                inputs: vec![
                    source, definition, controller, added, removed, ability, boundary,
                ],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

/// One copy of the activating source, using the existing counted copy proposal.
#[must_use]
pub fn plain_source_copy() -> Program {
    use vizier_rules::ProposalKind;
    let source = Register::new(0, ValueType::Object);
    let definition = Register::new(1, ValueType::Definition);
    let controller = Register::new(2, ValueType::Player);
    let count = Register::new(3, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, definition, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CreateTokenProposal]),
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CreateTokenCopy,
                inputs: vec![source, definition, controller, count],
            },
            Operation::Return,
        ],
    }
}
