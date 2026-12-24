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
    if let [
        Operation::ConstInt { out, value },
        Operation::EmitContribution {
            kind: ContributionKind::GrantKeywordsFromSet,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    {
        if inputs.as_slice() != [*out] {
            return Err(StaticProgramError);
        }
        return Ok(Some(StaticOperation::GrantKeywordsFromSet {
            families: *value,
        }));
    }
    if let [
        Operation::ConstInt { out, value },
        Operation::EmitContribution {
            kind: ContributionKind::SetCreatureTypesFromSet,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    {
        if inputs.as_slice() != [*out] || !(0..=1).contains(value) {
            return Err(StaticProgramError);
        }
        return Ok(Some(StaticOperation::SetCreatureTypesFromSet {
            add: *value == 1,
        }));
    }
    let [
        Operation::EmitContribution { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    let operation = if *kind == ContributionKind::GrantActivatedAbilitiesFromAllGraveyards {
        StaticOperation::GrantActivatedAbilitiesFromAllGraveyards
    } else if *kind == ContributionKind::GrantActivatedAbilitiesFromSet {
        StaticOperation::GrantActivatedAbilitiesFromSet {
            except_mana: false,
            once_each_turn: false,
        }
    } else if *kind == ContributionKind::GrantNonManaActivatedAbilitiesFromSet {
        StaticOperation::GrantActivatedAbilitiesFromSet {
            except_mana: true,
            once_each_turn: false,
        }
    } else if *kind == ContributionKind::GrantOnceActivatedAbilitiesFromSet {
        StaticOperation::GrantActivatedAbilitiesFromSet {
            except_mana: false,
            once_each_turn: true,
        }
    } else {
        return Ok(None);
    };
    if !inputs.is_empty() {
        return Err(StaticProgramError);
    }
    Ok(Some(operation))
}
