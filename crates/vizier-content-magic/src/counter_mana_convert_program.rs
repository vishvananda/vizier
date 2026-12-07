//! Targeted resource production followed by conversion of the captured source.
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, Operation, Program, ProgramKind, Register,
    ValueType,
};

#[must_use]
pub fn program(color: crate::ManaColor) -> Program {
    let player = Register::new(0, ValueType::Player);
    let amount = Register::new(1, ValueType::Int);
    let source = Register::new(2, ValueType::Object);
    let kind = Register::new(3, ValueType::Int);
    let target = Register::new(4, ValueType::Target);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, amount, source],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: [
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::AddResource),
            Capability::CoreAction(ActionKind::TransformObject),
        ]
        .into(),
        operations: vec![
            Operation::ValidateTarget {
                target: player,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: kind,
                value: color as i64,
            },
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: vec![player, kind, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            Operation::AsTarget {
                out: target,
                input: source,
            },
            Operation::ApplyAction {
                kind: ActionKind::TransformObject,
                inputs: vec![target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn decode(candidate: &Program) -> Option<crate::ManaColor> {
    [
        crate::ManaColor::White,
        crate::ManaColor::Blue,
        crate::ManaColor::Black,
        crate::ManaColor::Red,
        crate::ManaColor::Green,
        crate::ManaColor::Colorless,
    ]
    .into_iter()
    .find(|color| program(*color) == *candidate)
}
