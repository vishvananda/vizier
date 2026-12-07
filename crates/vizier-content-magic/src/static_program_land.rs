use vizier_rules::{CaptureKind, ContributionKind, Operation, Program, ProgramKind, ValueType};

use super::{StaticOperation, StaticProgramError};

pub(super) fn decode_basic_land_mana_replacements(
    program: &Program,
) -> Result<Option<Vec<StaticOperation>>, StaticProgramError> {
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
        || !program.required_capabilities.is_empty()
    {
        return Ok(None);
    }
    let Some((Operation::Return, body)) = program.operations.split_last() else {
        return Ok(None);
    };
    let (chunks, remainder) = body.as_chunks::<3>();
    if !remainder.is_empty() {
        return Ok(None);
    }
    let mut operations = Vec::new();
    for chunk in chunks {
        let [
            Operation::ConstInt {
                out: from_register,
                value: from,
            },
            Operation::ConstInt {
                out: to_register,
                value: to,
            },
            Operation::EmitContribution { kind, inputs },
        ] = chunk
        else {
            return Ok(None);
        };
        if *kind != ContributionKind::ReplaceBasicLandMana
            || inputs.as_slice() != [*from_register, *to_register]
        {
            return Ok(None);
        }
        operations.push(StaticOperation::ReplaceBasicLandMana {
            from: super::basic_land_type(*from)?,
            to: super::protection_color(*to)?,
        });
    }
    Ok((!operations.is_empty()).then_some(operations))
}

pub(super) fn decode_captured_land_type_landwalk(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [target_capture, land_type_capture] = program.captures.as_slice() else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !super::valid_object_capture(*target_capture)
        || land_type_capture.kind != CaptureKind::ChosenValue
        || land_type_capture.value_type != ValueType::Int
    {
        return Ok(None);
    }
    let [
        Operation::LoadCapture {
            out: land_type,
            capture_tag,
        },
        Operation::EmitContribution {
            kind: ContributionKind::GrantLandTypeLandwalk,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if land_type.value_type != ValueType::Int
        || *capture_tag != land_type_capture.tag
        || inputs.as_slice() != [*land_type]
    {
        return Err(StaticProgramError);
    }
    Ok(Some(StaticOperation::GrantCapturedLandTypeLandwalk {
        target_capture: target_capture.tag,
        land_type_capture: land_type_capture.tag,
    }))
}

pub(super) fn decode_basic_land_type(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::ConstInt {
            out: land_type_register,
            value: land_type,
        },
        Operation::EmitContribution { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if !matches!(
        *kind,
        ContributionKind::SetBasicLandType | ContributionKind::SetNonbasicLandType
    ) || inputs.as_slice() != [*land_type_register]
    {
        return Err(StaticProgramError);
    }
    let land_type = super::basic_land_type(*land_type)?;
    Ok(Some(if *kind == ContributionKind::SetNonbasicLandType {
        StaticOperation::SetNonbasicLandType(land_type)
    } else {
        StaticOperation::SetBasicLandType(land_type)
    }))
}

pub(super) fn decode_captured_snow_land_type_landwalk(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [target_capture, land_type_capture] = program.captures.as_slice() else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !super::valid_object_capture(*target_capture)
        || land_type_capture.kind != CaptureKind::ChosenValue
        || land_type_capture.value_type != ValueType::Int
    {
        return Ok(None);
    }
    let [
        Operation::LoadCapture {
            out: land_type,
            capture_tag,
        },
        Operation::EmitContribution {
            kind: ContributionKind::GrantSnowLandTypeLandwalk,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if land_type.value_type != ValueType::Int
        || *capture_tag != land_type_capture.tag
        || inputs.as_slice() != [*land_type]
    {
        return Err(StaticProgramError);
    }
    Ok(Some(StaticOperation::GrantCapturedSnowLandTypeLandwalk {
        target_capture: target_capture.tag,
        land_type_capture: land_type_capture.tag,
    }))
}
