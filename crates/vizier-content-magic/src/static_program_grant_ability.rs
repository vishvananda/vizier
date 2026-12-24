use vizier_rules::{ContributionKind, Operation, Program, ProgramKind};

use super::{StaticOperation, StaticProgramError};
use crate::continuous_group::grant_recipient;

pub(super) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    if program.kind != ProgramKind::ContinuousContribution
        || program.operations.len() != 4
        || !matches!(program.operations.last(), Some(Operation::Return))
    {
        return Ok(None);
    }
    let Some(operation) = decode_operations(&program.operations)? else {
        return Ok(None);
    };
    let StaticOperation::GrantAbility {
        only_if_no_rampage,
        independent,
        ..
    } = operation
    else {
        unreachable!()
    };
    if (program.captures.is_empty() && !only_if_no_rampage && !independent)
        || matches!(program.captures.as_slice(), [capture] if grant_recipient(*capture))
    {
        Ok(Some(operation))
    } else {
        Err(StaticProgramError)
    }
}

pub(super) fn decode_operations(
    operations: &[Operation],
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::ConstInt {
            out: ordinal_register,
            value: ordinal,
        },
        Operation::ConstBool {
            out: condition_register,
            value: only_if_no_rampage,
        },
        Operation::EmitContribution { kind, inputs },
        ..,
    ] = operations
    else {
        return Ok(None);
    };
    if !matches!(
        kind,
        ContributionKind::GrantAbility | ContributionKind::GrantAbilityInstance
    ) {
        return Ok(None);
    }
    let independent = *kind == ContributionKind::GrantAbilityInstance;
    if inputs.as_slice() != [*ordinal_register, *condition_register]
        || ordinal_register.value_type != vizier_rules::ValueType::Int
        || condition_register.value_type != vizier_rules::ValueType::Bool
    {
        return Err(StaticProgramError);
    }
    let ordinal = u32::try_from(*ordinal).map_err(|_| StaticProgramError)?;
    Ok(Some(StaticOperation::GrantAbility {
        ordinal,
        only_if_no_rampage: *only_if_no_rampage,
        independent,
    }))
}
