use vizier_content_magic::{
    AbilityAst, CounterKind, EffectSpec, SourceTapCondition, StructuredAbility,
    TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerStep, TriggerSubject,
};

use super::{ability_ordinal, positive_i64_operand, proto, rule_key_operand};
use crate::ComplianceError;

pub(super) fn trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    match (
        operation.operation_key.as_str(),
        operation.operands.as_slice(),
    ) {
        ("controller_damage_add_source_counters", [counter]) => {
            require_vitality(counter)?;
            Ok(Some(StructuredAbility {
                face_index: 0,
                ordinal: ability_ordinal(index)?,
                ast: AbilityAst::TriggeredEffects {
                    trigger: Box::new(TriggerSpec {
                        event: TriggerEventKind::Damage,
                        step: None,
                        source_tap_condition: SourceTapCondition::Any,
                        additional_events: Vec::new(),
                        activation_cost_filter:
                            vizier_content_magic::TriggerActivationCostFilter::Any,
                        activation_kind_filter:
                            vizier_content_magic::TriggerActivationKindFilter::Any,
                        observation_condition: None,
                        intervening_condition: None,
                        from_zone: None,
                        to_zone: None,
                        zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
                        object_filter: None,
                        controller_scope: TriggerControllerScope::Any,
                        exclude_source: false,
                        subject: TriggerSubject::DamageRecipientController,
                        resolution_payment: None,
                        resolution_sacrifice: None,
                    }),
                    active_zones: vec![vizier_content_magic::AbilityZone::Battlefield],
                    targets: Vec::new(),
                    mode_choice: None,
                    effects: vec![EffectSpec::AddSourceCountersEqualToCapturedDamage {
                        counter: CounterKind::Vitality,
                    }],
                    duration: None,
                },
            }))
        }
        ("upkeep_optional_remove_source_counter_gain_life", [counter, amount]) => {
            require_vitality(counter)?;
            Ok(Some(StructuredAbility {
                face_index: 0,
                ordinal: ability_ordinal(index)?,
                ast: AbilityAst::TriggeredEffects {
                    trigger: Box::new(TriggerSpec {
                        event: TriggerEventKind::StepOrPhase,
                        step: Some(TriggerStep::Upkeep),
                        source_tap_condition: SourceTapCondition::Any,
                        additional_events: Vec::new(),
                        activation_cost_filter:
                            vizier_content_magic::TriggerActivationCostFilter::Any,
                        activation_kind_filter:
                            vizier_content_magic::TriggerActivationKindFilter::Any,
                        observation_condition: None,
                        intervening_condition: None,
                        from_zone: None,
                        to_zone: None,
                        zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
                        object_filter: None,
                        controller_scope: TriggerControllerScope::SourceController,
                        exclude_source: false,
                        subject: TriggerSubject::Any,
                        resolution_payment: Some(vizier_content_magic::ResolutionPaymentSpec {
                            cost: vizier_content_magic::ResolutionPaymentCostSpec::SourceCounters {
                                counter: CounterKind::Vitality,
                                amount: vizier_content_magic::ResolutionNumberExpression::Constant(
                                    1,
                                ),
                            },
                            payer: vizier_content_magic::TriggerPlayer::AbilityController,
                            effect_on: vizier_content_magic::ResolutionPaymentOutcome::Paid,
                            repetition: vizier_content_magic::ResolutionPaymentRepetition::Once,
                            preparation_effects: Vec::new(),
                            alternate_effects: Vec::new(),
                        }),
                        resolution_sacrifice: None,
                    }),
                    active_zones: vec![vizier_content_magic::AbilityZone::Battlefield],
                    targets: Vec::new(),
                    mode_choice: None,
                    effects: vec![EffectSpec::TriggerPlayerChange {
                        effect: vizier_content_magic::TriggerEffect::GainLife {
                            player: vizier_content_magic::TriggerPlayer::AbilityController,
                            amount: positive_i64_operand(amount, "local optional life gain")?,
                        },
                    }],
                    duration: None,
                },
            }))
        }
        ("controller_damage_add_source_counters", _) => Err(ComplianceError::invalid(
            "local controller-damage trigger requires one counter kind",
        )),
        ("upkeep_optional_remove_source_counter_gain_life", _) => Err(ComplianceError::invalid(
            "local optional upkeep trigger requires a counter kind and life amount",
        )),
        _ => Ok(None),
    }
}

fn require_vitality(operand: &proto::Value) -> Result<(), ComplianceError> {
    if rule_key_operand(operand) == Some("vitality") {
        Ok(())
    } else {
        Err(ComplianceError::unsupported(
            "local Living Artifact trigger counter is unsupported",
        ))
    }
}
