//! Strict decoding of the controller's departure guard around entry counters.
use super::{StaticOperation, StaticProgramError};
use vizier_rules::{Operation, Program, ProgramKind, QueryKind, ValueType};

pub(crate) fn guard(
    operations: &[Operation],
    controller: vizier_rules::Register,
) -> Option<(&[Operation], &[Operation])> {
    let [
        Operation::Query {
            out,
            kind: QueryKind::PlayerPermanentLeftBattlefieldThisTurn,
            inputs,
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
    (controller.value_type == ValueType::Player
        && inputs.as_slice() == [controller]
        && out.value_type == ValueType::Bool
        && condition == out)
        .then_some((then_operations, else_operations))
}

pub(super) fn decode_entry(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    if program.kind != ProgramKind::Replacement {
        return Ok(None);
    }
    let [incoming] = program.parameters.as_slice() else {
        return Ok(None);
    };
    let Some((
        Operation::Query {
            out: controller,
            kind: QueryKind::TargetController,
            inputs,
        },
        rest,
    )) = program.operations.split_first()
    else {
        return Ok(None);
    };
    let Some((entry, otherwise)) = guard(rest, *controller) else {
        return Ok(None);
    };
    if incoming.value_type != ValueType::Target
        || inputs.as_slice() != [*incoming]
        || !otherwise.is_empty()
    {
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
        StaticOperation::EntersWithCountersIfControllerPermanentLeftThisTurn { counter, count },
    ))
}
