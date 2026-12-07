use super::{StaticOperation, StaticProgramError};
use crate::Supertype;
use vizier_rules::{CaptureSpec, ContributionKind, Operation, Program, ProgramKind, ValueType};

pub(super) fn decode_captured_constant(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [target_capture] = program.captures.as_slice() else {
        return Ok(None);
    };
    let [
        Operation::ConstInt {
            out: supertype_register,
            value: supertype,
        },
        Operation::EmitContribution {
            kind: ContributionKind::GrantSupertype,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !valid_object_capture(*target_capture)
        || supertype_register.value_type != ValueType::Int
        || inputs.as_slice() != [*supertype_register]
    {
        return Err(StaticProgramError);
    }
    Ok(Some(StaticOperation::GrantSupertype {
        target_capture: target_capture.tag,
        supertype: Supertype::from_runtime_tag(*supertype).ok_or(StaticProgramError)?,
    }))
}

fn valid_object_capture(capture: CaptureSpec) -> bool {
    matches!(
        (capture.kind, capture.value_type),
        (vizier_rules::CaptureKind::LockedTarget, ValueType::Target)
            | (
                vizier_rules::CaptureKind::SourceAtCreation,
                ValueType::Object
            )
    )
}
