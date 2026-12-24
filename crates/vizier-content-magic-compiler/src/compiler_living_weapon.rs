//! CR 702.92: an untargeted entry trigger with a fixed Germ definition.
use crate::{AbilityKind, AbilitySpec, EffectPrimitive, EffectSpec};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [EffectSpec::Primitive(EffectPrimitive::TokenCreationWithSourceAttachment { .. })] =
        spec.effects.as_slice()
    else {
        return None;
    };
    let definition = Register::new(0, ValueType::Definition);
    let controller = Register::new(1, ValueType::Player);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: if spec.kind == AbilityKind::Triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![definition, controller],
        captures: Vec::new(),
        required_capabilities: [
            Capability::CreateTokenProposal,
            Capability::CoreAction(ActionKind::TokenCreationWithSourceAttachment),
        ]
        .into_iter()
        .collect(),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::TokenCreationWithSourceAttachment,
                inputs: vec![definition, controller],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
#[path = "compiler_living_weapon_tests.rs"]
pub(crate) mod tests;
