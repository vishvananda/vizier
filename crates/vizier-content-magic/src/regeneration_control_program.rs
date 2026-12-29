//! A regeneration rider changes control of the exact event object.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, ContributionKind,
    DurationKind, IR_VERSION, Operation, Program, ProgramKind, Register, ValueType,
};

/// The trigger remembers the regenerated occurrence and its controller.
#[must_use]
pub fn resolution() -> Program {
    let object = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let ability = Register::new(2, ValueType::Ability);
    let target = Register::new(3, ValueType::Target);
    let new_controller = Register::new(4, ValueType::Target);
    let duration = Register::new(5, ValueType::Duration);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![object, controller, ability],
        captures: vec![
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
        ],
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateContinuousEffect,
        )]),
        operations: vec![
            Operation::AsTarget {
                out: target,
                input: object,
            },
            Operation::AsTarget {
                out: new_controller,
                input: controller,
            },
            Operation::Capture {
                capture_tag: 0,
                value: target,
            },
            Operation::Capture {
                capture_tag: 1,
                value: new_controller,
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
    };
    crate::tag_event_parameter(&mut program, crate::EventRole::Object, object);
    program
}

/// A contribution uses the recipient locked by the resolution and the
/// controller captured at the same resolution.
#[must_use]
pub fn contribution() -> Program {
    let player = Register::new(0, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![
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
        ],
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::LoadCapture {
                out: player,
                capture_tag: 1,
            },
            Operation::EmitContribution {
                kind: ContributionKind::SetControllerToCapturedPlayer,
                inputs: vec![player],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn regeneration_control_payload_names_event_object_and_controller() {
        let program = resolution();
        assert_eq!(
            crate::event_parameter(&program, crate::EventRole::Object),
            Some(Register::new(0, ValueType::Object))
        );
        assert_eq!(program.kind, ProgramKind::TriggerResolution);
        assert_eq!(contribution().kind, ProgramKind::ContinuousContribution);
        assert!(program.operations.iter().any(|operation| matches!(
            operation,
            Operation::ConstDuration {
                value: DurationKind::Permanent,
                ..
            }
        )));
    }
}
