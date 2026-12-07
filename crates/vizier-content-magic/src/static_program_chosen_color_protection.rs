use super::{StaticOperation, StaticProgramError};
use vizier_rules::{
    CaptureKind, ContributionKind, Operation, Program, ProgramKind, QueryKind, ValueType,
};

pub(super) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::LoadCapture {
            out: source,
            capture_tag: source_capture,
        },
        Operation::Query {
            out: color,
            kind: QueryKind::ObjectChosenColor,
            inputs,
        },
        Operation::ConstBool {
            out: exemption,
            value: source_attachment_exempt,
        },
        Operation::EmitContribution {
            kind: ContributionKind::ProtectionFromColor,
            inputs: contribution_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    let [source_spec] = program.captures.as_slice() else {
        return Err(StaticProgramError);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || source.value_type != ValueType::Object
        || color.value_type != ValueType::Int
        || exemption.value_type != ValueType::Bool
        || inputs.as_slice() != [*source]
        || contribution_inputs.as_slice() != [*color, *exemption]
        || source_spec.tag != *source_capture
        || source_spec.kind != CaptureKind::SourceAtCreation
        || source_spec.value_type != ValueType::Object
    {
        return Err(StaticProgramError);
    }
    Ok(Some(StaticOperation::ProtectionFromChosenColor {
        source_attachment_exempt: *source_attachment_exempt,
    }))
}
