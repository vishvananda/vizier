//! Counter placement from the tapped cost object's current power uses ordinary IR.
use std::collections::BTreeSet;
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

pub(super) fn lower(counter: crate::CounterKind) -> Program {
    let source = Register::new(0, ValueType::Target);
    let creature = Register::new(1, ValueType::Object);
    let counter_kind = Register::new(2, ValueType::Int);
    let power = Register::new(3, ValueType::Int);
    let zero = Register::new(4, ValueType::Int);
    let amount = Register::new(5, ValueType::Int);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, creature],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CounterChangeProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::Query {
                out: power,
                kind: QueryKind::ObjectPower,
                inputs: vec![creature],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CheckedSubtractFloorZero {
                out: amount,
                left: power,
                right: zero,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![source, counter_kind, amount],
            },
            Operation::Return,
        ],
    }
}
