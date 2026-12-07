//! Give control of the original source to the opponent chosen during resolution.

use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, Operation, Program, ProgramKind, Register, ValueType,
};

#[must_use]
pub fn program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let recipient = Register::new(2, ValueType::Player);
    let recipient_target = Register::new(3, ValueType::Target);
    let duration = Register::new(4, ValueType::Duration);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, ability, recipient],
        captures: vec![
            CaptureSpec {
                tag: 0,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            },
            CaptureSpec {
                tag: 1,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Target,
            },
        ],
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateContinuousEffect,
        )]),
        operations: vec![
            Operation::AsTarget {
                out: recipient_target,
                input: recipient,
            },
            Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            Operation::Capture {
                capture_tag: 1,
                value: recipient_target,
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
