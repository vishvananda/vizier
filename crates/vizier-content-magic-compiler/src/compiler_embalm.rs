//! CR 702.128: graveyard activation and the copiable exceptions of embalm.
#[cfg(test)]
use crate::{AbilityZone, ActivationSourceDisposition, ActivationTiming};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(super) fn program() -> Program {
    let parameters = vec![
        Register::new(0, ValueType::Object),
        Register::new(1, ValueType::Definition),
        Register::new(2, ValueType::Player),
    ];
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        captures: Vec::new(),
        required_capabilities: [
            Capability::CoreAction(ActionKind::Embalm),
            Capability::CreateTokenProposal,
        ]
        .into(),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::Embalm,
                inputs: parameters.clone(),
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
        parameters,
    }
}

#[cfg(test)]
#[path = "compiler_embalm_tests.rs"]
pub(crate) mod tests;
