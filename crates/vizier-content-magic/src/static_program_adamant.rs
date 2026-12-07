//! Payment predicates decode once for rendering and entry replacement admission.
use super::{StaticOperation, StaticProgramError};
use crate::ManaColor;
use vizier_rules::{IntegerComparison, Operation, Program, ProgramKind, QueryKind, ValueType};

pub(crate) struct Guard<'a> {
    pub color: Option<ManaColor>,
    pub minimum: u32,
    pub effect: &'a [Operation],
}

pub(crate) fn guard(operations: &[Operation]) -> Option<Guard<'_>> {
    let [
        Operation::ConstInt {
            out: color,
            value: color_bit,
        },
        Operation::Query {
            out: count,
            kind: QueryKind::SpellManaSpent,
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
    ] = operations
    else {
        return None;
    };
    if color.value_type != ValueType::Int
        || count.value_type != ValueType::Int
        || threshold.value_type != ValueType::Int
        || holds.value_type != ValueType::Bool
        || inputs.as_slice() != [*color]
        || left != count
        || right != threshold
        || condition != holds
        || !else_operations.is_empty()
    {
        return None;
    }
    let color = if *color_bit == 0 {
        None
    } else {
        Some(ManaColor::from_runtime_bit(u8::try_from(*color_bit).ok()?)?)
    };
    Some(Guard {
        color,
        minimum: u32::try_from(*minimum).ok().filter(|n| *n > 0)?,
        effect: then_operations,
    })
}

pub(super) fn decode_entry(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    if program.kind != ProgramKind::Replacement {
        return Ok(None);
    }
    let Some(guard) = guard(&program.operations) else {
        return Ok(None);
    };
    let mut inner = program.clone();
    inner.operations = guard.effect.to_vec();
    inner.operations.push(Operation::Return);
    let StaticOperation::EntersWithCounters { counter, count } =
        super::decode_static_operation(&inner)?
    else {
        return Err(StaticProgramError);
    };
    Ok(Some(StaticOperation::EntersWithManaSpentCounters {
        counter,
        count,
        color: guard.color,
        minimum: guard.minimum,
    }))
}

#[cfg(test)]
#[path = "static_program_adamant_tests.rs"]
pub(crate) mod tests;
