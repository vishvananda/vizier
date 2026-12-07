use vizier_content_magic::{
    AbilityAst, BlockerRestrictionSpec, EffectSpec, PermanentType, SourceTapCondition,
    StructuredAbility, UntapRestrictionSubject,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{basic_land, color_operand, permanent_type_operand, target_subtype_operand};
use crate::ComplianceError;
use crate::content_support::{
    ability_ordinal, composed_static, integer_operand, named_subtype_operand, rule_key_operand,
};

pub(super) fn structured(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ast = match operation.operation_key.as_str() {
        "static_can_block_any_number" | "static_must_be_blocked_by_all_flying" => {
            if !operation.operands.is_empty() {
                return Err(ComplianceError::invalid(
                    "local blocking ability takes no operands",
                ));
            }
            let effect = if operation.operation_key == "static_can_block_any_number" {
                EffectSpec::CanBlockAnyNumber
            } else {
                flying_blocking_requirement()
            };
            composed_static(effect)
        }
        "static_additional_block_capacity" => {
            let [additional] = operation.operands.as_slice() else {
                return Err(ComplianceError::invalid(
                    "local static additional block capacity requires one amount",
                ));
            };
            let additional = integer_operand(additional)?;
            composed_static(EffectSpec::StaticAdditionalBlockCapacity(
                u16::try_from(additional)
                    .ok()
                    .filter(|additional| *additional > 0)
                    .ok_or_else(|| {
                        ComplianceError::invalid(
                            "local static additional block capacity must be positive",
                        )
                    })?,
            ))
        }
        "static_cant_block_power_at_least" => {
            let [minimum_power] = operation.operands.as_slice() else {
                return Err(ComplianceError::invalid(
                    "local static blocking restriction requires one power threshold",
                ));
            };
            composed_static(EffectSpec::StaticBlockPowerRestriction(
                vizier_content_magic::BlockPowerRestriction::MinimumPower(integer_operand(
                    minimum_power,
                )?),
            ))
        }
        "static_cant_block_color_power_at_least" => {
            let [color, minimum_power] = operation.operands.as_slice() else {
                return Err(ComplianceError::invalid(
                    "local static color blocking restriction requires a color and power threshold",
                ));
            };
            composed_static(EffectSpec::StaticBlockPowerRestriction(
                vizier_content_magic::BlockPowerRestriction::MinimumPowerForColor {
                    color: color_operand(color)?,
                    minimum_power: integer_operand(minimum_power)?,
                },
            ))
        }
        "static_attack_unless_defender_controls_basic_land" => {
            let [land_type] = operation.operands.as_slice() else {
                return Err(ComplianceError::invalid(
                    "local attack restriction requires one basic land type",
                ));
            };
            composed_static(EffectSpec::StaticAttackUnlessDefenderControlsBasicLand(
                basic_land::operand(land_type)?,
            ))
        }
        "static_attacks_each_combat_if_able" if operation.operands.is_empty() => {
            composed_static(EffectSpec::StaticAttacksEachCombatIfAble)
        }
        "static_cant_be_blocked_by_subtype" => {
            let [subtype] = operation.operands.as_slice() else {
                return Err(ComplianceError::invalid(
                    "local blocking prohibition requires one subtype",
                ));
            };
            if target_subtype_operand(subtype)? != "Wall" {
                return Err(ComplianceError::unsupported(
                    "local blocking prohibition currently supports only Walls",
                ));
            }
            composed_static(EffectSpec::StaticCantBeBlockedByWalls(
                vizier_content_magic::BlockProhibition::Walls,
            ))
        }
        "static_cant_be_blocked_by_permanent_types" => {
            let (permanent_type_operands, selector) = match operation.operands.split_last() {
                Some((last, remaining)) if rule_key_operand(last) == Some("attached_creature") => (
                    remaining,
                    Some(super::static_ability::attached_creature_selector(Vec::new())),
                ),
                _ => (operation.operands.as_slice(), None),
            };
            let mut permanent_types = permanent_type_operands
                .iter()
                .map(permanent_type_operand)
                .collect::<Result<Vec<_>, _>>()?;
            permanent_types.sort_by_key(|value| value.runtime_bit());
            permanent_types.dedup();
            if permanent_types.is_empty() {
                return Err(ComplianceError::invalid(
                    "local blocking prohibition requires at least one permanent type",
                ));
            }
            match selector {
                None => composed_static(EffectSpec::StaticCantBeBlockedByPermanentTypes {
                    restriction: BlockerRestrictionSpec::PermanentTypes(permanent_types),
                }),
                Some(selector) => composed_static(EffectSpec::StaticSelectedPermanentEffects {
                    selector,
                    effects: vec![
                        vizier_content_magic::StaticPermanentEffect::RestrictBlockersByPermanentTypes(
                            permanent_types,
                        ),
                    ],
                }),
            }
        }
        "static_cant_be_targeted_by_permanent_types" => {
            let [origin, permanent_types @ .., subject] = operation.operands.as_slice() else {
                return Err(ComplianceError::invalid(
                    "targeting restriction requires origin, source types, and subject",
                ));
            };
            let origin = match rule_key_operand(origin) {
                Some("spells") => vizier_content_magic::StaticTargetingOrigin::Spell,
                Some("abilities") => vizier_content_magic::StaticTargetingOrigin::Ability,
                Some("spells_or_abilities") => {
                    vizier_content_magic::StaticTargetingOrigin::SpellOrAbility
                }
                _ => {
                    return Err(ComplianceError::invalid(
                        "targeting restriction origin is unsupported",
                    ));
                }
            };
            if rule_key_operand(subject) != Some("attached_creature") {
                return Err(ComplianceError::invalid(
                    "targeting restriction subject is unsupported",
                ));
            }
            let mut permanent_types = permanent_types
                .iter()
                .map(permanent_type_operand)
                .collect::<Result<Vec<_>, _>>()?;
            permanent_types.sort_by_key(|value| value.runtime_bit());
            permanent_types.dedup();
            if permanent_types.is_empty() {
                return Err(ComplianceError::invalid(
                    "targeting restriction requires source types",
                ));
            }
            composed_static(EffectSpec::StaticSelectedPermanentEffects {
                selector: super::static_ability::attached_creature_selector(Vec::new()),
                effects: vec![
                    vizier_content_magic::StaticPermanentEffect::RestrictTargetingByPermanentTypes {
                        origin,
                        permanent_types,
                    },
                ],
            })
        }
        "static_landwalk_subtype" => {
            let [subtype] = operation.operands.as_slice() else {
                return Err(ComplianceError::invalid(
                    "local landwalk restriction requires one subtype",
                ));
            };
            composed_static(EffectSpec::StaticLandwalkSubtype {
                subtype: named_subtype_operand(subtype)?,
            })
        }
        "static_landwalk_does_not_apply" if operation.operands.is_empty() => {
            composed_static(EffectSpec::LandwalkDoesNotApply)
        }
        "static_landwalk_does_not_apply" => {
            return Err(ComplianceError::invalid(
                "local global landwalk exception takes no operands",
            ));
        }
        "static_does_not_untap_during_untap_step" => composed_static(
            EffectSpec::StaticUntapRestriction(untap_subject(&operation.operands)?),
        ),
        "static_may_choose_not_to_untap_source" if operation.operands.is_empty() => {
            composed_static(EffectSpec::StaticOptionalSourceUntap)
        }
        "static_untap_maximum" => untap_maximum(&operation.operands)?,
        _ => match intrinsic_blocking(operation) {
            Some(ast) => ast,
            None => return Ok(None),
        },
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast,
    }))
}

/// Parameterless intrinsic blocking restrictions use the same static effect owner as Oracle text.
fn intrinsic_blocking(operation: &proto::TypedOperation) -> Option<AbilityAst> {
    if !operation.operands.is_empty() {
        return None;
    }
    let effect = match operation.operation_key.as_str() {
        "static_can_block_only_flying" => EffectSpec::StaticEffectDiscardMayTopdeck(
            vizier_content_magic::StaticRuleEffect::CanBlockOnlyFlying,
        ),
        "static_cant_block" => EffectSpec::StaticBlockPowerRestriction(
            vizier_content_magic::BlockPowerRestriction::Any,
        ),
        "static_cant_be_blocked" => {
            EffectSpec::StaticCantBeBlockedByWalls(vizier_content_magic::BlockProhibition::All)
        }
        _ => return None,
    };
    Some(composed_static(effect))
}

fn untap_maximum(values: &[proto::Value]) -> Result<AbilityAst, ComplianceError> {
    let [permanent_type, maximum, source_condition] = values else {
        return Err(ComplianceError::invalid(
            "local static untap maximum requires a card type, maximum, and source condition",
        ));
    };
    let permanent_type = match permanent_type.kind.as_ref() {
        Some(proto::value::Kind::CardType(value)) if value == "artifact" => PermanentType::Artifact,
        Some(proto::value::Kind::CardType(value)) if value == "creature" => PermanentType::Creature,
        Some(proto::value::Kind::CardType(value)) if value == "enchantment" => {
            PermanentType::Enchantment
        }
        Some(proto::value::Kind::CardType(value)) if value == "land" => PermanentType::Land,
        _ => {
            return Err(ComplianceError::invalid(
                "local static untap maximum requires a permanent card type",
            ));
        }
    };
    if integer_operand(maximum)? != 1 {
        return Err(ComplianceError::invalid(
            "local static untap maximum currently requires one",
        ));
    }
    let source_tap_condition = match rule_key_operand(source_condition) {
        Some("any") => SourceTapCondition::Any,
        Some("untapped") => SourceTapCondition::Untapped,
        _ => {
            return Err(ComplianceError::invalid(
                "local static untap maximum has an invalid source condition",
            ));
        }
    };
    Ok(composed_static(EffectSpec::StaticUntapMaximum {
        permanent_type,
        maximum: 1,
        source_tap_condition,
    }))
}

fn untap_subject(values: &[proto::Value]) -> Result<UntapRestrictionSubject, ComplianceError> {
    match values {
        [] => Ok(UntapRestrictionSubject::Source),
        [kind] if rule_key_operand(kind) == Some("attached") => {
            Ok(UntapRestrictionSubject::AttachedObject)
        }
        [kind, minimum_power] if rule_key_operand(kind) == Some("creature_power_at_least") => {
            Ok(UntapRestrictionSubject::CreaturePowerAtLeast {
                minimum_power: integer_operand(minimum_power)?,
            })
        }
        [permanent_type, color]
            if matches!(
                permanent_type.kind.as_ref(),
                Some(proto::value::Kind::CardType(_))
            ) && matches!(color.kind.as_ref(), Some(proto::value::Kind::Color(_))) =>
        {
            let permanent_type = match permanent_type.kind.as_ref() {
                Some(proto::value::Kind::CardType(value)) if value == "creature" => {
                    PermanentType::Creature
                }
                Some(proto::value::Kind::CardType(value)) if value == "artifact" => {
                    PermanentType::Artifact
                }
                Some(proto::value::Kind::CardType(value)) if value == "enchantment" => {
                    PermanentType::Enchantment
                }
                Some(proto::value::Kind::CardType(value)) if value == "land" => PermanentType::Land,
                _ => {
                    return Err(ComplianceError::invalid(
                        "local static untap restriction has an invalid permanent type",
                    ));
                }
            };
            let color = color_operand(color)?;
            Ok(UntapRestrictionSubject::PermanentTypeAndColor {
                permanent_type,
                color,
            })
        }
        _ => Err(ComplianceError::invalid(
            "local static untap restriction has an invalid subject",
        )),
    }
}

fn flying_blocking_requirement() -> EffectSpec {
    let mut selector = super::static_ability::attached_creature_selector(Vec::new());
    selector.permanent_types.clear();
    selector.object_relation = vizier_content_magic::StaticObjectRelation::Source;
    EffectSpec::StaticAttachedMustBeBlockedByAllAble {
        selector,
        flying_only: true,
    }
}
