//! Evolve lowers to an ordinary zone trigger, intervening comparison and source counter.
use crate::{
    AbilityAst, AbilityZone, CounterKind, EffectSpec, PermanentType, ResolutionNumberExpression,
    SourceTapCondition, TargetSpecPredicate, TriggerConditionSpec, TriggerControllerScope,
    TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn evolve() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(
            TriggerSpec {
                event: TriggerEventKind::ZoneChange,
                additional_events: Vec::new(),
                step: None,
                source_tap_condition: SourceTapCondition::Any,
                activation_cost_filter: crate::TriggerActivationCostFilter::Any,
                activation_kind_filter: crate::TriggerActivationKindFilter::Any,
                observation_condition: None,
                intervening_condition: Some(
                    TriggerConditionSpec::EnteringCreatureGreaterPowerOrToughness,
                ),
                from_zone: None,
                to_zone: Some(AbilityZone::Battlefield),
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: Some(TargetSpecPredicate::PermanentTypes(vec![
                    PermanentType::Creature,
                ])),
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: true,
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
        "keyword.evolve",
        "keyword.evolve",
    )
}

#[cfg(test)]
pub(crate) mod tests;
