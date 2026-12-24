//! Exert is a keyword action, not a creature keyword. Its attack permission
//! and reflexive trigger are one typed definition; exert activation costs
//! use the ordinary additional-cost owner.
use crate::EffectSpec;

#[cfg(test)]
#[path = "compiler_exert_tests.rs"]
pub(crate) mod tests;

pub(super) fn lower_effect(
    effect: &EffectSpec,
    kind: crate::AbilityKind,
) -> Option<vizier_rules::Program> {
    use vizier_rules::{
        ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType,
    };
    let EffectSpec::ExertObject = effect else {
        return None;
    };
    let target = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if kind == crate::AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![target, player],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([Capability::CoreAction(
            ActionKind::ExertObject,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::ExertObject,
                inputs: vec![target, player],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}
