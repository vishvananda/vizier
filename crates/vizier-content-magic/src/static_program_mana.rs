use vizier_rules::{CaptureKind, ContributionKind, Operation, Program, ProgramKind, ValueType};

use crate::{BasicLandType, ManaColor, StaticOperation};

pub(super) fn decode_mana_production_replacement(
    program: &Program,
) -> Result<Option<StaticOperation>, super::StaticProgramError> {
    let [marker] = program.captures.as_slice() else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || marker.kind != CaptureKind::ChosenValue
        || marker.value_type != ValueType::Int
    {
        return Ok(None);
    }
    if let [
        Operation::EmitContribution {
            kind: ContributionKind::ChooseLandTapColor,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
        && inputs.is_empty()
        && program.parameters.is_empty()
    {
        return Ok(Some(StaticOperation::ChooseLandTapColor {
            marker_capture: marker.tag,
        }));
    }
    let (land_type, land_type_value, output, output_value, amount) =
        match program.operations.as_slice() {
            [
                Operation::ConstInt {
                    out: land_type,
                    value: land_type_value,
                },
                Operation::ConstInt {
                    out: output,
                    value: output_value,
                },
                Operation::EmitContribution {
                    kind: ContributionKind::ReplaceManaProduction,
                    inputs,
                },
                Operation::Return,
            ] if inputs.as_slice() == [*land_type, *output] => {
                (*land_type, *land_type_value, *output, *output_value, None)
            }
            [
                Operation::ConstInt {
                    out: land_type,
                    value: land_type_value,
                },
                Operation::ConstInt {
                    out: output,
                    value: output_value,
                },
                Operation::ConstInt {
                    out: amount,
                    value: amount_value,
                },
                Operation::EmitContribution {
                    kind: ContributionKind::AddManaOnTap,
                    inputs,
                },
                Operation::Return,
            ] if inputs.as_slice() == [*land_type, *output, *amount] => (
                *land_type,
                *land_type_value,
                *output,
                *output_value,
                Some((*amount, *amount_value)),
            ),
            _ => return Ok(None),
        };
    if land_type.value_type != ValueType::Int || output.value_type != ValueType::Int {
        return Err(super::StaticProgramError);
    }
    let amount = amount
        .map(|(register, value)| {
            if register.value_type != ValueType::Int {
                return Err(super::StaticProgramError);
            }
            u32::try_from(value)
                .map(Some)
                .map_err(|_| super::StaticProgramError)
        })
        .transpose()?
        .flatten();
    let land_type = if land_type_value == 0 {
        None
    } else {
        Some(
            BasicLandType::ALL
                .into_iter()
                .find(|value| i64::from(value.runtime_bit()) == land_type_value)
                .ok_or(super::StaticProgramError)?,
        )
    };
    let output = [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
        ManaColor::Colorless,
    ]
    .into_iter()
    .find(|value| i64::from(*value as u8) == output_value)
    .ok_or(super::StaticProgramError)?;
    Ok(Some(match amount {
        None => StaticOperation::ReplaceManaProduction {
            land_type,
            output,
            marker_capture: marker.tag,
        },
        Some(amount) => StaticOperation::AddManaOnTap {
            land_type: land_type.ok_or(super::StaticProgramError)?,
            output,
            amount,
            marker_capture: marker.tag,
        },
    }))
}
