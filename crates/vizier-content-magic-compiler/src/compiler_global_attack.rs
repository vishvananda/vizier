use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CapturedRuleKind, DurationKind, IR_VERSION,
    Operation, Program, ProgramKind, Register, ValueType,
};

use crate::{EffectDuration, EffectRecipient, EffectSpec};

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::CreateRuleEffect {
        rule: CapturedRuleKind::CantAttack,
        recipient: EffectRecipient::AbilityController,
        duration: EffectDuration::UntilEndOfTurn,
    } = effect
    else {
        return None;
    };
    let controller = Register::new(0, ValueType::Player);
    let target = Register::new(1, ValueType::Target);
    let duration = Register::new(2, ValueType::Duration);
    let rule = Register::new(3, ValueType::CapturedRule);
    let rule_effect = crate::compiler_rule_effect::lower(
        CapturedRuleKind::CantAttack,
        target,
        duration,
        rule,
        DurationKind::UntilEndOfTurn,
    )?;
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateRuleEffect,
        )]),
        operations: std::iter::once(Operation::AsTarget {
            out: target,
            input: controller,
        })
        .chain(rule_effect.operations)
        .chain(std::iter::once(Operation::Return))
        .collect(),
    })
}
