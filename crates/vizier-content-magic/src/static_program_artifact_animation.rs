use vizier_rules::{ContributionKind, Operation, Program, ProgramKind, QueryKind, ValueType};

use super::{StaticOperation, StaticProgramError};

pub(super) fn decode_noncreature_artifact_animation(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [attached] = program.parameters.as_slice() else {
        return Ok(None);
    };
    let [
        Operation::Query {
            out: mana_value,
            kind: QueryKind::ObjectManaValue,
            inputs: query_inputs,
        },
        Operation::ConstBool {
            out: lingers,
            value: continues_until_end_of_turn_after_source_leaves,
        },
        Operation::EmitContribution {
            kind: ContributionKind::AnimateNoncreatureArtifactManaValue,
            inputs: contribution_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || attached.value_type != ValueType::Object
        || mana_value.value_type != ValueType::Int
        || lingers.value_type != ValueType::Bool
        || query_inputs.as_slice() != [*attached]
        || contribution_inputs.as_slice() != [*mana_value, *lingers]
    {
        return Err(StaticProgramError);
    }
    match program.captures.as_slice() {
        [] => Ok(Some(StaticOperation::AnimateNoncreatureArtifactManaValue {
            continues_until_end_of_turn_after_source_leaves:
                *continues_until_end_of_turn_after_source_leaves,
        })),
        _ => Err(StaticProgramError),
    }
}

pub(super) fn decode_remove_all_abilities(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
    {
        return Ok(None);
    }
    if let Some((operation, consumed)) = decode_ability_removal(&program.operations)?
        && program.operations.len() == consumed + 1
        && matches!(program.operations.last(), Some(Operation::Return))
    {
        return Ok(Some(operation));
    }
    Ok(None)
}

pub(super) fn decode_ability_removal(
    operations: &[Operation],
) -> Result<Option<(StaticOperation, usize)>, StaticProgramError> {
    let [
        Operation::ConstBool {
            out: lingering_register,
            value: continues_until_end_of_turn_after_source_leaves,
        },
        Operation::EmitContribution {
            kind: ContributionKind::RemoveAllAbilities,
            inputs,
        },
        ..,
    ] = operations
    else {
        return Ok(None);
    };
    if lingering_register.value_type != ValueType::Bool
        || inputs.as_slice() != [*lingering_register]
    {
        return Err(StaticProgramError);
    }
    Ok(Some((
        StaticOperation::RemoveAllAbilities {
            continues_until_end_of_turn_after_source_leaves:
                *continues_until_end_of_turn_after_source_leaves,
        },
        2,
    )))
}
