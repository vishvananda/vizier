//! CR 702.151 expands one printed keyword to two activated abilities.
use crate::ability_spec::activated_effects;
use crate::{AbilityAst, ActivationTiming, EffectPrimitive, EffectSpec};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind};

pub(super) fn reconfigure(
    mut activation: crate::ActivationSpec,
) -> Vec<(AbilityAst, &'static str, &'static str)> {
    activation.timing = ActivationTiming::Sorcery;
    let attach: AbilityAst = activated_effects(
        activation.clone(),
        vec![crate::compiler_equip::equip_target_spec()],
        vec![EffectSpec::AttachSourceToTarget { optional: false }],
        None,
    );
    let detach = activated_effects(
        activation,
        vec![],
        vec![EffectSpec::Primitive(EffectPrimitive::DetachSource)],
        None,
    );
    vec![
        (
            attach,
            "keyword.reconfigure",
            "attachment.reconfigure_attach",
        ),
        (
            detach,
            "keyword.reconfigure",
            "attachment.reconfigure_detach",
        ),
    ]
}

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
