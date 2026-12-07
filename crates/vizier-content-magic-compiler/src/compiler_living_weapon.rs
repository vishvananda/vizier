//! CR 702.92: an untargeted entry trigger with a fixed Germ definition.
use crate::{AbilityAst, AbilityKind, AbilitySpec, AbilityZone, EffectPrimitive, EffectSpec};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(super) fn living_weapon() -> (AbilityAst, &'static str, &'static str) {
    let token = crate::compiler_token::creature_token(
        "Phyrexian Germ Token",
        vec![crate::ManaColor::Black],
        &["Phyrexian", "Germ"],
        0,
        0,
    );
    (
        crate::compiler_triggers::source_zone_change_effect_ast(
            None,
            Some(AbilityZone::Battlefield),
            EffectSpec::Primitive(EffectPrimitive::TokenCreationWithSourceAttachment { token }),
        ),
        "keyword.living_weapon",
        "keyword.living_weapon",
    )
}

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
