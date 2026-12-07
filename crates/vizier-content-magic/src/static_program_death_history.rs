//! Typed decoding for a conditional entry-counter replacement.
use super::{StaticOperation, StaticProgramError};
use vizier_rules::{IntegerComparison, Operation, Program, ProgramKind, QueryKind, ValueType};

pub(crate) fn guard(operations: &[Operation]) -> Option<(&[Operation], &[Operation])> {
    let [
        Operation::Query {
            out: count,
            kind: QueryKind::CreaturesDiedThisTurn,
            inputs,
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CompareInt {
            out: holds,
            left,
            right,
            comparison: IntegerComparison::GreaterThan,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = operations
    else {
        return None;
    };
    (count.value_type == ValueType::Int
        && zero.value_type == ValueType::Int
        && holds.value_type == ValueType::Bool
        && inputs.is_empty()
        && left == count
        && right == zero
        && condition == holds)
        .then_some((then_operations, else_operations))
}

pub(super) fn decode_entry(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    if program.kind != ProgramKind::Replacement {
        return Ok(None);
    }
    let Some((entry, otherwise)) = guard(&program.operations) else {
        return Ok(None);
    };
    if !otherwise.is_empty() {
        return Err(StaticProgramError);
    }
    let mut inner = program.clone();
    inner.operations = entry.to_vec();
    inner.operations.push(Operation::Return);
    let StaticOperation::EntersWithCounters { counter, count } =
        super::decode_static_operation(&inner)?
    else {
        return Err(StaticProgramError);
    };
    Ok(Some(
        StaticOperation::EntersWithCountersIfCreatureDiedThisTurn { counter, count },
    ))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use vizier_rules::{ActionKind, Capability, Register};

    pub(crate) fn conditional_entry_decoder_requires_exact_history_and_counter_operands() {
        let incoming = Register::new(0, ValueType::Target);
        let counter = Register::new(1, ValueType::Int);
        let quantity = Register::new(2, ValueType::Int);
        let deaths = Register::new(3, ValueType::Int);
        let zero = Register::new(4, ValueType::Int);
        let holds = Register::new(5, ValueType::Bool);
        let mut program = Program {
            version: vizier_rules::IR_VERSION,
            continuation_version: vizier_rules::CONTINUATION_VERSION,
            kind: ProgramKind::Replacement,
            parameters: vec![incoming],
            captures: Vec::new(),
            required_capabilities: [
                Capability::StateQuery,
                Capability::CoreAction(ActionKind::PutEntryCounters),
            ]
            .into(),
            operations: vec![
                Operation::Query {
                    out: deaths,
                    kind: QueryKind::CreaturesDiedThisTurn,
                    inputs: Vec::new(),
                },
                Operation::ConstInt {
                    out: zero,
                    value: 0,
                },
                Operation::CompareInt {
                    out: holds,
                    left: deaths,
                    right: zero,
                    comparison: IntegerComparison::GreaterThan,
                },
                Operation::If {
                    condition: holds,
                    then_operations: vec![
                        Operation::ConstInt {
                            out: counter,
                            value: crate::CounterKind::PlusOnePlusOne.runtime_tag(),
                        },
                        Operation::ConstInt {
                            out: quantity,
                            value: 2,
                        },
                        Operation::ApplyAction {
                            kind: ActionKind::PutEntryCounters,
                            inputs: vec![incoming, counter, quantity],
                            continuation_slot: None,
                            item_bound: 1,
                        },
                    ],
                    else_operations: Vec::new(),
                },
                Operation::Return,
            ],
        };
        assert_eq!(
            super::super::decode_static_operation(&program).unwrap(),
            StaticOperation::EntersWithCountersIfCreatureDiedThisTurn {
                counter: crate::CounterKind::PlusOnePlusOne,
                count: 2
            }
        );
        if let Operation::CompareInt { comparison, .. } = &mut program.operations[2] {
            *comparison = IntegerComparison::GreaterThanOrEqual;
        }
        assert!(super::super::decode_static_operation(&program).is_err());
        if let Operation::CompareInt { comparison, .. } = &mut program.operations[2] {
            *comparison = IntegerComparison::GreaterThan;
        }
        if let Operation::If {
            else_operations, ..
        } = &mut program.operations[3]
        {
            else_operations.push(Operation::Return);
        }
        assert!(super::super::decode_static_operation(&program).is_err());
    }
}
