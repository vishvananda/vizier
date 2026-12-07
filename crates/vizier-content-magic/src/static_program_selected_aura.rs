use vizier_rules::{ContributionKind, Operation, RestrictionKind, ValueType};

use super::super::helpers::granted_keyword;
use super::super::{StaticOperation, StaticProgramError};

pub(super) fn decode(
    operations: &[Operation],
) -> Result<Option<(StaticOperation, usize)>, StaticProgramError> {
    if matches!(
        operations.get(1),
        Some(Operation::EmitContribution {
            kind: ContributionKind::RemoveKeyword,
            ..
        })
    ) {
        let [
            Operation::ConstInt { out, value },
            Operation::EmitContribution { inputs, .. },
            ..,
        ] = operations
        else {
            return Err(StaticProgramError);
        };
        if out.value_type != ValueType::Int || inputs.as_slice() != [*out] {
            return Err(StaticProgramError);
        }
        return Ok(Some((
            StaticOperation::RemoveSelectedKeyword(granted_keyword(*value)?),
            2,
        )));
    }
    match operations {
        [
            Operation::ConstBool {
                out: exempt_register,
                value: source_attachment_exempt,
            },
            Operation::ConstBool {
                out: existing_register,
                value: preserve_existing,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::AuraAttachment,
                inputs,
            },
            ..,
        ] if exempt_register.value_type == ValueType::Bool
            && existing_register.value_type == ValueType::Bool
            && inputs.as_slice() == [*exempt_register, *existing_register] =>
        {
            Ok(Some((
                StaticOperation::AuraAttachmentRestriction {
                    source_attachment_exempt: *source_attachment_exempt,
                    preserve_existing: *preserve_existing,
                },
                3,
            )))
        }
        _ => Ok(None),
    }
}
