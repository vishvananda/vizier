//! CR 710: flipping changes a permanent's status, never transforms it back.
use crate::EffectSpec;
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(crate) fn lower(kind: ProgramKind) -> Program {
    let source = Register::new(0, ValueType::Target);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: [Capability::CoreAction(ActionKind::FlipObject)].into(),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::FlipObject,
                inputs: vec![source],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn lower_effect(effect: &EffectSpec, kind: crate::AbilityKind) -> Option<Program> {
    if *effect != EffectSpec::FlipSource {
        return None;
    }
    let kind = match kind {
        crate::AbilityKind::Activated | crate::AbilityKind::Spell => ProgramKind::Resolution,
        crate::AbilityKind::Triggered => ProgramKind::TriggerResolution,
        crate::AbilityKind::Static => return None,
    };
    Some(lower(kind))
}
