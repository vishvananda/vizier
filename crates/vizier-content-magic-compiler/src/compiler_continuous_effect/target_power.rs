use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, IR_VERSION, Operation,
    Program, ProgramKind, Register, ValueType,
};

use super::duration_kind;
use crate::EffectDuration;

pub(super) fn resolution(amount: i64, duration: EffectDuration) -> Program {
    let source = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Target);
    let ability = Register::new(2, ValueType::Ability);
    let target_power = Register::new(3, ValueType::Int);
    let amount_register = Register::new(4, ValueType::Int);
    let toughness = Register::new(5, ValueType::Int);
    let duration_register = Register::new(6, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, target, ability],
        captures: vec![
            CaptureSpec {
                tag: super::TARGET_CAPTURE,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            },
            CaptureSpec {
                tag: super::POWER_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ],
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: target_power,
                kind: vizier_rules::QueryKind::TargetPower,
                inputs: vec![target],
            },
            Operation::ConstInt {
                out: amount_register,
                value: amount,
            },
            Operation::CheckedAdd {
                out: toughness,
                left: target_power,
                right: amount_register,
            },
            Operation::Capture {
                capture_tag: super::TARGET_CAPTURE,
                value: source,
            },
            Operation::Capture {
                capture_tag: super::POWER_CAPTURE,
                value: toughness,
            },
            Operation::ConstDuration {
                out: duration_register,
                value: duration_kind(duration),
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
