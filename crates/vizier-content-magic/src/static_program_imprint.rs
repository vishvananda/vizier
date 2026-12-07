//! Decoder for the shared linked-exile ability contribution.
use super::{StaticOperation, StaticProgramError};
use vizier_rules::{ContributionKind, Operation, Program, ProgramKind};

pub(super) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::EmitContribution { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    let operation = match kind {
        ContributionKind::GrantActivatedAbilitiesFromLinkedExile => {
            StaticOperation::GrantActivatedAbilitiesFromLinkedExile
        }
        ContributionKind::GrantActivatedAbilitiesFromCraftedExile => {
            StaticOperation::GrantActivatedAbilitiesFromCraftedExile
        }
        _ => return Ok(None),
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.required_capabilities.is_empty()
        || !program.captures.is_empty()
        || !inputs.is_empty()
    {
        return Err(StaticProgramError);
    }
    Ok(Some(operation))
}
