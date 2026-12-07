//! Shared typed programs for player speed (CR 702.179).
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

#[must_use]
pub fn increase() -> Program {
    let player = Register::new(0, ValueType::Player);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::IncreaseSpeed)]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::IncreaseSpeed,
                inputs: vec![player],
                item_bound: 1,
                continuation_slot: None,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn draw_and_lose_life() -> Program {
    crate::draw_life_program::program(
        crate::draw_life_program::Count::ControllerSpeed,
        ProgramKind::TriggerResolution,
    )
}
