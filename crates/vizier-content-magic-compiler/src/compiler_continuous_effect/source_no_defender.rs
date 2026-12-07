use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, ContributionKind,
    IR_VERSION, Operation, Program, ProgramKind, Register, ValueType,
};

use crate::EffectDuration;
use crate::compiler_continuous_captures::recipient_capture;

pub(super) fn contribution() -> Program {
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![recipient_capture(crate::EffectRecipient::Source).expect("source capture")],
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::EmitContribution {
                kind: ContributionKind::CanAttackAsThoughNoDefender,
                inputs: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn resolution(duration: EffectDuration) -> Program {
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let duration_register = Register::new(2, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, ability],
        captures: vec![CaptureSpec {
            tag: super::TARGET_CAPTURE,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateContinuousEffect,
        )]),
        operations: vec![
            Operation::Capture {
                capture_tag: super::TARGET_CAPTURE,
                value: source,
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
    }
}
