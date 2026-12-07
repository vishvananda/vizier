//! One mandatory signed adjustment for each kind on an announced permanent.
use vizier_rules::{
    ActionKind, Capability, MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, Register,
    ValueType,
};

pub const RECIPIENT: Register = Register::new(0, ValueType::Target);
pub const CHOOSER: Register = Register::new(1, ValueType::Player);

#[must_use]
pub fn program() -> Program {
    let action = ActionKind::AdjustExistingCounters;
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![RECIPIENT, CHOOSER],
        captures: Vec::new(),
        required_capabilities: action
            .contract()
            .required_capabilities
            .iter()
            .copied()
            .chain([Capability::CoreAction(action)])
            .collect(),
        operations: vec![
            Operation::ValidateTarget {
                target: RECIPIENT,
                target_spec: 1,
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![RECIPIENT, CHOOSER],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn is_program(value: &Program) -> bool {
    *value == program()
}
