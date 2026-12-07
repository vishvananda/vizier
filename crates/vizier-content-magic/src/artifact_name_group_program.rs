//! Copy an attached object's copiable values, then test the resolved artifact group.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IterationAuthority, Operation,
    Program, ProgramKind, ProposalKind, Register, ValueType,
};

#[must_use]
pub fn program(minimum: u32) -> Program {
    let attachment = Register::new(0, ValueType::ObjectSet);
    let definition = Register::new(1, ValueType::Definition);
    let player = Register::new(2, ValueType::Player);
    let count = Register::new(3, ValueType::Int);
    let threshold = Register::new(4, ValueType::Int);
    let object = Register::new(5, ValueType::Object);
    let action = ActionKind::WinIfArtifactNameGroupAtLeast;
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![attachment, definition, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CreateTokenProposal,
            Capability::CoreAction(action),
            Capability::StateQuery,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: count,
                value: 1,
            },
            Operation::ForEach {
                collection: attachment,
                item: object,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::CreateTokenCopy,
                    inputs: vec![object, definition, player, count],
                }],
            },
            Operation::ConstInt {
                out: threshold,
                value: i64::from(minimum),
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![player, threshold],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn minimum(value: &Program) -> Option<u32> {
    let Operation::ConstInt { value: minimum, .. } = value.operations.get(2)? else {
        return None;
    };
    let minimum = u32::try_from(*minimum)
        .ok()
        .filter(|minimum| (1..=u32::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(minimum))?;
    (*value == program(minimum)).then_some(minimum)
}
