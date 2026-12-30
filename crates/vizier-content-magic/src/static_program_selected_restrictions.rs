use vizier_rules::{Operation, RestrictionKind, ValueType};

use super::{StaticOperation, StaticProgramError, permanent_types_from_mask};

pub(super) fn decode(
    operations: &[Operation],
) -> Result<Option<(StaticOperation, usize)>, StaticProgramError> {
    match operations {
        [
            Operation::EmitProhibition {
                act,
                predicate: None,
                inputs,
            },
            ..,
        ] if inputs.is_empty() && act.is_of_recipient() => {
            Ok(Some((StaticOperation::Prohibited(*act), 1)))
        }
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::CantBeBlockedByMoreThanOne,
                inputs,
            },
            ..,
        ] if inputs.is_empty() => Ok(Some((StaticOperation::CantBeBlockedByMoreThanOne, 1))),
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::CantBeBlockedExceptByThreeOrMore,
                inputs,
            },
            ..,
        ] if inputs.is_empty() => Ok(Some((StaticOperation::CantBeBlockedExceptByThreeOrMore, 1))),
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::MayAssignCombatDamageAsUnblocked,
                inputs,
            },
            ..,
        ] if inputs.is_empty() => Ok(Some((StaticOperation::MayAssignCombatDamageAsUnblocked, 1))),
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::CantBeBlockedByGreaterPower,
                inputs,
            },
            ..,
        ] if inputs.is_empty() => Ok(Some((StaticOperation::CantBeBlockedByGreaterPower, 1))),
        [
            Operation::ConstInt { out, value },
            Operation::EmitRestriction {
                kind: RestrictionKind::AdditionalBlockCapacity,
                inputs,
            },
            ..,
        ] if out.value_type == ValueType::Int && inputs.as_slice() == [*out] => {
            let additional = u16::try_from(*value)
                .ok()
                .filter(|additional| *additional > 0)
                .ok_or(StaticProgramError)?;
            Ok(Some((
                StaticOperation::AdditionalBlockCapacity { additional },
                2,
            )))
        }
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::AttacksEachCombatIfAble,
                inputs,
            },
            ..,
        ] if inputs.is_empty() => Ok(Some((StaticOperation::AttacksEachCombatIfAble, 1))),
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::Goaded,
                inputs,
            },
            ..,
        ] if inputs.is_empty() => Ok(Some((StaticOperation::Goaded, 1))),
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::BlocksEachCombatIfAble,
                inputs,
            },
            ..,
        ] if inputs.is_empty() => Ok(Some((StaticOperation::BlocksEachCombatIfAble, 1))),
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::CantAttackSourceController,
                inputs,
            },
            ..,
        ] if inputs.is_empty() => Ok(Some((StaticOperation::CantAttackSourceController, 1))),
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::CantAttackSourceControllerOrPlaneswalkers,
                inputs,
            },
            ..,
        ] if inputs.is_empty() => Ok(Some((
            StaticOperation::CantAttackSourceControllerOrPlaneswalkers,
            1,
        ))),
        [
            Operation::ConstInt { out, value },
            Operation::EmitRestriction {
                kind: RestrictionKind::AllowControllerIgnoreAttachedRestrictions,
                inputs,
            },
            ..,
        ] if out.value_type == ValueType::Int && inputs.as_slice() == [*out] => {
            let sacrifice = match *value {
                0 => false,
                1 => true,
                _ => return Err(StaticProgramError),
            };
            Ok(Some((
                StaticOperation::AllowControllerIgnoreAttachedRestrictions { sacrifice },
                2,
            )))
        }
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::CantBeTargetedBySpellsUnlessAttackedOrBlocked,
                inputs,
            },
            ..,
        ] if inputs.is_empty() => Ok(Some((
            StaticOperation::CantBeTargetedBySpellsUnlessAttackedOrBlocked,
            1,
        ))),
        [Operation::EmitRestriction { kind, inputs }, ..]
            if inputs.is_empty() && *kind == RestrictionKind::CantActivateAbilities =>
        {
            Ok(Some((StaticOperation::CantActivateAbilities, 1)))
        }
        [Operation::EmitRestriction { kind, inputs }, ..]
            if inputs.is_empty()
                && *kind == RestrictionKind::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent =>
        {
            Ok(Some((
                StaticOperation::CantBeBlockedUnlessAttackingOwnerOrOwnersPermanent,
                1,
            )))
        }
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::LethalDamageUsesPower,
                inputs,
            },
            ..,
        ] if inputs.is_empty() => Ok(Some((StaticOperation::LethalDamageUsesPower, 1))),
        [Operation::EmitRestriction { kind, inputs }, ..]
            if inputs.is_empty() && *kind == RestrictionKind::AssignCombatDamageUsingToughness =>
        {
            Ok(Some((StaticOperation::AssignCombatDamageUsingToughness, 1)))
        }
        [Operation::EmitRestriction { kind, inputs }, ..]
            if inputs.is_empty()
                && *kind == RestrictionKind::AttacksAttachedControllerEachCombatIfAble =>
        {
            Ok(Some((
                StaticOperation::AttacksAttachedControllerEachCombatIfAble,
                1,
            )))
        }
        [
            Operation::ConstInt {
                out: minimum_power_register,
                value: minimum_power,
            },
            Operation::EmitRestriction { kind, inputs },
            ..,
        ] if *minimum_power == i64::MIN
            && *kind == RestrictionKind::CantBlockAttackerPowerAtLeast
            && inputs.as_slice() == [*minimum_power_register] =>
        {
            Ok(Some((StaticOperation::CantBlock, 2)))
        }
        [
            Operation::ConstInt {
                out: cost_register,
                value: generic_cost,
            },
            Operation::EmitRestriction {
                kind:
                    kind @ (RestrictionKind::CantAttackSourceControllerUnlessPaid
                    | RestrictionKind::CantAttackSourceControllerOrPlaneswalkersUnlessPaid
                    | RestrictionKind::CantAttackSourceControllersPlaneswalkersUnlessPaid),
                inputs,
            },
            ..,
        ] if cost_register.value_type == ValueType::Int
            && inputs.as_slice() == [*cost_register] =>
        {
            Ok(Some((
                StaticOperation::CantAttackSourceControllerUnlessPaid {
                    generic_cost: u32::try_from(*generic_cost).map_err(|_| StaticProgramError)?,
                    player: *kind
                        != RestrictionKind::CantAttackSourceControllersPlaneswalkersUnlessPaid,
                    planeswalkers: *kind != RestrictionKind::CantAttackSourceControllerUnlessPaid,
                },
                2,
            )))
        }
        [
            Operation::ConstInt {
                out: cost_register,
                value: amount,
            },
            Operation::ConstInt {
                out: unit_register,
                value: unit,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::CantBlockSourceControllersCreaturesUnlessPaid,
                inputs,
            },
            ..,
        ] if cost_register.value_type == ValueType::Int
            && unit_register.value_type == ValueType::Int
            && inputs.as_slice() == [*cost_register, *unit_register] =>
        {
            Ok(Some((
                StaticOperation::CantBlockSourceControllerUnlessPaid {
                    amount: u32::try_from(*amount).map_err(|_| StaticProgramError)?,
                    unit: u8::try_from(*unit)
                        .ok()
                        .and_then(vizier_rules::CombatCostUnit::from_tag)
                        .ok_or(StaticProgramError)?,
                },
                3,
            )))
        }
        [
            Operation::ConstInt {
                out: cost_register,
                value: generic_cost,
            },
            Operation::EmitRestriction {
                kind:
                    kind @ (RestrictionKind::CantAttackUnlessControllerPays
                    | RestrictionKind::CantBlockUnlessControllerPays),
                inputs,
            },
            ..,
        ] if cost_register.value_type == ValueType::Int
            && inputs.as_slice() == [*cost_register] =>
        {
            Ok(Some((
                if *kind == RestrictionKind::CantBlockUnlessControllerPays {
                    StaticOperation::CantBlockUnlessControllerPays {
                        generic_cost: u32::try_from(*generic_cost)
                            .map_err(|_| StaticProgramError)?,
                    }
                } else {
                    StaticOperation::CantAttackUnlessControllerPays {
                        generic_cost: u32::try_from(*generic_cost)
                            .map_err(|_| StaticProgramError)?,
                    }
                },
                2,
            )))
        }
        [
            Operation::ConstInt {
                out: permanent_types_register,
                value: permanent_types,
            },
            Operation::ConstInt {
                out: color_register,
                value: color,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::BlockableOnlyByPermanentTypesOrColor,
                inputs,
            },
            ..,
        ] if inputs.as_slice() == [*permanent_types_register, *color_register] => Ok(Some((
            StaticOperation::BlockableOnlyByPermanentTypesOrColor {
                permanent_types: permanent_types_from_mask(*permanent_types)?,
                color: super::color_from_runtime_bit(*color)?,
            },
            3,
        ))),
        [
            Operation::ConstInt {
                out: minimum_power_register,
                value: minimum_power,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::CantBeBlockedByBlockerPowerAtLeast,
                inputs,
            },
            ..,
        ] if minimum_power_register.value_type == ValueType::Int
            && inputs.as_slice() == [*minimum_power_register] =>
        {
            Ok(Some((
                StaticOperation::CantBeBlockedByBlockerPowerAtLeast {
                    minimum_power: *minimum_power,
                },
                2,
            )))
        }
        [
            Operation::ConstInt {
                out: minimum_power_register,
                value: minimum_power,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand,
                inputs,
            },
            ..,
        ] if minimum_power_register.value_type == ValueType::Int
            && inputs.as_slice() == [*minimum_power_register] =>
        {
            Ok(Some((
                StaticOperation::CantBeBlockedByPowerAtLeastIfDefenderControlsSnowLand {
                    minimum_power: *minimum_power,
                },
                2,
            )))
        }
        _ => Ok(None),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use vizier_rules::Register;

    #[test]
    fn lethal_damage_uses_power_decodes_only_without_operands() {
        let operation = |inputs| Operation::EmitRestriction {
            kind: RestrictionKind::LethalDamageUsesPower,
            inputs,
        };
        assert_eq!(
            decode(&[operation(vec![])]),
            Ok(Some((StaticOperation::LethalDamageUsesPower, 1)))
        );
        assert!(
            decode(&[operation(vec![Register::new(0, ValueType::Int)])])
                .map_or(true, |decoded| decoded.is_none())
        );
    }

    #[test]
    fn selected_max_one_blocker_decodes_only_without_operands() {
        let operation = |inputs| Operation::EmitRestriction {
            kind: RestrictionKind::CantBeBlockedByMoreThanOne,
            inputs,
        };
        assert_eq!(
            decode(&[operation(vec![])]),
            Ok(Some((StaticOperation::CantBeBlockedByMoreThanOne, 1)))
        );
        assert!(
            decode(&[operation(vec![Register::new(0, ValueType::Int)])])
                .map_or(true, |decoded| decoded.is_none())
        );
    }

    pub(crate) fn ignore_permissions_decode_only_known_cost_tags() {
        for value in [-1, 0, 1, 2] {
            let cost = Register::new(0, ValueType::Int);
            let operations = [
                Operation::ConstInt { out: cost, value },
                Operation::EmitRestriction {
                    kind: RestrictionKind::AllowControllerIgnoreAttachedRestrictions,
                    inputs: vec![cost],
                },
            ];
            let decoded = decode(&operations);
            if value == 0 || value == 1 {
                assert_eq!(
                    decoded,
                    Ok(Some((
                        StaticOperation::AllowControllerIgnoreAttachedRestrictions {
                            sacrifice: value == 1,
                        },
                        2
                    )))
                );
            } else {
                assert_eq!(decoded, Err(StaticProgramError));
            }
        }
    }
}
