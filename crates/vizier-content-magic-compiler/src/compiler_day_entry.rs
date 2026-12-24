//! Magic's initial day designation and subsequent day/night change subscription.
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(crate) fn program() -> Program {
    let incoming = Register::new(0, ValueType::Target);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Replacement,
        parameters: vec![incoming],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([Capability::CoreAction(
            ActionKind::InitializeDayAsEnters,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::InitializeDayAsEnters,
                inputs: vec![incoming],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
#[path = "compiler_day_entry_tests.rs"]
pub(crate) mod tests;
