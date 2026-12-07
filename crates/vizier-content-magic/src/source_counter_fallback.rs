//! Remove one source counter when available; otherwise sacrifice the source.
//! The branch observes the count before removal, unlike a sacrifice-at-zero rule.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IntegerComparison, Operation,
    Program, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

#[must_use]
pub fn program(counter: crate::CounterKind) -> Program {
    let source = Register::new(0, ValueType::Target);
    let kind = Register::new(1, ValueType::Int);
    let count = Register::new(2, ValueType::Int);
    let one = Register::new(3, ValueType::Int);
    let available = Register::new(4, ValueType::Bool);
    let remove = Register::new(5, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CounterChangeProposal,
            Capability::CoreAction(ActionKind::SacrificeObject),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: kind,
                value: counter.runtime_tag(),
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectCounterCount,
                inputs: vec![source, kind],
            },
            Operation::ConstInt { out: one, value: 1 },
            Operation::CompareInt {
                out: available,
                left: count,
                right: one,
                comparison: IntegerComparison::GreaterThanOrEqual,
            },
            Operation::If {
                condition: available,
                then_operations: vec![
                    Operation::ConstInt {
                        out: remove,
                        value: -1,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::CounterChange,
                        inputs: vec![source, kind, remove],
                    },
                ],
                else_operations: vec![Operation::ApplyAction {
                    kind: ActionKind::SacrificeObject,
                    inputs: vec![source],
                    continuation_slot: None,
                    item_bound: 1,
                }],
            },
            Operation::Return,
        ],
    }
}
