//! Decode the canonical source-count branch; no Oracle text survives lowering.
use crate::CharacteristicCount;
use vizier_rules::{IntegerComparison, Operation, Program, QueryKind, Register, ValueType};

pub struct SourceCountBranch<'a> {
    pub source: Register,
    pub count: CharacteristicCount,
    pub minimum: u32,
    pub prefix: &'a [Operation],
    pub then_operations: &'a [Operation],
    pub else_operations: &'a [Operation],
}

/// Decode a terminal count guard, including every operand relationship.
#[must_use]
pub fn decode_source_count_branch(program: &Program) -> Option<SourceCountBranch<'_>> {
    let split = program.operations.len().checked_sub(6)?;
    let (prefix, guard) = program.operations.split_at(split);
    let [
        Operation::ConstInt {
            out: selector,
            value: tag,
        },
        Operation::Query {
            out: amount,
            kind: QueryKind::ObjectCharacteristicCount,
            inputs,
        },
        Operation::ConstInt {
            out: threshold,
            value: minimum,
        },
        Operation::CompareInt {
            out: holds,
            left,
            right,
            comparison: IntegerComparison::GreaterThanOrEqual,
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
        Operation::Return,
    ] = guard
    else {
        return None;
    };
    let [source, count_selector] = inputs.as_slice() else {
        return None;
    };
    if source.value_type != ValueType::Object
        || !program.parameters.contains(source)
        || count_selector != selector
        || left != amount
        || right != threshold
        || condition != holds
        || selector.value_type != ValueType::Int
        || amount.value_type != ValueType::Int
        || threshold.value_type != ValueType::Int
        || holds.value_type != ValueType::Bool
    {
        return None;
    }
    Some(SourceCountBranch {
        source: *source,
        count: CharacteristicCount::from_runtime_tag(*tag)?,
        minimum: u32::try_from(*minimum).ok()?,
        prefix,
        then_operations,
        else_operations,
    })
}

#[cfg(test)]
#[path = "source_count_condition_tests.rs"]
pub(crate) mod tests;
