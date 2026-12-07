//! Increment lowers to a cast trigger, captured payment comparison and source counter.
use crate::{
    AbilityAst, CounterKind, EffectSpec, ResolutionNumberExpression, SourceTapCondition,
    TriggerConditionSpec, TriggerControllerScope, TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn increment() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::SpellCast,
                additional_events: Vec::new(),
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: Some(
                    TriggerConditionSpec::SpellManaSpentGreaterThanSourcePowerOrToughness,
                ),
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: None,
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            vec![EffectSpec::ChangeSourceCounters {
                counter: CounterKind::PlusOnePlusOne,
                amount: ResolutionNumberExpression::Constant(1),
                maximum: None,
            }],
        ),
        "keyword.increment",
        "keyword.increment",
    )
}

#[cfg(test)]
pub(crate) mod tests;
