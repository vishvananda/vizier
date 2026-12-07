//! Resolution program for Support 2 followed by temporary creature control.

use std::collections::BTreeSet;
use vizier_rules::{
    Capability, CaptureKind, CaptureSpec, IterationAuthority, Operation, Program, ProgramKind,
    Register, SelectorKind, ValueType,
};

#[must_use]
pub fn program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let ability = Register::new(1, ValueType::Ability);
    let player = Register::new(2, ValueType::Player);
    let controller = Register::new(3, ValueType::Target);
    let duration = Register::new(4, ValueType::Duration);
    let untapped = Register::new(5, ValueType::Bool);
    let support_group = Register::new(6, ValueType::Int);
    let support_targets = Register::new(7, ValueType::TargetSet);
    let support_target = Register::new(8, ValueType::Target);
    let counter_kind = Register::new(9, ValueType::Int);
    let counter_amount = Register::new(10, ValueType::Int);
    let control_group = Register::new(11, ValueType::Int);
    let control_targets = Register::new(12, ValueType::TargetSet);

    let [counter_kind_value, counter_amount_value, support_batch] = crate::target_counter_batch(
        support_targets,
        2,
        [counter_kind, counter_amount, support_target],
        crate::CounterKind::PlusOnePlusOne,
        1,
    );
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![ability, player],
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
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CounterChangeProposal,
            Capability::CoreAction(vizier_rules::ActionKind::CreateContinuousEffect),
            Capability::CoreAction(vizier_rules::ActionKind::SetObjectTapped),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: support_group,
                value: 1,
            },
            Operation::Select {
                out: support_targets,
                selector: SelectorKind::LegalTargetsInGroup,
                inputs: vec![ability, support_group],
                maximum: 2,
            },
            counter_kind_value,
            counter_amount_value,
            support_batch,
            Operation::ConstInt {
                out: control_group,
                value: 2,
            },
            Operation::Select {
                out: control_targets,
                selector: SelectorKind::LegalTargetsInGroup,
                inputs: vec![ability, control_group],
                maximum: 1,
            },
            Operation::ForEach {
                collection: control_targets,
                item: target,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::AsTarget {
                        out: controller,
                        input: player,
                    },
                    Operation::Capture {
                        capture_tag: 0,
                        value: target,
                    },
                    Operation::Capture {
                        capture_tag: 1,
                        value: controller,
                    },
                    Operation::ConstDuration {
                        out: duration,
                        value: vizier_rules::DurationKind::UntilEndOfTurn,
                    },
                    Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::CreateContinuousEffect,
                        inputs: vec![ability, duration],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                    Operation::ConstBool {
                        out: untapped,
                        value: false,
                    },
                    Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::SetObjectTapped,
                        inputs: vec![target, untapped],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
            },
            Operation::Return,
        ],
    }
}
