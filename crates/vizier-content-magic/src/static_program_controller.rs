use vizier_rules::{CaptureKind, ContributionKind, Operation, Program, ProgramKind, ValueType};

use super::{StaticOperation, StaticProgramError};

pub(super) fn decode_captured_controller(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [target_capture, controller_capture] = program.captures.as_slice() else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !matches!(
            (target_capture.kind, target_capture.value_type),
            (CaptureKind::LockedTarget, ValueType::Target)
                | (CaptureKind::SourceAtCreation, ValueType::Object)
        )
        || controller_capture.kind != CaptureKind::ChosenValue
        || controller_capture.value_type != ValueType::Target
    {
        return Ok(None);
    }
    let [
        Operation::LoadCapture {
            out: controller,
            capture_tag: loaded_controller,
        },
        Operation::EmitContribution {
            kind: ContributionKind::SetControllerToCapturedPlayer,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if controller.value_type != ValueType::Target
        || *loaded_controller != controller_capture.tag
        || inputs.as_slice() != [*controller]
    {
        return Err(StaticProgramError);
    }
    Ok(Some(StaticOperation::SetCapturedController {
        target_capture: target_capture.tag,
        controller_capture: controller_capture.tag,
    }))
}
