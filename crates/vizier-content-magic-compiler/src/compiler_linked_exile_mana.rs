use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

use crate::ability_spec::activated_effects;
use crate::{
    AbilityAst, ActivationSpec, EffectDuration, EffectRecipient, EffectSpec, ResolutionObjectSpec,
};

pub(super) fn remember(mut activation: ActivationSpec) -> (AbilityAst, &'static str, &'static str) {
    activation.resolution_objects = vec![ResolutionObjectSpec::Source];
    let effect = EffectSpec::CreateRuleEffect {
        rule: vizier_rules::CapturedRuleKind::RememberLinkedExilePayment,
        recipient: EffectRecipient::ResolutionObject { index: 1 },
        duration: EffectDuration::Permanent,
    };
    (
        activated_effects(activation, Vec::new(), vec![effect], None),
        "activated.remember_linked_exile_payment",
        "card_flow.remember_linked_exile_payment",
    )
}

pub(super) fn restore(mut activation: ActivationSpec) -> (AbilityAst, &'static str, &'static str) {
    if activation
        .mana_cost
        .as_ref()
        .is_some_and(|cost| cost.symbols.is_empty())
    {
        activation.mana_cost = None;
    }
    activation.mana_ability = true;
    let effect = EffectSpec::CreateRuleEffect {
        rule: vizier_rules::CapturedRuleKind::RestoreLinkedExilePayment,
        recipient: EffectRecipient::Source,
        duration: EffectDuration::Permanent,
    };
    (
        activated_effects(activation, Vec::new(), vec![effect], None),
        "activated.restore_linked_exile_payment",
        "mana.restore_linked_exile_payment",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let (rule, parameters, subject, capabilities) = match effect {
        EffectSpec::CreateRuleEffect {
            rule: vizier_rules::CapturedRuleKind::RememberLinkedExilePayment,
            recipient: EffectRecipient::ResolutionObject { index: 1 },
            duration: EffectDuration::Permanent,
        } => (
            vizier_rules::CapturedRuleKind::RememberLinkedExilePayment,
            vec![
                Register::new(0, ValueType::Object),
                Register::new(1, ValueType::Object),
                Register::new(2, ValueType::Player),
                Register::new(3, ValueType::Int),
            ],
            Register::new(1, ValueType::Object),
            BTreeSet::from([Capability::CoreAction(ActionKind::CreateRuleEffect)]),
        ),
        EffectSpec::CreateRuleEffect {
            rule: vizier_rules::CapturedRuleKind::RestoreLinkedExilePayment,
            recipient: EffectRecipient::Source,
            duration: EffectDuration::Permanent,
        } => (
            vizier_rules::CapturedRuleKind::RestoreLinkedExilePayment,
            vec![
                Register::new(0, ValueType::Player),
                Register::new(1, ValueType::Object),
            ],
            Register::new(1, ValueType::Object),
            BTreeSet::from([Capability::CoreAction(ActionKind::CreateRuleEffect)]),
        ),
        _ => return None,
    };
    let target = Register::new(4, ValueType::Target);
    let duration = Register::new(5, ValueType::Duration);
    let rule_register = Register::new(6, ValueType::CapturedRule);
    let lowered = crate::compiler_rule_effect::lower(
        rule,
        target,
        duration,
        rule_register,
        vizier_rules::DurationKind::Permanent,
    )?;
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations: std::iter::once(Operation::AsTarget {
            out: target,
            input: subject,
        })
        .chain(lowered.operations)
        .chain([Operation::Return])
        .collect(),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn linked_exile_mana_effects_use_shared_rule_action() {
        for effect in [
            (EffectSpec::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::RememberLinkedExilePayment,
                recipient: EffectRecipient::ResolutionObject { index: 1 },
                duration: EffectDuration::Permanent,
            },),
            (EffectSpec::CreateRuleEffect {
                rule: vizier_rules::CapturedRuleKind::RestoreLinkedExilePayment,
                recipient: EffectRecipient::Source,
                duration: EffectDuration::Permanent,
            },),
        ] {
            let program = lower_effect(&effect.0).expect("linked exile-mana effect");
            assert!(
                program
                    .required_capabilities
                    .contains(&Capability::CoreAction(ActionKind::CreateRuleEffect))
            );
            assert!(matches!(
                program
                    .operations
                    .iter()
                    .find(|operation| matches!(operation, Operation::ApplyAction { .. })),
                Some(Operation::ApplyAction {
                    kind: ActionKind::CreateRuleEffect,
                    ..
                })
            ));
        }
    }
}
