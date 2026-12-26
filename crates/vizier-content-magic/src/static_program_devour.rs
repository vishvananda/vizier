//! Strict decoding of the typed devour entry replacement.
use super::{
    DevourQuality, EntryExiledCards, EntryProducer, EntryReader, StaticOperation,
    StaticProgramError,
};
use vizier_rules::{ActionKind, Operation, Program, ProgramKind, ValueType};
pub(super) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    if let [
        Operation::ApplyAction {
            kind: ActionKind::DevourPerDevoured,
            inputs,
            continuation_slot: Some(0),
            item_bound,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    {
        return match program.parameters.as_slice() {
            [incoming]
                if program.kind == ProgramKind::Replacement
                    && program.captures.is_empty()
                    && incoming.value_type == ValueType::Target
                    && inputs.as_slice() == [*incoming]
                    && *item_bound != 0 =>
            {
                Ok(Some(StaticOperation::DevourPerDevoured))
            }
            _ => Err(StaticProgramError),
        };
    }
    if let [
        Operation::ConstInt { out, value },
        Operation::ConstInt {
            out: named,
            value: code,
        },
        Operation::ApplyAction {
            kind: ActionKind::DevourNamed,
            inputs,
            continuation_slot: Some(0),
            item_bound,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    {
        let ([incoming], Some(quality), Ok(multiplier)) = (
            program.parameters.as_slice(),
            DevourQuality::named_by(*code),
            u32::try_from(*value),
        ) else {
            return Err(StaticProgramError);
        };
        if program.kind != ProgramKind::Replacement
            || !program.captures.is_empty()
            || incoming.value_type != ValueType::Target
            || out.value_type != ValueType::Int
            || named.value_type != ValueType::Int
            || inputs.as_slice() != [*incoming, *out, *named]
            || *item_bound == 0
        {
            return Err(StaticProgramError);
        }
        return Ok(Some(StaticOperation::Devour {
            multiplier,
            quality,
        }));
    }
    if let [
        Operation::ConstInt { out, value },
        Operation::ConstInt {
            out: counted,
            value: count,
        },
        Operation::ApplyAction {
            kind: ActionKind::EntryExileCards,
            inputs,
            continuation_slot: Some(0),
            item_bound,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    {
        let ([incoming], Some(cards), 0 | 1) = (
            program.parameters.as_slice(),
            EntryExiledCards::named_by(*value),
            *count,
        ) else {
            return Err(StaticProgramError);
        };
        if program.kind != ProgramKind::Replacement
            || !program.captures.is_empty()
            || incoming.value_type != ValueType::Target
            || out.value_type != ValueType::Int
            || counted.value_type != ValueType::Int
            || inputs.as_slice() != [*incoming, *out, *counted]
            || *item_bound == 0
        {
            return Err(StaticProgramError);
        }
        return Ok(Some(StaticOperation::EntersExilingCards {
            cards,
            one: *count == 1,
        }));
    }
    if let [
        Operation::ConstInt { out, value },
        Operation::ConstInt {
            out: numbered,
            value: number,
        },
        Operation::ConstInt {
            out: read,
            value: read_code,
        },
        Operation::ConstInt {
            out: counted,
            value: each,
        },
        Operation::ApplyAction {
            kind: ActionKind::EntryResult,
            inputs,
            continuation_slot: Some(0),
            item_bound,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    {
        let ([incoming], Some(producer), Some(reader)) = (
            program.parameters.as_slice(),
            EntryProducer::named_by(*value, *number),
            EntryReader::named_by(*read_code, *each),
        ) else {
            return Err(StaticProgramError);
        };
        if program.kind != ProgramKind::Replacement
            || !program.captures.is_empty()
            || incoming.value_type != ValueType::Target
            || [out, numbered, read, counted]
                .iter()
                .any(|register| register.value_type != ValueType::Int)
            || inputs.as_slice() != [*incoming, *out, *numbered, *read, *counted]
            || *item_bound == 0
            || !producer.supplies(reader)
        {
            return Err(StaticProgramError);
        }
        return Ok(Some(StaticOperation::EntersReading { producer, reader }));
    }
    let [
        Operation::ConstInt { out, value },
        Operation::ApplyAction {
            kind: ActionKind::Devour,
            inputs,
            continuation_slot: Some(0),
            item_bound,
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
        || out.value_type != ValueType::Int
        || inputs.as_slice() != [*incoming, *out]
        || *item_bound == 0
    {
        return Err(StaticProgramError);
    }
    let multiplier = u32::try_from(*value).map_err(|_| StaticProgramError)?;
    Ok(Some(StaticOperation::Devour {
        multiplier,
        quality: DevourQuality::Creature,
    }))
}
