//! Recognize only the typed opponent-damage entry-counter replacement.
use super::{StaticOperation, StaticProgramError};
use vizier_rules::{
    ActionKind, IntegerComparison, Operation, Program, ProgramKind, QueryKind, ValueType,
};

pub(super) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::Query {
            out: controller,
            kind: QueryKind::TargetController,
            inputs: controller_inputs,
        },
        Operation::Query {
            out: damage,
            kind: QueryKind::OpponentsDamageThisTurn,
            inputs: damage_inputs,
        },
        Operation::ConstInt {
            out: counter,
            value: counter_kind,
        },
        rest @ ..,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    let [incoming] = program.parameters.as_slice() else {
        return Err(StaticProgramError);
    };
    if program.kind != ProgramKind::Replacement
        || !program.captures.is_empty()
        || incoming.value_type != ValueType::Target
        || controller.value_type != ValueType::Player
        || damage.value_type != ValueType::Int
        || counter.value_type != ValueType::Int
        || controller_inputs.as_slice() != [*incoming]
        || damage_inputs.as_slice() != [*controller]
        || *counter_kind != crate::CounterKind::PlusOnePlusOne.runtime_tag()
    {
        return Err(StaticProgramError);
    }
    let (amount, quantity, rest) = if let [Operation::ConstInt { out, value }, rest @ ..] = rest
        && rest.len() == 4
    {
        if out.value_type != ValueType::Int {
            return Err(StaticProgramError);
        }
        (
            Some(u32::try_from(*value).map_err(|_| StaticProgramError)?),
            *out,
            rest,
        )
    } else {
        (None, *damage, rest)
    };
    let [
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CompareInt {
            out: applies,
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
    ] = rest
    else {
        return Err(StaticProgramError);
    };
    if zero.value_type != ValueType::Int
        || applies.value_type != ValueType::Bool
        || left != damage
        || right != zero
        || condition != applies
        || !else_operations.is_empty()
    {
        return Err(StaticProgramError);
    }
    let [
        Operation::ApplyAction {
            kind: ActionKind::PutEntryCounters,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = then_operations.as_slice()
    else {
        return Err(StaticProgramError);
    };
    if inputs.as_slice() != [*incoming, *counter, quantity] {
        return Err(StaticProgramError);
    }
    Ok(Some(StaticOperation::Bloodthirst { amount }))
}
