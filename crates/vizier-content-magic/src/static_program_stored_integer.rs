use vizier_rules::{ActionKind, Operation, Program, ProgramKind};

use super::{StaticProgramError, StoredIntegerChoice};
use crate::CharacteristicCount;

/// Decodes the canonical dynamic maximum for an entry-time life payment.
///
/// # Errors
///
/// Returns an error when the typed action is present with a noncanonical shape.
pub fn decode_entry_life_payment(
    program: &Program,
) -> Result<Option<(u16, Option<CharacteristicCount>)>, StaticProgramError> {
    let uses_action = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ChooseEntryObjectInteger,
                ..
            }
        )
    });
    let uses_count_query = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::Query {
                kind: vizier_rules::QueryKind::ObjectCharacteristicCount,
                ..
            }
        )
    });
    if let Some(slot) = decode_life_total_payment(program)? {
        return Ok(Some((slot, None)));
    }
    if !uses_action || !uses_count_query {
        return Ok(None);
    }
    let [
        Operation::ConstInt {
            out: slot_register,
            value: slot,
        },
        Operation::ConstInt {
            out: minimum_register,
            value: minimum,
        },
        Operation::ConstInt {
            out: selector_register,
            value: selector,
        },
        Operation::Query {
            out: maximum_register,
            kind: vizier_rules::QueryKind::ObjectCharacteristicCount,
            inputs,
        },
        Operation::ApplyAction {
            kind: ActionKind::ChooseEntryObjectInteger,
            inputs: action_inputs,
            continuation_slot: Some(0),
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticProgramError);
    };
    let maximum = CharacteristicCount::from_runtime_tag(*selector).ok_or(StaticProgramError)?;
    let [source] = program.parameters.as_slice() else {
        return Err(StaticProgramError);
    };
    if program.kind != ProgramKind::Replacement
        || source.value_type != vizier_rules::ValueType::Object
        || program.parameters.as_slice() != [*source]
        || !program.captures.is_empty()
        || *minimum != 0
        || inputs.as_slice() != [*source, *selector_register]
        || action_inputs.as_slice() != [*slot_register, *minimum_register, *maximum_register]
    {
        return Err(StaticProgramError);
    }
    Ok(Some((
        u16::try_from(*slot).map_err(|_| StaticProgramError)?,
        Some(maximum),
    )))
}

/// A payment bounded by the controller's life total alone (CR 119.4).
fn decode_life_total_payment(program: &Program) -> Result<Option<u16>, StaticProgramError> {
    let [
        Operation::ConstInt {
            out: slot_register,
            value: slot,
        },
        Operation::ConstInt {
            out: minimum_register,
            value: 0,
        },
        Operation::Query {
            out: controller,
            kind: vizier_rules::QueryKind::Controller,
            inputs: controller_inputs,
        },
        Operation::Query {
            out: maximum_register,
            kind: vizier_rules::QueryKind::PlayerLifeTotal,
            inputs: life_inputs,
        },
        Operation::ApplyAction {
            kind: ActionKind::ChooseEntryObjectInteger,
            inputs: action_inputs,
            continuation_slot: Some(0),
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    let [source] = program.parameters.as_slice() else {
        return Err(StaticProgramError);
    };
    if program.kind != ProgramKind::Replacement
        || source.value_type != vizier_rules::ValueType::Object
        || !program.captures.is_empty()
        || controller_inputs.as_slice() != [*source]
        || life_inputs.as_slice() != [*controller]
        || action_inputs.as_slice() != [*slot_register, *minimum_register, *maximum_register]
    {
        return Err(StaticProgramError);
    }
    Ok(Some(u16::try_from(*slot).map_err(|_| StaticProgramError)?))
}

pub(super) fn decode_entry_life_payment_operation(
    program: &Program,
) -> Result<Option<super::StaticOperation>, StaticProgramError> {
    Ok(decode_entry_life_payment(program)?
        .map(|(slot, maximum)| super::StaticOperation::EntersPayLifeAndStore { slot, maximum }))
}

/// Decodes a bounded integer stored on the entering permanent.
///
/// # Errors
///
/// Returns an error when the typed action is present with a noncanonical shape.
pub fn decode_entry_stored_integer(
    program: &Program,
) -> Result<Option<StoredIntegerChoice>, StaticProgramError> {
    if let Some(choice) = crate::entry_counter_choice::decode(program)? {
        return Ok(Some(choice.declaration(0)));
    }
    let uses_action = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ChooseEntryObjectInteger,
                ..
            }
        )
    });
    if !uses_action {
        return Ok(None);
    }
    let [
        Operation::ConstInt {
            out: slot_register,
            value: slot,
        },
        Operation::ConstInt {
            out: minimum_register,
            value: minimum,
        },
        Operation::ConstInt {
            out: maximum_register,
            value: maximum,
        },
        Operation::ApplyAction {
            kind: ActionKind::ChooseEntryObjectInteger,
            inputs,
            continuation_slot: Some(0),
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticProgramError);
    };
    if program.kind != ProgramKind::Replacement
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
        || inputs.as_slice() != [*slot_register, *minimum_register, *maximum_register]
        || minimum > maximum
    {
        return Err(StaticProgramError);
    }
    Ok(Some(StoredIntegerChoice {
        slot: u16::try_from(*slot).map_err(|_| StaticProgramError)?,
        minimum: *minimum,
        maximum: *maximum,
        optional: false,
    }))
}

/// Decodes a bounded integer choice made while an object ability resolves.
///
/// # Errors
///
/// Returns an error when the typed action is present with a noncanonical shape.
pub fn decode_object_stored_integer(
    program: &Program,
) -> Result<Option<StoredIntegerChoice>, StaticProgramError> {
    let uses_action = program.operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::ChooseObjectInteger,
                ..
            }
        )
    });
    if !uses_action {
        return Ok(None);
    }
    let [source, chosen] = program.parameters.as_slice() else {
        return Err(StaticProgramError);
    };
    let [
        Operation::ConstInt {
            out: slot_register,
            value: slot,
        },
        Operation::ConstInt {
            out: minimum_register,
            value: minimum,
        },
        Operation::ConstInt {
            out: maximum_register,
            value: maximum,
        },
        Operation::ConstBool {
            out: optional_register,
            value: optional,
        },
        Operation::ApplyAction {
            kind: ActionKind::ChooseObjectInteger,
            inputs,
            continuation_slot: Some(0),
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticProgramError);
    };
    if !matches!(
        program.kind,
        ProgramKind::Resolution | ProgramKind::TriggerResolution
    ) || !program.captures.is_empty()
        || source.value_type != vizier_rules::ValueType::Target
        || chosen.value_type != vizier_rules::ValueType::Int
        || inputs.as_slice()
            != [
                *source,
                *chosen,
                *slot_register,
                *minimum_register,
                *maximum_register,
                *optional_register,
            ]
        || minimum > maximum
    {
        return Err(StaticProgramError);
    }
    Ok(Some(StoredIntegerChoice {
        slot: u16::try_from(*slot).map_err(|_| StaticProgramError)?,
        minimum: *minimum,
        maximum: *maximum,
        optional: *optional,
    }))
}
