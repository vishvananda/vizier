//! Heroic is an ability word; the cast's target choices supply its trigger.

use crate::{
    AbilityAst, EffectSpec, SourceTapCondition, TargetSpecPredicate, TriggerControllerScope,
    TriggerEventKind, TriggerSpec, TriggerSubject,
};

pub(crate) fn trigger(
    effects: Vec<EffectSpec>,
    heroic: bool,
) -> (AbilityAst, &'static str, &'static str) {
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
                intervening_condition: None,
                from_zone: None,
                to_zone: None,
                zone_change_reason: crate::ZoneChangeReasonFilter::Any,
                object_filter: Some(TargetSpecPredicate::SpellTargetingSource),
                controller_scope: TriggerControllerScope::SourceController,
                exclude_source: false,
                subject: TriggerSubject::Any,
                resolution_payment: None,
                resolution_sacrifice: None,
            },
            effects,
        ),
        "trigger.cast_targeting_source",
        if heroic {
            "trigger.heroic"
        } else {
            "trigger.cast_targeting_source"
        },
    )
}

#[cfg(test)]
pub(crate) mod tests;
