//! Target-bound protection reads its source's recorded choice at resolution.
use crate::ManaColor;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, ContributionKind, DurationKind,
    IntegerComparison, Operation, Program, ProgramKind, QueryKind, Register, ValueType,
};

fn captures() -> Vec<CaptureSpec> {
    vec![
        CaptureSpec {
            tag: 0,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        },
        CaptureSpec {
            tag: 1,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        },
    ]
}

#[must_use]
pub fn resolution() -> Program {
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let target = Register::new(2, ValueType::Target);
    let color = Register::new(3, ValueType::Int);
    let duration = Register::new(4, ValueType::Duration);
    let mut operations = vec![
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::Query {
            out: color,
            kind: QueryKind::ObjectChosenColor,
            inputs: vec![source],
        },
        Operation::Capture {
            capture_tag: 0,
            value: target,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
    ];
    for (index, value) in (0_u16..).zip(ManaColor::ALL) {
        let base = 5 + index * 3;
        let expected = Register::new(base, ValueType::Int);
        let matches = Register::new(base + 1, ValueType::Bool);
        let mask = Register::new(base + 2, ValueType::Int);
        operations.extend([
            Operation::ConstInt {
                out: expected,
                value: value as i64,
            },
            Operation::CompareInt {
                out: matches,
                left: color,
                right: expected,
                comparison: IntegerComparison::Equal,
            },
            Operation::If {
                condition: matches,
                then_operations: vec![
                    Operation::ConstInt {
                        out: mask,
                        value: i64::from(value.runtime_bit()),
                    },
                    Operation::Capture {
                        capture_tag: 1,
                        value: mask,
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
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, ability, target],
        captures: captures(),
        required_capabilities: [
            Capability::StateQuery,
            Capability::TargetValidation,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]
        .into(),
        operations,
    }
}

#[must_use]
pub fn contribution() -> Program {
    let target = Register::new(0, ValueType::Target);
    let object = Register::new(1, ValueType::Object);
    let colors = Register::new(2, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: captures(),
        required_capabilities: [Capability::StateQuery].into(),
        operations: vec![
            Operation::LoadCapture {
                out: target,
                capture_tag: 0,
            },
            Operation::Query {
                out: object,
                kind: QueryKind::TargetObject,
                inputs: vec![target],
            },
            Operation::LoadCapture {
                out: colors,
                capture_tag: 1,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ProtectionFromCapturedColors,
                inputs: vec![object, colors],
            },
            Operation::Return,
        ],
    }
}
