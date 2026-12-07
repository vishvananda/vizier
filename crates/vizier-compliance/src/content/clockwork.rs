use vizier_content_magic::{
    AbilityAst, ActivationTiming, CounterKind, EffectSpec, EntryCounterAmount, ManaCostExpr,
    SourceTapCondition, StructuredAbility, TriggerConditionSpec, TriggerControllerScope,
    TriggerEventKind, TriggerSpec, TriggerStep, TriggerSubject,
};

use super::{ability_ordinal, integer_operand, positive_u32_operand, proto, rule_key_operand};
use crate::ComplianceError;
use crate::content_support::{composed_activated, composed_activation, composed_static};

pub(super) fn activated(
    mana_cost: ManaCostExpr,
    ability: &proto::AbilityDefinition,
    operation: &proto::TypedOperation,
) -> Result<AbilityAst, ComplianceError> {
    let [counter, maximum, timing] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local bounded source-counter activation requires a counter, maximum, and timing",
        ));
    };
    if operation.operation_key == "put_source_counters" {
        if rule_key_operand(counter) != Some("plus_one_plus_one")
            || rule_key_operand(timing) != Some("controller_upkeep")
        {
            return Err(ComplianceError::unsupported(
                "local fixed source-counter activation is unsupported",
            ));
        }
        let mut activation = composed_activation(mana_cost, ability.taps_source);
        activation.timing =
            ActivationTiming::during_step(vizier_content_magic::TriggerStep::Upkeep, true);
        return Ok(composed_activated(
            activation,
            Vec::new(),
            vec![EffectSpec::ChangeSourceCounters {
                counter: CounterKind::PlusOnePlusOne,
                amount: vizier_content_magic::ResolutionNumberExpression::Constant(i64::from(
                    positive_u32_operand(maximum, "local source-counter count")?,
                )),
                maximum: None,
            }],
            None,
        ));
    }
    if rule_key_operand(counter) != Some("plus_one_plus_zero")
        || rule_key_operand(timing) != Some("controller_upkeep")
    {
        return Err(ComplianceError::unsupported(
            "local bounded source-counter activation is unsupported",
        ));
    }
    let mut activation = composed_activation(mana_cost, ability.taps_source);
    activation.timing =
        ActivationTiming::during_step(vizier_content_magic::TriggerStep::Upkeep, true);
    Ok(composed_activated(
        activation,
        Vec::new(),
        vec![EffectSpec::PutSourceCountersUpToActivationX {
            counter: CounterKind::PlusOnePlusZero,
            maximum: positive_u32_operand(maximum, "local source-counter maximum")?,
        }],
        None,
    ))
}

pub(super) fn entry(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<StructuredAbility, ComplianceError> {
    if matches!(
        operation.operation_key.as_str(),
        "enters_with_variable_counters" | "static_counter_backed_self_prevention"
    ) {
        let [counter] = operation.operands.as_slice() else {
            return Err(ComplianceError::invalid(
                "local variable entry or counter prevention requires one counter kind",
            ));
        };
        let counter = counter_operand(counter)?;
        let ast = if operation.operation_key == "enters_with_variable_counters" {
            entry_effect(EffectSpec::EntersWithVariableCounters { counter })
        } else {
            composed_static(EffectSpec::StaticCounterBackedSelfPrevention { counter })
        };
        return Ok(StructuredAbility {
            face_index: 0,
            ordinal: ability_ordinal(index)?,
            ast,
        });
    }
    let [counter, count] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local entry-counter ability requires a counter kind and count",
        ));
    };
    let counter = counter_operand(counter)?;
    Ok(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: entry_effect(EffectSpec::EntersWithCounters {
            counter,
            count: EntryCounterAmount::Expression(vizier_content_magic::NumberExpr::Constant(
                i64::from(positive_u32_operand(count, "local entry counter count")?),
            )),
        }),
    })
}

fn entry_effect(effect: EffectSpec) -> AbilityAst {
    AbilityAst::StaticEffects {
        active_zones: vec![vizier_content_magic::AbilityZone::Battlefield],
        effects: vec![effect],
        duration: Some(vizier_content_magic::EffectDuration::WhileSource),
    }
}

fn counter_operand(counter: &proto::Value) -> Result<CounterKind, ComplianceError> {
    match rule_key_operand(counter) {
        Some("plus_one_plus_one") => Ok(CounterKind::PlusOnePlusOne),
        Some("plus_one_plus_zero") => Ok(CounterKind::PlusOnePlusZero),
        Some("minus_one_minus_one") => Ok(CounterKind::MinusOneMinusOne),
        Some("wind") => Ok(CounterKind::Wind),
        _ => Err(ComplianceError::unsupported(
            "local power/toughness counter kind is unsupported",
        )),
    }
}

pub(super) fn trigger(
    index: usize,
    operation: &proto::TypedOperation,
) -> Result<Option<StructuredAbility>, ComplianceError> {
    if operation.operation_key != "end_of_combat_participated_change_source_counter" {
        return Ok(None);
    }
    let [counter, amount] = operation.operands.as_slice() else {
        return Err(ComplianceError::invalid(
            "local end-of-combat counter trigger requires a counter kind and amount",
        ));
    };
    if rule_key_operand(counter) != Some("plus_one_plus_zero") || integer_operand(amount)? != -1 {
        return Err(ComplianceError::unsupported(
            "local end-of-combat counter trigger is unsupported",
        ));
    }
    Ok(Some(StructuredAbility {
        face_index: 0,
        ordinal: ability_ordinal(index)?,
        ast: AbilityAst::TriggeredEffects {
            trigger: Box::new(TriggerSpec {
                event: TriggerEventKind::StepOrPhase,
                step: Some(TriggerStep::EndOfCombat),
                source_tap_condition: SourceTapCondition::Any,
                additional_events: Vec::new(),
                activation_cost_filter: vizier_content_magic::TriggerActivationCostFilter::Any,
                activation_kind_filter: vizier_content_magic::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: Some(
                    TriggerConditionSpec::SourceAttackedOrBlockedThisCombat,
                ),
                from_zone: None,
                to_zone: None,
                zone_change_reason: vizier_content_magic::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::Any,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: None,
            }),
            active_zones: vec![vizier_content_magic::AbilityZone::Battlefield],
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![EffectSpec::ChangeSourceCounters {
                counter: CounterKind::PlusOnePlusZero,
                amount: vizier_content_magic::ResolutionNumberExpression::Constant(-1),
                maximum: None,
            }],
            duration: None,
        },
    }))
}
