use crate::CounterKind;
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    ProposalKind, QueryKind, Register, ValueType,
};

#[must_use]
pub fn program(threshold: u32) -> Program {
    let source = Register::new(0, ValueType::Object);
    let attached = Register::new(1, ValueType::Object);
    let attached_target = Register::new(2, ValueType::Target);
    let counter = Register::new(3, ValueType::Int);
    let current = Register::new(4, ValueType::Int);
    let amount = Register::new(5, ValueType::Int);
    let threshold_value = Register::new(7, ValueType::Int);
    let reached = Register::new(8, ValueType::Bool);
    let source_target = Register::new(9, ValueType::Target);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, attached],
        captures: vec![vizier_rules::CaptureSpec {
            tag: 0,
            kind: vizier_rules::CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CounterChangeProposal,
            Capability::CoreAction(ActionKind::SacrificeObject),
        ]),
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: source,
            },
            Operation::AsTarget {
                out: attached_target,
                input: attached,
            },
            Operation::ConstInt {
                out: counter,
                value: CounterKind::PlusOnePlusOne.runtime_tag(),
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![attached_target, counter, amount],
            },
            Operation::Query {
                out: current,
                kind: QueryKind::ObjectReferenceCounterCount,
                inputs: vec![attached, counter],
            },
            Operation::ConstInt {
                out: threshold_value,
                value: i64::from(threshold),
            },
            Operation::CompareInt {
                out: reached,
                left: current,
                right: threshold_value,
                comparison: vizier_rules::IntegerComparison::GreaterThanOrEqual,
            },
            Operation::AsTarget {
                out: source_target,
                input: source,
            },
            Operation::If {
                condition: reached,
                then_operations: vec![Operation::ApplyAction {
                    kind: ActionKind::SacrificeObject,
                    inputs: vec![source_target],
                    continuation_slot: None,
                    item_bound: 1,
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

#[must_use]
pub fn decode(program: &Program) -> Option<u32> {
    let threshold = program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::ConstInt { out, value } if out.index == 7 => u32::try_from(*value).ok(),
            _ => None,
        })?;
    (*program == self::program(threshold)).then_some(threshold)
}
