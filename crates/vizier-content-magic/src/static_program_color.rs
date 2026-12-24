use vizier_rules::{CaptureKind, ContributionKind, Operation, Program, ProgramKind, ValueType};

use super::{StaticOperation, StaticProgramError};

pub(super) fn decode_captured_color(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [target_capture, color_capture] = program.captures.as_slice() else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || target_capture.kind != CaptureKind::LockedTarget
        || target_capture.value_type != ValueType::Target
        || color_capture.kind != CaptureKind::ChosenValue
        || color_capture.value_type != ValueType::Int
    {
        return Ok(None);
    }
    let [
        Operation::LoadCapture {
            out: color,
            capture_tag: loaded_color,
        },
        Operation::EmitContribution {
            kind: ContributionKind::SetColor,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if color.value_type != ValueType::Int
        || *loaded_color != color_capture.tag
        || inputs.as_slice() != [*color]
    {
        return Err(StaticProgramError);
    }
    Ok(Some(StaticOperation::SetCapturedColor {
        target_capture: target_capture.tag,
        color_capture: color_capture.tag,
    }))
}

pub(super) fn decode_captured_source_chosen_color(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [target_capture, color_capture] = program.captures.as_slice() else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !super::valid_object_capture(*target_capture)
        || color_capture.kind != CaptureKind::ChosenValue
        || color_capture.value_type != ValueType::Color
    {
        return Ok(None);
    }
    if let [
        Operation::LoadCapture { out, capture_tag },
        Operation::EmitContribution {
            kind: ContributionKind::ProtectionFromCapturedColor,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    {
        if *capture_tag != color_capture.tag
            || out.value_type != ValueType::Color
            || inputs.as_slice() != [*out]
        {
            return Err(StaticProgramError);
        }
        return Ok(Some(StaticOperation::ProtectionFromCapturedColors {
            target_capture: target_capture.tag,
            colors_capture: color_capture.tag,
        }));
    }
    let [
        Operation::EmitContribution {
            kind: ContributionKind::SetSourceChosenColor,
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
    Ok(Some(StaticOperation::SetSourceChosenColor {
        target_capture: target_capture.tag,
        color_capture: color_capture.tag,
    }))
}
