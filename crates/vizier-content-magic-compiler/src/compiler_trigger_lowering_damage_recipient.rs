use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(super) fn destroy_event_recipient(regeneration_allowed_value: bool) -> Program {
    let recipient = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Target);
    let regeneration_allowed = Register::new(2, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![recipient],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::DestroyObject)]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: recipient,
            },
            Operation::ConstBool {
                out: regeneration_allowed,
                value: regeneration_allowed_value,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                inputs: vec![target, regeneration_allowed],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
#[path = "compiler_trigger_lowering_damage_recipient_tests.rs"]
pub(crate) mod tests;
