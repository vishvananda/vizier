//! Lower composed temporary keyword and ability grants.

use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, IR_VERSION, Operation,
    Program, ProgramKind, Register, ValueType,
};

use crate::{AbilitySpec, EffectRecipient, EffectSpec};

pub(super) fn combined_keyword_ability_resolution(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::GrantKeyword {
            keyword,
            recipient: EffectRecipient::Target,
        },
        EffectSpec::GiveAbility {
            granted_ability_ordinal: ordinal,
            recipient: EffectRecipient::Target,
            ..
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let duration = spec.duration.clone()?;
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let keyword_register = Register::new(2, ValueType::Int);
    let ordinal_register = Register::new(3, ValueType::Int);
    let duration_register = Register::new(4, ValueType::Duration);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, ability],
        captures: vec![
            CaptureSpec {
                tag: super::TARGET_CAPTURE,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            },
            CaptureSpec {
                tag: super::KEYWORD_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ],
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: keyword_register,
                value: keyword.runtime_tag(),
            },
            Operation::ConstInt {
                out: ordinal_register,
                value: i64::from(*ordinal),
            },
            Operation::Capture {
                capture_tag: super::TARGET_CAPTURE,
                value: target,
            },
            Operation::Capture {
                capture_tag: super::KEYWORD_CAPTURE,
                value: keyword_register,
            },
            Operation::ConstDuration {
                out: duration_register,
                value: super::duration_kind(duration),
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability, duration_register],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    })
}
