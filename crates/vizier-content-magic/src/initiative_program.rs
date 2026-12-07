//! Typed Magic rule programs for initiative's source-less inherent abilities.
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

#[must_use]
pub fn take() -> Program {
    let player = Register::new(0, ValueType::Player);
    let designation = Register::new(1, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: [Capability::CoreAction(ActionKind::TakeExclusiveDesignation)]
            .into_iter()
            .collect(),
        operations: vec![
            Operation::ConstInt {
                out: designation,
                value: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::TakeExclusiveDesignation,
                inputs: vec![player, designation],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn venture() -> Program {
    let player = Register::new(0, ValueType::Player);
    let action = ActionKind::VentureIntoUndercity;
    let mut capabilities = action
        .contract()
        .required_capabilities
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    capabilities.insert(Capability::CoreAction(action));
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations: vec![
            Operation::ApplyAction {
                kind: action,
                inputs: vec![player],
                continuation_slot: Some(0),
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}
