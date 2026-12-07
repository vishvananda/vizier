//! Typed composition for temporary control, untapping, and independently granted abilities.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, DurationKind, IterationAuthority, Operation,
    Program, ProgramKind, Register, SelectorKind, ValueType,
};

#[must_use]
pub fn program(each_opponent: bool, base: Option<(i64, i64)>) -> Program {
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let controller = Register::new(2, ValueType::Player);
    let controller_target = Register::new(3, ValueType::Target);
    let duration = Register::new(4, ValueType::Duration);
    let untapped = Register::new(5, ValueType::Bool);
    let mut captures = vec![
        CaptureSpec {
            tag: 0,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Target,
        },
        CaptureSpec {
            tag: 1,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Target,
        },
    ];
    let mut operations = Vec::new();
    if !each_opponent {
        operations.push(Operation::ValidateTarget {
            target,
            target_spec: 1,
        });
    }
    operations.extend([
        Operation::AsTarget {
            out: controller_target,
            input: controller,
        },
        Operation::Capture {
            capture_tag: 0,
            value: target,
        },
        Operation::Capture {
            capture_tag: 1,
            value: controller_target,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
    ]);
    if let Some((power, toughness)) = base {
        let power_register = Register::new(6, ValueType::Int);
        let toughness_register = Register::new(7, ValueType::Int);
        captures.extend([
            CaptureSpec {
                tag: 2,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
            CaptureSpec {
                tag: 3,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ]);
        operations.extend([
            Operation::ConstInt {
                out: power_register,
                value: power,
            },
            Operation::ConstInt {
                out: toughness_register,
                value: toughness,
            },
            Operation::Capture {
                capture_tag: 2,
                value: power_register,
            },
            Operation::Capture {
                capture_tag: 3,
                value: toughness_register,
            },
        ]);
    }
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ConstBool {
            out: untapped,
            value: false,
        },
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs: vec![target, untapped],
            continuation_slot: None,
            item_bound: 1,
        },
    ]);
    let parameters = if each_opponent {
        let targets = Register::new(8, ValueType::TargetSet);
        operations = vec![
            Operation::Select {
                out: targets,
                selector: SelectorKind::LegalTargets,
                inputs: vec![ability],
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ForEach {
                collection: targets,
                item: target,
                maximum: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
                authority: IterationAuthority::FiniteCollection,
                operations,
            },
        ];
        vec![ability, controller]
    } else {
        vec![target, ability, controller]
    };
    operations.push(Operation::Return);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters,
        captures,
        required_capabilities: BTreeSet::from([
            if each_opponent {
                Capability::CandidateSelection
            } else {
                Capability::TargetValidation
            },
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
            Capability::CoreAction(ActionKind::SetObjectTapped),
        ]),
        operations,
    }
}
