use vizier_rules::{ContributionKind, Operation, Program, ProgramKind};

use super::{StaticOperation, StaticProgramError};

pub(super) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
        || !program.required_capabilities.is_empty()
    {
        return Ok(None);
    }
    let [
        Operation::EmitContribution {
            kind: ContributionKind::GrantActivatedAbilitiesFromAllGraveyards,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if !inputs.is_empty() {
        return Err(StaticProgramError);
    }
    Ok(Some(
        StaticOperation::GrantActivatedAbilitiesFromAllGraveyards,
    ))
}
