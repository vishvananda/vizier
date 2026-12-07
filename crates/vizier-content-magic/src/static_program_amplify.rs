//! Strict decoding of the typed amplify entry replacement.
use super::{StaticOperation, StaticProgramError};
use vizier_rules::{ActionKind, Operation, Program, ProgramKind, ValueType};
pub(super) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::ConstInt { out, value },
        Operation::ApplyAction {
            kind: ActionKind::Amplify,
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
    Ok(Some(StaticOperation::Amplify { multiplier }))
}
