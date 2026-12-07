//! Canonical captured target and color-mask protection contribution.
use super::{StaticOperation, StaticProgramError};
use vizier_rules::{ContributionKind, Operation, Program, ProgramKind, ValueType};

pub(super) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    if let Some(operation) = decode_target(program)? {
        return Ok(Some(operation));
    }
    let [
        Operation::LoadCapture {
            out: target,
            capture_tag: target_capture,
        },
        Operation::LoadCapture {
            out: colors,
            capture_tag: colors_capture,
        },
        Operation::EmitContribution {
            kind: ContributionKind::ProtectionFromCapturedColors,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || target.value_type != ValueType::Object
        || colors.value_type != ValueType::Int
        || inputs.as_slice() != [*target, *colors]
        || program.captures.len() != 2
        || !program.captures.iter().any(|capture| {
            capture.tag == *target_capture
                && capture.value_type == ValueType::Object
                && super::valid_object_capture(*capture)
        })
        || !program
            .captures
            .iter()
            .any(|capture| capture.tag == *colors_capture && capture.value_type == ValueType::Int)
    {
        return Err(StaticProgramError);
    }
    Ok(Some(StaticOperation::ProtectionFromCapturedColors {
        target_capture: *target_capture,
        colors_capture: *colors_capture,
    }))
}

fn decode_target(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::LoadCapture {
            out: target,
            capture_tag: target_capture,
        },
        Operation::Query {
            out: object,
            kind: vizier_rules::QueryKind::TargetObject,
            inputs: target_inputs,
        },
        Operation::LoadCapture {
            out: colors,
            capture_tag: colors_capture,
        },
        Operation::EmitContribution {
            kind: ContributionKind::ProtectionFromCapturedColors,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || target.value_type != ValueType::Target
        || object.value_type != ValueType::Object
        || colors.value_type != ValueType::Int
        || target_inputs.as_slice() != [*target]
        || inputs.as_slice() != [*object, *colors]
        || program.captures.len() != 2
        || !program.captures.iter().any(|capture| {
            capture.tag == *target_capture
                && capture.kind == vizier_rules::CaptureKind::LockedTarget
                && capture.value_type == ValueType::Target
        })
        || !program.captures.iter().any(|capture| {
            capture.tag == *colors_capture
                && capture.kind == vizier_rules::CaptureKind::ChosenValue
                && capture.value_type == ValueType::Int
        })
    {
        return Err(StaticProgramError);
    }
    Ok(Some(StaticOperation::ProtectionFromCapturedColors {
        target_capture: *target_capture,
        colors_capture: *colors_capture,
    }))
}
