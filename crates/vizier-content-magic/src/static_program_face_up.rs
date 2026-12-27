//! Strict decoding of what a permanent does as it is turned face up.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{StaticOperation, StaticProgramError};
use crate::CounterKind;
use vizier_rules::{ActionKind, Operation, Program, ProgramKind, ValueType};

pub(super) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    if let [
        Operation::ApplyAction {
            kind: ActionKind::AttachAsTurnedFaceUp,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    {
        return if program.kind == ProgramKind::Replacement
            && program.captures.is_empty()
            && program.parameters.len() == 1
            && program.parameters[0].value_type == ValueType::Target
            && *inputs == program.parameters
        {
            Ok(Some(StaticOperation::TurnedFaceUpAttach))
        } else {
            Err(StaticProgramError)
        };
    }
    let [
        Operation::ConstInt {
            out: kind,
            value: counter,
        },
        Operation::ConstInt {
            out: number,
            value: count,
        },
        Operation::ApplyAction {
            kind: ActionKind::PutTurnedFaceUpCounters,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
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
        || inputs.as_slice() != [*incoming, *kind, *number]
    {
        return Err(StaticProgramError);
    }
    Ok(Some(StaticOperation::TurnedFaceUpCounters {
        counter: CounterKind::from_runtime_tag(*counter).ok_or(StaticProgramError)?,
        count: u32::try_from(*count).map_err(|_| StaticProgramError)?,
    }))
}
