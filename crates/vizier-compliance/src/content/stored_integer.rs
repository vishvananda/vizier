use vizier_content_magic::{
    AbilityAst, AbilityZone, CharacteristicCount, CharacteristicExpression, EffectDuration,
    EffectRecipient, EffectSpec, SourceTapCondition, StructuredAbility, TriggerControllerScope,
    TriggerEventKind, TriggerSpec, TriggerStep, TriggerSubject, ZoneChangeReasonFilter,
};
use vizier_protocol::vizier::test::compliance::v1 as proto;

use super::{ability_ordinal, boolean_operand, integer_operand, rule_key_operand};
use crate::ComplianceError;

const MAX_EXPRESSION_DEPTH: usize = 16;

pub(super) fn static_ability(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    let ast = match operation.operation_key.as_str() {
        "enters_choose_stored_integer" => {
            let [slot, minimum, maximum] = operation.operands.as_slice() else {
                return Err(ComplianceError::invalid(
                    "stored entry choice requires slot, minimum, and maximum",
                ));
            };
            let (slot, minimum, maximum) = bounds(slot, minimum, maximum)?;
            static_ast(
                EffectSpec::Primitive(vizier_content_magic::EffectPrimitive::ChooseStoredInteger {
                    timing: vizier_content_magic::StoredIntegerTiming::Entry,
                    recipient: vizier_content_magic::EffectRecipient::Source,
                    slot,
                    minimum,
                    maximum,
                    optional: false,
                }),
                vec![AbilityZone::Battlefield],
            )
        }
        "static_define_power_toughness" => {
            let mut operands = operation.operands.as_slice();
            take_key(&mut operands, "power")?;
            let power = parse_axis(&mut operands, 0)?;
            take_key(&mut operands, "toughness")?;
            let toughness = parse_axis(&mut operands, 0)?;
            if !operands.is_empty() || (power.is_none() && toughness.is_none()) {
                return Err(ComplianceError::invalid(
                    "characteristic definition requires at least one complete axis",
                ));
            }
            static_ast(
                EffectSpec::Primitive(
                    vizier_content_magic::EffectPrimitive::DefineCharacteristics {
                        definitions: vizier_content_magic::CharacteristicValues {
                            values: [power, toughness],
                            keys: std::marker::PhantomData,
                        },
                    },
                ),
                vec![AbilityZone::Any],
            )
        }
        _ => return Ok(None),
    };
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast,
    }))
}

pub(super) fn trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "upkeep_choose_stored_integer" {
        return Ok(None);
    }
    let [slot, minimum, maximum, optional] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "stored upkeep choice requires slot, minimum, maximum, and optional",
        ));
    };
    let (slot, minimum, maximum) = bounds(slot, minimum, maximum)?;
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::StepOrPhase,
                step: Some(TriggerStep::Upkeep),
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
                activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(
                vizier_content_magic::EffectPrimitive::ChooseStoredInteger {
                    timing: vizier_content_magic::StoredIntegerTiming::Resolution,
                    recipient: EffectRecipient::Source,
                    slot,
                    minimum,
                    maximum,
                    optional: boolean_operand(optional)?,
                },
            )],
            duration: None,
        },
    }))
}

fn static_ast(effect: EffectSpec, active_zones: Vec<AbilityZone>) -> AbilityAst {
    AbilityAst::StaticEffects {
        active_zones,
        effects: vec![effect],
        duration: Some(EffectDuration::WhileSource),
    }
}

fn bounds(
    slot: &proto::Value,
    minimum: &proto::Value,
    maximum: &proto::Value,
) -> Result<(u16, i64, i64), ComplianceError> {
    let slot = u16::try_from(integer_operand(slot)?)
        .map_err(|_| ComplianceError::invalid("stored integer slot is out of range"))?;
    let minimum = integer_operand(minimum)?;
    let maximum = integer_operand(maximum)?;
    if minimum > maximum {
        return Err(ComplianceError::invalid(
            "stored integer minimum exceeds maximum",
        ));
    }
    Ok((slot, minimum, maximum))
}

fn parse_axis(
    operands: &mut &[proto::Value],
    depth: usize,
) -> Result<Option<CharacteristicExpression>, ComplianceError> {
    if operands.first().and_then(rule_key_operand) == Some("none") {
        *operands = &operands[1..];
        return Ok(None);
    }
    parse_expression(operands, depth).map(Some)
}

fn parse_expression(
    operands: &mut &[proto::Value],
    depth: usize,
) -> Result<CharacteristicExpression, ComplianceError> {
    if depth >= MAX_EXPRESSION_DEPTH {
        return Err(ComplianceError::invalid(
            "characteristic expression exceeds the depth limit",
        ));
    }
    let operator = operands
        .first()
        .and_then(rule_key_operand)
        .ok_or_else(|| ComplianceError::invalid("characteristic expression operator is missing"))?;
    *operands = &operands[1..];
    match operator {
        "constant" => Ok(CharacteristicExpression::Constant(take_integer(operands)?)),
        "count" => Ok(CharacteristicExpression::Count(parse_count(
            take_rule_key(operands)?,
        )?)),
        "stored_integer" => {
            let slot = u16::try_from(take_integer(operands)?)
                .map_err(|_| ComplianceError::invalid("stored integer slot is out of range"))?;
            let default = take_integer(operands)?;
            Ok(CharacteristicExpression::StoredInteger { slot, default })
        }
        "add" | "subtract" => {
            let left = Box::new(parse_expression(operands, depth + 1)?);
            let right = Box::new(parse_expression(operands, depth + 1)?);
            Ok(if operator == "add" {
                CharacteristicExpression::Add(left, right)
            } else {
                CharacteristicExpression::Subtract(left, right)
            })
        }
        _ => Err(ComplianceError::invalid(
            "characteristic expression operator is unsupported",
        )),
    }
}

fn parse_count(value: &str) -> Result<CharacteristicCount, ComplianceError> {
    match value {
        "battlefield_creatures_named_source" => {
            Ok(CharacteristicCount::BattlefieldCreaturesNamedSource)
        }
        "source_controller_non_wall_creatures" => {
            Ok(CharacteristicCount::SourceControllerNonWallCreatures)
        }
        "source_controller_swamps" => Ok(CharacteristicCount::SourceControllerSwamps),
        "source_controller_or_attacking_defender_forests" => {
            Ok(CharacteristicCount::SourceControllerOrAttackingDefenderForests)
        }
        "opponents_artifacts" => Ok(CharacteristicCount::OpponentsArtifacts),
        _ => Err(ComplianceError::invalid(
            "characteristic count selector is unsupported",
        )),
    }
}

fn take_key(operands: &mut &[proto::Value], expected: &str) -> Result<(), ComplianceError> {
    if take_rule_key(operands)? != expected {
        return Err(ComplianceError::invalid(format!(
            "expected characteristic axis {expected}",
        )));
    }
    Ok(())
}

fn take_rule_key<'a>(operands: &mut &'a [proto::Value]) -> Result<&'a str, ComplianceError> {
    let Some((value, remaining)) = operands.split_first() else {
        return Err(ComplianceError::invalid("typed operand is missing"));
    };
    let value = rule_key_operand(value)
        .ok_or_else(|| ComplianceError::invalid("typed rule-key operand is required"))?;
    *operands = remaining;
    Ok(value)
}

fn take_integer(operands: &mut &[proto::Value]) -> Result<i64, ComplianceError> {
    let Some((value, remaining)) = operands.split_first() else {
        return Err(ComplianceError::invalid("integer operand is missing"));
    };
    let value = integer_operand(value)?;
    *operands = remaining;
    Ok(value)
}
