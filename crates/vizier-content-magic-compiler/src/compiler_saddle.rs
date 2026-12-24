//! CR 702.171: a sorcery-speed total-power tap cost and a timed designation.
use crate::EffectSpec;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(super) fn lower_effect(effect: &EffectSpec, kind: crate::AbilityKind) -> Option<Program> {
    if !matches!(effect, EffectSpec::BecomeSaddled) {
        return None;
    }
    Some(program(kind))
}

pub(crate) fn program(kind: crate::AbilityKind) -> Program {
    let target = Register::new(0, ValueType::Target);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([Capability::CoreAction(
            ActionKind::BecomeSaddled,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::BecomeSaddled,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
#[path = "compiler_saddle_tests.rs"]
pub(crate) mod tests;
