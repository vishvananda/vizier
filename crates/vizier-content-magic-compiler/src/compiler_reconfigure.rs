//! CR 702.151 expands one printed keyword to two activated abilities.
#[cfg(test)]
use crate::ActivationTiming;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind};

pub(super) fn lower_detach() -> Program {
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![],
        captures: vec![],
        required_capabilities: [Capability::CoreAction(ActionKind::DetachSource)].into(),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::DetachSource,
                inputs: vec![],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
#[path = "compiler_reconfigure_tests.rs"]
pub(crate) mod tests;
