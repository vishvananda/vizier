//! Provoke's optional untap and captured blocking requirement (CR 702.39).
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, CaptureKind, CaptureSpec, CapturedRuleKind, DecisionKind, DurationKind,
    Operation, Program, ProgramKind, Register, SelectorKind, ValueType,
};

pub const REMINDER: &str = "Whenever this creature attacks, you may have target creature defending player controls untap and block it if able.";

/// One optional instruction: declining neither untaps nor creates a requirement.
#[must_use]
pub fn resolution_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let options = Register::new(2, ValueType::DecisionOptionSet);
    let accepted = Register::new(3, ValueType::Bool);
    let untapped = Register::new(4, ValueType::Bool);
    let rule = Register::new(5, ValueType::CapturedRule);
    let duration = Register::new(6, ValueType::Duration);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target, player],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::ControllerAtCreation,
            value_type: ValueType::Player,
        }],
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::SetObjectTapped),
            Capability::CoreAction(ActionKind::CreateRuleEffect),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Capture {
                capture_tag: 0,
                value: player,
            },
            Operation::Select {
                out: options,
                selector: SelectorKind::BooleanOptions,
                inputs: vec![],
                maximum: 2,
            },
            Operation::Choose {
                out: accepted,
                player,
                options,
                kind: DecisionKind::Boolean,
                continuation_slot: 0,
                maximum: 1,
            },
            Operation::If {
                condition: accepted,
                then_operations: vec![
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
                    Operation::ConstCapturedRule {
                        out: rule,
                        value: CapturedRuleKind::BlockSourceIfAble,
                    },
                    Operation::ConstDuration {
                        out: duration,
                        value: DurationKind::UntilEndOfCombat,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CreateRuleEffect,
                        inputs: vec![rule, target, duration],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
                else_operations: vec![],
            },
            Operation::Return,
        ],
    }
}
