use crate::{AbilityKind, AbilitySpec, EffectSpec};
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

pub(crate) fn lower_event_object_keyword(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::GrantKeyword {
            keyword,
            recipient: crate::EffectRecipient::TriggerEventObject,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Triggered
        || !spec.targets.is_empty()
        || spec.trigger.as_ref()?.event != crate::TriggerEventKind::CombatBlock
    {
        return None;
    }
    let mut program = object_subject_target_resolution(spec.duration.clone()?);
    let keyword_register = Register::new(4, ValueType::Int);
    program.captures = crate::compiler_continuous_captures::target_value_effect_captures(1);
    program.operations.splice(
        2..2,
        [
            Operation::ConstInt {
                out: keyword_register,
                value: keyword.runtime_tag(),
            },
            Operation::Capture {
                capture_tag: 1,
                value: keyword_register,
            },
        ],
    );
    Some(program)
}

pub(crate) fn lower_combat_object_regeneration_prohibition(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Triggered
        || !spec.targets.is_empty()
        || !matches!(
            spec.trigger.as_ref().map(|trigger| trigger.event),
            Some(crate::TriggerEventKind::CombatBlock)
        )
        || !matches!(
            spec.duration.as_ref(),
            Some(crate::EffectDuration::UntilEndOfTurn)
        )
        || !matches!(
            spec.effects.as_slice(),
            [EffectSpec::CantBeRegeneratedUntilEndOfTurn]
        )
    {
        return None;
    }
    Some(object_subject_target_resolution(
        crate::EffectDuration::UntilEndOfTurn,
    ))
}

fn object_subject_target_resolution(duration: crate::EffectDuration) -> Program {
    let subject = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let target = Register::new(2, ValueType::Target);
    let duration_register = Register::new(3, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject, ability],
        captures: crate::compiler_continuous_captures::target_effect_captures(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateContinuousEffect,
        )]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: subject,
            },
            Operation::Capture {
                capture_tag: crate::compiler_continuous_effect::TARGET_CAPTURE,
                value: target,
            },
            Operation::ConstDuration {
                out: duration_register,
                value: crate::compiler_continuous_effect::duration_kind(duration),
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration_register],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}
