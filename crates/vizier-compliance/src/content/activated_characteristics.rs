use vizier_content_magic::{
    AbilityAst, ActivationTiming, BasePowerToughnessValue, CounterChangeAmount, CounterKind,
    EffectDuration, EffectRecipient, EffectSpec, NumberExpr, TargetSpecPredicate,
};

use super::super::{
    ComplianceError, integer_operand, permanent_type_operand, proto, rule_key_operand,
    target_subtype_operand,
};
use super::{activated_effects, one, ordinary_activation};

pub(super) fn ast(
    mana_cost: vizier_content_magic::ManaCostExpr,
    ability: &proto::AbilityDefinition,
    operands: &[proto::Value],
) -> Result<AbilityAst, ComplianceError> {
    let mut operands = operands.iter();
    let recipient = match operands.next().and_then(rule_key_operand) {
        Some("source") => EffectRecipient::Source,
        Some("target") => EffectRecipient::Target,
        _ => {
            return Err(ComplianceError::invalid(
                "local characteristic change requires a source or target recipient",
            ));
        }
    };
    let targets = if recipient == EffectRecipient::Target {
        let required = permanent_type_operand(operands.next().ok_or_else(|| {
            ComplianceError::invalid("target characteristic change requires a permanent type")
        })?)?;
        if operands.next().and_then(rule_key_operand) != Some("excluding") {
            return Err(ComplianceError::invalid(
                "target characteristic change requires an excluded permanent type",
            ));
        }
        let excluded = permanent_type_operand(operands.next().ok_or_else(|| {
            ComplianceError::invalid(
                "target characteristic change requires an excluded permanent type",
            )
        })?)?;
        vec![one(target_characteristics(required, excluded))]
    } else {
        Vec::new()
    };

    let counter_change =
        if operands.as_slice().first().and_then(rule_key_operand) == Some("counter") {
            operands.next();
            let counter = match operands.next().and_then(rule_key_operand) {
                Some("plus_one_plus_one") => CounterKind::PlusOnePlusOne,
                _ => {
                    return Err(ComplianceError::invalid(
                        "characteristic counter axis requires a registered counter kind",
                    ));
                }
            };
            let amount = integer_operand(operands.next().ok_or_else(|| {
                ComplianceError::invalid("characteristic counter axis requires an amount")
            })?)?;
            if recipient != EffectRecipient::Target || amount <= 0 {
                return Err(ComplianceError::invalid(
                    "characteristic counter axis requires a target and a positive amount",
                ));
            }
            Some(EffectSpec::Primitive(
                vizier_content_magic::EffectPrimitive::ChangeObjectCounters {
                    optional: false,
                    counter: Some(counter),
                    amount: CounterChangeAmount::Fixed(amount),
                    recipient,
                },
            ))
        } else {
            None
        };

    if operands.next().and_then(rule_key_operand) != Some("card_types") {
        return Err(ComplianceError::invalid(
            "characteristic change requires an explicit card_types axis",
        ));
    }
    let mut card_types = Vec::new();
    while matches!(
        operands
            .as_slice()
            .first()
            .and_then(|value| value.kind.as_ref()),
        Some(proto::value::Kind::CardType(_))
    ) {
        card_types.push(permanent_type_operand(
            operands.next().expect("card-type operand exists"),
        )?);
    }
    card_types.sort_unstable();
    let original_count = card_types.len();
    card_types.dedup();
    if card_types.is_empty() || card_types.len() != original_count {
        return Err(ComplianceError::invalid(
            "characteristic card types must be nonempty and unique",
        ));
    }
    let subtype = if operands.as_slice().first().and_then(rule_key_operand) == Some("subtype") {
        operands.next();
        Some(target_subtype_operand(operands.next().ok_or_else(
            || ComplianceError::invalid("characteristic subtype axis requires a subtype"),
        )?)?)
    } else {
        None
    };
    let type_change = match operands.next().and_then(rule_key_operand) {
        Some("replace_types") => vizier_content_magic::CardTypeChangeMode::Replace,
        Some("retain_types") => vizier_content_magic::CardTypeChangeMode::RetainExisting,
        _ => {
            return Err(ComplianceError::invalid(
                "characteristic type axis requires replace_types or retain_types",
            ));
        }
    };

    let power_toughness =
        if operands.as_slice().first().and_then(rule_key_operand) == Some("power_toughness") {
            operands.next();
            match operands.next().and_then(rule_key_operand) {
                Some("fixed") => {
                    let power = integer_operand(operands.next().ok_or_else(|| {
                        ComplianceError::invalid("fixed base power is required")
                    })?)?;
                    let toughness = integer_operand(operands.next().ok_or_else(|| {
                        ComplianceError::invalid("fixed base toughness is required")
                    })?)?;
                    Some(EffectSpec::Primitive(
                        vizier_content_magic::EffectPrimitive::SetBaseCharacteristics {
                            value: BasePowerToughnessValue::Fixed {
                                power: NumberExpr::Constant(power),
                                toughness: Some(NumberExpr::Constant(toughness)),
                            },
                            recipient,
                        },
                    ))
                }
                Some("mana_value") => Some(EffectSpec::Primitive(
                    vizier_content_magic::EffectPrimitive::SetBaseCharacteristics {
                        value: BasePowerToughnessValue::RecipientManaValue,
                        recipient,
                    },
                )),
                _ => {
                    return Err(ComplianceError::invalid(
                        "power_toughness axis requires fixed or mana_value",
                    ));
                }
            }
        } else {
            None
        };

    if operands.next().and_then(rule_key_operand) != Some("duration") {
        return Err(ComplianceError::invalid(
            "characteristic change requires a duration",
        ));
    }
    let duration = match operands.next().and_then(rule_key_operand) {
        Some("end_of_turn") => EffectDuration::UntilEndOfTurn,
        Some("end_of_combat") => EffectDuration::UntilEndOfCombat,
        Some("next_upkeep") => EffectDuration::UntilNextStep {
            player: vizier_content_magic::DurationPlayer::EffectController,
            step: vizier_content_magic::DurationStep::Upkeep,
        },
        Some("permanent") => EffectDuration::Permanent,
        _ => {
            return Err(ComplianceError::invalid(
                "unsupported characteristic duration",
            ));
        }
    };
    let timing = match operands.next().and_then(rule_key_operand) {
        Some("any") => ActivationTiming::Any,
        Some("combat") => ActivationTiming::Combat,
        _ => {
            return Err(ComplianceError::invalid(
                "unsupported characteristic activation timing",
            ));
        }
    };
    if operands.next().is_some() {
        return Err(ComplianceError::invalid(
            "unexpected characteristic operation operand",
        ));
    }

    let mut effects = Vec::new();
    effects.extend(counter_change);
    effects.push(EffectSpec::ChangeCardTypes {
        recipient,
        card_types,
        subtype,
        type_change,
    });
    effects.extend(power_toughness);
    let mut activation = ordinary_activation(mana_cost, ability.taps_source);
    activation.source_disposition = if ability.sacrifices_source {
        vizier_content_magic::ActivationSourceDisposition::Sacrifice
    } else {
        vizier_content_magic::ActivationSourceDisposition::None
    };
    activation.timing = timing;
    let mut ast = activated_effects(activation, targets, effects, Some(duration));
    if let AbilityAst::ActivatedEffects {
        additional_costs, ..
    } = &mut ast
    {
        *additional_costs = super::activated_additional_costs(ability)?;
    }
    Ok(ast)
}

fn target_characteristics(
    required: vizier_content_magic::PermanentType,
    excluded: vizier_content_magic::PermanentType,
) -> TargetSpecPredicate {
    TargetSpecPredicate::PermanentCharacteristics {
        required_types: vec![required],
        required_supertypes: Vec::new(),
        required_subtypes: Vec::new(),
        required_keywords: Vec::new(),
        required_colors: Vec::new(),
        excluded_types: vec![excluded],
        excluded_colors: Vec::new(),
        excluded_supertypes: Vec::new(),
        excluded_subtypes: Vec::new(),
        excluded_keywords: Vec::new(),
        controller: vizier_content_magic::TargetSpecControllerRelation::Any,
        owner: vizier_content_magic::TargetSpecOwnerRelation::Any,
        nontoken: false,
        attacking: None,
        exclude_source: false,
        comparisons: Vec::new(),
    }
}
