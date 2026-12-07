use std::collections::BTreeSet;

use vizier_rules::{
    Capability, CaptureSpec, IterationAuthority, Operation, Program, ProgramKind, Register,
    SelectorKind, ValueType,
};

pub(super) fn lower_effect(
    effect: &crate::EffectSpec,
    kind: crate::AbilityKind,
) -> Option<Program> {
    let crate::EffectSpec::CreateRuleEffect {
        rule,
        recipient: crate::EffectRecipient::AttachedObject,
        duration,
    } = effect
    else {
        return None;
    };
    if kind != crate::AbilityKind::Activated
        || matches!(
            rule,
            vizier_rules::CapturedRuleKind::RememberLinkedExilePayment
                | vizier_rules::CapturedRuleKind::RestoreLinkedExilePayment
        )
    {
        return None;
    }

    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let relation = Register::new(2, ValueType::Int);
    let objects = Register::new(3, ValueType::ObjectSet);
    let object = Register::new(4, ValueType::Object);
    let target = Register::new(5, ValueType::Target);
    let duration_register = Register::new(6, ValueType::Duration);
    let rule_register = Register::new(7, ValueType::CapturedRule);
    let lowered = super::lower(
        *rule,
        target,
        duration_register,
        rule_register,
        crate::compiler_continuous_effect::duration_kind(duration.clone()),
    )?;
    let [duration_setup, rule_setup, apply] = lowered.operations;

    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, ability],
        captures: Vec::<CaptureSpec>::new(),
        required_capabilities: BTreeSet::from([Capability::CandidateSelection, lowered.capability]),
        operations: vec![
            Operation::ConstInt {
                out: relation,
                value: vizier_rules::ObjectRelationKind::Attachment.runtime_tag(),
            },
            Operation::Select {
                out: objects,
                selector: SelectorKind::RelatedObjectsOfObject,
                inputs: vec![source, relation],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            duration_setup,
            rule_setup,
            Operation::ForEach {
                collection: objects,
                item: object,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::AsTarget {
                        out: target,
                        input: object,
                    },
                    apply,
                ],
            },
            Operation::Return,
        ],
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::lower_effect;
    use crate::{AbilityKind, EffectDuration, EffectRecipient, EffectSpec};
    use vizier_rules::{Operation, SelectorKind};

    pub(crate) fn activated_rule_effect_selects_the_object_attached_to_its_source() {
        let effect = EffectSpec::CreateRuleEffect {
            rule: vizier_rules::CapturedRuleKind::AttackIfAble,
            recipient: EffectRecipient::AttachedObject,
            duration: EffectDuration::UntilEndOfTurn,
        };
        let program = lower_effect(&effect, AbilityKind::Activated).expect("lowering");

        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::Select {
                selector: SelectorKind::RelatedObjectsOfObject,
                ..
            }
        )));
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ForEach {
                operations,
                ..
            } if operations.iter().any(|operation| matches!(operation,
                Operation::ApplyAction { kind: vizier_rules::ActionKind::CreateRuleEffect, .. }))
        )));
        assert!(lower_effect(&effect, AbilityKind::Triggered).is_none());
    }
}
