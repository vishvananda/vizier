//! Validate the power-threshold guard before interpreting its ordinary branch.
use super::{StaticOperation, StaticProgramError};
use vizier_rules::{IntegerComparison, Operation, Program, ProgramKind, QueryKind, ValueType};

pub(crate) fn guard(ops: &[Operation]) -> Option<(i64, &[Operation], &[Operation])> {
    let ops = if let [
        Operation::Query {
            out,
            kind: QueryKind::TargetController,
            inputs,
        },
        rest @ ..,
    ] = ops
    {
        if out.value_type != ValueType::Player || inputs.len() != 1 {
            return None;
        }
        rest
    } else {
        ops
    };
    let [
        Operation::ConstInt {
            out: threshold,
            value,
        },
        Operation::Query {
            out: count,
            kind: QueryKind::ControlledCreaturesPowerAtLeastCount,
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
    ] = ops
    else {
        return None;
    };
    (threshold.value_type == ValueType::Int && count.value_type == ValueType::Int
        && zero.value_type == ValueType::Int && holds.value_type == ValueType::Bool
        && matches!(inputs.as_slice(), [player, bound] if player.value_type == ValueType::Player && bound == threshold)
        && left == count && right == zero && condition == holds)
        .then_some((*value, then_operations, else_operations))
}

pub(super) fn decode_entry(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    if program.kind != ProgramKind::Replacement {
        return Ok(None);
    }
    let Some((threshold, entry, otherwise)) = guard(&program.operations) else {
        return Ok(None);
    };
    let [incoming] = program.parameters.as_slice() else {
        return Err(StaticProgramError);
    };
    let Some(Operation::Query {
        out: controller,
        kind: QueryKind::TargetController,
        inputs,
    }) = program.operations.first()
    else {
        return Err(StaticProgramError);
    };
    let Operation::Query {
        inputs: power_inputs,
        ..
    } = &program.operations[2]
    else {
        return Err(StaticProgramError);
    };
    if inputs != &[*incoming] || power_inputs[0] != *controller || !otherwise.is_empty() {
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
        StaticOperation::EntersWithCountersIfControllerCreaturePowerAtLeast {
            counter,
            count,
            threshold,
        },
    ))
}
