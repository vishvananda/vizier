//! Shared lowering for captured-subject rule effects.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CapturedRuleKind, DurationKind, IR_VERSION,
    Operation, Program, ProgramKind, Register, ValueType,
};

#[path = "compiler_rule_effect_attached.rs"]
mod attached;

pub(super) struct RuleEffectInstructions {
    pub capability: Capability,
    pub operations: [Operation; 3],
}

pub(super) fn lower_effect(
    effect: &crate::EffectSpec,
    kind: crate::AbilityKind,
) -> Option<Program> {
    if let Some(program) = attached::lower_effect(effect, kind) {
        return Some(program);
    }
    let crate::EffectSpec::CreateRuleEffect {
        rule,
        recipient,
        duration,
    } = effect
    else {
        return None;
    };
    if !matches!(
        recipient,
        crate::EffectRecipient::Source | crate::EffectRecipient::Target
    ) {
        return None;
    }
    if matches!(
        rule,
        CapturedRuleKind::RememberLinkedExilePayment | CapturedRuleKind::RestoreLinkedExilePayment
    ) {
        return None;
    }
    let subject = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let duration_register = Register::new(2, ValueType::Duration);
    let rule_register = Register::new(3, ValueType::CapturedRule);
    let lowered = lower(
        *rule,
        subject,
        duration_register,
        rule_register,
        crate::compiler_continuous_effect::duration_kind(duration.clone()),
    )?;
    let mut operations = Vec::new();
    let mut required_capabilities = [lowered.capability].into_iter().collect::<BTreeSet<_>>();
    let triggered = kind == crate::AbilityKind::Triggered;
    if triggered && *recipient == crate::EffectRecipient::Target {
        operations.push(Operation::ValidateTarget {
            target: subject,
            target_spec: 1,
        });
        required_capabilities.insert(Capability::TargetValidation);
    }
    operations.extend(lowered.operations);
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: if triggered {
            ProgramKind::TriggerResolution
        } else {
            ProgramKind::Resolution
        },
        parameters: vec![subject, ability],
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

/// Lower one typed rule and target into a shared query-effect declaration.
pub(super) fn lower(
    rule: CapturedRuleKind,
    subject: Register,
    duration: Register,
    rule_register: Register,
    value: DurationKind,
) -> Option<RuleEffectInstructions> {
    if subject.value_type != ValueType::Target
        || duration.value_type != ValueType::Duration
        || rule_register.value_type != ValueType::CapturedRule
    {
        return None;
    }
    Some(RuleEffectInstructions {
        capability: Capability::CoreAction(ActionKind::CreateRuleEffect),
        operations: [
            Operation::ConstDuration {
                out: duration,
                value,
            },
            Operation::ConstCapturedRule {
                out: rule_register,
                value: rule,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateRuleEffect,
                inputs: vec![rule_register, subject, duration],
                continuation_slot: None,
                item_bound: 1,
            },
        ],
    })
}

#[cfg(test)]
#[path = "compiler_rule_effect_target_tests.rs"]
mod target_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use vizier_rules::{CONTINUATION_VERSION, IR_VERSION, NativeRegistry, Program, ProgramKind};

    #[test]
    fn captured_rules_preserve_subject_duration_and_verified_action_contracts() {
        super::attached::tests::activated_rule_effect_selects_the_object_attached_to_its_source();
        super::target_tests::triggered_rule_effect_validates_its_target_and_declares_the_contract();
        for (rule, subject_type) in [
            (CapturedRuleKind::AttackIfAble, ValueType::Target),
            (CapturedRuleKind::CantBlock, ValueType::Target),
        ] {
            let subject = Register::new(0, subject_type);
            let duration = Register::new(1, ValueType::Duration);
            let rule_register = Register::new(2, ValueType::CapturedRule);
            for value in [
                DurationKind::UntilEndOfTurn,
                DurationKind::UntilEndOfCombat,
                DurationKind::Permanent,
            ] {
                let lowered = lower(rule, subject, duration, rule_register, value.clone()).unwrap();
                assert_eq!(
                    lowered.operations[0],
                    Operation::ConstDuration {
                        out: duration,
                        value
                    }
                );
                let program = Program {
                    version: IR_VERSION,
                    continuation_version: CONTINUATION_VERSION,
                    kind: ProgramKind::TriggerResolution,
                    parameters: vec![subject],
                    captures: vec![],
                    required_capabilities: [lowered.capability].into(),
                    operations: lowered
                        .operations
                        .into_iter()
                        .chain([Operation::Return])
                        .collect(),
                };
                vizier_rules::verify(&program, &NativeRegistry::default()).unwrap();
                let mut invalid = program;
                invalid.required_capabilities.clear();
                assert!(vizier_rules::verify(&invalid, &NativeRegistry::default()).is_err());
            }
            for invalid in [ValueType::Player, ValueType::ObjectSet, ValueType::Int] {
                assert!(
                    lower(
                        rule,
                        Register::new(0, invalid),
                        duration,
                        rule_register,
                        DurationKind::Permanent
                    )
                    .is_none()
                );
                assert!(
                    lower(
                        rule,
                        subject,
                        Register::new(1, invalid),
                        rule_register,
                        DurationKind::Permanent
                    )
                    .is_none()
                );
            }
        }
    }
}
