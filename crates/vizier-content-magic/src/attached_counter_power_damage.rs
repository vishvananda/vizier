//! Canonical typed program for an attached creature's counter threshold and power damage.
use crate::CounterKind;
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DAMAGE_SOURCE_CAPTURE,
    IR_VERSION, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

#[must_use]
pub fn attached_counter_power_damage_destroy_program(
    counter: CounterKind,
    amount: i64,
    threshold: u32,
) -> Program {
    let source = Register::new(0, ValueType::Object);
    let attached = Register::new(13, ValueType::Target);
    let counter_kind = Register::new(1, ValueType::Int);
    let current_count = Register::new(2, ValueType::Int);
    let counter_amount = Register::new(3, ValueType::Int);
    let threshold_value = Register::new(5, ValueType::Int);
    let at_threshold = Register::new(6, ValueType::Bool);
    let attached_object = Register::new(7, ValueType::Object);
    let power = Register::new(8, ValueType::Int);
    let controller = Register::new(9, ValueType::Player);
    let zero = Register::new(10, ValueType::Int);
    let nonnegative_power = Register::new(11, ValueType::Int);
    let can_regenerate = Register::new(12, ValueType::Bool);

    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, attached_object],
        captures: vec![
            CaptureSpec {
                tag: 0,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            },
            CaptureSpec {
                tag: DAMAGE_SOURCE_CAPTURE,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            },
        ],
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::ControllerQuery,
            Capability::CounterChangeProposal,
            Capability::DamageProposal,
            Capability::CoreAction(ActionKind::DestroyObject),
        ]),
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            // A departed incarnation remains available for information queries,
            // while AsTarget makes mutations to that incarnation ineffective.
            Operation::AsTarget {
                out: attached,
                input: attached_object,
            },
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: counter_amount,
                value: amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![attached, counter_kind, counter_amount],
            },
            // The instruction cursor stages replacements before this query.
            Operation::Query {
                out: current_count,
                kind: QueryKind::ObjectReferenceCounterCount,
                inputs: vec![attached_object, counter_kind],
            },
            Operation::ConstInt {
                out: threshold_value,
                value: i64::from(threshold),
            },
            Operation::CompareInt {
                out: at_threshold,
                left: current_count,
                right: threshold_value,
                comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
            },
            Operation::If {
                condition: at_threshold,
                then_operations: vec![
                    Operation::Capture {
                        capture_tag: DAMAGE_SOURCE_CAPTURE,
                        value: attached_object,
                    },
                    Operation::Query {
                        out: power,
                        kind: QueryKind::ObjectPower,
                        inputs: vec![attached_object],
                    },
                    Operation::ConstInt {
                        out: zero,
                        value: 0,
                    },
                    Operation::CheckedSubtractFloorZero {
                        out: nonnegative_power,
                        left: power,
                        right: zero,
                    },
                    Operation::Query {
                        out: controller,
                        kind: QueryKind::Controller,
                        inputs: vec![attached_object],
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::Damage,
                        inputs: vec![controller, nonnegative_power],
                    },
                    Operation::ConstBool {
                        out: can_regenerate,
                        value: false,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::DestroyObject,
                        inputs: vec![attached, can_regenerate],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}
