use vizier_rules::{ContributionKind, Operation, ValueType};

use super::{StaticOperation, StaticProgramError};

pub(super) fn decode(
    operations: &[Operation],
) -> Result<Option<(StaticOperation, usize)>, StaticProgramError> {
    if let Some(operation) = super::super::grant_ability::decode_operations(operations)? {
        if matches!(
            operation,
            StaticOperation::GrantAbility {
                only_if_no_rampage: true,
                ..
            }
        ) {
            return Err(StaticProgramError);
        }
        return Ok(Some((operation, 3)));
    }
    if let Some(decoded) = super::type_change::decode(operations)? {
        return Ok(Some(decoded));
    }
    if let Some(operation) = super::characteristics::decode(operations)? {
        return Ok(Some(operation));
    }
    if let [
        Operation::ConstInt {
            out: power,
            value: power_value,
        },
        Operation::ConstInt {
            out: toughness,
            value: toughness_value,
        },
        Operation::EmitContribution {
            kind: ContributionKind::SetBasePowerToughness,
            inputs,
        },
        ..,
    ] = operations
        && power.value_type == ValueType::Int
        && toughness.value_type == ValueType::Int
        && inputs.as_slice() == [*power, *toughness]
    {
        return Ok(Some((
            StaticOperation::SetConstantBasePowerToughness {
                power: *power_value,
                toughness: *toughness_value,
            },
            3,
        )));
    }

    if let [
        Operation::ConstInt { out, value },
        Operation::EmitContribution {
            kind: ContributionKind::SetBasePowerToughnessToCounterCount,
            inputs,
        },
        ..,
    ] = operations
        && inputs.as_slice() == [*out]
    {
        let counter = crate::CounterKind::from_runtime_tag(*value).ok_or(StaticProgramError)?;
        return Ok(Some((
            StaticOperation::SetBasePowerToughnessToCounterCount { counter },
            2,
        )));
    }

    match operations {
        [
            Operation::EmitContribution {
                kind: ContributionKind::SetSourceChosenColor,
                inputs,
            },
            ..,
        ] if inputs.is_empty() => Ok(Some((StaticOperation::SetToSourceChosenColor, 1))),
        [
            Operation::EmitContribution {
                kind: ContributionKind::SetBasePowerToughnessToManaValue,
                inputs,
            },
            ..,
        ] if inputs.is_empty() => Ok(Some((StaticOperation::SetBasePowerToughnessToManaValue, 1))),
        [
            Operation::EmitContribution {
                kind: ContributionKind::GrantActivatedAbilitiesFromLandCardsInGraveyards,
                inputs,
            },
            ..,
        ] if inputs.is_empty() => Ok(Some((
            StaticOperation::GrantActivatedAbilitiesFromLandCardsInGraveyards,
            1,
        ))),
        [
            Operation::EmitContribution {
                kind: ContributionKind::AddSourceChosenColor,
                inputs,
            },
            ..,
        ] if inputs.is_empty() => Ok(Some((StaticOperation::AddSourceChosenColor, 1))),
        [
            Operation::ConstInt { out, value },
            Operation::EmitContribution {
                kind: kind @ (ContributionKind::SetBasePower | ContributionKind::SetBaseToughness),
                inputs,
            },
            ..,
        ] if out.value_type == ValueType::Int && inputs.as_slice() == [*out] => Ok(Some((
            if *kind == ContributionKind::SetBasePower {
                StaticOperation::SetConstantBasePower { power: *value }
            } else {
                StaticOperation::SetConstantBaseToughness { toughness: *value }
            },
            2,
        ))),
        [
            Operation::ConstInt {
                out: colors_register,
                value,
            },
            Operation::EmitContribution {
                kind: ContributionKind::SetColorSet,
                inputs,
            },
            ..,
        ] if colors_register.value_type == ValueType::Int
            && inputs.as_slice() == [*colors_register] =>
        {
            let mask = u8::try_from(*value).map_err(|_| StaticProgramError)?;
            if mask & !0b1_1111 != 0 {
                return Err(StaticProgramError);
            }
            Ok(Some((StaticOperation::SetColorSet(mask), 2)))
        }
        [
            Operation::ConstInt {
                out: colors_register,
                value,
            },
            Operation::EmitContribution {
                kind: ContributionKind::AddColorSet,
                inputs,
            },
            ..,
        ] if colors_register.value_type == ValueType::Int
            && inputs.as_slice() == [*colors_register] =>
        {
            let mask = u8::try_from(*value).map_err(|_| StaticProgramError)?;
            if mask & !0b1_1111 != 0 {
                return Err(StaticProgramError);
            }
            Ok(Some((StaticOperation::AddColorSet(mask), 2)))
        }
        _ => Ok(None),
    }
}
