//! Assemble a bounded set of coins and one linked program for its count.

use crate::{
    AbilityKind, AbilitySpec, BinaryBranchKind, EffectRecipient, EffectSpec, GrantedKeyword,
};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, DurationKind, IR_VERSION, IntegerComparison,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, Register, ValueType,
};

use super::RandomLink;

pub(super) fn face_keywords(link: &RandomLink) -> Option<[GrantedKeyword; 2]> {
    if !matches!(link.kind, BinaryBranchKind::FixedCoinBatch { .. }) {
        return None;
    }
    let keyword = |effects: &[EffectSpec]| match effects {
        [
            EffectSpec::GrantKeyword {
                recipient: EffectRecipient::Source,
                keyword,
            },
        ] => Some(*keyword),
        _ => None,
    };
    Some([keyword(&link.success)?, keyword(&link.failure)?])
}

pub(super) fn primary(spec: &AbilitySpec, link: &RandomLink, count: u16) -> Option<Program> {
    if spec.kind != AbilityKind::Triggered
        || !spec.targets.is_empty()
        || spec.mode_choice.is_some()
        || !(1..=MAXIMUM_BOUNDED_ITEMS).contains(&count)
        || face_keywords(link).is_none()
    {
        return None;
    }
    let ability = Register::new(0, ValueType::Ability);
    let amount = Register::new(1, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![ability],
        captures: crate::compiler_continuous_effect::captured_keyword_captures(),
        required_capabilities: [Capability::CoreAction(ActionKind::SampleFixedCoinBatch)].into(),
        operations: vec![
            Operation::ConstInt {
                out: amount,
                value: i64::from(count),
            },
            Operation::ApplyAction {
                kind: ActionKind::SampleFixedCoinBatch,
                inputs: vec![ability, amount],
                continuation_slot: None,
                item_bound: count,
            },
            Operation::Return,
        ],
    })
}

pub(super) fn linked(link: &RandomLink, count: u16) -> Result<Program, String> {
    if let Some(keywords) = face_keywords(link) {
        return Ok(face_program(count, keywords));
    }
    Err("unsupported fixed coin batch outcome".to_owned())
}

fn face_program(count: u16, [heads, tails]: [GrantedKeyword; 2]) -> Program {
    let result = Register::new(0, ValueType::Int);
    let source = Register::new(1, ValueType::Object);
    let ability = Register::new(2, ValueType::Ability);
    let target = Register::new(3, ValueType::Target);
    let mut operations = vec![Operation::AsTarget {
        out: target,
        input: source,
    }];
    for (first_register, required, grant) in [(4, i64::from(count), heads), (8, 0, tails)] {
        let limit = Register::new(first_register, ValueType::Int);
        let matching = Register::new(first_register + 1, ValueType::Bool);
        let keyword = Register::new(first_register + 2, ValueType::Int);
        let duration = Register::new(first_register + 3, ValueType::Duration);
        operations.extend([
            Operation::ConstInt {
                out: limit,
                value: required,
            },
            Operation::CompareInt {
                out: matching,
                left: result,
                right: limit,
                comparison: IntegerComparison::Equal,
            },
            Operation::If {
                condition: matching,
                then_operations: vec![
                    Operation::ConstInt {
                        out: keyword,
                        value: grant.runtime_tag(),
                    },
                    Operation::Capture {
                        capture_tag: 0,
                        value: target,
                    },
                    Operation::Capture {
                        capture_tag: 1,
                        value: keyword,
                    },
                    Operation::ConstDuration {
                        out: duration,
                        value: DurationKind::UntilEndOfTurn,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CreateContinuousEffect,
                        inputs: vec![ability, duration],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
                else_operations: Vec::new(),
            },
        ]);
    }
    operations.push(Operation::Return);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![result, source, ability],
        captures: crate::compiler_continuous_effect::captured_keyword_captures(),
        required_capabilities: [Capability::CoreAction(ActionKind::CreateContinuousEffect)].into(),
        operations,
    }
}
