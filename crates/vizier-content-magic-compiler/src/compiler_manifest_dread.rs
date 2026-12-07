//! Manifest dread uses the manifest owner for the resulting face-down card and
//! the existing library inspection continuation for its private choice.
use crate::AbilitySpec;
use std::collections::BTreeSet;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(super) fn lower(spec: &AbilitySpec) -> Program {
    let player = Register::new(0, ValueType::Player);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if spec.kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::ManifestFromInspectedLibraryTop),
            Capability::ZoneMoveProposal,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CandidateSelection,
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::ManifestFromInspectedLibraryTop,
                inputs: vec![player],
                continuation_slot: Some(0),
                item_bound: 2,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
#[path = "compiler_manifest_dread_tests.rs"]
pub(crate) mod tests;
