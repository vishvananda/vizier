use vizier_rules::{ContributionKind, Operation, Program, ProgramKind};

use super::{StaticOperation, StaticProgramError, valid_object_capture};

pub(super) fn decode_captured_card_type_change(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    use vizier_rules::ValueType;

    let [target_capture] = program.captures.as_slice() else {
        return Ok(None);
    };
    let [
        Operation::ConstInt {
            out: card_types_register,
            value: card_type_mask,
        },
        Operation::ConstInt {
            out: type_change_register,
            value: type_change,
        },
        Operation::ConstInt {
            out: subtype_register,
            value: subtype,
        },
        Operation::EmitContribution {
            kind: ContributionKind::ChangeCardTypes,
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
        || [card_types_register, type_change_register, subtype_register]
            .iter()
            .any(|register| register.value_type != ValueType::Int)
        || inputs.as_slice()
            != [
                *card_types_register,
                *type_change_register,
                *subtype_register,
            ]
    {
        return Err(StaticProgramError);
    }
    let (card_types, subtype, type_change) =
        super::type_change::decode_operands(*card_type_mask, *subtype, *type_change)?;
    Ok(Some(StaticOperation::ChangeCapturedCardTypes {
        target_capture: target_capture.tag,
        card_types,
        subtype,
        type_change,
    }))
}

pub(super) fn decode_captured_base_power_toughness_to_mana_value(
    program: &Program,
) -> Result<Option<StaticOperation>, StaticProgramError> {
    use vizier_rules::{QueryKind, ValueType};

    let [affected] = program.parameters.as_slice() else {
        return Ok(None);
    };
    let [target_capture] = program.captures.as_slice() else {
        return Ok(None);
    };
    let [
        Operation::Query {
            out: mana_value,
            kind: QueryKind::ObjectManaValue,
            inputs: query_inputs,
        },
        Operation::EmitContribution {
            kind: ContributionKind::SetBasePowerToughness,
            inputs: contribution_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || affected.value_type != ValueType::Object
        || mana_value.value_type != ValueType::Int
        || !valid_object_capture(*target_capture)
        || query_inputs.as_slice() != [*affected]
        || contribution_inputs.as_slice() != [*mana_value, *mana_value]
    {
        return Err(StaticProgramError);
    }
    Ok(Some(
        StaticOperation::SetCapturedBasePowerToughnessToManaValue {
            target_capture: target_capture.tag,
        },
    ))
}
