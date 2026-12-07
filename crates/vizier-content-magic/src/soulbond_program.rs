//! Canonical executable shape shared by soulbond lowering and decoding.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

#[must_use]
pub fn program() -> Program {
    let source = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let chosen = Register::new(2, ValueType::ObjectSet);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, controller, chosen],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::PairObjects)]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::PairObjects,
                inputs: vec![source, chosen, controller],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
