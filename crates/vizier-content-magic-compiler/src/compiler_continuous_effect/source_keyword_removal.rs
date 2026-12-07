use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, DurationKind, IR_VERSION, Operation, Program,
    ProgramKind, Register, ValueType,
};

use crate::compiler_continuous_captures::target_value_effect_captures;
use crate::{
    AbilityKind, AbilitySpec, EffectRecipient, EffectSpec, TriggerEventKind, TriggerSubject,
};

pub(crate) fn resolution(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Triggered
        || spec.duration.is_some()
        || spec.trigger.as_ref().is_none_or(|trigger| {
            trigger.event != TriggerEventKind::BecomesBlocking
                || trigger.subject != TriggerSubject::Source
        })
    {
        return None;
    }
    let [
        EffectSpec::RemoveKeyword {
            keyword,
            recipient: EffectRecipient::Source,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    Some(program(*keyword))
}

fn program(keyword: crate::GrantedKeyword) -> Program {
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let target = Register::new(2, ValueType::Target);
    let keyword_value = Register::new(3, ValueType::Int);
    let duration = Register::new(4, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, ability],
        captures: target_value_effect_captures(super::KEYWORD_CAPTURE),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateContinuousEffect,
        )]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: source,
            },
            Operation::Capture {
                capture_tag: super::TARGET_CAPTURE,
                value: target,
            },
            Operation::ConstInt {
                out: keyword_value,
                value: keyword.runtime_tag(),
            },
            Operation::Capture {
                capture_tag: super::KEYWORD_CAPTURE,
                value: keyword_value,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::Permanent,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
