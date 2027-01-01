use vizier_rules::{ContributionKind, Operation, Program, ProgramKind, RestrictionKind, ValueType};

use super::helpers::{basic_land_type, granted_keyword};
use super::{StaticOperation, StaticProgramError};
use crate::PermanentType;

#[path = "static_program_selected_aura.rs"]
mod aura;
#[path = "static_program_selected_characteristic_tail.rs"]
mod characteristic_tail;
#[path = "static_program_selected_characteristics.rs"]
pub(crate) mod characteristics;
#[cfg(test)]
#[path = "static_program_selected_keyword_loss.rs"]
mod keyword_loss;
#[path = "static_program_selected_restrictions.rs"]
mod restrictions;
#[path = "static_program_selected_simple.rs"]
mod simple;
#[path = "static_program_selected_supertype.rs"]
mod supertype;
#[path = "static_program_selected_type_change.rs"]
mod type_change;

#[cfg(test)]
pub(crate) fn assert_selected_type_change_contract() {
    keyword_loss::tests::decodes_selected_keyword_loss_without_a_capture();
    characteristic_tail::tests::recognizes_a_typed_card_type_change_in_the_selected_tail();
    crate::chosen_creature_type::tests::chosen_type_contribution_refuses_malformed_capture_contracts();
    restrictions::tests::ignore_permissions_decode_only_known_cost_tags();
    type_change::tests::decodes_selected_replacement_card_types_and_subtype();
    type_change::tests::rejects_unknown_card_type_bits_and_subtype_tags();
}

pub(super) fn decode_selected_permanent_effects(
    program: &Program,
) -> Result<Option<Vec<StaticOperation>>, StaticProgramError> {
    if !is_selected_program(program) {
        return Ok(None);
    }
    let mut operations = Vec::new();
    let mut index = 0;
    while index + 1 < program.operations.len() {
        if let Some(operation) = decode_color_blocking_restriction(&program.operations[index..])? {
            operations.push(operation);
            index += 2;
            continue;
        }
        if let Some((operation, width)) =
            decode_ice_selected_operation(&program.operations[index..])?
        {
            operations.push(operation);
            index += width;
            continue;
        }
        if let Some(operation) = supertype::decode(&program.operations[index..])? {
            operations.push(operation);
            index += 2;
            continue;
        }
        if let Some((operation, consumed)) = characteristics::decode(&program.operations[index..])?
        {
            operations.push(operation);
            index += consumed;
            continue;
        }
        if let Some((operation, consumed)) = restrictions::decode(&program.operations[index..])? {
            operations.push(operation);
            index += consumed;
            continue;
        }
        if let Some((operation, consumed)) = decode_targeting(&program.operations[index..])? {
            operations.push(operation);
            index += consumed;
            continue;
        }
        if let Some((operation, consumed)) = simple::decode(&program.operations[index..])? {
            operations.push(operation);
            index += consumed;
            continue;
        }
        if operations.is_empty() && is_global_keyword_removal(&program.operations[index..]) {
            return Ok(None);
        }
        if let Some((operation, consumed)) = aura::decode(&program.operations[index..])? {
            operations.push(operation);
            index += consumed;
            continue;
        }
        match &program.operations[index..] {
            [
                Operation::ConstInt {
                    out: count_register,
                    value: count,
                },
                Operation::ConstInt {
                    out: land_type_register,
                    value: land_type,
                },
                Operation::EmitRestriction {
                    kind: RestrictionKind::CantAttackUnlessControllerSacrificesBasicLands,
                    inputs,
                },
                ..,
            ] if count_register.value_type == ValueType::Int
                && land_type_register.value_type == ValueType::Int
                && inputs.as_slice() == [*count_register, *land_type_register]
                && u16::try_from(*count).is_ok_and(|value| value > 0) =>
            {
                operations.push(
                    StaticOperation::CantAttackUnlessControllerSacrificesBasicLands {
                        count: u16::try_from(*count).expect("validated positive count"),
                        basic_land_type: basic_land_type(*land_type)?,
                    },
                );
                index += 3;
            }
            [
                Operation::ConstInt {
                    out: power_register,
                    value: power,
                },
                Operation::ConstInt {
                    out: toughness_register,
                    value: toughness,
                },
                Operation::EmitContribution {
                    kind: ContributionKind::ModifyPowerToughness,
                    inputs,
                },
                ..,
            ] if power_register.value_type == ValueType::Int
                && toughness_register.value_type == ValueType::Int
                && inputs.as_slice() == [*power_register, *toughness_register]
                && (operations
                    .iter()
                    .any(|prior| matches!(prior, StaticOperation::RemoveAllAbilities { .. }))
                    || has_unambiguous_selected_tail(&program.operations)) =>
            {
                operations.push(StaticOperation::ModifyPowerToughness {
                    power: *power,
                    toughness: *toughness,
                    keyword: None,
                });
                index += 3;
            }
            [
                Operation::ConstInt {
                    out: keyword_register,
                    value,
                },
                Operation::EmitContribution {
                    kind: ContributionKind::GrantKeyword,
                    inputs,
                },
                ..,
            ] if keyword_register.value_type == ValueType::Int
                && inputs.as_slice() == [*keyword_register] =>
            {
                operations.push(StaticOperation::GrantSelectedKeyword(granted_keyword(
                    *value,
                )?));
                index += 2;
            }
            [
                Operation::ConstInt {
                    out: minimum_register,
                    value: minimum,
                },
                Operation::EmitRestriction { kind, inputs },
                ..,
            ] if inputs.as_slice() == [*minimum_register]
                && matches!(
                    kind,
                    RestrictionKind::CantAttackUnlessOtherCreaturesAttack
                        | RestrictionKind::CantBlockUnlessOtherCreaturesBlock
                ) =>
            {
                let minimum = u16::try_from(*minimum).map_err(|_| super::StaticProgramError)?;
                operations.push(match kind {
                    RestrictionKind::CantAttackUnlessOtherCreaturesAttack => {
                        StaticOperation::CantAttackUnlessOtherCreaturesAttack { minimum }
                    }
                    RestrictionKind::CantBlockUnlessOtherCreaturesBlock => {
                        StaticOperation::CantBlockUnlessOtherCreaturesBlock { minimum }
                    }
                    _ => unreachable!("guarded combat participation restriction"),
                });
                index += 2;
            }
            [
                Operation::ConstInt {
                    out: permanent_types_register,
                    value: permanent_types,
                },
                Operation::EmitRestriction {
                    kind: RestrictionKind::CantBeBlockedByPermanentTypes,
                    inputs,
                },
                ..,
            ] if inputs.as_slice() == [*permanent_types_register] => {
                operations.push(StaticOperation::CantBeBlockedByPermanentTypes {
                    permanent_types: permanent_types_from_mask(*permanent_types)?,
                });
                index += 2;
            }
            _ if operations.is_empty() => return Ok(None),
            _ => return Err(StaticProgramError),
        }
    }
    if index + 1 != program.operations.len()
        || operations.is_empty()
        || operations.len() > usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)
    {
        return Err(StaticProgramError);
    }
    Ok(Some(operations))
}

fn decode_targeting(
    operations: &[Operation],
) -> Result<Option<(StaticOperation, usize)>, StaticProgramError> {
    if let Some(operation) = decode_targeting_restriction(operations)? {
        return Ok(Some((operation, 3)));
    }
    Ok(decode_targeting_color_restriction(operations)?.map(|operation| (operation, 3)))
}

fn is_global_keyword_removal(operations: &[Operation]) -> bool {
    matches!(
        operations,
        [
            Operation::ConstInt { out, .. },
            Operation::EmitContribution {
                kind: ContributionKind::RemoveKeyword,
                inputs,
            },
            ..
        ] if out.value_type == ValueType::Int && inputs.as_slice() == [*out]
    )
}

fn decode_ice_selected_operation(
    operations: &[Operation],
) -> Result<Option<(StaticOperation, usize)>, StaticProgramError> {
    let decoded = match operations {
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::CanBlockAnyNumber,
                inputs,
            },
            ..,
        ] if inputs.is_empty() => Some((StaticOperation::CanBlockAnyNumber, 1)),
        [
            Operation::EmitContribution {
                kind: ContributionKind::ModifyAttachedPowerToughnessSnowLands,
                inputs,
            },
            ..,
        ] if inputs.is_empty() => Some((StaticOperation::ModifyAttachedPowerToughnessSnowLands, 1)),
        [Operation::EmitRestriction { kind, inputs }, ..]
            if inputs.is_empty() && *kind == RestrictionKind::ControllerChangeToOtherPlayer =>
        {
            Some((StaticOperation::ControllerChangeToOtherPlayerRestriction, 1))
        }
        [Operation::EmitRestriction { kind, inputs }, ..]
            if inputs.is_empty() && *kind == RestrictionKind::AttacksAlone =>
        {
            Some((StaticOperation::AttacksAlone, 1))
        }
        [Operation::EmitRestriction { kind, inputs }, ..]
            if inputs.is_empty() && *kind == RestrictionKind::CantAttack =>
        {
            Some((StaticOperation::CantAttack, 1))
        }
        [Operation::EmitRestriction { kind, inputs }, ..]
            if inputs.is_empty() && *kind == RestrictionKind::AttacksEachCombatIfAble =>
        {
            Some((StaticOperation::AttacksEachCombatIfAble, 1))
        }
        [Operation::EmitRestriction { kind, inputs }, ..]
            if inputs.is_empty()
                && *kind == RestrictionKind::CantAttackIfAttackedDuringControllersLastTurn =>
        {
            Some((
                StaticOperation::CantAttackIfAttackedDuringControllersLastTurn,
                1,
            ))
        }
        [Operation::EmitRestriction { kind, inputs }, ..]
            if inputs.is_empty() && *kind == RestrictionKind::BlockableOnlyByWalls =>
        {
            Some((StaticOperation::BlockableOnlyByWalls, 1))
        }
        [
            Operation::ConstInt {
                out: kind_register,
                value: kind,
            },
            Operation::EmitRestriction {
                kind:
                    restriction @ (RestrictionKind::LandManaProduction
                    | RestrictionKind::LandTapManaUnit),
                inputs,
            },
            ..,
        ] if kind_register.value_type == ValueType::Int
            && inputs.as_slice() == [*kind_register] =>
        {
            let kind = mana_kind(*kind)?;
            let operation = if *restriction == RestrictionKind::LandTapManaUnit {
                StaticOperation::LandTapManaUnit(kind)
            } else {
                StaticOperation::LandManaProduction(kind)
            };
            Some((operation, 2))
        }
        [
            Operation::ConstInt {
                out: factor_register,
                value: factor,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::ManaMultiplier,
                inputs,
            },
            ..,
        ] if inputs.as_slice() == [*factor_register] => Some((
            StaticOperation::ManaMultiplier(
                u8::try_from(*factor)
                    .ok()
                    .filter(|factor| *factor > 1)
                    .ok_or(StaticProgramError)?,
            ),
            2,
        )),
        [
            Operation::ConstInt {
                out: permanent_type_register,
                value: permanent_type,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::CantCastSpellsWithPermanentType,
                inputs,
            },
            ..,
        ] if inputs.as_slice() == [*permanent_type_register] => Some((
            StaticOperation::CantCastSpellsWithPermanentType(
                PermanentType::ALL
                    .into_iter()
                    .find(|value| i64::from(value.runtime_bit()) == *permanent_type)
                    .ok_or(StaticProgramError)?,
            ),
            2,
        )),
        _ => None,
    };
    Ok(decoded)
}

fn decode_color_blocking_restriction(
    operations: &[Operation],
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::ConstInt {
            out: color_register,
            value: color,
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::CantBeBlockedByColors,
            inputs,
        },
        ..,
    ] = operations
    else {
        return Ok(None);
    };
    if inputs.as_slice() != [*color_register] {
        return Ok(None);
    }
    Ok(Some(StaticOperation::CantBeBlockedByColors(vec![
        color_from_runtime_bit(*color)?,
    ])))
}

fn decode_targeting_restriction(
    operations: &[Operation],
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::ConstInt {
            out: origin_register,
            value: origin,
        },
        Operation::ConstInt {
            out: permanent_types_register,
            value: permanent_types,
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::CantBeTargetedByPermanentTypes,
            inputs,
        },
        ..,
    ] = operations
    else {
        return Ok(None);
    };
    if inputs.as_slice() != [*origin_register, *permanent_types_register] {
        return Ok(None);
    }
    Ok(Some(StaticOperation::CantBeTargetedByPermanentTypes {
        origin: crate::StaticTargetingOrigin::from_runtime_tag(*origin)
            .ok_or(StaticProgramError)?,
        permanent_types: permanent_types_from_mask_allow_empty(*permanent_types)?,
    }))
}

fn decode_targeting_color_restriction(
    operations: &[Operation],
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::ConstInt {
            out: origin_register,
            value: origin,
        },
        Operation::ConstInt {
            out: color_register,
            value: color,
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::CantBeTargetedByColor,
            inputs,
        },
        ..,
    ] = operations
    else {
        return Ok(None);
    };
    if inputs.as_slice() != [*origin_register, *color_register] {
        return Ok(None);
    }
    Ok(Some(StaticOperation::CantBeTargetedByColor {
        origin: crate::StaticTargetingOrigin::from_runtime_tag(*origin)
            .ok_or(StaticProgramError)?,
        color: color_from_runtime_bit(*color)?,
    }))
}

fn has_unambiguous_selected_tail(operations: &[Operation]) -> bool {
    // No single pump with a keyword has a supertype change.
    if operations.iter().any(|operation| {
        matches!(
            operation,
            Operation::EmitContribution {
                kind: ContributionKind::GrantSupertype | ContributionKind::RemoveSupertype,
                ..
            }
        )
    }) {
        return true;
    }
    let Some(tail) = operations.get(3..) else {
        return false;
    };
    if matches!(
        aura::decode(tail),
        Ok(Some((StaticOperation::RemoveSelectedKeyword(_), _)))
    ) {
        return true;
    }
    // A typed color operation after a pump distinguishes a selected
    // contribution from the single pump with an optional keyword.
    if matches!(
        simple::decode(tail),
        Ok(Some((
            StaticOperation::SetColorSet(_) | StaticOperation::AddColorSet(_),
            _
        )))
    ) {
        return true;
    }
    if characteristic_tail::has_card_type_change(tail) {
        return true;
    }
    if tail.iter().any(|operation| {
        matches!(
            operation,
            Operation::EmitRestriction {
                kind: RestrictionKind::AttacksAlone
                    | RestrictionKind::CantBeBlockedByMoreThanOne
                    | RestrictionKind::CantBeBlockedByGreaterPower
                    | RestrictionKind::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent,
                inputs,
            } if inputs.is_empty()
        ) || matches!(
            operation,
            Operation::EmitRestriction {
                kind: RestrictionKind::AttacksEachCombatIfAble,
                inputs,
            } if inputs.is_empty()
        ) || matches!(
            operation,
            Operation::EmitRestriction {
                kind: RestrictionKind::CantBeTargetedByPermanentTypes,
                inputs,
            } if inputs.len() == 2
        )
    }) {
        return true;
    }
    if matches!(
        restrictions::decode(tail),
        Ok(Some((StaticOperation::AssignCombatDamageUsingToughness, 1)))
    ) {
        return true;
    }
    tail.iter()
        .filter(|operation| {
            matches!(
                operation,
                Operation::EmitContribution {
                    kind: ContributionKind::GrantKeyword,
                    inputs,
                } if inputs.len() == 1
            )
        })
        .count()
        > 1
}

fn color_from_runtime_bit(value: i64) -> Result<crate::ManaColor, StaticProgramError> {
    crate::ManaColor::ALL
        .into_iter()
        .find(|color| i64::from(color.runtime_bit()) == value)
        .ok_or(StaticProgramError)
}

fn mana_kind(value: i64) -> Result<crate::ManaKind, StaticProgramError> {
    match value {
        0 => Ok(crate::ManaKind::White),
        1 => Ok(crate::ManaKind::Blue),
        2 => Ok(crate::ManaKind::Black),
        3 => Ok(crate::ManaKind::Red),
        4 => Ok(crate::ManaKind::Green),
        5 => Ok(crate::ManaKind::Colorless),
        _ => Err(StaticProgramError),
    }
}

fn permanent_types_from_mask(value: i64) -> Result<Vec<PermanentType>, StaticProgramError> {
    let mask = u8::try_from(value).map_err(|_| StaticProgramError)?;
    let known_mask = PermanentType::ALL
        .iter()
        .fold(0_u8, |known, permanent_type| {
            known | permanent_type.runtime_bit()
        });
    if mask == 0 || mask & !known_mask != 0 {
        return Err(StaticProgramError);
    }
    Ok(PermanentType::ALL
        .into_iter()
        .filter(|permanent_type| mask & permanent_type.runtime_bit() != 0)
        .collect())
}

fn permanent_types_from_mask_allow_empty(
    value: i64,
) -> Result<Vec<PermanentType>, StaticProgramError> {
    if value == 0 {
        Ok(Vec::new())
    } else {
        permanent_types_from_mask(value)
    }
}

fn is_selected_program(program: &Program) -> bool {
    program.kind == ProgramKind::ContinuousContribution
        && program.parameters.is_empty()
        && program.captures.is_empty()
        && matches!(program.operations.last(), Some(Operation::Return))
}

#[cfg(test)]
pub(crate) fn assert_characteristic_decoding() {
    characteristics::tests::decodes_selected_card_type_replacement_without_a_capture();
    characteristics::tests::decodes_selected_ability_removal();
}
