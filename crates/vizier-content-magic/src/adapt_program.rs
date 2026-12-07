//! CR 701.46: check the source's +1/+1 counters when the action resolves.
use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, IntegerComparison, Operation, Program,
    ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

#[must_use]
pub fn program(amount: i64) -> Option<Program> {
    if amount < 0 {
        return None;
    }
    let source = Register::new(0, ValueType::Target);
    let counter = Register::new(1, ValueType::Int);
    let current = Register::new(2, ValueType::Int);
    let zero = Register::new(3, ValueType::Int);
    let eligible = Register::new(4, ValueType::Bool);
    let quantity = Register::new(5, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CounterChangeProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: counter,
                value: crate::CounterKind::PlusOnePlusOne.runtime_tag(),
            },
            Operation::Query {
                out: current,
                kind: QueryKind::ObjectCounterCount,
                inputs: vec![source, counter],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CompareInt {
                out: eligible,
                left: current,
                right: zero,
                comparison: IntegerComparison::Equal,
            },
            Operation::ConstInt {
                out: quantity,
                value: amount,
            },
            Operation::If {
                condition: eligible,
                then_operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::CounterChange,
                    inputs: vec![source, counter, quantity],
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    })
}

/// Refuse changed guards, counters, subjects or branches, not just wrong amounts.
#[must_use]
pub fn decode(candidate: &Program) -> Option<i64> {
    let Operation::ConstInt { value, .. } = candidate.operations.get(4)? else {
        return None;
    };
    (program(*value)?.eq(candidate)).then_some(*value)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn decoder_requires_the_zero_counter_guard_and_exact_proposal() {
        for amount in [0, 1, 2, 4, 12] {
            let original = program(amount).unwrap();
            assert_eq!(decode(&original), Some(amount));
            let mut mutant = original.clone();
            let Operation::CompareInt { comparison, .. } = &mut mutant.operations[3] else {
                unreachable!();
            };
            *comparison = IntegerComparison::GreaterThanOrEqual;
            assert_eq!(decode(&mutant), None);
            let mut mutant = original.clone();
            let Operation::ConstInt { value, .. } = &mut mutant.operations[0] else {
                unreachable!();
            };
            *value = crate::CounterKind::Charge.runtime_tag();
            assert_eq!(decode(&mutant), None);
            let mut mutant = original;
            let Operation::If {
                else_operations,
                then_operations,
                ..
            } = &mut mutant.operations[5]
            else {
                unreachable!();
            };
            *else_operations = then_operations.clone();
            assert_eq!(decode(&mutant), None);
        }
        assert!(program(-1).is_none());
    }
}
