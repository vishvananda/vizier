use super::{StaticOperation, StaticProgramError};
use vizier_rules::{ActionKind, Operation, Program, ProgramKind, ValueType};

pub(super) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::ApplyAction {
            kind: ActionKind::InitializeDayAsEnters,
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
        || incoming.value_type != ValueType::Target
        || !program.captures.is_empty()
        || inputs.as_slice() != [*incoming]
    {
        return Err(StaticProgramError);
    }
    Ok(Some(StaticOperation::InitializeDayAsEnters))
}
