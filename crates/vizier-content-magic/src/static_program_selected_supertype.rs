use super::{StaticOperation, StaticProgramError};
use vizier_rules::{ContributionKind, Operation, ValueType};

pub(super) fn decode(
    operations: &[Operation],
) -> Result<Option<StaticOperation>, StaticProgramError> {
    match operations {
        [
            Operation::ConstInt {
                out: register,
                value,
            },
            Operation::EmitContribution {
                kind: ContributionKind::GrantSupertype,
                inputs,
            },
            ..,
        ] if register.value_type == ValueType::Int && inputs.as_slice() == [*register] => {
            Ok(Some(StaticOperation::GrantSelectedSupertype(
                crate::Supertype::from_runtime_tag(*value).ok_or(StaticProgramError)?,
            )))
        }
        [
            Operation::ConstInt {
                out: register,
                value,
            },
            Operation::EmitContribution {
                kind: ContributionKind::RemoveSupertype,
                inputs,
            },
            ..,
        ] if register.value_type == ValueType::Int && inputs.as_slice() == [*register] => {
            Ok(Some(StaticOperation::RemoveSelectedSupertype(
                crate::Supertype::from_runtime_tag(*value).ok_or(StaticProgramError)?,
            )))
        }
        _ => Ok(None),
    }
}
