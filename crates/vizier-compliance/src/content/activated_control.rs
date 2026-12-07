use super::{
    AbilityAst, ComplianceError, DurationCharacteristic, DurationComparison, DurationCondition,
    DurationObject, DurationPlayer, EffectDuration, EffectPlayer, EffectRecipient, EffectSpec,
    PermanentType, TargetChooser, TargetSpec, TargetSpecPredicate, activated_effects,
    ordinary_activation, proto, rule_key_operand,
};

pub(super) fn gain_control(
    mana_cost: vizier_content_magic::ManaCostExpr,
    taps_source: bool,
    operands: &[proto::Value],
) -> Result<AbilityAst, ComplianceError> {
    let Some(duration_index) = operands
        .iter()
        .position(|operand| rule_key_operand(operand) == Some("duration_all"))
    else {
        return Err(ComplianceError::invalid(
            "gain-control ability requires duration_all",
        ));
    };
    let predicate = match &operands[..duration_index] {
        [card_type] if rule_key_operand(card_type) == Some("artifact") => {
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Artifact])
        }
        [card_type] if rule_key_operand(card_type) == Some("creature") => {
            TargetSpecPredicate::PermanentTypes(vec![PermanentType::Creature])
        }
        [card_type, comparison]
            if rule_key_operand(card_type) == Some("creature")
                && rule_key_operand(comparison) == Some("target_power_at_most_source_power") =>
        {
            TargetSpecPredicate::PermanentCharacteristics {
                required_types: vec![PermanentType::Creature],
                required_supertypes: Vec::new(),
                required_subtypes: Vec::new(),
                required_keywords: Vec::new(),
                required_colors: Vec::new(),
                excluded_types: Vec::new(),
                excluded_colors: Vec::new(),
                excluded_supertypes: Vec::new(),
                excluded_subtypes: Vec::new(),
                excluded_keywords: Vec::new(),
                controller: vizier_content_magic::TargetSpecControllerRelation::Any,
                owner: vizier_content_magic::TargetSpecOwnerRelation::Any,
                nontoken: false,
                attacking: None,
                exclude_source: false,
                comparisons: vec![vizier_content_magic::TargetSpecCharacteristicComparison {
                    target: vizier_content_magic::TargetSpecCharacteristic::Power,
                    comparison: vizier_content_magic::TargetSpecComparison::LessThanOrEqual,
                    source: vizier_content_magic::TargetSpecCharacteristic::Power,
                }],
            }
        }
        _ => {
            return Err(ComplianceError::unsupported(
                "gain-control target is outside the typed fixture vocabulary",
            ));
        }
    };
    let mut conditions = operands[duration_index + 1..]
        .iter()
        .map(|operand| match rule_key_operand(operand) {
            Some("source_is_tapped") => Ok(DurationCondition::ObjectIsTapped {
                object: DurationObject::Source,
            }),
            Some("source_controlled_by_effect_controller") => {
                Ok(DurationCondition::ObjectControlledBy {
                    object: DurationObject::Source,
                    player: DurationPlayer::EffectController,
                })
            }
            Some("affected_power_at_most_source_power") => {
                Ok(DurationCondition::CompareCharacteristics {
                    left_object: DurationObject::Affected,
                    left: DurationCharacteristic::Power,
                    comparison: DurationComparison::LessThanOrEqual,
                    right_object: DurationObject::Source,
                    right: DurationCharacteristic::Power,
                })
            }
            _ => Err(ComplianceError::unsupported(
                "gain-control duration condition is outside the typed fixture vocabulary",
            )),
        })
        .collect::<Result<Vec<_>, _>>()?;
    conditions.sort_unstable();
    if conditions.is_empty() || conditions.windows(2).any(|pair| pair[0] == pair[1]) {
        return Err(ComplianceError::invalid(
            "gain-control duration conditions must be unique",
        ));
    }
    Ok(activated_effects(
        ordinary_activation(mana_cost, taps_source),
        vec![TargetSpec {
            count_binding: vizier_content_magic::TargetCountBinding::Fixed,
            minimum: 1,
            maximum: 1,
            predicate,
            distinct: true,
            chooser: TargetChooser::AbilityController,
        }],
        vec![EffectSpec::SetController {
            recipient: EffectRecipient::Target,
            controller: EffectPlayer::AbilityController,
        }],
        Some(EffectDuration::WhileConditions(conditions)),
    ))
}
